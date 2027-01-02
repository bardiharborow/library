//! Finds works. Descriptions are indexed when they change. Files, shelves, collections and what a
//! person may see are looked up for every search.

use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD};
use diesel_async::AsyncPgConnection;
use serde::{Deserialize, Serialize};
use url::form_urlencoded;

use super::mapping::identifier_key;
use crate::{AppError, sql::sql};

#[derive(Deserialize)]
struct Number {
    work: String,
    class: String,
    value: String,
}

/// Updates the index for works. Those that were merged are removed from it.
pub async fn reindex(conn: &mut AsyncPgConnection, works: &[String]) -> Result<(), AppError> {
    if works.is_empty() {
        return Ok(());
    }
    let numbers: Vec<Number> = sql(
        "SELECT DISTINCT members.work, class::text, trim(value) AS value FROM (
            SELECT id AS work, resource_id FROM entities WHERE id = ANY ($1)
            UNION ALL SELECT work_id, resource_id FROM instances JOIN entities USING (id)
            WHERE work_id = ANY ($1) AND state IN ('draft', 'published')) AS members
        JOIN identifier_detail USING (resource_id) CROSS JOIN unnest(classes) AS class
        WHERE value IS NOT NULL AND class <> 'Barcode'
            AND NOT statuses && ARRAY['http://id.loc.gov/vocabulary/mstatus/cancinv', 'http://id.loc.gov/vocabulary/mstatus/incorrect']",
    )
    .bind(works)
    .all(conn)
    .await?;
    let (mut owners, mut keys) = (Vec::new(), Vec::new());
    for number in numbers {
        if let Some(key) = identifier_key(&number.class, &number.value) {
            owners.push(number.work);
            keys.push(key);
        }
    }
    sql("DELETE FROM search_documents USING entities WHERE work_id = id AND id = ANY ($1) AND state = 'merged'")
        .bind(works)
        .run(conn)
        .await?;
    sql(INDEX)
        .bind(works)
        .bind(owners)
        .bind(keys)
        .run(conn)
        .await?;
    sql("INSERT INTO search_names AS old
            SELECT id, name, coalesce((SELECT language FROM literal WHERE resource_id = named.resource_id AND language IS NOT NULL LIMIT 1), ''),
                search_key(resource_name(resource_id)), search_key(name)
            FROM (SELECT id, resource_id, CASE WHEN kind = 'agent' THEN agent_name(resource_id) ELSE resource_name(resource_id) END AS name
                FROM entities WHERE id IN (SELECT unnest(agents || subjects || series) FROM search_documents WHERE work_id = ANY ($1))) AS named
            WHERE name IS NOT NULL ORDER BY id
            ON CONFLICT (id) DO UPDATE SET (name, language, sort, key) = (excluded.name, excluded.language, excluded.sort, excluded.key)
                WHERE (old.name, old.language, old.sort) <> (excluded.name, excluded.language, excluded.sort)")
        .bind(works)
        .run(conn)
        .await?;
    Ok(())
}

const INDEX: &str = r"
WITH members AS (
    SELECT id AS work, resource_id, true AS is_work FROM entities WHERE id = ANY ($1) AND kind = 'work' AND state <> 'merged'
    UNION ALL
    SELECT work_id, resource_id, false FROM instances JOIN entities USING (id)
    WHERE work_id = ANY ($1) AND state IN ('draft', 'published')
), titles AS (
    SELECT work, is_work, title_id, coalesce(main_title, label) AS main, subtitle, part_number, part_name,
        classes <@ ARRAY['Title'] AS proper
    FROM members JOIN title_detail USING (resource_id) WHERE coalesce(main_title, label) IS NOT NULL
    UNION ALL
    SELECT work, false, hub_title.title_id, coalesce(main_title, label), subtitle, part_number, part_name, false
    FROM members JOIN resource_relationship_both AS link ON link.subject_id = members.resource_id AND link.property = 'expressionOf'
        JOIN title_detail AS hub_title ON hub_title.resource_id = link.object_id
    WHERE coalesce(main_title, label) IS NOT NULL
), main AS (
    SELECT DISTINCT ON (work) work, title_id,
        concat_ws('. ', main, nullif(concat_ws(', ', nullif(part_number, ''), nullif(part_name, '')), '')) AS title,
        coalesce(subtitle, '') AS subtitle,
        coalesce((SELECT language FROM literal WHERE resource_id = title_id AND language IS NOT NULL
            ORDER BY property, position LIMIT 1), '') AS language
    FROM titles ORDER BY work, is_work DESC, proper DESC, title_id
), people AS (
    SELECT DISTINCT work, agent_id, is_work, classes && ARRAY['PrimaryContribution'] AS main,
        min(contribution_id) OVER (PARTITION BY work, agent_id) AS position
    FROM members JOIN contribution_detail USING (resource_id) WHERE agent_id IS NOT NULL
), topics AS (
    SELECT work, object_id, resource_name(object_id) AS name FROM members JOIN resource_subject ON subject_id = resource_id
    UNION SELECT work, object_id, resource_name(object_id) FROM members JOIN resource_genre_form ON subject_id = resource_id
), links AS (
    SELECT DISTINCT work, associated.object_id AS series FROM members
    JOIN resource_link AS relation ON relation.subject_id = members.resource_id AND relation.property = 'relation'
    JOIN resource_link AS associated ON associated.subject_id = relation.object_id AND associated.property = 'associatedResource'
    JOIN resource_class ON resource_class.resource_id = associated.object_id AND class = 'Series'
), notes AS (
    SELECT work, resource_name(object_id) AS value FROM members JOIN resource_summary ON subject_id = resource_id
    UNION ALL SELECT work, resource_name(object_id) FROM members JOIN resource_note ON subject_id = resource_id
    UNION ALL SELECT work, concat_ws(' ', first_literal(object_id, 'classificationPortion'), first_literal(object_id, 'itemPortion'))
        FROM members JOIN resource_classification ON subject_id = resource_id
    UNION ALL SELECT work, array_to_string(agents || places, ' ') FROM members JOIN provision_activity_detail USING (resource_id)
    UNION ALL SELECT work_id, shelf_mark FROM copies JOIN items USING (id) JOIN instances ON instances.id = instance_id
        WHERE work_id = ANY ($1) AND state <> 'withdrawn'
), years AS (
    SELECT work, substring(date FROM '[0-9]{4}')::integer AS year
    FROM members JOIN provision_activity_detail USING (resource_id) WHERE date ~ '[0-9]{4}'
), numbers AS (
    SELECT * FROM unnest($2, $3) AS number (work, key)
), local AS (
    SELECT resource_id, id FROM entities WHERE resource_id IN (
        SELECT agent_id FROM people UNION SELECT object_id FROM topics UNION SELECT series FROM links)
)
INSERT INTO search_documents AS old
SELECT entities.id, entities.revision, main.title, main.subtitle, main.language,
    regexp_replace(search_key(main.title), '^(the|a|an) (?=.)', ''),
    ARRAY(SELECT DISTINCT unnest(ARRAY[search_key(main), search_key(concat_ws(' ', main, subtitle))]) FROM titles WHERE work = entities.id),
    coalesce((SELECT string_agg(name, '; ' ORDER BY main DESC, position) FROM (
        SELECT agent_name(agent_id) AS name, main, position FROM people WHERE work = entities.id AND is_work
        ORDER BY main DESC, position LIMIT 3) AS first), ''),
    ARRAY(SELECT DISTINCT unnest(ARRAY[search_key(agent_name(agent_id)), search_key(resource_name(agent_id))]) FROM people WHERE work = entities.id),
    ARRAY(SELECT DISTINCT key FROM numbers WHERE work = entities.id),
    ARRAY(SELECT DISTINCT id FROM people JOIN local ON local.resource_id = agent_id WHERE work = entities.id),
    ARRAY(SELECT DISTINCT id FROM topics JOIN local ON local.resource_id = object_id WHERE work = entities.id),
    ARRAY(SELECT DISTINCT id FROM links JOIN local ON local.resource_id = links.series WHERE work = entities.id),
    ARRAY(SELECT substring(iri FROM '/languages/([a-z]{3})$') FROM resource_language JOIN resource ON resource.id = object_id
        WHERE subject_id = entities.resource_id AND iri ~ '/languages/[a-z]{3}$'),
    ARRAY(SELECT class::text FROM resource_class WHERE resource_id = entities.resource_id AND class NOT IN ('Work', 'Monograph') ORDER BY class),
    (SELECT min(year) FROM years WHERE work = entities.id), (SELECT max(year) FROM years WHERE work = entities.id),
    coalesce(entities.published_at, entities.created_at),
    setweight(to_tsvector('simple', coalesce((SELECT string_agg(search_key(concat_ws(' ', main, subtitle, part_number, part_name)), ' ') FROM titles WHERE work = entities.id), '')), 'A')
    || setweight(to_tsvector('simple', coalesce((SELECT string_agg(search_key(resource_name(agent_id)), ' ') FROM people WHERE work = entities.id), '')), 'B')
    || setweight(to_tsvector('simple', coalesce((SELECT string_agg(search_key(name), ' ') FROM (
        SELECT name FROM topics WHERE work = entities.id UNION SELECT coalesce(title.main_title, resource_name(links.series))
        FROM links LEFT JOIN title_detail AS title ON title.resource_id = links.series WHERE work = entities.id) AS names), '')), 'C')
    || setweight(to_tsvector('simple', left(coalesce((SELECT string_agg(search_key(value), ' ') FROM notes WHERE work = entities.id), ''), 100000)), 'D')
FROM entities JOIN (
    SELECT id, coalesce(title, id) AS title, coalesce(subtitle, '') AS subtitle, coalesce(language, '') AS language
    FROM entities LEFT JOIN main ON main.work = id WHERE id = ANY ($1)) AS main USING (id)
WHERE entities.kind = 'work' AND entities.state <> 'merged' ORDER BY entities.id
ON CONFLICT (work_id) DO UPDATE SET (revision, title, subtitle, title_language, sort_title, title_keys,
    creators, creator_keys, identifiers, agents, subjects, series, languages, materials, year_from,
    year_to, added_at, document) = (excluded.revision, excluded.title, excluded.subtitle,
    excluded.title_language, excluded.sort_title, excluded.title_keys, excluded.creators,
    excluded.creator_keys, excluded.identifiers, excluded.agents, excluded.subjects, excluded.series,
    excluded.languages, excluded.materials, excluded.year_from, excluded.year_to, excluded.added_at,
    excluded.document)";

/// What to filter by. Each has its own name in addresses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Filter {
    Collection,
    Creator,
    Subject,
    Series,
    Material,
    Language,
    Format,
    Availability,
    Location,
    /// For librarians
    State,
}

impl Filter {
    pub const ALL: [Self; 10] = [
        Self::Availability,
        Self::Format,
        Self::Language,
        Self::Material,
        Self::Creator,
        Self::Subject,
        Self::Series,
        Self::Collection,
        Self::Location,
        Self::State,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Collection => "collection",
            Self::Creator => "creator",
            Self::Subject => "subject",
            Self::Series => "series",
            Self::Material => "material",
            Self::Language => "language",
            Self::Format => "format",
            Self::Availability => "available",
            Self::Location => "location",
            Self::State => "state",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Collection => "Collection",
            Self::Creator => "Person or organization",
            Self::Subject => "Subject",
            Self::Series => "Series",
            Self::Material => "Kind of material",
            Self::Language => "Language",
            Self::Format => "Digital format",
            Self::Availability => "Availability",
            Self::Location => "Location",
            Self::State => "Status of the record",
        }
    }

    /// The column with an array of values for each work
    /// Whether nearly every work has values of its own
    const fn is_entity(self) -> bool {
        matches!(self, Self::Creator | Self::Subject | Self::Series)
    }

    fn column(self) -> &'static str {
        match self {
            Self::Collection => "collections",
            Self::Creator => "agents",
            Self::Subject => "subjects",
            Self::Series => "series",
            Self::Material => "materials",
            Self::Language => "languages",
            Self::Format => "formats",
            Self::Availability => "availability",
            Self::Location => "shelves",
            Self::State => "states",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Sort {
    #[default]
    Relevance,
    Title,
    Added,
    /// By when the first file was added
    Acquired,
}

impl Sort {
    fn key(self) -> &'static str {
        match self {
            Self::Relevance => "relevance",
            Self::Title => "title",
            Self::Added => "added",
            Self::Acquired => "acquired",
        }
    }
}

/// A search, as its address has it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Query {
    pub text: String,
    /// Only look in titles, or only in names
    pub title: String,
    pub author: String,
    pub filters: Vec<(Filter, String)>,
    pub from: Option<i32>,
    pub to: Option<i32>,
    pub sort: Option<Sort>,
    pub cursor: String,
}

impl Query {
    pub fn parse(query: &str) -> Self {
        let mut parsed = Self::default();
        for (key, value) in form_urlencoded::parse(query.as_bytes()) {
            let value = super::record::clean(&value, false);
            if value.is_empty() || value.chars().count() > 1000 {
                continue;
            }
            match &*key {
                "q" | "query" => parsed.text = value,
                "title" => parsed.title = value,
                "author" => parsed.author = value,
                "from" => parsed.from = value.parse().ok(),
                "to" => parsed.to = value.parse().ok(),
                "cursor" => parsed.cursor = value,
                "sort" => {
                    parsed.sort = [Sort::Relevance, Sort::Title, Sort::Added, Sort::Acquired]
                        .into_iter()
                        .find(|sort| sort.key() == value);
                }
                name => {
                    if let Some(filter) = Filter::ALL.into_iter().find(|f| f.key() == name)
                        && parsed.filters.len() < 50
                        && !parsed.filters.contains(&(filter, value.clone()))
                    {
                        parsed.filters.push((filter, value));
                    }
                }
            }
        }
        parsed
    }

    /// The part of an address after `?`.
    pub fn write(&self) -> String {
        let mut query = form_urlencoded::Serializer::new(String::new());
        for (key, value) in [
            ("q", &self.text),
            ("title", &self.title),
            ("author", &self.author),
        ] {
            if !value.is_empty() {
                query.append_pair(key, value);
            }
        }
        for (filter, value) in &self.filters {
            query.append_pair(filter.key(), value);
        }
        for (key, year) in [("from", self.from), ("to", self.to)] {
            if let Some(year) = year {
                query.append_pair(key, &year.to_string());
            }
        }
        if let Some(sort) = self.sort {
            query.append_pair("sort", sort.key());
        }
        if !self.cursor.is_empty() {
            query.append_pair("cursor", &self.cursor);
        }
        query.finish()
    }

    /// The same search with a filter added or removed, from its first page.
    #[must_use]
    pub fn toggle(&self, filter: Filter, value: &str) -> Self {
        let mut query = self.clone();
        query.cursor.clear();
        let selected = (filter, value.to_owned());
        if query.filters.contains(&selected) {
            query.filters.retain(|known| *known != selected);
        } else {
            query.filters.push(selected);
        }
        query
    }

    #[must_use]
    pub fn with_sort(&self, sort: Sort) -> Self {
        Self {
            sort: Some(sort),
            cursor: String::new(),
            ..self.clone()
        }
    }

    pub fn selected(&self, filter: Filter) -> Vec<String> {
        let of = self.filters.iter().filter(|(known, _)| *known == filter);
        of.map(|(_, value)| value.clone()).collect()
    }

    pub fn has_text(&self) -> bool {
        [&self.text, &self.title, &self.author]
            .iter()
            .any(|text| !text.is_empty())
    }

    /// Searches are sorted by relevance, and lists by title.
    pub fn sorting(&self) -> Sort {
        match self.sort {
            Some(Sort::Relevance) | None if !self.has_text() => Sort::Title,
            sort => sort.unwrap_or_default(),
        }
    }

    /// Ties a cursor to this search, so that it can't be used for another one.
    fn bound(&self) -> String {
        let first = Self {
            cursor: String::new(),
            sort: Some(self.sorting()),
            ..self.clone()
        };
        let digest = <sha2::Sha256 as sha2::Digest>::digest(first.write());
        BASE64_URL_SAFE_NO_PAD.encode(digest.get(..9).unwrap_or_default())
    }

    fn read_cursor(&self) -> Result<Option<(String, String)>, AppError> {
        if self.cursor.is_empty() {
            return Ok(None);
        }
        let read = || {
            let bytes = BASE64_URL_SAFE_NO_PAD.decode(&self.cursor).ok()?;
            let (bound, key, id): (String, String, String) = serde_json::from_slice(&bytes).ok()?;
            (bound == self.bound()).then_some((key, id))
        };
        let cursor = read().ok_or_else(|| {
            AppError::BadRequest("The link to this page belongs to another search.".to_owned())
        })?;
        Ok(Some(cursor))
    }

    fn write_cursor(&self, key: &str, id: &str) -> String {
        let cursor = serde_json::json!([self.bound(), key, id]);
        BASE64_URL_SAFE_NO_PAD.encode(cursor.to_string())
    }
}

/// Who searches, and from where.
#[derive(Debug, Clone, Copy)]
pub struct Scope {
    /// Librarians also find drafts and hidden collections.
    pub librarian: bool,
    /// Only works with a file to download
    pub digital: bool,
    pub size: i64,
    pub facets: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct Hit {
    pub work_id: String,
    pub revision: i64,
    pub title: String,
    pub subtitle: String,
    pub title_language: String,
    pub creators: String,
    pub languages: Vec<String>,
    pub materials: Vec<String>,
    pub year_from: Option<i32>,
    pub year_to: Option<i32>,
    pub formats: Vec<String>,
    pub availability: Vec<String>,
    pub state: String,
    pub editions: i64,
    /// How many copies are on a shelf
    pub copies: i64,
    /// `identifier`, `title`, `name`, `subject` or `description`. Empty without a search.
    pub matched: String,
    pub cover: Option<Cover>,
    #[serde(skip_serializing)]
    key: String,
    #[serde(skip_serializing)]
    total: i64,
}

#[derive(PartialEq, Eq, Debug, Clone, Deserialize, Serialize)]
pub struct Cover {
    pub id: String,
    pub width: i32,
    pub height: i32,
}

impl Hit {
    pub fn years(&self) -> String {
        match (self.year_from, self.year_to) {
            (Some(from), Some(to)) if from != to => format!("{from}–{to}"),
            (Some(year), _) => year.to_string(),
            _ => String::new(),
        }
    }

    /// What there is of the work, such as `1813–2003, 3 editions, 2 on the shelf, EPUB`
    pub fn summary(&self) -> String {
        let mut parts = vec![self.years()];
        if self.editions > 1 {
            parts.push(format!("{} editions", self.editions));
        }
        if self.copies > 0 {
            parts.push(format!("{} on the shelf", self.copies));
        }
        if !self.formats.is_empty() {
            let formats: Vec<&str> = self
                .formats
                .iter()
                .map(|format| format_label(format))
                .collect();
            parts.push(format!("Download: {}", formats.join(", ")));
        }
        parts.retain(|part| !part.is_empty());
        if parts.is_empty() {
            "No copy available".to_owned()
        } else {
            parts.join(" · ")
        }
    }

    /// Why it was found
    pub fn reason(&self) -> &'static str {
        match self.matched.as_str() {
            "identifier" => "Same number",
            "title" => "Matches the title",
            "name" => "Matches a name",
            "subject" => "Matches a subject or series",
            "description" => "Matches the description",
            _ => "",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Facet {
    pub filter: Filter,
    pub values: Vec<FacetValue>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FacetValue {
    pub value: String,
    pub label: String,
    pub count: i64,
    pub selected: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Page {
    pub hits: Vec<Hit>,
    pub total: i64,
    /// The cursor of the next page
    pub next: Option<String>,
    pub facets: Vec<Facet>,
}

/// Turns what someone typed into the identifiers that it may be.
fn identifiers(text: &str) -> Vec<String> {
    let mut keys = Vec::new();
    for class in ["Isbn", "Issn", "Lccn", "OclcNumber", "Doi", "Local"] {
        keys.extend(identifier_key(class, text));
    }
    keys
}

/// What `tsquery` needs to find every word, the last of which may be unfinished.
fn words(key: &str, weight: &str) -> String {
    let words: Vec<&str> = key.split(' ').filter(|word| !word.is_empty()).collect();
    let last = words.len().saturating_sub(1);
    let word = |(i, word): (usize, &&str)| {
        // `search_key` leaves only letters and digits.
        let prefix = if i == last { "*" } else { "" };
        match (prefix, weight) {
            ("", "") => (*word).to_owned(),
            _ => format!("{word}:{prefix}{weight}"),
        }
    };
    words
        .iter()
        .enumerate()
        .map(word)
        .collect::<Vec<_>>()
        .join(" & ")
}

/// Scripts that don't put spaces between words
fn is_unspaced(text: &str) -> bool {
    text.chars().any(|c| matches!(c, '\u{0E00}'..='\u{0EFF}' | '\u{1000}'..='\u{109F}'
        | '\u{1780}'..='\u{17FF}' | '\u{3040}'..='\u{30FF}' | '\u{3400}'..='\u{9FFF}' | '\u{20000}'..='\u{3FFFF}'))
}

/// The first part of a statement, which ends with the table `rows` of works that match the words. The
/// filters aren't applied yet.
struct Prepared {
    q: crate::sql::Sql,
    /// A condition for each filter in use
    tests: Vec<(Filter, String)>,
}

impl Prepared {
    /// Every condition but that of one filter
    fn except(&self, skipped: Option<Filter>) -> String {
        let tests: Vec<_> = self
            .tests
            .iter()
            .filter(|(filter, _)| Some(*filter) != skipped)
            .map(|(_, test)| test.as_str())
            .collect();
        if tests.is_empty() {
            "true".to_owned()
        } else {
            tests.join(" AND ")
        }
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "builds one answer or query from top to bottom"
)]
#[expect(
    clippy::similar_names,
    reason = "these are the words that the catalogue uses"
)]
async fn prepare(
    conn: &mut AsyncPgConnection,
    query: &Query,
    scope: Scope,
) -> Result<Prepared, AppError> {
    let keys: Vec<String> =
        sql("SELECT search_key(text) FROM unnest($1) WITH ORDINALITY AS t (text, n) ORDER BY n")
            .bind(vec![
                query.text.clone(),
                query.title.clone(),
                query.author.clone(),
            ])
            .values(conn)
            .await?;
    let [text_key, title_key, author_key] = <[String; 3]>::try_from(keys).unwrap_or_default();

    let mut q = sql("WITH ");
    // Which works match the words, and how well
    let mut from =
        "search_documents AS d JOIN holdings AS held ON held.work_id = d.work_id".to_owned();
    if !scope.librarian {
        from += " JOIN member_works ON member_works.work_id = d.work_id";
    }
    let mut conditions = vec!["held.state IN ('draft', 'published')".to_owned()];
    if scope.librarian && !query.selected(Filter::State).is_empty() {
        // Retired works are only found if someone asks for them.
        conditions = vec!["held.state <> 'merged'".to_owned()];
    }
    let (mut score, mut matched) = ("0::real".to_owned(), "''".to_owned());
    if !query.text.is_empty() {
        let numbers = q.placeholder(identifiers(&query.text));
        let key = q.placeholder(&text_key);
        let all = q.placeholder(words(&text_key, ""));
        let (titles, names, subjects) = (
            q.placeholder(words(&text_key, "A")),
            q.placeholder(words(&text_key, "AB")),
            q.placeholder(words(&text_key, "ABC")),
        );
        let mut any = format!(
            "d.identifiers && {numbers} OR ({all} <> '' AND d.document @@ {all}::text::tsquery)"
        );
        if is_unspaced(&query.text) {
            any.extend([
                " OR EXISTS (SELECT FROM unnest(title_keys || creator_keys) AS k WHERE strpos(k, ",
                &key,
                ") > 0)",
            ]);
        }
        if scope.librarian {
            // The barcode of a copy
            let owner: Option<String> = sql(
                "SELECT work_id FROM barcodes JOIN items ON items.id = copy_id
                JOIN instances ON instances.id = instance_id WHERE barcodes.value = $1",
            )
            .bind(query.text.trim())
            .value(conn)
            .await?;
            let owner = q.placeholder(owner.unwrap_or_default());
            let barcode = format!("d.work_id = {owner}");
            any.extend([" OR ", &barcode]);
            matched = format!("WHEN {barcode} THEN 'identifier'");
        } else {
            matched.clear();
        }
        conditions.push(format!("({any})"));
        matched = format!(
            "CASE WHEN d.identifiers && {numbers} THEN 'identifier' {matched}
            WHEN {all} = '' THEN 'title'
            WHEN {key} = ANY (title_keys) OR d.document @@ {titles}::text::tsquery THEN 'title'
            WHEN {key} = ANY (creator_keys) OR d.document @@ {names}::text::tsquery THEN 'name'
            WHEN d.document @@ {subjects}::text::tsquery THEN 'subject'
            WHEN d.document @@ {all}::text::tsquery THEN 'description' ELSE 'title' END"
        );
        score = format!(
            "CASE WHEN d.identifiers && {numbers} THEN 30 WHEN {key} = ANY (title_keys) THEN 20
            WHEN {key} = ANY (creator_keys) THEN 10 ELSE 0 END
            + CASE WHEN {all} = '' THEN 0 ELSE ts_rank(d.document, {all}::text::tsquery) END"
        );
    }
    for (key, weight) in [(&title_key, "A"), (&author_key, "B")] {
        if !key.is_empty() {
            let words = q.placeholder(words(key, weight));
            conditions.push(format!("d.document @@ {words}::text::tsquery"));
        }
    }
    if let Some(year) = query.from {
        let year = q.placeholder(year);
        conditions.push(format!("d.year_to >= {year}"));
    }
    if let Some(year) = query.to {
        let year = q.placeholder(year);
        conditions.push(format!("d.year_from <= {year}"));
    }
    if scope.digital {
        conditions
            .push("d.work_id IN (SELECT work_id FROM holdings WHERE formats <> '{}')".to_owned());
    }
    // Counts need the other filters for each value, so each filter becomes a column there. Without
    // counts, they only narrow the search.
    let hidden = if scope.librarian {
        "true"
    } else {
        "NOT librarians_only"
    };
    q.push(&format!(
        "lists AS MATERIALIZED (
            SELECT work_id, array_agg(collection_id) AS collections FROM collection_works
            JOIN collections ON collections.id = collection_id WHERE {hidden} GROUP BY work_id
        ), rows AS (
            SELECT d.work_id, held.state, ({score})::real AS score, {matched} AS matched,
                d.agents, d.subjects, d.series, d.materials, d.languages, d.sort_title, d.added_at,
                held.acquired_at, held.formats, held.copies, held.shelves,
                CASE WHEN held.formats <> '{{}}' AND held.copies > 0 THEN ARRAY['digital', 'shelf']
                    WHEN held.formats <> '{{}}' THEN ARRAY['digital']
                    WHEN held.copies > 0 THEN ARRAY['shelf'] ELSE ARRAY['none'] END AS availability,
                coalesce(lists.collections, '{{}}') AS collections, ARRAY[held.state] AS states
            FROM {from} LEFT JOIN lists ON lists.work_id = d.work_id WHERE {}
        )",
        conditions.join(" AND ")
    ));
    let mut tests = Vec::new();
    for filter in Filter::ALL {
        let values = query.selected(filter);
        if !values.is_empty() && (filter != Filter::State || scope.librarian) {
            let values = q.placeholder(values);
            // Whoever chooses a room means all of its shelves.
            let values = if filter == Filter::Location {
                format!(
                    "ARRAY(WITH RECURSIVE inside AS (
                        SELECT id FROM locations WHERE id = ANY ({values})
                        UNION SELECT locations.id FROM locations JOIN inside ON locations.parent_id = inside.id
                    ) SELECT id FROM inside)"
                )
            } else {
                values
            };
            tests.push((filter, format!("{} && {values}", filter.column())));
        }
    }
    Ok(Prepared { q, tests })
}

/// What lists are sorted by, as text. Later things come first if the order is by time.
fn sort_key(sort: Sort) -> &'static str {
    match sort {
        Sort::Relevance => "lpad((1000000000 - round(score * 1000000))::bigint::text, 12, '0')",
        Sort::Title => "sort_title",
        Sort::Added => {
            "lpad((100000000000000000 - (extract(epoch FROM added_at) * 1000000)::bigint)::text, 18, '0')"
        }
        Sort::Acquired => {
            "lpad((100000000000000000 - coalesce(extract(epoch FROM acquired_at) * 1000000, 0)::bigint)::text, 18, '0')"
        }
    }
}

/// How many works there would be with each value of a filter, given the other filters
async fn count_facets(
    conn: &mut AsyncPgConnection,
    query: &Query,
    prepared: &Prepared,
    librarian: bool,
) -> Result<Vec<Facet>, AppError> {
    let mut counts = prepared.q.clone();
    // Most works have the same few languages, formats, shelves and so on, so these are counted
    // for groups of works. Tests of people and subjects are part of what makes a group.
    let (grouped, single): (Vec<Filter>, Vec<Filter>) =
        Filter::ALL.iter().partition(|filter| !filter.is_entity());
    let columns: Vec<&str> = grouped.iter().map(|filter| filter.column()).collect();
    let mut group = columns.join(", ");
    for (filter, test) in &prepared.tests {
        if single.contains(filter) {
            group.extend([", ", test, " AS ", filter.column(), "_fits"]);
        }
    }
    let positions: Vec<String> = (1..=columns.len()
        + prepared
            .tests
            .iter()
            .filter(|(filter, _)| single.contains(filter))
            .count())
        .map(|n| n.to_string())
        .collect();
    counts.push(&format!(
        ", alike AS MATERIALIZED (
            SELECT {group}, count(*) AS works, row_number() OVER () AS id FROM rows GROUP BY {}
        )",
        positions.join(", ")
    ));
    let parts: Vec<String> = Filter::ALL
        .iter()
        .filter(|filter| librarian || **filter != Filter::State)
        .map(|filter| {
            let column = filter.column();
            let selected = counts.placeholder(query.selected(*filter));
            let fits: Vec<String> = prepared
                .tests
                .iter()
                .filter(|(tested, _)| tested != filter)
                .map(|(tested, test)| {
                    if grouped.contains(filter) && single.contains(tested) {
                        format!("{}_fits", tested.column())
                    } else {
                        test.clone()
                    }
                })
                .collect();
            let test = if fits.is_empty() { "true".to_owned() } else { fits.join(" AND ") };
            let values = if *filter == Filter::Location {
                // A work counts once for a room, however many of its shelves it is on.
                format!(
                    "(WITH RECURSIVE above AS (
                        SELECT id AS shelf, id, parent_id FROM locations
                        UNION ALL SELECT shelf, locations.id, locations.parent_id FROM above JOIN locations ON locations.id = above.parent_id
                    ) SELECT DISTINCT alike.id, above.id AS value, works FROM alike CROSS JOIN unnest(shelves) AS own
                        JOIN above ON shelf = own WHERE {test}) AS places"
                )
            } else if grouped.contains(filter) {
                format!("alike CROSS JOIN unnest({column}) AS value WHERE {test}")
            } else {
                format!("(SELECT 1 AS works, value FROM rows CROSS JOIN unnest({column}) AS value WHERE {test}) AS own")
            };
            format!(
                "(SELECT '{}' AS filter, value, sum(works)::bigint AS count, value = ANY ({selected}) AS selected
                FROM {values} GROUP BY value
                ORDER BY selected DESC, count DESC, value LIMIT 12 + cardinality({selected}))",
                filter.key()
            )
        })
        .collect();
    counts.push(&format!(
        " SELECT counted.*, coalesce(
            CASE filter WHEN 'collection' THEN (SELECT name FROM collections WHERE id = value)
                WHEN 'location' THEN location_path(value)
                WHEN 'creator' THEN (SELECT name FROM search_names WHERE id = value)
                WHEN 'subject' THEN (SELECT name FROM search_names WHERE id = value)
                WHEN 'series' THEN (SELECT name FROM search_names WHERE id = value)
            END, value) AS label FROM ({}) AS counted",
        parts.join(" UNION ALL ")
    ));
    Ok(facets(counts.all(conn).await?))
}

pub async fn search(
    conn: &mut AsyncPgConnection,
    query: &Query,
    scope: Scope,
) -> Result<Page, AppError> {
    let cursor = query.read_cursor()?;
    let prepared = prepare(conn, query, scope).await?;
    let except = |skipped| prepared.except(skipped);
    let mut q = prepared.q.clone();

    let facets = if scope.facets {
        count_facets(conn, query, &prepared, scope.librarian).await?
    } else {
        Vec::new()
    };

    let key = sort_key(query.sorting());
    let after = match &cursor {
        Some((key, id)) => {
            let (key, id) = (q.placeholder(key), q.placeholder(id));
            format!("(key, work_id) > ({key} COLLATE \"C\", {id} COLLATE \"C\")")
        }
        None => "true".to_owned(),
    };
    let size = q.placeholder(scope.size + 1);
    q.push(&format!(
        ", sorted AS (
            SELECT work_id COLLATE \"default\" AS own, work_id COLLATE \"C\" AS work_id, {key} COLLATE \"C\" AS key, count(*) OVER () AS total, matched, formats, availability, copies, state
            FROM rows WHERE {}
        ), page AS (SELECT * FROM sorted WHERE {after} ORDER BY key, work_id LIMIT {size})
        SELECT page.*, d.revision, d.title, d.subtitle, d.title_language, d.creators, d.languages, d.materials,
            d.year_from, d.year_to,
            (SELECT count(*) FROM instances JOIN entities USING (id) WHERE work_id = page.own
                AND entities.state IN ('published', CASE WHEN {} THEN 'draft' END)) AS editions,
            (SELECT to_jsonb(cover) FROM (SELECT covers.id, width, height FROM visible_covers AS covers
                JOIN instances ON instances.id = instance_id JOIN entities ON entities.id = instances.id
                WHERE work_id = page.own AND entities.state = 'published'
                ORDER BY instances.digital DESC, covers.created_at, covers.id LIMIT 1) AS cover) AS cover
        FROM page JOIN search_documents AS d ON d.work_id = page.own ORDER BY page.key, page.work_id",
        except(None),
        scope.librarian
    ));
    let mut hits: Vec<Hit> = q.all(conn).await?;
    let more = i64::try_from(hits.len()).is_ok_and(|found| found > scope.size);
    if more {
        hits.pop();
    }
    let next = hits
        .last()
        .filter(|_| more)
        .map(|last| query.write_cursor(&last.key, &last.work_id));
    Ok(Page {
        // A page after the last one still has a total of zero, which nobody is sent to.
        total: hits.first().map_or(0, |hit| hit.total),
        hits,
        next,
        facets,
    })
}

#[derive(Deserialize)]
struct Counted {
    filter: String,
    value: String,
    label: String,
    count: i64,
    selected: bool,
}

fn facets(counted: Vec<Counted>) -> Vec<Facet> {
    let mut facets: Vec<Facet> = Filter::ALL
        .into_iter()
        .map(|filter| Facet {
            filter,
            values: Vec::new(),
        })
        .collect();
    for row in counted {
        let Some(facet) = facets
            .iter_mut()
            .find(|facet| facet.filter.key() == row.filter)
        else {
            continue;
        };
        facet.values.push(FacetValue {
            label: value_label(facet.filter, &row.value, &row.label),
            value: row.value,
            count: row.count,
            selected: row.selected,
        });
    }
    facets.retain(|facet| !facet.values.is_empty());
    facets
}

/// A digital edition with files that someone may download
#[derive(Debug, Clone, Deserialize)]
pub struct Publication {
    pub instance_id: String,
    pub work_id: String,
    pub modified: String,
    key: String,
}

/// A part of a list of digital editions
#[derive(Debug, Clone, Default)]
pub struct Publications {
    pub found: Vec<Publication>,
    pub total: i64,
    /// Where the other parts start. The first part needs no cursor, so it is an empty one.
    pub next: Option<String>,
    pub previous: Option<String>,
    pub last: Option<String>,
    /// By filter and value, with how many editions have it
    pub facets: Vec<(Filter, String, i64)>,
}

/// Lists digital editions instead of works. Filters by format look at the edition's own files.
#[expect(
    clippy::too_many_lines,
    reason = "builds one answer or query from top to bottom"
)]
pub async fn publications(
    conn: &mut AsyncPgConnection,
    query: &Query,
    librarian: bool,
    size: i64,
) -> Result<Publications, AppError> {
    #[derive(Deserialize)]
    struct Found {
        total: i64,
        rows: Vec<Publication>,
        before: Vec<(String, String)>,
        last: Option<(String, String)>,
        facets: Vec<(Filter, String, i64)>,
    }
    let cursor = query.read_cursor()?;
    let prepared = prepare(
        conn,
        query,
        Scope {
            librarian,
            digital: true,
            size,
            facets: false,
        },
    )
    .await?;
    let mut q = prepared.q.clone();
    let (after, before) = match &cursor {
        Some((key, id)) => {
            let (key, id) = (q.placeholder(key), q.placeholder(id));
            let place = format!("({key} COLLATE \"C\", {id} COLLATE \"C\")");
            (
                format!("(key, instance_id) > {place}"),
                format!("(key, instance_id) <= {place}"),
            )
        }
        None => ("true".to_owned(), "false".to_owned()),
    };
    let (part, more) = (q.placeholder(size), q.placeholder(size + 1));
    let facet = |filter: Filter| {
        let (column, test) = (filter.column(), prepared.except(Some(filter)));
        format!(
            "SELECT '{}' AS filter, value, sum(works)::bigint AS count FROM (
                SELECT {column} AS list, count(*) AS works FROM eligible WHERE {test} GROUP BY list
            ) AS alike, unnest(list) AS value GROUP BY value",
            filter.key()
        )
    };
    // Only what is asked about, because there may be many rows
    let mut others = vec![Filter::Language.column()];
    for (filter, _) in &prepared.tests {
        if *filter != Filter::Format && !others.contains(&filter.column()) {
            others.push(filter.column());
        }
    }
    let others = others.join(", ");
    q.push(&format!(
        ", eligible AS MATERIALIZED (
            SELECT instance_id, work_id, changed_at, {key} COLLATE \"C\" AS key, formats, {others}
            FROM (SELECT instance_id COLLATE \"C\" AS instance_id, work_id, formats, acquired_at, changed_at FROM digital_holdings) AS own
            JOIN (SELECT work_id, score, added_at, sort_title, {others} FROM rows) AS rows USING (work_id)
        ), sorted AS MATERIALIZED (
            SELECT instance_id COLLATE \"default\" AS own, instance_id, work_id, changed_at, key FROM eligible WHERE {all}
        ), part AS (SELECT * FROM sorted WHERE {after} ORDER BY key, instance_id LIMIT {more})
        SELECT (SELECT count(*) FROM sorted) AS total,
            (SELECT coalesce(jsonb_agg(jsonb_build_object('instance_id', instance_id, 'work_id', part.work_id, 'key', key,
                'modified', greatest(changed_at, (SELECT max(created_at) FROM visible_covers WHERE visible_covers.instance_id = part.own),
                    (SELECT max(updated_at) FROM entities WHERE id = ANY (agents || subjects || series || ARRAY[part.own, part.work_id]))))
                ORDER BY key, instance_id), '[]') FROM part JOIN search_documents USING (work_id)) AS rows,
            (SELECT coalesce(jsonb_agg(jsonb_build_array(key, instance_id) ORDER BY key DESC, instance_id DESC), '[]')
                FROM (SELECT * FROM sorted WHERE {before} ORDER BY key DESC, instance_id DESC LIMIT {more}) AS earlier) AS before,
            (SELECT jsonb_build_array(key, instance_id) FROM sorted ORDER BY key DESC, instance_id DESC
                OFFSET (SELECT (greatest(count(*), 1) - 1) % {part} + 1 FROM sorted) LIMIT 1) AS last,
            (SELECT coalesce(jsonb_agg(jsonb_build_array(filter, value, count) ORDER BY count DESC, value), '[]')
                FROM ({formats} UNION ALL {languages}) AS counted) AS facets",
        key = sort_key(query.sorting()),
        all = prepared.except(None),
        formats = facet(Filter::Format),
        languages = facet(Filter::Language),
    ));
    let mut found: Found = q.one(conn).await?;
    let fits = |count: usize| i64::try_from(count).is_ok_and(|count| count <= size);
    let more = !fits(found.rows.len());
    if more {
        found.rows.pop();
    }
    let next = found
        .rows
        .last()
        .filter(|_| more)
        .map(|last| query.write_cursor(&last.key, &last.instance_id));
    let previous = cursor.is_some().then(|| match found.before.last() {
        Some((key, id)) if !fits(found.before.len()) => query.write_cursor(key, id),
        _ => String::new(),
    });
    let last = found
        .last
        .filter(|_| found.total > size)
        .map(|(key, id)| query.write_cursor(&key, &id));
    Ok(Publications {
        found: found.rows,
        total: found.total,
        next,
        previous,
        last,
        facets: found.facets,
    })
}

/// One of them, if this person may see it
pub async fn publication(
    conn: &mut AsyncPgConnection,
    instance: &str,
    librarian: bool,
) -> Result<Option<Publication>, AppError> {
    sql("SELECT instance_id, work_id, '' AS key, greatest(max(updated_at),
            (SELECT max(created_at) FROM visible_covers WHERE instance_id = $1),
            (SELECT max(e.updated_at) FROM search_documents d JOIN entities e ON e.id = ANY (agents || subjects || series || ARRAY[d.work_id, $1])
                WHERE d.work_id = a.work_id)) AS modified
        FROM deliverable_assets a WHERE instance_id = $1 AND ($2 OR work_id IN (SELECT work_id FROM member_works)) GROUP BY instance_id, work_id")
        .bind(instance)
        .bind(librarian)
        .optional(conn)
        .await
}

/// What to call a value that is a code.
pub fn value_label(filter: Filter, value: &str, label: &str) -> String {
    match filter {
        Filter::Language => {
            let name = super::language::name(value);
            if name.is_empty() { value } else { name }.to_owned()
        }
        Filter::Material => crate::rdf::vocabulary::REGISTRY
            .get(&format!("{}{value}", crate::rdf::BF))
            .map_or_else(|| value.to_owned(), |term| term.label.clone()),
        Filter::Format => format_label(value).to_owned(),
        Filter::Availability => match value {
            "digital" => "Available digitally",
            "shelf" => "On the shelf",
            _ => "Not available",
        }
        .to_owned(),
        Filter::State => match value {
            "draft" => "Draft",
            "published" => "Published",
            _ => "Retired",
        }
        .to_owned(),
        _ => label.to_owned(),
    }
}

pub fn format_label(media_type: &str) -> &str {
    match media_type {
        "application/epub+zip" => "EPUB",
        "application/pdf" => "PDF",
        "text/plain" => "Plain text",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_restore_the_search() {
        let address = "q=emma+w&creator=a1&creator=a2&language=eng&from=1800&to=1900&sort=added";
        let query = Query::parse(address);
        assert_eq!(query.write(), address);
        assert_eq!(query.selected(Filter::Creator), ["a1", "a2"]);
        assert_eq!(
            query
                .toggle(Filter::Creator, "a1")
                .selected(Filter::Creator),
            ["a2"]
        );
        assert_eq!(query.sorting(), Sort::Added);
        assert_eq!(Query::parse("").sorting(), Sort::Title);
        assert_eq!(Query::parse("q=a").sorting(), Sort::Relevance);
    }

    #[test]
    fn cursors_belong_to_one_search() {
        let mut query = Query::parse("q=emma");
        let cursor = query.write_cursor("key", "w1");
        query.cursor.clone_from(&cursor);
        assert_eq!(
            query.read_cursor().unwrap(),
            Some(("key".to_owned(), "w1".to_owned()))
        );
        for other in ["q=emm", "q=emma&sort=title", "q=emma&language=eng"] {
            let mut query = Query::parse(other);
            query.cursor.clone_from(&cursor);
            assert!(query.read_cursor().is_err(), "{other}");
        }
    }

    #[test]
    fn the_last_word_can_be_unfinished() {
        assert_eq!(words("pride and prej", ""), "pride & and & prej:*");
        assert_eq!(words("pride prej", "AB"), "pride:AB & prej:*AB");
        assert_eq!(words("", ""), "");
    }
}

//! Catalogues on the internet that can describe a publication.

use std::{
    collections::{BTreeSet, HashMap},
    time::Duration,
};

use anyhow::{Context, bail, ensure};
use diesel::{prelude::*, sql_query, sql_types};
use diesel_async::RunQueryDsl;
use futures_util::future::BoxFuture;
use reqwest::header::LOCATION;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use url::Url;

use crate::{
    AppState,
    catalogue::{
        Candidate, Classification, Contributor, Identifier, Record, Series, Subject, language,
        marc,
        record::{clean, isbn10_check, normalize_isbn, normalize_lccn, tidy_date},
    },
    covers,
    oidc::read_limited,
};

/// Wikidata's answers are the largest, because it can't leave out what isn't needed.
const MAX_RESPONSE: usize = 16 * 1024 * 1024;
/// How many matches to ask each source for.
const MAX_MATCHES: usize = 5;
/// Popular books have hundreds.
const MAX_SUBJECTS: usize = 10;
const MAX_REDIRECTS: usize = 5;

/// What to look for. Numbers are in the form that `normalize_isbn` and `normalize_lccn` return.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", tag = "by", content = "value")]
pub enum Query {
    Isbn(String),
    Lccn(String),
    Title(String),
}

impl Query {
    /// Checks what someone typed. The error is written for them.
    pub fn new(by: &str, text: &str) -> Result<Self, String> {
        let text = clean(text, false);
        match by {
            "isbn" => normalize_isbn(&text)
                .map(Self::Isbn)
                .ok_or_else(|| format!("“{text}” is not a valid ISBN.")),
            "lccn" => normalize_lccn(&text)
                .map(Self::Lccn)
                .ok_or_else(|| format!("“{text}” is not a valid LCCN.")),
            _ if text.is_empty() => Err("Enter a title.".to_owned()),
            _ => Ok(Self::Title(text)),
        }
    }

    /// Identifies the query in the cache.
    pub fn key(&self) -> String {
        match self {
            Self::Isbn(value) => format!("isbn:{value}"),
            Self::Lccn(value) => format!("lccn:{value}"),
            Self::Title(value) => format!("title:{}", value.to_lowercase()),
        }
    }
}

pub trait MetadataSource: Send + Sync {
    /// A short name, for the `sources` columns
    fn id(&self) -> &'static str;

    /// The shortest time between requests that the source allows
    fn interval(&self) -> Duration;

    fn search<'a>(
        &'a self,
        state: &'a AppState,
        query: &'a Query,
    ) -> BoxFuture<'a, anyhow::Result<Vec<Candidate>>>;

    /// Where to find a picture of the cover, for a candidate from this source
    fn cover(&self, _candidate: &Candidate) -> Option<Url> {
        None
    }
}

/// The name of a source, for people.
pub fn label(id: &str) -> &str {
    match id {
        "loc" => "Library of Congress",
        "openlibrary" => "Open Library",
        "wikidata" => "Wikidata",
        "marcxml" => "MARCXML import",
        "file" => "The file",
        "manual" => "Entered by hand",
        _ => id,
    }
}

/// Waits for this source's turn, which all instances of the app share, then fetches a page.
async fn fetch(state: &AppState, source: &dyn MetadataSource, url: Url) -> anyhow::Result<String> {
    #[derive(QueryableByName)]
    struct Turn {
        #[diesel(sql_type = sql_types::Double)]
        wait: f64,
    }
    let turn: Turn = {
        let mut conn = state.db.get().await?;
        sql_query(
            "INSERT INTO source_limits AS s (source, next_at)
            VALUES ($1, clock_timestamp() + make_interval(secs => $2))
            ON CONFLICT (source) DO UPDATE SET
                next_at = greatest(s.next_at, clock_timestamp()) + make_interval(secs => $2)
            RETURNING extract(epoch FROM next_at - clock_timestamp())::float8 - $2 AS wait",
        )
        .bind::<sql_types::Text, _>(source.id())
        .bind::<sql_types::Double, _>(source.interval().as_secs_f64())
        .get_result(&mut conn)
        .await?
    };
    tokio::time::sleep(Duration::try_from_secs_f64(turn.wait).unwrap_or_default()).await;

    let response = state.http.get(url).send().await?;
    let status = response.status();
    ensure!(status.is_success(), "the server answered with {status}");
    let body = read_limited(response, MAX_RESPONSE).await?;
    String::from_utf8(body).context("the answer isn't UTF-8")
}

/// Downloads a picture from an address that a source gave.
pub async fn download(state: &AppState, mut url: Url) -> anyhow::Result<Vec<u8>> {
    for _ in 0..=MAX_REDIRECTS {
        let response = state.http.get(url.clone()).send().await?;
        let status = response.status();
        if status.is_redirection() {
            let location = response.headers().get(LOCATION);
            let location = location.context("a redirect leads nowhere")?.to_str()?;
            let next = url.join(location)?;
            ensure!(may_follow(&url, &next), "a redirect leads to another site");
            url = next;
            continue;
        }
        ensure!(status.is_success(), "the server answered with {status}");
        return read_limited(response, covers::MAX_FILE).await;
    }
    bail!("there are too many redirects")
}

/// Open Library keeps its covers at the Internet Archive. Nothing else is followed, so that nobody
/// can make the app send requests inside its own network.
fn may_follow(from: &Url, to: &Url) -> bool {
    let archive = to
        .domain()
        .is_some_and(|domain| domain == "archive.org" || domain.ends_with(".archive.org"));
    from.origin() == to.origin() || (archive && to.scheme() == "https")
}

/// The Library of Congress catalogue, over SRU, <https://www.loc.gov/standards/sru/>.
pub struct Library {
    pub url: Url,
    pub interval: Duration,
}

impl Library {
    pub fn new() -> anyhow::Result<Self> {
        Ok(Self {
            url: "https://lx2.loc.gov/sru/lcdb".parse()?,
            // It allows 30 requests for MARCXML a minute, and blocks clients for an hour after that.
            interval: Duration::from_secs(2),
        })
    }

    fn request(&self, query: &Query) -> Url {
        let query = match query {
            Query::Isbn(isbn) => format!("bath.isbn={isbn}"),
            Query::Lccn(lccn) => format!("bath.lccn={lccn}"),
            Query::Title(title) => {
                let title = title.replace('\\', "\\\\").replace('"', "\\\"");
                format!("dc.title=\"{title}\"")
            }
        };
        let mut url = self.url.clone();
        url.query_pairs_mut()
            .append_pair("version", "1.1")
            .append_pair("operation", "searchRetrieve")
            .append_pair("query", &query)
            .append_pair("maximumRecords", &MAX_MATCHES.to_string())
            .append_pair("recordSchema", "marcxml");
        url
    }
}

impl MetadataSource for Library {
    fn id(&self) -> &'static str {
        "loc"
    }

    fn interval(&self) -> Duration {
        self.interval
    }

    fn search<'a>(
        &'a self,
        state: &'a AppState,
        query: &'a Query,
    ) -> BoxFuture<'a, anyhow::Result<Vec<Candidate>>> {
        Box::pin(async move {
            let xml = fetch(state, self, self.request(query)).await?;
            let records = marc::read(&xml)?;
            Ok(records
                .into_iter()
                .filter(|(record, _)| !record.title.is_empty())
                .map(|(record, original)| Candidate {
                    source: self.id().to_owned(),
                    key: marc::control_number(&original),
                    format: "marcxml".to_owned(),
                    original,
                    record,
                })
                .collect())
        })
    }
}

/// Open Library, <https://openlibrary.org/developers/api>.
pub struct OpenLibrary {
    pub url: Url,
    /// For pictures, <https://openlibrary.org/dev/docs/api/covers>. Requests by number, as here, have
    /// no limit.
    pub covers: Url,
    pub interval: Duration,
}

impl OpenLibrary {
    /// Clients that say how to contact their owner can send more requests.
    pub fn new(identified: bool) -> anyhow::Result<Self> {
        Ok(Self {
            url: "https://openlibrary.org".parse()?,
            covers: "https://covers.openlibrary.org".parse()?,
            interval: Duration::from_millis(if identified { 334 } else { 1000 }),
        })
    }

    async fn editions(&self, state: &AppState, keys: &str) -> anyhow::Result<Vec<Candidate>> {
        let mut url = self.url.join("/api/books")?;
        url.query_pairs_mut()
            .append_pair("bibkeys", keys)
            .append_pair("format", "json")
            .append_pair("jscmd", "data");
        let answer: serde_json::Map<String, Value> =
            serde_json::from_str(&fetch(state, self, url).await?)?;
        Ok(answer
            .values()
            .map(|edition| Candidate {
                source: self.id().to_owned(),
                key: text(edition, "key").to_owned(),
                format: "json".to_owned(),
                original: edition.to_string(),
                record: from_open_library(edition),
            })
            .filter(|candidate| !candidate.record.title.is_empty())
            .collect())
    }
}

impl MetadataSource for OpenLibrary {
    fn id(&self) -> &'static str {
        "openlibrary"
    }

    fn interval(&self) -> Duration {
        self.interval
    }

    fn search<'a>(
        &'a self,
        state: &'a AppState,
        query: &'a Query,
    ) -> BoxFuture<'a, anyhow::Result<Vec<Candidate>>> {
        Box::pin(async move {
            let keys = match query {
                Query::Isbn(isbn) => format!("ISBN:{isbn}"),
                Query::Lccn(lccn) => format!("LCCN:{lccn}"),
                Query::Title(title) => {
                    let mut url = self.url.join("/search.json")?;
                    url.query_pairs_mut()
                        .append_pair("title", title)
                        .append_pair("limit", &MAX_MATCHES.to_string())
                        // The edition that matches best, for each work.
                        .append_pair("fields", "key,editions,editions.key");
                    let answer: Value = serde_json::from_str(&fetch(state, self, url).await?)?;
                    let editions: Vec<_> = list(&answer, "docs")
                        .filter_map(|work| {
                            let edition = work.pointer("/editions/docs/0/key")?.as_str()?;
                            Some(format!("OLID:{}", edition.strip_prefix("/books/")?))
                        })
                        .collect();
                    if editions.is_empty() {
                        return Ok(Vec::new());
                    }
                    editions.join(",")
                }
            };
            self.editions(state, &keys).await
        })
    }

    fn cover(&self, candidate: &Candidate) -> Option<Url> {
        let edition: Value = serde_json::from_str(&candidate.original).ok()?;
        // Such as https://covers.openlibrary.org/b/id/15152634-L.jpg.
        let address = edition.pointer("/cover/large")?.as_str()?;
        let (_, name) = address.rsplit_once("/b/id/")?;
        let number: u64 = name.strip_suffix("-L.jpg")?.parse().ok()?;
        let path = format!("/b/id/{number}-L.jpg?default=false");
        self.covers.join(&path).ok()
    }
}

fn from_open_library(edition: &Value) -> Record {
    let names = |field: &'static str| list(edition, field).map(|value| text(value, "name"));
    let first = |pointer: &str| {
        let value = edition.pointer(pointer).and_then(Value::as_str);
        value.unwrap_or_default().to_owned()
    };
    let identifiers = [
        ("isbn", "isbn_13"),
        ("isbn", "isbn_10"),
        ("lccn", "lccn"),
        ("oclc", "oclc"),
        ("openlibrary", "openlibrary"),
    ];
    let pages = edition.get("number_of_pages").and_then(Value::as_u64);
    let extent = text(edition, "pagination");
    Record {
        title: text(edition, "title").to_owned(),
        subtitle: text(edition, "subtitle").to_owned(),
        contributors: names("authors")
            .map(|name| Contributor {
                kind: "person".to_owned(),
                name: name.to_owned(),
                dates: String::new(),
                role: "aut".to_owned(),
                uri: String::new(),
                ..Contributor::default()
            })
            .collect(),
        subjects: list(edition, "subjects")
            .take(MAX_SUBJECTS)
            .map(|subject| Subject {
                kind: "topic".to_owned(),
                scheme: "openlibrary".to_owned(),
                term: text(subject, "name").to_owned(),
                uri: text(subject, "url").to_owned(),
            })
            .collect(),
        classifications: classes(
            first("/classifications/lc_classifications/0"),
            first("/classifications/dewey_decimal_class/0").replace('/', ""),
        ),
        responsibility: text(edition, "by_statement").to_owned(),
        publisher: names("publishers").next().unwrap_or_default().to_owned(),
        place: names("publish_places")
            .next()
            .unwrap_or_default()
            .to_owned(),
        published: tidy_date(text(edition, "publish_date")),
        extent: match pages {
            Some(pages) if extent.is_empty() => format!("{pages} pages"),
            _ => extent.to_owned(),
        },
        identifiers: identifiers
            .into_iter()
            .flat_map(|(scheme, field)| {
                let values = edition.get("identifiers").into_iter();
                values
                    .flat_map(move |identifiers| list(identifiers, field))
                    .filter_map(Value::as_str)
                    .map(move |value| Identifier {
                        scheme: scheme.to_owned(),
                        value: value.to_owned(),
                        ..Identifier::default()
                    })
            })
            .collect(),
        ..Record::default()
    }
    .cleaned()
}

/// Classes of the Library of Congress and Dewey. Either can be empty.
fn classes(lcc: String, ddc: String) -> Vec<Classification> {
    [("lcc", lcc), ("ddc", ddc)]
        .into_iter()
        .map(|(scheme, class)| Classification {
            scheme: scheme.to_owned(),
            class,
            item: String::new(),
        })
        .collect()
}

/// Wikidata, <https://www.wikidata.org/wiki/Wikidata:Data_access>. It describes works and their
/// editions as separate items.
pub struct Wikidata {
    pub url: Url,
    pub interval: Duration,
}

type Items = HashMap<String, Value>;

/// The kinds of item that a title can belong to: literary work, written work, book, edition, novel,
/// non-fiction work, textbook, short story collection, play and graphic novel.
const BOOKS: [&str; 10] = [
    "Q7725634",
    "Q47461344",
    "Q571",
    EDITION,
    "Q8261",
    "Q20540385",
    "Q83790",
    "Q1279564",
    "Q25379",
    "Q725377",
];
const EDITION: &str = "Q3331189";
const HUMAN: &str = "Q5";
/// How many items the API returns at once
const MAX_ITEMS: usize = 50;

/// Properties for people, and their MARC relator codes. Authors are handled separately.
const PEOPLE: [(&str, &str); 4] = [
    ("P98", "edt"),
    ("P655", "trl"),
    ("P110", "ill"),
    ("P2679", "aui"),
];

impl Wikidata {
    /// Clients that say how to contact their owner can send 200 requests a minute, and others 10,
    /// <https://www.mediawiki.org/wiki/Wikimedia_APIs/Rate_limits>.
    pub fn new(identified: bool) -> anyhow::Result<Self> {
        Ok(Self {
            url: "https://www.wikidata.org/w/api.php".parse()?,
            interval: Duration::from_millis(if identified { 300 } else { 6000 }),
        })
    }

    async fn ask(&self, state: &AppState, parameters: &[(&str, &str)]) -> anyhow::Result<Value> {
        let mut url = self.url.clone();
        url.query_pairs_mut()
            .append_pair("format", "json")
            .append_pair("formatversion", "2")
            .extend_pairs(parameters);
        let answer: Value = serde_json::from_str(&fetch(state, self, url).await?)?;
        // These have status 200.
        if let Some(error) = answer.get("error") {
            bail!("the server answered with “{}”", text(error, "code"));
        }
        Ok(answer)
    }

    /// Fetches items, each with the requested parts.
    async fn items(
        &self,
        state: &AppState,
        ids: &BTreeSet<&str>,
        parts: &str,
    ) -> anyhow::Result<Items> {
        let ids: Vec<_> = ids.iter().copied().collect();
        let mut items = Items::new();
        for ids in ids.chunks(MAX_ITEMS) {
            let parameters = [
                ("action", "wbgetentities"),
                ("ids", &ids.join("|")),
                ("props", parts),
                ("languages", "en"),
                // Many names are the same in all languages, and aren't repeated in English.
                ("languagefallback", "1"),
            ];
            let mut answer = self.ask(state, &parameters).await?;
            if let Some(Value::Object(found)) = answer.get_mut("entities").map(Value::take) {
                items.extend(found);
            }
        }
        Ok(items)
    }
}

impl MetadataSource for Wikidata {
    fn id(&self) -> &'static str {
        "wikidata"
    }

    fn interval(&self) -> Duration {
        self.interval
    }

    fn search<'a>(
        &'a self,
        state: &'a AppState,
        query: &'a Query,
    ) -> BoxFuture<'a, anyhow::Result<Vec<Candidate>>> {
        Box::pin(async move {
            let Some(search) = wikidata_search(query) else {
                return Ok(Vec::new());
            };
            let parameters = [
                ("action", "query"),
                ("list", "search"),
                ("srsearch", &search),
                ("srlimit", &MAX_MATCHES.to_string()),
                ("srprop", ""),
            ];
            let answer = self.ask(state, &parameters).await?;
            let matches = answer.pointer("/query/search").and_then(Value::as_array);
            let found: Vec<_> = matches
                .into_iter()
                .flatten()
                .map(|item| text(item, "title"))
                .collect();

            let parts = "labels|claims";
            let ids = found.iter().copied().collect();
            let mut items = self.items(state, &ids, parts).await?;
            let works: Vec<_> = items.values().filter_map(work_of).collect();
            let missing = works.iter().map(String::as_str);
            let missing = missing.filter(|id| !items.contains_key(*id)).collect();
            let works = self.items(state, &missing, parts).await?;
            items.extend(works);

            // Everything else is only named by its number. What people and languages need besides a
            // name takes a separate request, because items such as cities are huge.
            let mut named = BTreeSet::new();
            let mut described = BTreeSet::new();
            for item in items.values() {
                let people = PEOPLE.iter().map(|(property, _)| *property);
                for property in people.chain(["P50", "P407"]) {
                    described.extend(linked(item, property));
                }
                for property in ["P921", "P136"] {
                    named.extend(linked(item, property).take(MAX_SUBJECTS));
                }
                for property in ["P123", "P291", "P179"] {
                    named.extend(linked(item, property).take(1));
                }
            }
            named.extend(&described);
            let mut others = self.items(state, &named, "labels").await?;
            for (id, item) in self.items(state, &described, "claims").await? {
                if let (Some(other), Some(claims)) = (others.get_mut(&id), item.get("claims"))
                    && let Some(other) = other.as_object_mut()
                {
                    other.insert("claims".to_owned(), claims.clone());
                }
            }

            Ok(found
                .into_iter()
                .filter_map(|id| {
                    let item = items.get(id)?;
                    let work = work_of(item).and_then(|work| items.get(&work));
                    Some(Candidate {
                        source: self.id().to_owned(),
                        key: id.to_owned(),
                        format: "json".to_owned(),
                        original: item.to_string(),
                        record: from_wikidata(item, work, &others),
                    })
                })
                .filter(|candidate| !candidate.record.title.is_empty())
                .collect())
        })
    }
}

/// Writes a query for <https://www.mediawiki.org/wiki/Help:Extension:WikibaseCirrusSearch>, unless
/// there is nothing to look for.
fn wikidata_search(query: &Query) -> Option<String> {
    match query {
        Query::Isbn(isbn) => {
            let (prefix, rest) = isbn.split_at_checked(3)?;
            let (body, check) = rest.split_at_checked(9)?;
            let mut statements = spellings("P212=", &[prefix], body, check);
            if prefix == "978" {
                statements.extend(spellings("P957=", &[], body, &isbn10_check(body)));
            }
            Some(format!("haswbstatement:{}", statements.join("|")))
        }
        Query::Lccn(lccn) => Some(format!("haswbstatement:P1144={lccn}")),
        Query::Title(title) => {
            // Punctuation and words in capitals, such as OR, can be operators.
            let title = title.replace(|c: char| c.is_ascii_punctuation() && c != '\'', " ");
            let title = clean(&title, false).to_lowercase();
            let kinds = BOOKS.map(|kind| format!("P31={kind}")).join("|");
            (!title.is_empty()).then(|| format!("{title} haswbstatement:{kinds}"))
        }
    }
}

/// Wikidata only finds ISBNs as they were entered, usually with hyphens. Where those go depends on a
/// long list of publishers, so this returns every possibility.
fn spellings(start: &str, prefix: &[&str], body: &str, check: &str) -> Vec<String> {
    let spelling = |parts: &[&str], hyphen: &str| {
        let parts = [prefix, parts, &[check]].concat();
        format!("{start}{}", parts.join(hyphen))
    };
    let mut spellings = vec![spelling(&[body], "")];
    for group in 1..body.len() {
        for publisher in 1..body.len() {
            if let Some((group, rest)) = body.split_at_checked(group)
                && let Some((publisher, title)) = rest.split_at_checked(publisher)
                && !title.is_empty()
            {
                spellings.push(spelling(&[group, publisher, title], "-"));
            }
        }
    }
    spellings
}

/// The best values of a property: the preferred ones if there are any, and none that are deprecated.
fn claims<'a>(item: &'a Value, property: &str) -> Vec<&'a Value> {
    let all = item.get("claims").into_iter();
    let all: Vec<_> = all.flat_map(|claims| list(claims, property)).collect();
    let ranked = |rank| {
        let all = all.iter().copied();
        all.filter(|claim| text(claim, "rank") == rank)
            // Some only say that the value is unknown.
            .filter(|claim| value_of(claim).is_some())
            .collect::<Vec<_>>()
    };
    let preferred = ranked("preferred");
    if preferred.is_empty() {
        ranked("normal")
    } else {
        preferred
    }
}

fn value_of(claim: &Value) -> Option<&Value> {
    claim.pointer("/mainsnak/datavalue/value")
}

fn values<'a>(item: &'a Value, property: &str) -> impl Iterator<Item = &'a Value> + use<'a> {
    claims(item, property).into_iter().filter_map(value_of)
}

/// The values of a property that are text, such as numbers that identify something
fn strings<'a>(item: &'a Value, property: &str) -> impl Iterator<Item = &'a str> + use<'a> {
    values(item, property).filter_map(Value::as_str)
}

/// The numbers of the items that a property links to
fn linked<'a>(item: &'a Value, property: &str) -> impl Iterator<Item = &'a str> + use<'a> {
    values(item, property).filter_map(|value| value.get("id")?.as_str())
}

/// The work that an edition belongs to
fn work_of(item: &Value) -> Option<String> {
    linked(item, "P629").next().map(str::to_owned)
}

fn name(item: &Value) -> &str {
    let label = item.pointer("/labels/en/value").and_then(Value::as_str);
    label.unwrap_or_default()
}

/// The year of a date, if it is known that precisely
fn year(date: &Value) -> Option<String> {
    const YEAR: u64 = 9;
    if date.get("precision")?.as_u64()? < YEAR {
        return None;
    }
    // Such as +1775-12-16T00:00:00Z.
    let time = text(date, "time");
    let digits = time.get(1..)?.split('-').next()?;
    let year: u32 = digits.parse().ok()?;
    Some(if time.starts_with('-') {
        format!("{year} B.C.")
    } else {
        year.to_string()
    })
}

/// Describes an item, with what its work says about all editions.
fn from_wikidata(item: &Value, work: Option<&Value>, others: &Items) -> Record {
    let is_edition = linked(item, "P31").any(|kind| kind == EDITION)
        || ["P629", "P212", "P957"]
            .iter()
            .any(|property| !claims(item, property).is_empty());
    // A work's publisher and numbers are those of some edition, often the first.
    let edition = if is_edition { item } else { &Value::Null };
    let best = |property: &str| {
        let work = work.filter(|_| claims(item, property).is_empty());
        work.unwrap_or(item)
    };
    let name_of = |id: &str| others.get(id).map_or("", name);
    let first_name = |item: &Value, property: &str| {
        let id = linked(item, property).next();
        id.map_or("", name_of).to_owned()
    };
    let first = |item: &Value, property: &str| {
        let value = strings(item, property).next();
        value.unwrap_or_default().to_owned()
    };
    let title_of = |item, property| {
        values(item, property)
            .next()
            .map(|title| text(title, "text"))
    };
    let title = title_of(item, "P1476").unwrap_or_else(|| name(item));
    // A work's title is in its first language, so that of a translation is different.
    let original = work.and_then(|work| title_of(work, "P1476"));
    let original = original.filter(|original| original.to_lowercase() != title.to_lowercase());

    let mut contributors = wikidata_authors(item, others);
    if contributors.is_empty() {
        contributors = work.map_or_else(Vec::new, |work| wikidata_authors(work, others));
    }
    for (property, role) in PEOPLE {
        let people = linked(best(property), property);
        contributors.extend(people.map(|id| wikidata_person(id, role, others)));
    }

    let subjects = [("P921", "topic"), ("P136", "genre")]
        .into_iter()
        .flat_map(|(property, kind)| linked(best(property), property).map(move |id| (id, kind)))
        .map(|(id, kind)| Subject {
            kind: kind.to_owned(),
            scheme: "wikidata".to_owned(),
            term: name_of(id).to_owned(),
            uri: wikidata_uri(id),
        });
    let language = linked(best("P407"), "P407").next();
    let language = language.and_then(|id| others.get(id)).map(|item| {
        let mut codes = ["P219", "P218"]
            .into_iter()
            .flat_map(|property| strings(item, property))
            .map(language::from_tag);
        codes.find(|code| !code.is_empty()).unwrap_or_default()
    });
    let identifiers = [
        ("isbn", "P212"),
        ("isbn", "P957"),
        ("lccn", "P1144"),
        ("oclc", "P243"),
        ("doi", "P356"),
        ("openlibrary", "P648"),
    ];
    let pages = values(edition, "P1104").next();
    let pages = pages.map_or("", |pages| text(pages, "amount"));

    Record {
        title: title.to_owned(),
        subtitle: title_of(item, "P1680").unwrap_or_default().to_owned(),
        hub: original.unwrap_or_default().to_owned(),
        contributors,
        languages: language.into_iter().collect(),
        subjects: subjects.take(MAX_SUBJECTS).collect(),
        classifications: classes(first(best("P8360"), "P8360"), first(best("P8359"), "P8359")),
        edition: first(edition, "P393"),
        publisher: first_name(edition, "P123"),
        place: first_name(edition, "P291"),
        published: values(edition, "P577").find_map(year).unwrap_or_default(),
        extent: pages
            .strip_prefix('+')
            .map_or_default(|pages| format!("{pages} pages")),
        series: vec![Series {
            title: first_name(best("P179"), "P179"),
            number: String::new(),
        }],
        identifiers: identifiers
            .into_iter()
            .flat_map(|(scheme, property)| {
                strings(edition, property).map(move |value| Identifier {
                    scheme: scheme.to_owned(),
                    value: value.to_owned(),
                    ..Identifier::default()
                })
            })
            // Open Library's numbers for works end in W.
            .filter(|identifier| {
                identifier.scheme != "openlibrary" || identifier.value.ends_with('M')
            })
            .collect(),
        ..Record::default()
    }
    .cleaned()
}

/// Lists authors in the order of the title page. Those without an item only have a name.
fn wikidata_authors(item: &Value, others: &Items) -> Vec<Contributor> {
    let mut authors: Vec<_> = ["P50", "P2093"]
        .into_iter()
        .flat_map(|property| claims(item, property))
        .filter_map(|claim| {
            let value = value_of(claim)?;
            let author = match value.as_str() {
                Some(name) => Contributor {
                    kind: "person".to_owned(),
                    name: name.to_owned(),
                    dates: String::new(),
                    role: "aut".to_owned(),
                    uri: String::new(),
                    ..Contributor::default()
                },
                None => wikidata_person(text(value, "id"), "aut", others),
            };
            let position = claim.pointer("/qualifiers/P1545/0/datavalue/value");
            let position = position.and_then(Value::as_str);
            let position = position.and_then(|position| position.parse().ok());
            Some((position.unwrap_or(u32::MAX), author))
        })
        .collect();
    authors.sort_by_key(|(position, _)| *position);
    authors.into_iter().map(|(_, author)| author).collect()
}

fn wikidata_person(id: &str, role: &str, others: &Items) -> Contributor {
    let item = others.get(id).unwrap_or(&Value::Null);
    let mut kinds = linked(item, "P31").peekable();
    let is_person = kinds.peek().is_none() || kinds.any(|kind| kind == HUMAN);
    let date = |property| values(item, property).find_map(year).unwrap_or_default();
    let (born, died) = (date("P569"), date("P570"));
    // The same link as in records from the Library of Congress, so that duplicates are noticed.
    let authority = strings(item, "P244").find(|number| {
        number.starts_with('n') && number.bytes().all(|byte| byte.is_ascii_alphanumeric())
    });
    Contributor {
        kind: if is_person { "person" } else { "organization" }.to_owned(),
        name: name(item).to_owned(),
        dates: if is_person && !(born.is_empty() && died.is_empty()) {
            format!("{born}-{died}")
        } else {
            String::new()
        },
        role: role.to_owned(),
        uri: authority.map_or_else(
            || wikidata_uri(id),
            |number| format!("http://id.loc.gov/authorities/names/{number}"),
        ),
        ..Contributor::default()
    }
}

fn wikidata_uri(id: &str) -> String {
    format!("http://www.wikidata.org/entity/{id}")
}

fn text<'a>(value: &'a Value, field: &str) -> &'a str {
    value.get(field).and_then(Value::as_str).unwrap_or_default()
}

fn list<'a>(value: &'a Value, field: &str) -> impl Iterator<Item = &'a Value> + use<'a> {
    value
        .get(field)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalogue::Field;

    #[test]
    fn open_library_editions_are_understood() {
        let books: Value =
            serde_json::from_str(include_str!("../tests/data/openlibrary-books.json")).unwrap();
        let record = from_open_library(&books["ISBN:9780141439518"]);
        assert_eq!(record.title, "Pride and Prejudice");
        assert_eq!(record.get(Field::Contributors), "Jane Austen | aut");
        assert_eq!(record.publisher, "Penguin Books");
        assert_eq!(record.place, "London");
        assert_eq!(record.published, "2003");
        assert_eq!(record.extent, "xlii, 435 p.");
        assert_eq!(record.subjects.len(), 10);
        assert_eq!(
            record.get(Field::Identifiers),
            "isbn 9780141439518\noclc 703617314\nopenlibrary OL37076991M"
        );
    }

    fn wikidata_items() -> Items {
        let mut answer: Value =
            serde_json::from_str(include_str!("../tests/data/wikidata-entities.json")).unwrap();
        serde_json::from_value(answer["entities"].take()).unwrap()
    }

    #[test]
    fn wikidata_editions_include_their_work() {
        let items = wikidata_items();
        let edition = &items["Q63565749"];
        assert_eq!(work_of(edition).as_deref(), Some("Q170583"));
        let record = from_wikidata(edition, Some(&items["Q170583"]), &items);
        assert_eq!(record.title, "Pride and Prejudice");
        assert_eq!(
            record.get(Field::Contributors),
            "Jane Austen | aut | http://id.loc.gov/authorities/names/n79032879 |  | 1775-1817\n\
             Vivien Jones | edt | http://id.loc.gov/authorities/names/n84030740 |  | 1952-"
        );
        assert_eq!(record.languages, ["eng"]);
        assert_eq!(record.get(Field::Classifications), "ddc | 823.7");
        assert_eq!(record.publisher, "Penguin Classics");
        assert_eq!(record.published, "2014");
        assert_eq!(record.subjects.len(), 10);
        assert_eq!(record.subjects[0].term, "self-knowledge");
        assert_eq!(
            record.subjects[0].uri,
            "http://www.wikidata.org/entity/Q1527275"
        );
        // The ISBN is there in both lengths.
        assert_eq!(
            record.get(Field::Identifiers),
            "isbn 9780141439518\noclc 703617314\nopenlibrary OL3700132M"
        );
    }

    #[test]
    fn wikidata_works_say_nothing_about_an_edition() {
        let items = wikidata_items();
        let record = from_wikidata(&items["Q170583"], None, &items);
        assert_eq!(record.title, "Pride and Prejudice");
        assert_eq!(record.contributors.len(), 1);
        assert_eq!(record.languages, ["eng"]);
        // Of the first edition, in 1813.
        assert_eq!(record.published, "");
        assert_eq!(record.identifiers, []);
    }

    /// A claim with a value, as Wikidata writes it
    fn claim(value: impl Into<Value>, rank: &str) -> Value {
        serde_json::json!({"mainsnak": {"datavalue": {"value": value.into()}}, "rank": rank})
    }

    fn link(id: &str) -> Value {
        claim(serde_json::json!({ "id": id }), "normal")
    }

    #[test]
    fn less_common_wikidata_claims_are_understood() {
        let mut second = link("Q1");
        second["qualifiers"] = serde_json::json!({"P1545": [{"datavalue": {"value": "2"}}]});
        let mut first = claim("Ann Other", "normal");
        first["qualifiers"] = serde_json::json!({"P1545": [{"datavalue": {"value": "1"}}]});
        let item = serde_json::json!({
            "labels": {"en": {"value": "A"}},
            "claims": {
                "P31": [link(EDITION)],
                "P50": [link("Q9"), second],
                "P2093": [first],
                "P1680": [claim(serde_json::json!({"text": "B"}), "normal")],
                "P393": [claim("1", "deprecated"), claim("2", "normal"), claim("3", "preferred")],
                "P1104": [claim(serde_json::json!({"amount": "+512"}), "normal")],
                "P291": [link("Q2")],
                "P179": [link("Q3")],
                "P407": [link("Q4")],
                "P8360": [claim("PR1", "normal")],
                "P1144": [{"mainsnak": {"snaktype": "somevalue"}, "rank": "preferred"},
                    claim("2003265779", "normal")],
                "P648": [claim("OL1W", "normal"), claim("OL1M", "normal")],
            },
        });
        let others: Items = serde_json::from_value(serde_json::json!({
            "Q1": {"labels": {"en": {"value": "A Society"}}, "claims": {
                "P31": [link("Q43229")],
                "P569": [claim(serde_json::json!({"time": "+1900-00-00T00:00:00Z", "precision": 9}), "normal")],
                "P244": [claim("sh1", "normal")],
            }},
            "Q2": {"labels": {"en": {"value": "London"}}},
            "Q3": {"labels": {"en": {"value": "Classics"}}},
            "Q4": {"claims": {"P219": [claim("deu", "normal")]}},
            "Q9": {"labels": {"en": {"value": "Una Known"}}},
        }))
        .unwrap();
        let record = from_wikidata(&item, None, &others);
        assert_eq!(record.title, "A");
        assert_eq!(record.subtitle, "B");
        assert_eq!(
            record.get(Field::Contributors),
            "Ann Other | aut\n\
             A Society | aut | http://www.wikidata.org/entity/Q1 | organization\n\
             Una Known | aut | http://www.wikidata.org/entity/Q9"
        );
        assert_eq!(record.edition, "3");
        assert_eq!(record.extent, "512 pages");
        assert_eq!(record.place, "London");
        assert_eq!(record.get(Field::Series), "Classics");
        assert_eq!(record.languages, ["ger"]);
        assert_eq!(record.get(Field::Classifications), "lcc | PR1");
        assert_eq!(
            record.get(Field::Identifiers),
            "lccn 2003265779\nopenlibrary OL1M"
        );
        assert_eq!(
            from_wikidata(&Value::Null, None, &others),
            Record::default()
        );
    }

    #[test]
    fn translations_have_the_title_of_their_work() {
        let titled = |title: &str| {
            let title = claim(serde_json::json!({ "text": title }), "normal");
            serde_json::json!({"claims": {"P1476": [title], "P136": [link("Q1")]}})
        };
        let others: Items = serde_json::from_value(
            serde_json::json!({"Q1": {"labels": {"en": {"value": "novel"}}}}),
        )
        .unwrap();
        let work = titled("Cien años de soledad");
        for (title, hub) in [
            ("One Hundred Years of Solitude", "Cien años de soledad"),
            ("Cien Años de Soledad", ""),
        ] {
            let record = from_wikidata(&titled(title), Some(&work), &others);
            assert_eq!(record.hub, hub);
            assert_eq!(record.subjects[0].kind, "genre");
        }
    }

    #[test]
    fn years_are_only_used_if_they_are_known() {
        for (time, precision, expected) in [
            ("+1775-12-16T00:00:00Z", 11, Some("1775")),
            ("+2014-00-00T00:00:00Z", 9, Some("2014")),
            ("-0070-10-15T00:00:00Z", 11, Some("70 B.C.")),
            ("+1770-00-00T00:00:00Z", 8, None),
        ] {
            let date = serde_json::json!({"time": time, "precision": precision});
            assert_eq!(year(&date).as_deref(), expected, "{time}");
        }
    }

    #[test]
    fn wikidata_is_asked_for_every_spelling_of_an_isbn() {
        let search = |query: Query| wikidata_search(&query);
        let isbn = search(Query::Isbn("9780141439518".to_owned())).unwrap();
        let statements: Vec<_> = isbn
            .strip_prefix("haswbstatement:")
            .unwrap()
            .split('|')
            .collect();
        // One without hyphens and 28 with them, in both lengths.
        assert_eq!(statements.len(), 58);
        assert_eq!(statements.iter().collect::<BTreeSet<_>>().len(), 58);
        for statement in [
            "P212=9780141439518",
            "P212=978-0-14-143951-8",
            "P957=0141439513",
            "P957=0-14-143951-3",
        ] {
            assert!(statements.contains(&statement), "{statement}");
        }
        // These have no shorter form.
        let isbn = search(Query::Isbn("9791032305690".to_owned())).unwrap();
        assert!(isbn.contains("P212=979-10-323-0569-0"));
        assert!(!isbn.contains("P957"));

        assert_eq!(
            search(Query::Lccn("77028983".to_owned())).as_deref(),
            Some("haswbstatement:P1144=77028983")
        );
        let title = search(Query::Title("Ender's Game: -this OR \"that\"".to_owned())).unwrap();
        assert!(title.starts_with("ender's game this or that haswbstatement:P31=Q7725634|P31="));
        assert_eq!(search(Query::Title("?!".to_owned())), None);
    }

    #[test]
    fn covers_have_an_address() {
        let library = OpenLibrary::new(false).unwrap();
        let cover = |original: &str| {
            let url = library.cover(&Candidate {
                source: "openlibrary".to_owned(),
                key: String::new(),
                format: "json".to_owned(),
                original: original.to_owned(),
                record: Record::default(),
            });
            url.map(String::from)
        };
        assert_eq!(
            cover(r#"{"cover": {"large": "https://covers.openlibrary.org/b/id/12-L.jpg"}}"#)
                .as_deref(),
            Some("https://covers.openlibrary.org/b/id/12-L.jpg?default=false")
        );
        assert_eq!(cover(r#"{"cover": {"large": "http://x/b/id/../1"}}"#), None);
        assert_eq!(cover("{}"), None);
    }

    #[test]
    fn redirects_stay_within_the_source() {
        let may = |from: &str, to: &str| may_follow(&from.parse().unwrap(), &to.parse().unwrap());
        let start = "https://covers.openlibrary.org/a";
        assert!(may(start, "https://covers.openlibrary.org/b"));
        assert!(may(start, "https://archive.org/b"));
        assert!(may(start, "https://ia800603.us.archive.org/b"));
        assert!(!may(start, "http://archive.org/b"));
        assert!(!may(start, "https://notarchive.org/b"));
        assert!(!may(start, "https://169.254.169.254/b"));
    }

    #[test]
    fn less_common_fields_are_understood() {
        let record = from_open_library(&serde_json::json!({
            "title": "A", "subtitle": "B", "by_statement": "C", "number_of_pages": 12,
            "classifications": {"lc_classifications": ["PR1"], "dewey_decimal_class": ["823/.7"]},
        }));
        assert_eq!(record.subtitle, "B");
        assert_eq!(record.responsibility, "C");
        assert_eq!(record.extent, "12 pages");
        assert_eq!(record.get(Field::Classifications), "lcc | PR1\nddc | 823.7");
        assert_eq!(from_open_library(&Value::Null), Record::default());
    }

    #[test]
    fn queries_are_checked_and_have_a_key() {
        let isbn = Query::new("isbn", "0-14-143951-3").unwrap();
        assert_eq!(isbn.key(), "isbn:9780141439518");
        let lccn = Query::new("lccn", " 85-2 ").unwrap();
        assert_eq!(lccn.key(), "lccn:85000002");
        let title = Query::new("title", " Moby  Dick ").unwrap();
        assert_eq!(title, Query::Title("Moby Dick".to_owned()));
        assert_eq!(title.key(), "title:moby dick");
        for by in ["isbn", "lccn", "title"] {
            assert!(Query::new(by, " ").is_err());
        }
    }

    #[test]
    fn titles_cannot_change_the_library_of_congress_query() {
        let library = Library::new().unwrap();
        let query = |query| {
            let url = library.request(&query);
            let (_, value) = url.query_pairs().find(|(key, _)| key == "query").unwrap();
            value.into_owned()
        };
        assert_eq!(
            query(Query::Title(r#"a" or \ b"#.to_owned())),
            r#"dc.title="a\" or \\ b""#
        );
        assert_eq!(query(Query::Isbn("1".to_owned())), "bath.isbn=1");
        assert_eq!(query(Query::Lccn("2".to_owned())), "bath.lccn=2");
    }

    #[test]
    fn request_rates_follow_the_published_limits() {
        assert_eq!(Library::new().unwrap().interval().as_secs(), 2);
        assert_eq!(
            OpenLibrary::new(false).unwrap().interval().as_millis(),
            1000
        );
        assert_eq!(OpenLibrary::new(true).unwrap().interval().as_millis(), 334);
        assert_eq!(Wikidata::new(false).unwrap().interval().as_secs(), 6);
        assert_eq!(Wikidata::new(true).unwrap().interval().as_millis(), 300);
    }
}

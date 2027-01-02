//! A work with everything around it, as pages, feeds and the API show it.

use std::collections::{BTreeMap, HashMap};

use diesel_async::AsyncPgConnection;
use serde::{Deserialize, Serialize};
use url::Url;

use super::{
    Contributor, Record, language,
    mapping::Description,
    record::{CARRIERS, RELATIONSHIPS, label},
    search::Cover,
};
use crate::{
    AppError,
    files::assets::{self, Asset},
    graph::{self, Entity, State},
    inventory::copies::{self, Copy},
    sql::sql,
};

/// Something with an address of its own
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Named {
    pub id: String,
    pub name: String,
    /// As catalogues write it
    #[serde(skip_serializing)]
    pub heading: String,
    /// A language tag, if it is known
    #[serde(default)]
    pub language: String,
}

/// Someone with what they did
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    pub id: String,
    pub name: String,
    pub language: String,
    pub role: String,
    pub role_code: String,
}

/// Another work, which the library may not have
#[derive(Debug, Clone)]
pub struct Related {
    pub label: &'static str,
    pub id: Option<String>,
    pub title: String,
    pub language: String,
}

#[derive(Debug, Clone)]
pub struct Edition {
    pub entity: Entity,
    pub digital: bool,
    /// Both the edition's own values and the work's
    pub record: Record,
    pub people: Vec<Person>,
    pub series: Vec<(Named, String)>,
    pub cover: Option<Cover>,
    pub files: Vec<Asset>,
    pub copies: Vec<Copy>,
}

#[derive(Debug, Clone)]
pub struct Work {
    pub entity: Entity,
    pub record: Record,
    pub cover: Option<Cover>,
    pub people: Vec<Person>,
    pub subjects: Vec<Named>,
    pub related: Vec<Related>,
    /// Works that are versions of the same original
    pub versions: Vec<Related>,
    pub editions: Vec<Edition>,
}

impl Edition {
    /// The edition's own title, or else the work's
    pub fn title(&self) -> String {
        if self.record.edition_title.is_empty() {
            self.record.full_title()
        } else {
            self.record.edition_title.clone()
        }
    }

    pub fn subtitle(&self) -> &str {
        if self.record.edition_title.is_empty() {
            &self.record.subtitle
        } else {
            &self.record.edition_subtitle
        }
    }

    /// What tells it apart from others, such as `Penguin Books, 2003`
    pub fn heading(&self) -> String {
        let parts = [
            &self.record.edition,
            &self.record.publisher,
            &self.record.published,
        ];
        let parts: Vec<&str> = parts
            .into_iter()
            .map(String::as_str)
            .filter(|part| !part.is_empty())
            .collect();
        match parts.as_slice() {
            [] if self.digital => "Digital edition".to_owned(),
            [] => "Edition".to_owned(),
            parts => parts.join(", "),
        }
    }

    pub fn carriers(&self) -> String {
        let carriers = self
            .record
            .carriers
            .iter()
            .map(|code| label(CARRIERS, code));
        carriers.collect::<Vec<_>>().join(", ")
    }

    pub fn is_draft(&self) -> bool {
        self.entity.state == State::Draft
    }
}

impl Work {
    pub fn title(&self) -> String {
        if self.record.title.is_empty() {
            self.entity.id.clone()
        } else {
            self.record.full_title()
        }
    }

    /// For the `lang` attribute
    pub fn language(&self) -> &str {
        language_of(&self.record)
    }

    pub fn is_draft(&self) -> bool {
        self.entity.state == State::Draft
    }

    pub fn languages(&self) -> Vec<(&str, String)> {
        let name = |code: &str| match language::name(code) {
            "" => code.to_owned(),
            name => name.to_owned(),
        };
        self.record
            .languages
            .iter()
            .map(|code| (code.as_str(), name(code)))
            .collect()
    }

    pub fn has_files(&self) -> bool {
        self.editions
            .iter()
            .any(|edition| !edition.files.is_empty())
    }

    pub fn edition(&self, id: &str) -> Option<&Edition> {
        self.editions.iter().find(|edition| edition.entity.id == id)
    }
}

/// The language of a title, or else the one that the work is in, if there is only one
pub fn language_of(record: &Record) -> &str {
    match record.languages.as_slice() {
        _ if !record.title_language.is_empty() => &record.title_language,
        [only] => language::to_tag(only),
        _ => "",
    }
}

/// The names that searches filter by and pages show, for those who contributed to each work or
/// edition, or what else `from` finds.
async fn named_by(
    conn: &mut AsyncPgConnection,
    entities: &[&str],
    from: &str,
) -> Result<HashMap<String, Vec<Named>>, AppError> {
    #[derive(Deserialize)]
    struct Row {
        owner: String,
        #[serde(flatten)]
        named: Named,
    }
    let entities: Vec<String> = entities.iter().map(|id| (*id).to_owned()).collect();
    let rows: Vec<Row> = sql(format!(
        "SELECT DISTINCT own.id AS owner, e.id, coalesce(CASE WHEN e.kind = 'agent' THEN agent_name(link.target) ELSE resource_name(link.target) END, '') AS name,
            coalesce(resource_name(link.target), '') AS heading,
            coalesce((SELECT language FROM literal WHERE resource_id = link.target AND language IS NOT NULL LIMIT 1), '') AS language
        FROM entities AS own CROSS JOIN LATERAL ({from}) AS link JOIN entities AS e ON e.resource_id = link.target
        WHERE own.id = ANY ($1) ORDER BY name, id"
    ))
    .bind(entities)
    .all(conn)
    .await?;
    let mut found: HashMap<String, Vec<Named>> = HashMap::new();
    for row in rows {
        found.entry(row.owner).or_default().push(row.named);
    }
    Ok(found)
}

async fn named(
    conn: &mut AsyncPgConnection,
    entity: &Entity,
    from: &str,
) -> Result<Vec<Named>, AppError> {
    let mut found = named_by(conn, &[&entity.id], from).await?;
    Ok(found.remove(&entity.id).unwrap_or_default())
}

fn people(contributors: &[Contributor], known: &[Named]) -> Vec<Person> {
    let mut people: Vec<Person> = Vec::new();
    for contributor in contributors {
        let heading = contributor.heading();
        let found = known
            .iter()
            .find(|named| named.heading == heading || named.heading == contributor.name);
        let person = Person {
            id: found.map_or_default(|named| named.id.clone()),
            name: found.map_or_else(
                || contributor.display_name().to_owned(),
                |named| named.name.clone(),
            ),
            language: found.map_or_default(|named| named.language.clone()),
            role: contributor.role_label().to_owned(),
            role_code: contributor.role.clone(),
        };
        if !people.contains(&person) {
            people.push(person);
        }
    }
    people
}

const AGENTS: &str =
    "SELECT agent_id AS target FROM contribution_detail WHERE resource_id = own.resource_id";
const SUBJECTS: &str =
    "SELECT object_id AS target FROM resource_subject WHERE subject_id = own.resource_id
    UNION SELECT object_id FROM resource_genre_form WHERE subject_id = own.resource_id";
const SERIES: &str = "SELECT associated.object_id AS target FROM resource_link AS relation
    JOIN resource_link AS associated ON associated.subject_id = relation.object_id AND associated.property = 'associatedResource'
    JOIN resource_class ON resource_class.resource_id = associated.object_id AND class = 'Series'
    WHERE relation.subject_id = own.resource_id AND relation.property = 'relation'";

/// A work that someone may see, with those of its editions that they may see.
pub async fn work(
    conn: &mut AsyncPgConnection,
    origin: &Url,
    id: &str,
    librarian: bool,
) -> Result<Work, AppError> {
    let entity = graph::get(conn, id).await?;
    if entity.kind != graph::Kind::Work
        || !super::export::is_visible(conn, &entity, librarian).await?
    {
        return Err(AppError::NotFound);
    }
    let editions: Vec<(String, bool)> = sql(
        "SELECT jsonb_build_array(id, digital) FROM instances JOIN entities USING (id)
        WHERE work_id = $1 AND (state = 'published' OR $2 AND state = 'draft') ORDER BY created_at, id",
    )
    .bind(id)
    .bind(librarian)
    .values(conn)
    .await?;
    let covers: Vec<(String, Cover)> = sql(
        "SELECT jsonb_build_array(instance_id, jsonb_build_object('id', covers.id, 'width', width, 'height', height))
        FROM visible_covers AS covers JOIN instances ON instances.id = instance_id WHERE work_id = $1",
    )
    .bind(id)
    .values(conn)
    .await?;
    let covers: BTreeMap<String, Cover> = covers.into_iter().collect();
    let mut files = assets::of_work(conn, id, librarian).await?;
    let mut all = copies::of_work(conn, id).await?;
    all.retain(|copy| librarian || copy.state != "withdrawn");

    let record = Description::load(conn, origin, id, None).await?.record();
    let agents = named(conn, &entity, AGENTS).await?;
    let mut work = Work {
        people: people(&record.contributors, &agents),
        subjects: named(conn, &entity, SUBJECTS).await?,
        related: related(conn, &entity, &record, librarian).await?,
        versions: versions(conn, &entity, librarian).await?,
        cover: None,
        editions: Vec::new(),
        entity,
        record,
    };
    for (id, digital) in editions {
        let entity = graph::get(conn, &id).await?;
        let record = Description::load(conn, origin, &work.entity.id, Some(&id))
            .await?
            .record();
        let agents = named(conn, &entity, AGENTS).await?;
        let numbers: BTreeMap<String, String> = record
            .series
            .iter()
            .map(|series| (series.title.clone(), series.number.clone()))
            .collect();
        let series = named(conn, &entity, SERIES).await?;
        work.editions.push(Edition {
            people: people(&record.edition_contributors, &agents),
            series: series
                .into_iter()
                .map(|series| {
                    (
                        series.clone(),
                        numbers.get(&series.name).cloned().unwrap_or_default(),
                    )
                })
                .collect(),
            cover: covers.get(&id).cloned(),
            files: files
                .extract_if(.., |file| file.instance_id == id)
                .collect(),
            copies: all.extract_if(.., |copy| copy.instance_id == id).collect(),
            entity,
            digital,
            record,
        });
    }
    let shown = work
        .editions
        .iter()
        .filter(|edition| !edition.is_draft() && edition.cover.is_some());
    work.cover = shown
        .max_by_key(|edition| edition.digital)
        .and_then(|edition| edition.cover.clone());
    Ok(work)
}

#[derive(Deserialize)]
struct Link {
    property: String,
    outgoing: bool,
    id: String,
    title: String,
    language: String,
}

/// Links to other works, in both directions. Those that a member may not see aren't there.
async fn related(
    conn: &mut AsyncPgConnection,
    entity: &Entity,
    record: &Record,
    librarian: bool,
) -> Result<Vec<Related>, AppError> {
    let mut related: Vec<Related> = Vec::new();
    for relation in &record.relations {
        let words = RELATIONSHIPS
            .iter()
            .find(|(key, ..)| *key == relation.relationship);
        let Some((_, label, _)) = words else { continue };
        // These are added below, if the reader may see them.
        if relation.work.is_none() && !relation.title.is_empty() {
            related.push(Related {
                label,
                id: None,
                title: relation.title.clone(),
                language: String::new(),
            });
        }
    }
    let links: Vec<Link> = sql(
        "SELECT DISTINCT link.property::text, link.subject_id = $1 AS outgoing, d.work_id AS id, d.title, d.title_language AS language
        FROM resource_relationship_both AS link JOIN entities AS e ON e.resource_id = CASE link.subject_id WHEN $1 THEN link.object_id ELSE link.subject_id END
        JOIN search_documents AS d ON d.work_id = e.id
        WHERE (link.subject_id = $1 OR link.object_id = $1) AND e.kind = 'work' AND e.resource_id <> $1
            AND ($2 AND e.state <> 'retired' OR e.id IN (SELECT work_id FROM member_works)) ORDER BY property, title, id",
    )
    .bind(entity.resource_id)
    .bind(librarian)
    .all(conn)
    .await?;
    for link in links {
        let Some((_, forward, back)) = RELATIONSHIPS.iter().find(|(key, ..)| *key == link.property)
        else {
            continue;
        };
        let label = if link.outgoing { forward } else { back };
        if !related
            .iter()
            .any(|known| known.label == *label && known.id.as_ref() == Some(&link.id))
        {
            related.push(Related {
                label,
                id: Some(link.id),
                title: link.title,
                language: link.language,
            });
        }
    }
    Ok(related)
}

async fn versions(
    conn: &mut AsyncPgConnection,
    entity: &Entity,
    librarian: bool,
) -> Result<Vec<Related>, AppError> {
    let rows: Vec<(String, String, String, Vec<String>)> = sql(
        "SELECT DISTINCT jsonb_build_array(d.work_id, d.title, d.title_language, d.languages)
        FROM resource_relationship_both AS one JOIN resource_relationship_both AS other
            ON other.object_id = one.object_id AND other.property = 'expressionOf' AND other.subject_id <> one.subject_id
        JOIN entities AS e ON e.resource_id = other.subject_id JOIN search_documents AS d ON d.work_id = e.id
        WHERE one.subject_id = $1 AND one.property = 'expressionOf'
            AND ($2 AND e.state <> 'retired' OR e.id IN (SELECT work_id FROM member_works)) LIMIT 50",
    )
    .bind(entity.resource_id)
    .bind(librarian)
    .values(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, title, language, languages)| {
            let name = languages.first().map_or("", |code| language::name(code));
            Related {
                label: if name.is_empty() {
                    "Other version"
                } else {
                    name
                },
                id: Some(id),
                title,
                language,
            }
        })
        .collect())
}

/// What a feed says about a digital edition.
pub struct Publication {
    pub record: Record,
    pub people: Vec<Person>,
    pub subjects: Vec<Named>,
    pub series: Vec<(Named, String)>,
    pub cover: Option<Cover>,
    /// ID and media type of each file
    pub files: Vec<(String, String)>,
}

/// Editions of works, in the same order. Read together, because a feed has many of them.
pub async fn publications(
    conn: &mut AsyncPgConnection,
    origin: &Url,
    editions: &[(String, Option<String>)],
) -> Result<Vec<Publication>, AppError> {
    let works: Vec<&str> = editions.iter().map(|(work, _)| work.as_str()).collect();
    let instances: Vec<&str> = editions
        .iter()
        .filter_map(|(_, id)| id.as_deref())
        .collect();
    let agents = named_by(conn, &[&works[..], &instances].concat(), AGENTS).await?;
    let subjects = named_by(conn, &works, SUBJECTS).await?;
    let all_series = named_by(conn, &instances, SERIES).await?;
    let instances: Vec<String> = instances.into_iter().map(str::to_owned).collect();
    let covers: Vec<(String, Cover)> = sql(
        "SELECT DISTINCT ON (instance_id) jsonb_build_array(instance_id,
            jsonb_build_object('id', id, 'width', width, 'height', height)) FROM visible_covers
            WHERE instance_id = ANY ($1) ORDER BY instance_id, created_at DESC",
    )
    .bind(instances.clone())
    .values(conn)
    .await?;
    let files: Vec<(String, String, String)> =
        sql("SELECT jsonb_build_array(instance_id, id, media_type)
            FROM deliverable_assets WHERE instance_id = ANY ($1) ORDER BY media_type, id")
        .bind(instances)
        .values(conn)
        .await?;
    let descriptions = Description::load_all(conn, origin, editions).await?;
    let of =
        |found: &HashMap<String, Vec<Named>>, id: &str| found.get(id).cloned().unwrap_or_default();
    let shown = editions
        .iter()
        .zip(descriptions)
        .map(|((work, instance), description)| {
            let instance = instance.as_deref().unwrap_or_default();
            let record = description.record();
            let mut agents_here = of(&agents, work);
            agents_here.extend(of(&agents, instance));
            let mut everyone = people(&record.contributors, &agents_here);
            everyone.extend(people(&record.edition_contributors, &agents_here));
            let number = |name: &str| {
                record
                    .series
                    .iter()
                    .find(|series| series.title == name)
                    .map(|series| series.number.clone())
            };
            let series = of(&all_series, instance)
                .into_iter()
                .map(|series| (series.clone(), number(&series.name).unwrap_or_default()))
                .collect();
            Publication {
                subjects: of(&subjects, work),
                people: everyone,
                series,
                cover: covers
                    .iter()
                    .find(|(id, _)| id == instance)
                    .map(|(_, cover)| cover.clone()),
                files: files
                    .iter()
                    .filter(|(id, ..)| id == instance)
                    .map(|(_, id, kind)| (id.clone(), kind.clone()))
                    .collect(),
                record,
            }
        });
    Ok(shown.collect())
}

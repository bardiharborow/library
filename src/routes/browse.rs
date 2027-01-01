//! Finding and viewing what the library has.

use std::collections::HashMap;

use askama::Template;
use axum::{
    Extension, Router,
    extract::State,
    http::header,
    response::{IntoResponse, Redirect, Response},
    routing::get,
};
use diesel::prelude::*;
use diesel_async::{AsyncPgConnection, RunQueryDsl};
use serde::Deserialize;
use time::Date;
use uuid::Uuid;

use super::pages;
use crate::{
    AppError, AppState,
    auth::User,
    catalogue::{
        Record,
        agents::{find, with_dates},
        language, marc,
        record::{CARRIERS, CONTENTS, PROVISIONS, RELATIONSHIPS, label},
        store::{self, Filter, PAGE_SIZE, Page, Stored},
    },
    circulation::{self, Item},
    db::Deadline,
    extract::{Path, Query},
    schema::{
        agents, digital_files, holds, instance_series, instances, items, loans, relations, series,
        subjects, works,
    },
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(home))
        .route("/agents/{id}", get(agent))
        .route("/agents/{id}/about", get(about))
        .route("/subjects/{id}", get(subject))
        .route("/series/{id}", get(one_series))
        .route("/works/{id}", get(work))
        .route("/instances/{id}/marcxml", get(marcxml))
}

#[derive(Debug, Deserialize)]
struct Search {
    #[serde(default)]
    q: String,
    #[serde(default)]
    page: Option<i64>,
}

#[derive(Template)]
#[template(path = "list.html")]
struct List {
    user: Option<User>,
    heading: String,
    /// More about the person or subject, elsewhere
    uri: String,
    /// Where a librarian can edit the person
    edit: Option<String>,
    /// Where works about the person are
    about: Option<String>,
    query: String,
    page: Page,
    number: i64,
    /// Links to the pages before and after
    previous: Option<String>,
    next: Option<String>,
}

impl List {
    fn new(
        user: User,
        heading: String,
        uri: String,
        query: String,
        page: Page,
        number: i64,
    ) -> Self {
        let encoded: String = url::form_urlencoded::byte_serialize(query.as_bytes()).collect();
        let link = |number: i64| format!("?q={encoded}&page={number}");
        Self {
            previous: (number > 1).then(|| link(number - 1)),
            next: (number.saturating_mul(PAGE_SIZE) < page.total).then(|| link(number + 1)),
            user: Some(user),
            heading,
            uri,
            edit: None,
            about: None,
            query,
            page,
            number,
        }
    }
}

async fn home(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    user: User,
    Query(search): Query<Search>,
) -> Result<Response, AppError> {
    let mut conn = deadline.connection(&state).await?;
    let number = search.page.unwrap_or(1).max(1);
    let query = search.q.trim().to_owned();
    let (heading, filter) = if query.is_empty() {
        ("Newest additions".to_owned(), Filter::All)
    } else {
        (
            format!("Results for “{query}”"),
            Filter::Search(query.clone()),
        )
    };
    let page = store::list(&mut conn, &filter, number).await?;
    pages::render(&List::new(
        user,
        heading,
        String::new(),
        query,
        page,
        number,
    ))
}

async fn agent(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    user: User,
    Path(id): Path<Uuid>,
    Query(search): Query<Search>,
) -> Result<Response, AppError> {
    let mut conn = deadline.connection(&state).await?;
    let agent = find(&mut conn, id).await?;
    if agent.id != id {
        return Ok(Redirect::to(&format!("/agents/{}", agent.id)).into_response());
    }
    let number = search.page.unwrap_or(1).max(1);
    let page = store::list(&mut conn, &Filter::Agent(agent.id), number).await?;
    let edit = user.librarian.then(|| format!("/agents/{}/edit", agent.id));
    let title = agent.title();
    let subject = store::list(&mut conn, &Filter::About(agent.id), 1).await?;
    pages::render(&List {
        edit,
        about: (subject.total > 0).then(|| format!("/agents/{}/about", agent.id)),
        ..List::new(user, title, agent.uri, String::new(), page, number)
    })
}

/// Lists works that have the agent as their subject.
async fn about(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    user: User,
    Path(id): Path<Uuid>,
    Query(search): Query<Search>,
) -> Result<Response, AppError> {
    let mut conn = deadline.connection(&state).await?;
    let agent = find(&mut conn, id).await?;
    let number = search.page.unwrap_or(1).max(1);
    let page = store::list(&mut conn, &Filter::About(agent.id), number).await?;
    let heading = format!("About {}", agent.title());
    pages::render(&List::new(
        user,
        heading,
        agent.uri,
        String::new(),
        page,
        number,
    ))
}

async fn one_series(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    user: User,
    Path(id): Path<Uuid>,
    Query(search): Query<Search>,
) -> Result<Response, AppError> {
    let mut conn = deadline.connection(&state).await?;
    let title = series::table
        .find(id)
        .select(series::title)
        .first(&mut conn)
        .await
        .optional()?
        .ok_or(AppError::NotFound)?;
    let number = search.page.unwrap_or(1).max(1);
    let page = store::list(&mut conn, &Filter::Series(id), number).await?;
    pages::render(&List::new(
        user,
        title,
        String::new(),
        String::new(),
        page,
        number,
    ))
}

async fn subject(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    user: User,
    Path(id): Path<Uuid>,
    Query(search): Query<Search>,
) -> Result<Response, AppError> {
    let mut conn = deadline.connection(&state).await?;
    let (name, uri) = subjects::table
        .find(id)
        .select((subjects::term, subjects::uri))
        .first(&mut conn)
        .await
        .optional()?
        .ok_or(AppError::NotFound)?;
    let number = search.page.unwrap_or(1).max(1);
    let page = store::list(&mut conn, &Filter::Subject(id), number).await?;
    pages::render(&List::new(user, name, uri, String::new(), page, number))
}

#[derive(Template)]
#[template(path = "work.html")]
struct WorkPage {
    user: Option<User>,
    librarian: bool,
    /// Whether there is a bucket to upload files to
    has_bucket: bool,
    id: Uuid,
    /// The first instance's, for the fields that describe the work
    record: Record,
    contributors: Vec<Link>,
    subjects: Vec<Link>,
    genres: Vec<Link>,
    related: Vec<Related>,
    /// Works with the same hub
    versions: Vec<Version>,
    language_tag: String,
    /// Codes and names
    languages: Vec<(String, String)>,
    /// From the first edition that has one, as in lists
    cover: Option<Uuid>,
    editions: Vec<Edition>,
}

struct Link {
    id: Uuid,
    name: String,
    note: String,
}

/// Another work, and what it is to this one.
pub struct Related {
    pub label: &'static str,
    pub title: String,
    pub work: Option<Uuid>,
}

struct Version {
    id: Uuid,
    title: String,
    language: &'static str,
}

struct Edition {
    stored: Stored,
    /// Those who only contributed to this one
    contributors: Vec<Link>,
    /// With the number as the note
    series: Vec<Link>,
    copies: Vec<Copy>,
    files: Vec<File>,
    hold: Hold,
}

pub struct Copy {
    pub item: Item,
    pub availability: String,
}

pub struct File {
    pub id: Uuid,
    pub format: String,
    pub size: String,
}

#[derive(PartialEq, Eq)]
enum Hold {
    Impossible,
    Possible,
    Placed,
}

impl Edition {
    fn carriers(&self) -> String {
        labels(CARRIERS, &self.stored.record.carriers)
    }

    /// Other publications, distribution and so on, each with what happened
    fn provisions(&self) -> Vec<(&str, String)> {
        let provisions = self.stored.record.provisions.iter();
        provisions
            .map(|p| {
                let parts = [p.place.as_str(), &p.agent, &p.date];
                let parts = parts.into_iter().filter(|part| !part.is_empty());
                let text = parts.collect::<Vec<_>>().join(", ");
                (label(PROVISIONS, &p.kind), text)
            })
            .collect()
    }
}

impl WorkPage {
    fn contents(&self) -> String {
        labels(CONTENTS, &self.record.contents)
    }
}

/// The labels of codes, as text.
fn labels(list: &[(&str, &'static str)], codes: &[String]) -> String {
    let labels: Vec<_> = codes.iter().map(|code| label(list, code)).collect();
    labels.join(", ")
}

async fn work(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    user: User,
    Path(id): Path<Uuid>,
) -> Result<Response, AppError> {
    let mut conn = deadline.connection(&state).await?;
    let conn = &mut *conn;
    let stored = editions(conn, id).await?;
    let ids: Vec<Uuid> = stored.iter().map(|stored| stored.instance_id).collect();
    let first = stored.first().ok_or(AppError::NotFound)?;
    let record = first.record.clone();
    let cover = stored.iter().find_map(|stored| stored.cover);
    let mut copies = copies(conn, &ids, &user).await?;
    let mut files = digital(conn, &ids).await?;
    let holds: Vec<Uuid> = holds::table
        .filter(holds::user_id.eq(user.id))
        .filter(holds::instance_id.eq_any(&ids))
        .select(holds::instance_id)
        .load(conn)
        .await?;
    let borrowed: Vec<Uuid> = loans::table
        .inner_join(items::table)
        .filter(loans::user_id.eq(user.id))
        .filter(loans::returned_on.is_null())
        .filter(items::instance_id.eq_any(&ids))
        .select(items::instance_id)
        .load(conn)
        .await?;
    let mut contributors = contributor_links(conn, id).await?;
    let mut series = series_links(conn, &ids).await?;

    let editions = stored
        .into_iter()
        .map(|stored| {
            let id = stored.instance_id;
            let copies = copies.remove(&id).unwrap_or_default();
            let lendable = copies.iter().any(|copy| copy.item.status == "available");
            Edition {
                hold: if holds.contains(&id) {
                    Hold::Placed
                } else if lendable && !borrowed.contains(&id) {
                    Hold::Possible
                } else {
                    Hold::Impossible
                },
                files: files.remove(&id).unwrap_or_default(),
                contributors: contributors.remove(&Some(id)).unwrap_or_default(),
                series: series.remove(&id).unwrap_or_default(),
                copies,
                stored,
            }
        })
        .collect();
    let (genres, subjects) = subject_links(conn, id)
        .await?
        .into_iter()
        .partition(|subject| subject.note == "genre");
    let languages: Vec<_> = record
        .languages
        .iter()
        .map(|code| {
            let name = match language::name(code) {
                "" => code,
                name => name,
            };
            (code.clone(), name.to_owned())
        })
        .collect();
    let main_language = record.languages.first().map_or("", String::as_str);
    pages::render(&WorkPage {
        librarian: user.librarian,
        has_bucket: state.files.is_some(),
        user: Some(user),
        id,
        contributors: contributors.remove(&None).unwrap_or_default(),
        subjects,
        genres,
        related: related(conn, id, &record).await?,
        versions: versions(conn, id).await?,
        language_tag: language::to_tag(main_language).to_owned(),
        languages,
        record,
        cover,
        editions,
    })
}

/// Loads all instances of a work. There are none if the work doesn't exist.
pub async fn editions(conn: &mut AsyncPgConnection, work: Uuid) -> Result<Vec<Stored>, AppError> {
    let ids: Vec<Uuid> = instances::table
        .filter(instances::work_id.eq(work))
        .order((instances::created_at, instances::id))
        .select(instances::id)
        .load(conn)
        .await?;
    store::load_many(conn, &ids).await
}

/// Lists the works that a work names, and then those that name it.
pub async fn related(
    conn: &mut AsyncPgConnection,
    work_id: Uuid,
    record: &Record,
) -> Result<Vec<Related>, AppError> {
    let labels = |relationship: &str| {
        let mut all = RELATIONSHIPS.iter();
        let found = all.find(|(known, ..)| *known == relationship);
        found.map_or(("Related to", "Related to"), |(_, label, inverse)| {
            (*label, *inverse)
        })
    };
    // Titles can change after a relation was saved.
    let ids: Vec<Uuid> = record.relations.iter().filter_map(|r| r.work).collect();
    let titles: HashMap<Uuid, String> = works::table
        .filter(works::id.eq_any(ids))
        .select((works::id, works::full_title))
        .load(conn)
        .await?
        .into_iter()
        .collect();
    let mut all: Vec<Related> = record
        .relations
        .iter()
        .map(|relation| Related {
            label: labels(&relation.relationship).0,
            title: relation
                .work
                .and_then(|id| titles.get(&id))
                .unwrap_or(&relation.title)
                .clone(),
            work: relation.work,
        })
        .collect();
    let others: Vec<(String, Uuid, String)> = relations::table
        .inner_join(works::table.on(works::id.eq(relations::work_id)))
        .filter(relations::related_id.eq(work_id))
        .order((works::full_title, works::id, relations::position))
        .select((relations::relationship, works::id, works::full_title))
        .load(conn)
        .await?;
    for (relationship, id, title) in others {
        let label = labels(&relationship).1;
        // Both can name each other.
        if !all.iter().any(|r| r.label == label && r.work == Some(id)) {
            all.push(Related {
                label,
                title,
                work: Some(id),
            });
        }
    }
    Ok(all)
}

/// Lists other works with the same hub, such as translations.
async fn versions(conn: &mut AsyncPgConnection, work_id: Uuid) -> Result<Vec<Version>, AppError> {
    let hub: Option<Uuid> = works::table
        .find(work_id)
        .select(works::hub_id)
        .first(conn)
        .await?;
    let Some(hub) = hub else {
        return Ok(Vec::new());
    };
    let rows: Vec<(Uuid, String, Vec<Option<String>>)> = works::table
        .filter(works::hub_id.eq(hub))
        .filter(works::id.ne(work_id))
        .order((works::full_title, works::id))
        .select((works::id, works::full_title, works::languages))
        .load(conn)
        .await?;
    Ok(rows
        .into_iter()
        .map(|(id, title, languages)| Version {
            id,
            title,
            language: languages
                .into_iter()
                .flatten()
                .next()
                .map_or("", |code| language::name(&code)),
        })
        .collect())
}

async fn series_links(
    conn: &mut AsyncPgConnection,
    instance_ids: &[Uuid],
) -> Result<HashMap<Uuid, Vec<Link>>, AppError> {
    let rows: Vec<(Uuid, Uuid, String, String)> = instance_series::table
        .inner_join(series::table)
        .filter(instance_series::instance_id.eq_any(instance_ids))
        .order(instance_series::position)
        .select((
            instance_series::instance_id,
            series::id,
            series::title,
            instance_series::number,
        ))
        .load(conn)
        .await?;
    let mut links: HashMap<Uuid, Vec<Link>> = HashMap::new();
    for (instance, id, name, note) in rows {
        let link = Link { id, name, note };
        links.entry(instance).or_default().push(link);
    }
    Ok(links)
}

/// Lists a work's contributors, and by instance those who only contributed to that one.
async fn contributor_links(
    conn: &mut AsyncPgConnection,
    work_id: Uuid,
) -> Result<HashMap<Option<Uuid>, Vec<Link>>, AppError> {
    use crate::{catalogue::record::ROLES, schema::contributions};
    let rows: Vec<(Option<Uuid>, Uuid, String, String, String)> = contributions::table
        .inner_join(agents::table)
        .filter(contributions::work_id.eq(work_id))
        .order(contributions::position)
        .select((
            contributions::instance_id,
            agents::id,
            agents::display_name,
            agents::dates,
            contributions::role,
        ))
        .load(conn)
        .await?;
    // Only people who share a name need their dates.
    let names: Vec<&String> = rows.iter().map(|(_, _, name, ..)| name).collect();
    let shared: Vec<String> = agents::table
        .filter(agents::display_name.eq_any(names))
        // Leaves out duplicates, and names that are no longer used.
        .filter(diesel::dsl::exists(
            contributions::table.filter(contributions::agent_id.eq(agents::id)),
        ))
        .group_by(agents::display_name)
        .having(diesel::dsl::count_star().gt(1))
        .select(agents::display_name)
        .load(conn)
        .await?;
    let mut links: HashMap<Option<Uuid>, Vec<Link>> = HashMap::new();
    for (instance, id, name, dates, role) in rows {
        links.entry(instance).or_default().push(Link {
            id,
            name: if shared.contains(&name) {
                with_dates(&name, &dates)
            } else {
                name
            },
            note: label(ROLES, &role).to_owned(),
        });
    }
    Ok(links)
}

async fn subject_links(conn: &mut AsyncPgConnection, work_id: Uuid) -> Result<Vec<Link>, AppError> {
    use crate::schema::work_subjects;
    let rows: Vec<(Uuid, String, String)> = work_subjects::table
        .inner_join(subjects::table)
        .filter(work_subjects::work_id.eq(work_id))
        .order(work_subjects::position)
        .select((subjects::id, subjects::term, subjects::kind))
        .load(conn)
        .await?;
    Ok(rows
        .into_iter()
        .map(|(id, name, note)| Link { id, name, note })
        .collect())
}

/// The copies of each instance that the user may know about.
pub async fn copies(
    conn: &mut AsyncPgConnection,
    instance_ids: &[Uuid],
    user: &User,
) -> Result<HashMap<Uuid, Vec<Copy>>, AppError> {
    let found: Vec<Item> = items::table
        .filter(items::instance_id.eq_any(instance_ids))
        .order((items::created_at, items::id))
        .select(Item::as_select())
        .load(conn)
        .await?;
    let ids: Vec<Uuid> = found.iter().map(|item| item.id).collect();
    let due: HashMap<Uuid, Date> = loans::table
        .filter(loans::item_id.eq_any(&ids))
        .filter(loans::returned_on.is_null())
        .select((loans::item_id, loans::due_on))
        .load(conn)
        .await?
        .into_iter()
        .collect();
    let held: HashMap<Uuid, Uuid> = holds::table
        .filter(holds::item_id.eq_any(&ids))
        .select((holds::item_id.assume_not_null(), holds::user_id))
        .load(conn)
        .await?
        .into_iter()
        .collect();
    let mut copies: HashMap<Uuid, Vec<Copy>> = HashMap::new();
    for item in found {
        // Members don't need to know about copies that are gone.
        if item.status == "withdrawn" && !user.librarian {
            continue;
        }
        let availability = match (due.get(&item.id), held.get(&item.id)) {
            (Some(due), _) => format!("on loan until {due}"),
            (None, Some(id)) if *id == user.id => "set aside for you".to_owned(),
            (None, Some(_)) => "set aside for someone else".to_owned(),
            (None, None) => circulation::describe(&item.status).to_owned(),
        };
        copies
            .entry(item.instance_id)
            .or_default()
            .push(Copy { item, availability });
    }
    Ok(copies)
}

pub async fn digital(
    conn: &mut AsyncPgConnection,
    instance_ids: &[Uuid],
) -> Result<HashMap<Uuid, Vec<File>>, AppError> {
    let rows: Vec<(Uuid, Uuid, String, i64)> = digital_files::table
        .filter(digital_files::instance_id.eq_any(instance_ids))
        .filter(digital_files::present)
        .order((digital_files::created_at, digital_files::id))
        .select((
            digital_files::instance_id.assume_not_null(),
            digital_files::id,
            digital_files::object_key,
            digital_files::size,
        ))
        .load(conn)
        .await?;
    let mut files: HashMap<Uuid, Vec<File>> = HashMap::new();
    for (instance_id, id, key, size) in rows {
        files.entry(instance_id).or_default().push(File {
            id,
            format: key
                .rsplit_once('.')
                .map_or("file", |(_, extension)| extension)
                .to_uppercase(),
            size: format_size(size),
        });
    }
    Ok(files)
}

pub fn format_size(bytes: i64) -> String {
    let kilobytes = bytes / 1000;
    if kilobytes < 1000 {
        format!("{} kB", kilobytes.max(1))
    } else {
        format!("{}.{} MB", kilobytes / 1000, kilobytes % 1000 / 100)
    }
}

async fn marcxml(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    _: User,
    Path(id): Path<Uuid>,
) -> Result<Response, AppError> {
    let mut conn = deadline.connection(&state).await?;
    let stored = store::load(&mut conn, id, false).await?;
    let headers = [
        (header::CONTENT_TYPE, "application/marcxml+xml".to_owned()),
        (
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{id}.marcxml\""),
        ),
    ];
    Ok((headers, marc::write([(id, &stored.record)])).into_response())
}

#[cfg(test)]
mod tests {
    use super::format_size;

    #[test]
    fn sizes_are_short() {
        assert_eq!(format_size(10), "1 kB");
        assert_eq!(format_size(999_999), "999 kB");
        assert_eq!(format_size(1_250_000), "1.2 MB");
    }
}

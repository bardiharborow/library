//! Finding and viewing what the library has.

use std::collections::HashMap;

use askama::Template;
use axum::{
    Extension, Router,
    extract::State,
    http::header,
    response::{IntoResponse, Response},
    routing::get,
};
use diesel::prelude::*;
use diesel_async::{AsyncPgConnection, RunQueryDsl};
use serde::Deserialize;
use time::Date;

use super::pages;
use crate::{
    AppError, AppState,
    auth::User,
    catalogue::{
        Record, language, marc,
        record::{CARRIERS, label},
        store::{self, Filter, PAGE_SIZE, Page, Stored},
    },
    circulation::{self, Item},
    db::Deadline,
    extract::{Path, Query},
    schema::{agents, digital_files, holds, instances, items, loans, subjects, works},
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(home))
        .route("/agents/{id}", get(agent))
        .route("/subjects/{id}", get(subject))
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
    Path(id): Path<i64>,
    Query(search): Query<Search>,
) -> Result<Response, AppError> {
    let mut conn = deadline.connection(&state).await?;
    let (name, uri) = agents::table
        .find(id)
        .select((agents::name, agents::uri))
        .first(&mut conn)
        .await
        .optional()?
        .ok_or(AppError::NotFound)?;
    let number = search.page.unwrap_or(1).max(1);
    let page = store::list(&mut conn, &Filter::Agent(id), number).await?;
    pages::render(&List::new(user, name, uri, String::new(), page, number))
}

async fn subject(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    user: User,
    Path(id): Path<i64>,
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
    work_id: i64,
    /// The first instance's, for the fields that describe the work
    record: Record,
    contributors: Vec<Link>,
    subjects: Vec<Link>,
    language_tag: String,
    editions: Vec<Edition>,
}

struct Link {
    id: i64,
    name: String,
    note: String,
}

struct Edition {
    stored: Stored,
    copies: Vec<Copy>,
    files: Vec<File>,
    hold: Hold,
}

struct Copy {
    item: Item,
    availability: String,
}

struct File {
    id: i64,
    format: String,
    size: String,
}

#[derive(PartialEq, Eq)]
enum Hold {
    Impossible,
    Possible,
    Placed,
}

impl Edition {
    fn carrier(&self) -> &str {
        label(CARRIERS, &self.stored.record.carrier)
    }
}

async fn work(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    user: User,
    Path(id): Path<i64>,
) -> Result<Response, AppError> {
    let mut conn = deadline.connection(&state).await?;
    let conn = &mut *conn;
    let ids: Vec<i64> = instances::table
        .inner_join(works::table)
        .filter(works::id.eq(id))
        .order(instances::id)
        .select(instances::id)
        .load(conn)
        .await?;
    let stored = store::load_many(conn, &ids).await?;
    let record = stored.first().ok_or(AppError::NotFound)?.record.clone();
    let mut copies = copies(conn, &ids, &user).await?;
    let mut files = digital(conn, &ids).await?;
    let holds: Vec<i64> = holds::table
        .filter(holds::user_id.eq(user.id))
        .filter(holds::instance_id.eq_any(&ids))
        .select(holds::instance_id)
        .load(conn)
        .await?;
    let borrowed: Vec<i64> = loans::table
        .inner_join(items::table)
        .filter(loans::user_id.eq(user.id))
        .filter(loans::returned_on.is_null())
        .filter(items::instance_id.eq_any(&ids))
        .select(items::instance_id)
        .load(conn)
        .await?;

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
                copies,
                stored,
            }
        })
        .collect();
    pages::render(&WorkPage {
        librarian: user.librarian,
        user: Some(user),
        work_id: id,
        contributors: contributor_links(conn, id).await?,
        subjects: subject_links(conn, id).await?,
        language_tag: language::to_tag(&record.language).to_owned(),
        record,
        editions,
    })
}

async fn contributor_links(
    conn: &mut AsyncPgConnection,
    work_id: i64,
) -> Result<Vec<Link>, AppError> {
    use crate::{catalogue::record::ROLES, schema::contributions};
    let rows: Vec<(i64, String, String)> = contributions::table
        .inner_join(agents::table)
        .filter(contributions::work_id.eq(work_id))
        .order(contributions::id)
        .select((agents::id, agents::name, contributions::role))
        .load(conn)
        .await?;
    Ok(rows
        .into_iter()
        .map(|(id, name, role)| Link {
            id,
            name,
            note: label(ROLES, &role).to_owned(),
        })
        .collect())
}

async fn subject_links(conn: &mut AsyncPgConnection, work_id: i64) -> Result<Vec<Link>, AppError> {
    use crate::schema::work_subjects;
    let rows: Vec<(i64, String, String)> = work_subjects::table
        .inner_join(subjects::table)
        .filter(work_subjects::work_id.eq(work_id))
        .order(work_subjects::id)
        .select((subjects::id, subjects::term, subjects::scheme))
        .load(conn)
        .await?;
    Ok(rows
        .into_iter()
        .map(|(id, name, note)| Link { id, name, note })
        .collect())
}

async fn copies(
    conn: &mut AsyncPgConnection,
    instance_ids: &[i64],
    user: &User,
) -> Result<HashMap<i64, Vec<Copy>>, AppError> {
    let found: Vec<Item> = items::table
        .filter(items::instance_id.eq_any(instance_ids))
        .order(items::id)
        .select(Item::as_select())
        .load(conn)
        .await?;
    let ids: Vec<i64> = found.iter().map(|item| item.id).collect();
    let due: HashMap<i64, Date> = loans::table
        .filter(loans::item_id.eq_any(&ids))
        .filter(loans::returned_on.is_null())
        .select((loans::item_id, loans::due_on))
        .load(conn)
        .await?
        .into_iter()
        .collect();
    let held: HashMap<i64, i64> = holds::table
        .filter(holds::item_id.eq_any(&ids))
        .select((holds::item_id.assume_not_null(), holds::user_id))
        .load(conn)
        .await?
        .into_iter()
        .collect();
    let mut copies: HashMap<i64, Vec<Copy>> = HashMap::new();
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

async fn digital(
    conn: &mut AsyncPgConnection,
    instance_ids: &[i64],
) -> Result<HashMap<i64, Vec<File>>, AppError> {
    let rows: Vec<(i64, i64, String, i64)> = digital_files::table
        .filter(digital_files::instance_id.eq_any(instance_ids))
        .filter(digital_files::present)
        .order(digital_files::id)
        .select((
            digital_files::instance_id.assume_not_null(),
            digital_files::id,
            digital_files::object_key,
            digital_files::size,
        ))
        .load(conn)
        .await?;
    let mut files: HashMap<i64, Vec<File>> = HashMap::new();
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
    Path(id): Path<i64>,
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

//! A catalogue for e-reader apps, <https://specs.opds.io/opds-2.0>.

use std::collections::BTreeMap;

use axum::{
    Extension, Json, Router,
    extract::{Request, State},
    http::{StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
    routing::get,
};
use diesel::{prelude::*, sql_query, sql_types};
use diesel_async::RunQueryDsl;
use serde::Deserialize;
use serde_json::{Value, json};
use time::{Date, macros::format_description};
use url::Url;
use uuid::Uuid;

use super::{covers, files};
use crate::{
    AppError, AppState,
    auth::User,
    catalogue::{language, record, store},
    db::Deadline,
    extract::Query,
    schema::digital_files,
};

const FEED: &str = "application/opds+json";
const AUTHENTICATION: &str = "application/opds-authentication+json";
const PAGE_SIZE: i64 = 50;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/opds", get(root))
        .route("/opds/publications", get(publications))
        .route("/opds/files/{id}", get(files::download))
        .route("/opds/covers/{id}", get(covers::show))
}

/// Tells apps how to sign in, as described at
/// <https://drafts.opds.io/authentication-for-opds-1.0>.
pub async fn explain_sign_in(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Response {
    let response = next.run(request).await;
    if response.status() != StatusCode::UNAUTHORIZED {
        return response;
    }
    let document = json!({
        "id": link(&state, "/opds"),
        "title": "Library",
        "description": "Use an app password from your account page. The username can be anything.",
        "links": [{"rel": "help", "href": link(&state, "/account"), "type": "text/html"}],
        "authentication": [{
            "type": "http://opds-spec.org/auth/basic",
            "labels": {"login": "Username", "password": "App password"},
        }],
    });
    let headers = [
        (header::CONTENT_TYPE, AUTHENTICATION),
        (
            header::WWW_AUTHENTICATE,
            "Basic realm=\"Library\", charset=\"UTF-8\"",
        ),
    ];
    (StatusCode::UNAUTHORIZED, headers, Json(document)).into_response()
}

fn link(state: &AppState, path: &str) -> String {
    let url: Result<Url, _> = state.config.public_url.join(path);
    url.map_or_else(|_| path.to_owned(), Into::into)
}

fn feed(document: &Value) -> Response {
    ([(header::CONTENT_TYPE, FEED)], Json(document)).into_response()
}

fn search_link(state: &AppState) -> Value {
    json!({
        "rel": "search",
        "href": format!("{}{{?query}}", link(state, "/opds/publications")),
        "type": FEED,
        "templated": true,
    })
}

async fn root(State(state): State<AppState>, _: User) -> Response {
    feed(&json!({
        "metadata": {"title": "Library"},
        "links": [
            {"rel": "self", "href": link(&state, "/opds"), "type": FEED},
            search_link(&state),
        ],
        "navigation": [{
            "title": "Newest additions",
            "href": link(&state, "/opds/publications"),
            "type": FEED,
            "rel": "http://opds-spec.org/sort/new",
        }],
    }))
}

#[derive(Deserialize)]
struct Search {
    #[serde(default)]
    query: String,
    page: Option<i64>,
}

async fn publications(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    _: User,
    Query(search): Query<Search>,
) -> Result<Response, AppError> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = sql_types::Uuid)]
        id: Uuid,
        #[diesel(sql_type = sql_types::BigInt)]
        total: i64,
    }

    let page = search.page.unwrap_or(1).max(1);
    let query = record::clean(&search.query, false);
    let mut conn = deadline.connection(&state).await?;
    let order = if query.is_empty() {
        "created_at DESC, id DESC"
    } else {
        // As on the website.
        "(SELECT ts_rank(document, websearch_to_tsquery('simple', unaccent($1)))
            FROM work_search WHERE work_search.work_id = instances.work_id) DESC, created_at DESC, id DESC"
    };
    let rows: Vec<Row> = sql_query(format!(
        "SELECT id, count(*) OVER () AS total FROM instances
        WHERE EXISTS (SELECT FROM digital_files WHERE instance_id = instances.id AND present)
            AND ($1 = '' OR work_id IN (SELECT work_id FROM work_search
                WHERE document @@ websearch_to_tsquery('simple', unaccent($1))))
        ORDER BY {order} LIMIT {PAGE_SIZE} OFFSET $2"
    ))
    .bind::<sql_types::Text, _>(record::normalize_isbn(&query).unwrap_or_else(|| query.clone()))
    .bind::<sql_types::BigInt, _>((page - 1).saturating_mul(PAGE_SIZE))
    .load(&mut conn)
    .await?;
    let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
    let total = rows.first().map_or(0, |row| row.total);
    let stored = store::load_many(&mut conn, &ids).await?;
    let files: Vec<(Option<Uuid>, Uuid, String)> = digital_files::table
        .filter(digital_files::instance_id.eq_any(&ids))
        .filter(digital_files::present)
        .order((digital_files::created_at, digital_files::id))
        .select((
            digital_files::instance_id,
            digital_files::id,
            digital_files::media_type,
        ))
        .load(&mut conn)
        .await?;

    let publications: Vec<Value> = stored
        .iter()
        .map(|stored| publication(&state, stored, &files))
        .collect();

    let address = |page: i64| {
        let encoded: String = url::form_urlencoded::byte_serialize(query.as_bytes()).collect();
        link(
            &state,
            &format!("/opds/publications?query={encoded}&page={page}"),
        )
    };
    let mut links = vec![
        json!({"rel": "self", "href": address(page), "type": FEED}),
        search_link(&state),
    ];
    if page > 1 {
        links.push(json!({"rel": "previous", "href": address(page - 1), "type": FEED}));
    }
    if page.saturating_mul(PAGE_SIZE) < total {
        links.push(json!({"rel": "next", "href": address(page + 1), "type": FEED}));
    }
    let mut document = json!({
        "metadata": {
            "title": if query.is_empty() { "Newest additions" } else { "Search results" },
            "numberOfItems": total,
            "itemsPerPage": PAGE_SIZE,
            "currentPage": page,
        },
        "links": links,
    });
    // Feeds can't have an empty list, but they need to have something.
    let (key, content) = if publications.is_empty() {
        let start = json!({
            "title": "Back to the start",
            "href": link(&state, "/opds"),
            "type": FEED,
            "rel": "start",
        });
        ("navigation", vec![start])
    } else {
        ("publications", publications)
    };
    if let Some(document) = document.as_object_mut() {
        document.insert(key.to_owned(), content.into());
    }
    Ok(feed(&document))
}

/// Describes an instance, with links to those of the `files` that belong to it.
fn publication(
    state: &AppState,
    stored: &store::Stored,
    files: &[(Option<Uuid>, Uuid, String)],
) -> Value {
    let downloads: Vec<Value> = files
        .iter()
        .filter(|(instance_id, ..)| *instance_id == Some(stored.instance_id))
        .map(|(_, id, media_type)| {
            json!({
                "rel": "http://opds-spec.org/acquisition",
                "href": link(state, &format!("/opds/files/{id}")),
                "type": media_type,
            })
        })
        .collect();
    let metadata = metadata(stored);
    match stored.cover {
        Some(id) => {
            let image = json!({
                "href": link(state, &format!("/opds/covers/{id}")),
                "type": "image/jpeg",
            });
            json!({"metadata": metadata, "links": downloads, "images": [image]})
        }
        None => json!({"metadata": metadata, "links": downloads}),
    }
}

/// Leaves out what isn't known.
fn metadata(stored: &store::Stored) -> Value {
    let record = &stored.record;
    let mut metadata = serde_json::Map::new();
    let mut add = |key: &str, value: Value| {
        let empty = match &value {
            Value::String(text) => text.is_empty(),
            Value::Array(values) => values.is_empty(),
            _ => false,
        };
        if !empty {
            metadata.insert(key.to_owned(), value);
        }
    };
    add("@type", json!("http://schema.org/Book"));
    let (title, subtitle) = if record.edition_title.is_empty() {
        (record.full_title(), &record.subtitle)
    } else {
        (record.edition_title.clone(), &record.edition_subtitle)
    };
    add("title", json!(title));
    add("subtitle", json!(subtitle));
    let identifier = record.identifier("isbn").map_or_else(
        || format!("urn:uuid:{}", stored.instance_id),
        |isbn| format!("urn:isbn:{isbn}"),
    );
    add("identifier", json!(identifier));
    let languages: Vec<_> = record
        .languages
        .iter()
        .map(|code| language::to_tag(code))
        .filter(|tag| !tag.is_empty())
        .collect();
    match languages.as_slice() {
        [language] => add("language", json!(language)),
        languages => add("language", json!(languages)),
    }
    add("description", json!(record.summary));
    add("publisher", json!(record.publisher));
    // Has to be a full date, unlike in our records. Most only have a year.
    let date = format_description!("[year]-[month]-[day]");
    if Date::parse(&record.published, date).is_ok() {
        add("published", json!(record.published));
    }
    let subjects: Vec<_> = record.subjects.iter().map(|s| s.term.as_str()).collect();
    add("subject", json!(subjects));
    let mut people: BTreeMap<&str, Vec<Value>> = BTreeMap::new();
    let contributors = record
        .contributors
        .iter()
        .chain(&record.edition_contributors);
    for contributor in contributors {
        let shown = contributor.display_name();
        let sorted = (shown != contributor.name).then_some(&contributor.name);
        let name = match sorted {
            Some(sorted) => json!({"name": shown, "sortAs": sorted}),
            None => json!(shown),
        };
        let (key, person) = match contributor.role.as_str() {
            "aut" | "cre" => ("author", name),
            "trl" => ("translator", name),
            "edt" => ("editor", name),
            "ill" => ("illustrator", name),
            "nrt" => ("narrator", name),
            "ctb" => ("contributor", name),
            // The rest have no key of their own.
            _ => {
                let role = contributor.role_label();
                let person = match sorted {
                    Some(sorted) => json!({"name": shown, "sortAs": sorted, "role": role}),
                    None => json!({"name": shown, "role": role}),
                };
                ("contributor", person)
            }
        };
        let others = people.entry(key).or_default();
        if !others.contains(&person) {
            others.push(person);
        }
    }
    for (key, names) in people {
        add(key, names.into());
    }
    Value::Object(metadata)
}

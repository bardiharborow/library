//! A catalogue for e-reader apps, <https://specs.opds.io/opds-2.0>.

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
        #[diesel(sql_type = sql_types::BigInt)]
        id: i64,
        #[diesel(sql_type = sql_types::BigInt)]
        total: i64,
    }

    let page = search.page.unwrap_or(1).max(1);
    let query = record::clean(&search.query, false);
    let mut conn = deadline.connection(&state).await?;
    let rows: Vec<Row> = sql_query(format!(
        "SELECT id, count(*) OVER () AS total FROM instances
        WHERE EXISTS (SELECT FROM digital_files WHERE instance_id = instances.id AND present)
            AND ($1 = '' OR work_id IN (SELECT work_id FROM work_search
                WHERE document @@ websearch_to_tsquery('simple', unaccent($1))))
        ORDER BY id DESC LIMIT {PAGE_SIZE} OFFSET $2"
    ))
    .bind::<sql_types::Text, _>(record::normalize_isbn(&query).unwrap_or_else(|| query.clone()))
    .bind::<sql_types::BigInt, _>((page - 1).saturating_mul(PAGE_SIZE))
    .load(&mut conn)
    .await?;
    let ids: Vec<i64> = rows.iter().map(|row| row.id).collect();
    let total = rows.first().map_or(0, |row| row.total);
    let stored = store::load_many(&mut conn, &ids).await?;
    let files: Vec<(Option<i64>, Uuid, String)> = digital_files::table
        .filter(digital_files::instance_id.eq_any(&ids))
        .filter(digital_files::present)
        .order(digital_files::id)
        .select((
            digital_files::instance_id,
            digital_files::uuid,
            digital_files::media_type,
        ))
        .load(&mut conn)
        .await?;

    let publications: Vec<Value> = stored
        .iter()
        .map(|stored| {
            let downloads: Vec<Value> = files
                .iter()
                .filter(|(instance_id, ..)| *instance_id == Some(stored.instance_id))
                .map(|(_, uuid, media_type)| {
                    json!({
                        "rel": "http://opds-spec.org/acquisition",
                        "href": link(&state, &format!("/opds/files/{uuid}")),
                        "type": media_type,
                    })
                })
                .collect();
            let image = stored.cover.map(|uuid| {
                json!({
                    "href": link(&state, &format!("/opds/covers/{uuid}")),
                    "type": "image/jpeg",
                })
            });
            match image {
                Some(image) => json!({
                    "metadata": metadata(stored), "links": downloads, "images": [image],
                }),
                None => json!({"metadata": metadata(stored), "links": downloads}),
            }
        })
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
    Ok(feed(&json!({
        "metadata": {
            "title": if query.is_empty() { "Newest additions" } else { "Search results" },
            "numberOfItems": total,
            "itemsPerPage": PAGE_SIZE,
            "currentPage": page,
        },
        "links": links,
        "publications": publications,
    })))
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
    add("title", json!(record.title));
    add("subtitle", json!(record.subtitle));
    let isbn = record.identifier("isbn");
    add(
        "identifier",
        json!(isbn.map_or_default(|isbn| format!("urn:isbn:{isbn}"))),
    );
    add("language", json!(language::to_tag(&record.language)));
    add("description", json!(record.summary));
    add("publisher", json!(record.publisher));
    // Has to be a date, unlike in our records.
    let year = record.published.get(..4).unwrap_or_default();
    if year.bytes().all(|b| b.is_ascii_digit()) {
        add("published", json!(year));
    }
    let subjects: Vec<_> = record.subjects.iter().map(|s| s.term.as_str()).collect();
    add("subject", json!(subjects));
    for (key, role) in [
        ("author", "aut"),
        ("translator", "trl"),
        ("editor", "edt"),
        ("illustrator", "ill"),
        ("narrator", "nrt"),
        ("contributor", "ctb"),
    ] {
        let people = record.contributors.iter().filter(|c| c.role == role);
        let names: Vec<_> = people.map(|c| c.name.as_str()).collect();
        add(key, json!(names));
    }
    Value::Object(metadata)
}

//! The JSON API for programs that a signed-in person runs. It uses the same commands as the pages.
//! `openapi.json` describes it.

use std::collections::BTreeMap;

use axum::{
    Extension, Router,
    extract::{RawQuery, Request, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    middleware::{Next, from_fn},
    response::{IntoResponse, Response},
    routing::{delete, get, patch, post},
};
use axum_extra::extract::cookie::CookieJar;
use diesel_async::{AsyncConnection, AsyncPgConnection};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sparesults::QueryResultsFormat;
use uuid::Uuid;

use crate::{
    AppError, AppState, acquire,
    auth::User,
    catalogue::{
        Record,
        changeset::{self, New},
        edit::{self, Save, Target},
        import,
        search::{self, Filter, Query, Scope},
    },
    db::Conn,
    devices,
    extract::{Json, Path},
    files::{
        assets, exports,
        uploads::{self, NewUpload, Upload},
    },
    graph::Author,
    guard::{RequestKey, ShownOnce},
    inventory::{
        copies::{self, Desk, NewCopy},
        locations::{self, Location, Values},
        stocktake,
    },
    jobs,
    rdf::{
        io::{self, Format},
        query::{self, Answer},
    },
    sources::{self, Provider, lookup},
    sql::sql,
};

const CONTRACT: &str = include_str!("openapi.json");

pub fn members() -> Router<AppState> {
    Router::new()
        .route("/api/v1/openapi.json", get(contract))
        .route("/api/v1/session", get(session))
        .route("/api/v1/search", get(find))
        .route("/api/v1/assets/{id}/content", get(asset))
        .route_layer(from_fn(only_json))
}

/// Everyone manages their own, even while the library is closed.
pub fn devices() -> Router<AppState> {
    Router::new()
        .route("/api/v1/devices", get(list_devices).post(pair))
        .route("/api/v1/devices/{id}", delete(revoke))
        .route_layer(from_fn(only_json))
}

pub fn librarians() -> Router<AppState> {
    Router::new()
        .route("/api/v1/lookups", post(look_up))
        .route("/api/v1/works", post(create_work))
        .route("/api/v1/changesets", post(change))
        .route("/api/v1/imports", post(stage))
        .route("/api/v1/imports/{id}", get(staged))
        .route("/api/v1/imports/{id}/confirm", post(confirm))
        .route("/api/v1/exports", post(export))
        .route("/api/v1/exports/{id}", get(exported))
        .route("/api/v1/exports/{id}/content", get(export_content))
        .route("/api/v1/locations", get(all_locations).post(add_location))
        .route(
            "/api/v1/locations/{id}",
            patch(change_location).get(location),
        )
        .route("/api/v1/copies", post(add_copy))
        .route("/api/v1/copies/{id}", get(copy))
        .route("/api/v1/moves", post(move_copies))
        .route("/api/v1/stocktakes", post(open_stocktake))
        .route("/api/v1/stocktakes/{id}", get(stocktake))
        .route("/api/v1/stocktakes/{id}/scans", post(scan))
        .route("/api/v1/stocktakes/{id}/close", post(close_stocktake))
        .route("/api/v1/uploads", post(upload))
        .route("/api/v1/uploads/{id}", get(uploaded))
        .route("/api/v1/uploads/{id}/complete", post(complete))
        .route("/api/v1/jobs/{id}", get(job))
        .route("/api/v1/jobs/{id}/retry", post(retry))
        .route("/api/v1/suppressions", post(suppress))
        .route_layer(from_fn(only_json))
        .route("/api/v1/graph-query", post(ask))
}

fn accepts(headers: &HeaderMap, media_type: &str) -> bool {
    let all: Vec<&str> = headers
        .get_all(header::ACCEPT)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .collect();
    let family = media_type.split('/').next().unwrap_or_default();
    let fits = |range: &str| {
        let mut parts = range.split(';').map(str::trim);
        let name = parts.next().unwrap_or_default();
        let refused = parts.any(|part| matches!(part, "q=0" | "q=0.0" | "q=0.00" | "q=0.000"));
        !refused
            && (name == "*/*"
                || name.eq_ignore_ascii_case(media_type)
                || name.strip_suffix("/*").is_some_and(|name| name == family))
    };
    all.is_empty() || all.iter().flat_map(|value| value.split(',')).any(fits)
}

/// Files have their own types, and only lead to the bucket.
async fn only_json(request: Request, next: Next) -> Response {
    if !request.uri().path().ends_with("/content")
        && !accepts(request.headers(), "application/json")
    {
        return AppError::NotAcceptable.into_response();
    }
    next.run(request).await
}

fn show(value: &impl Serialize) -> Response {
    let mut response = axum::Json(value).into_response();
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store"),
    );
    response
}

fn with_header(
    mut response: Response,
    name: header::HeaderName,
    value: &str,
) -> Result<Response, AppError> {
    response
        .headers_mut()
        .insert(name, value.parse().map_err(anyhow::Error::new)?);
    Ok(response)
}

/// An answer about something new, which is at `location` from now on
fn made(status: StatusCode, location: &str, value: &impl Serialize) -> Result<Response, AppError> {
    let mut response = show(value);
    *response.status_mut() = status;
    with_header(response, header::LOCATION, location)
}

fn tagged(response: Response, version: impl std::fmt::Display) -> Result<Response, AppError> {
    with_header(response, header::ETAG, &format!("\"{version}\""))
}

/// The version that a change is based on
fn expected<T: std::str::FromStr>(headers: &HeaderMap) -> Result<T, AppError> {
    let value = headers
        .get(header::IF_MATCH)
        .ok_or(AppError::PreconditionRequired)?;
    let version = value.to_str().ok().and_then(|value| {
        value
            .trim()
            .strip_prefix('"')?
            .strip_suffix('"')?
            .parse()
            .ok()
    });
    version.ok_or_else(|| {
        AppError::Stale("If-Match isn’t a current version of this resource.".to_owned())
    })
}

fn desk<'a>(
    state: &'a AppState,
    conn: &'a mut AsyncPgConnection,
    user: &User,
    key: &RequestKey,
) -> Desk<'a> {
    let key = Some(key.0.clone()).filter(|key| !key.is_empty());
    Desk {
        conn,
        origin: &state.config.public_url,
        author: Author::staff(user.id),
        library: &state.config.library_name,
        key,
    }
}

async fn contract() -> Response {
    ([(header::CONTENT_TYPE, "application/json")], CONTRACT).into_response()
}

/// Programs need the token for everything that changes something.
async fn session(user: User) -> Response {
    show(
        &json!({ "user": { "id": user.id, "name": user.name }, "librarian": user.librarian, "csrfToken": user.csrf }),
    )
}

async fn find(
    State(state): State<AppState>,
    user: User,
    RawQuery(raw): RawQuery,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    let raw = raw.unwrap_or_default();
    let limit = url::form_urlencoded::parse(raw.as_bytes())
        .find(|(key, _)| key == "limit")
        .and_then(|(_, value)| value.parse().ok());
    let limit: i64 = limit.unwrap_or(30);
    if !(1..=100).contains(&limit) {
        return Err(AppError::field("limit", "Ask for 1 to 100 works."));
    }
    let query = Query::parse(&raw);
    let scope = Scope {
        librarian: user.librarian,
        digital: false,
        size: limit,
        facets: true,
    };
    let page = search::search(&mut conn, &query, scope).await?;
    let works: Vec<String> = page.hits.iter().map(|hit| hit.work_id.clone()).collect();
    // Only those that fit filters that are about editions
    let digital = !query.selected(Filter::Format).is_empty();
    let rows: Vec<(String, String)> = sql(
        "SELECT jsonb_build_array(work_id, id) FROM instances JOIN entities USING (id)
        WHERE work_id = ANY ($1) AND (state = 'published' OR $2 AND state = 'draft') AND (digital OR NOT $3) ORDER BY instances.id",
    )
    .bind(works)
    .bind(user.librarian)
    .bind(digital)
    .values(&mut conn)
    .await?;
    let mut instances: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (work, instance) in rows {
        instances.entry(work).or_default().push(instance);
    }
    let origin = state.origin();
    let hits = page.hits.iter().map(|hit| {
        let mut value = json!(hit);
        if let Some(value) = value.as_object_mut() {
            value.insert(
                "address".to_owned(),
                json!(format!("{origin}/id/{}", hit.work_id)),
            );
            value.insert(
                "instances".to_owned(),
                json!(instances.get(&hit.work_id).cloned().unwrap_or_default()),
            );
        }
        value
    });
    let hits: Vec<Value> = hits.collect();
    Ok(show(
        &json!({ "works": hits, "total": page.total, "next": page.next, "facets": page.facets }),
    ))
}

async fn asset(
    State(state): State<AppState>,
    user: User,
    method: Method,
    Path(id): Path<String>,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    Ok(super::signed(
        &assets::link(&state, &mut conn, &id, &method, user.librarian).await?,
    ))
}

async fn list_devices(
    State(state): State<AppState>,
    user: User,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    let devices = devices::list(&mut conn, user.id, &state.config).await?;
    Ok(show(
        &json!({ "devices": devices, "pairing": state.config.reader_pairing }),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pair {
    name: String,
}

async fn pair(
    State(state): State<AppState>,
    user: User,
    jar: CookieJar,
    Conn(mut conn): Conn,
    Json(new): Json<Pair>,
) -> Result<Response, AppError> {
    let cookie = jar
        .get("pairing")
        .map_or_default(|cookie| cookie.value().to_owned());
    let grant = devices::pairing(&cookie, user.id, &state.config)
        .filter(|_| state.config.reader_pairing)
        .ok_or_else(|| AppError::Conflict("Sign in again at /devices/pair first.".to_owned()))?;
    let credentials = devices::create(&mut conn, &user, grant, &new.name).await?;
    let mut response = made(StatusCode::CREATED, "/api/v1/devices", &credentials)?;
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response.extensions_mut().insert(ShownOnce);
    Ok(response)
}

async fn revoke(
    State(state): State<AppState>,
    user: User,
    Path(id): Path<Uuid>,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    let token = devices::revoke(&mut conn, &user, id, &state.config).await?;
    drop(conn);
    if let Some(token) = token {
        state.oidc.revoke(&token).await;
    }
    Ok(StatusCode::NO_CONTENT.into_response())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Identifier {
    scheme: String,
    value: String,
}

#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
#[derive(Default)]
struct LookUp {
    identifier: Option<Identifier>,
    title: String,
    creator: String,
    language: String,
    providers: Option<Vec<String>>,
}

async fn look_up(
    user: User,
    Conn(mut conn): Conn,
    Json(new): Json<LookUp>,
) -> Result<Response, AppError> {
    let query = match &new.identifier {
        Some(identifier) => sources::Query::new(&identifier.scheme, &identifier.value)
            .map_err(|message| AppError::field("identifier", message))?,
        None => sources::Query::title(&new.title, &new.creator, &new.language)
            .ok_or_else(|| AppError::field("title", "Send an identifier or a title."))?,
    };
    let providers = new.providers.map(|names| {
        let known = names.iter().map(|name| {
            Provider::parse(name).filter(|provider| Provider::METADATA.contains(provider))
        });
        known
            .collect::<Option<Vec<_>>>()
            .filter(|known| !known.is_empty())
    });
    let providers = match providers {
        Some(None) => {
            return Err(AppError::field(
                "providers",
                "Choose from openlibrary, lc and wikidata.",
            ));
        }
        Some(known) => known,
        None => None,
    };
    let id = conn
        .transaction(async |conn| lookup::start(conn, user.id, &query, providers.as_deref()).await)
        .await?;
    made(
        StatusCode::ACCEPTED,
        &format!("/api/v1/jobs/{id}"),
        &job_value(&mut conn, id).await?,
    )
}

/// A job as the API shows it. What was sent to it isn't there.
async fn job_value(conn: &mut AsyncPgConnection, id: Uuid) -> Result<Value, AppError> {
    let status = jobs::status(conn, id).await?;
    let mut value = json!({
        "id": status.id, "kind": status.kind, "state": status.state, "attempts": status.attempts, "reason": status.reason,
        "result": status.result, "correlationId": status.correlation_id,
        "createdAt": crate::dates::text(&status.created_at),
        "nextAttemptAt": (status.state == "retry_wait").then(|| crate::dates::text(&status.due_at)),
        "canRetry": matches!(status.state.as_str(), "failed" | "partial" | "retry_wait"),
    });
    if status.kind == "lookup"
        && let Some(value) = value.as_object_mut()
    {
        let found = lookup::load(conn, id).await?;
        let answered = found
            .sources
            .iter()
            .any(|source| matches!(source.state.as_str(), "matched" | "no_match"));
        if status.state == "retry_wait" && answered {
            value.insert("state".to_owned(), json!("partial"));
        }
        let sources: Vec<Value> = found
            .sources
            .iter()
            .map(|source| {
                let proposals: Vec<Uuid> = found.proposals.iter().filter(|one| one.provider == source.provider).map(|one| one.id).collect();
                json!({ "provider": source.provider, "state": source.state, "reason": source.reason, "proposalId": proposals.first(), "proposalIds": proposals })
            })
            .collect();
        value.insert("kind".to_owned(), json!("metadata_lookup"));
        value.insert("sources".to_owned(), json!(sources));
        value.insert("proposals".to_owned(), json!(found.proposals));
        value.insert("canSaveManually".to_owned(), json!(true));
    }
    Ok(value)
}

async fn job(Path(id): Path<Uuid>, Conn(mut conn): Conn) -> Result<Response, AppError> {
    Ok(show(&job_value(&mut conn, id).await?))
}

async fn retry(Path(id): Path<Uuid>, Conn(mut conn): Conn) -> Result<Response, AppError> {
    jobs::retry(&mut conn, id).await?;
    made(
        StatusCode::ACCEPTED,
        &format!("/api/v1/jobs/{id}"),
        &job_value(&mut conn, id).await?,
    )
}

/// A new work, either as fields or as statements
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct NewWork {
    /// Whether members may see it at once
    #[serde(default)]
    publish: bool,
    description: Option<Record>,
    /// Whether the edition that `description` is about is digital
    #[serde(default)]
    digital: bool,
    /// The proposal of a lookup that the description is based on
    proposal: Option<Uuid>,
    graph: Option<Graph>,
    #[serde(default)]
    copies: Vec<NewCopy>,
    #[serde(default)]
    explanation: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Graph {
    create: BTreeMap<String, New>,
    add: String,
}

async fn create_work(
    State(state): State<AppState>,
    user: User,
    Extension(key): Extension<RequestKey>,
    Conn(mut conn): Conn,
    Json(new): Json<NewWork>,
) -> Result<Response, AppError> {
    let (state, user) = (&state, &user);
    let result = conn.transaction(async |conn| {
        let (work, instances, revision) = match (new.description, new.graph) {
            (Some(record), None) => {
                // The same checks as in the form
                let (record, errors) = edit::read(|field| Some(record.get(field)), Record::default());
                if !errors.is_empty() {
                    let fields = errors.into_iter().map(|error| crate::error::FieldError::new(format!("description.{}", error.path), error.message));
                    return Err(AppError::Invalid { message: "The description has mistakes.".to_owned(), fields: fields.collect() });
                }
                let save = Save {
                    record,
                    target: Target::NewWork,
                    digital: new.digital,
                    publish: new.publish,
                    expected: BTreeMap::new(),
                    proposal: new.proposal,
                    copy: None,
                    locks: None,
                    explanation: new.explanation,
                };
                let saved = edit::save(conn, &state.config, user.id, save).await?;
                let instance = saved.instance.map(|id| ("edition".to_owned(), id));
                (saved.work, instance.into_iter().collect::<BTreeMap<_, _>>(), saved.revision)
            }
            (None, Some(graph)) => {
                let mut create = graph.create;
                for new_one in create.values_mut() {
                    new_one.publish = new.publish;
                }
                let works: Vec<String> = create.iter().filter(|(_, one)| one.kind == crate::graph::Kind::Work).map(|(name, _)| name.clone()).collect();
                let [name] = works.as_slice() else {
                    return Err(AppError::field("graph.create", "Create exactly one work."));
                };
                let request = changeset::Request { create, add: graph.add, explanation: new.explanation, ..changeset::Request::default() };
                let mut applied = changeset::apply(conn, &state.config.public_url, Author::staff(user.id), &request).await?;
                let work = applied.created.remove(name).ok_or_else(|| anyhow::anyhow!("no work was created"))?;
                let instances = applied.created.into_iter().filter(|(_, id)| id.starts_with('i'));
                (work, instances.collect(), applied.revision)
            }
            _ => return Err(AppError::field("description", "Send either a description or a graph.")),
        };
        let mut added = Vec::new();
        for (index, copy) in new.copies.iter().enumerate() {
            let name = copy.instance.trim_start_matches("urn:new:");
            let instance = match instances.get(name) {
                Some(id) => id,
                None if name.is_empty() && instances.len() == 1 => instances.values().next().unwrap_or(&copy.instance),
                None => return Err(AppError::field(format!("copies[{index}].instance"), "Name one of the new editions.")),
            };
            // Each has its own movement.
            let key = RequestKey(if key.0.is_empty() { String::new() } else { format!("{}:{index}", key.0) });
            added.push(copies::add(&mut desk(state, conn, user, &key), &NewCopy { instance: instance.clone(), ..copy.clone() }).await?);
        }
        // Publishing starts looking for a file.
        let job: Option<Uuid> = sql("SELECT id FROM jobs WHERE dedupe_key = $1 AND state IN ('queued', 'running', 'retry_wait')")
            .bind(format!("acquire:{work}"))
            .value(conn)
            .await?;
        let current = crate::graph::get(conn, &work).await?.revision;
        Ok((work, instances, revision.unwrap_or(current).max(current), added, job))
    });
    let (work, instances, revision, added, job) = result.await?;
    let address = format!("{}/id/{work}", state.origin());
    let body = json!({
        "id": work, "address": address, "revision": revision, "instances": instances, "copies": added, "job": job,
    });
    tagged(made(StatusCode::CREATED, &address, &body)?, revision)
}

async fn change(
    State(state): State<AppState>,
    user: User,
    Conn(mut conn): Conn,
    Json(request): Json<changeset::Request>,
) -> Result<Response, AppError> {
    let applied = changeset::apply(
        &mut conn,
        &state.config.public_url,
        Author::staff(user.id),
        &request,
    )
    .await?;
    let mut response = show(&applied);
    if request.validate_only {
        response.extensions_mut().insert(crate::guard::NothingDone);
    }
    Ok(response)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Question {
    query: String,
}

async fn ask(
    headers: HeaderMap,
    Conn(conn): Conn,
    Json(question): Json<Question>,
) -> Result<Response, AppError> {
    let answer = query::run(conn, query::parse(&question.query)?).await?;
    let (media_type, content, truncated) = match &answer {
        Answer::Graph { triples, truncated } => {
            let format = Format::ALL
                .into_iter()
                .find(|format| accepts(&headers, format.media_type()))
                .ok_or(AppError::NotAcceptable)?;
            let content = io::serialize(&query::quads(triples), format)
                .map_err(|error| AppError::Validation(error.to_string()))?;
            (format.media_type(), content, *truncated)
        }
        Answer::Boolean(_) | Answer::Table { .. } => {
            let formats = [
                (QueryResultsFormat::Json, "application/sparql-results+json"),
                (QueryResultsFormat::Json, "application/json"),
                (QueryResultsFormat::Xml, "application/sparql-results+xml"),
                (QueryResultsFormat::Csv, "text/csv"),
                (QueryResultsFormat::Tsv, "text/tab-separated-values"),
            ];
            let (format, media_type) = formats
                .into_iter()
                .find(|(_, media_type)| accepts(&headers, media_type))
                .ok_or(AppError::NotAcceptable)?;
            (
                media_type,
                answer.write(format)?,
                matches!(
                    answer,
                    Answer::Table {
                        truncated: true,
                        ..
                    }
                ),
            )
        }
    };
    let mut response = (
        [
            (header::CONTENT_TYPE, media_type),
            (header::CACHE_CONTROL, "private, no-store"),
        ],
        content,
    )
        .into_response();
    response.headers_mut().insert(
        "result-truncated",
        HeaderValue::from_static(if truncated { "true" } else { "false" }),
    );
    Ok(response)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FromUpload {
    upload: Uuid,
}

/// Shows what is in a file that was sent and checked.
async fn stage(Conn(mut conn): Conn, Json(new): Json<FromUpload>) -> Result<Response, AppError> {
    let upload = uploads::get(&mut conn, new.upload)
        .await
        .map_err(|_error| AppError::field("upload", "There is no such upload."))?;
    if matches!(
        upload.purpose,
        uploads::Purpose::Book | uploads::Purpose::Cover
    ) {
        return Err(AppError::field(
            "upload",
            "This upload is for a book or cover, not a list or description.",
        ));
    }
    match (upload.state.as_str(), upload.result.parse::<Uuid>()) {
        ("accepted", Ok(id)) => made(
            StatusCode::CREATED,
            &format!("/api/v1/imports/{id}"),
            &import::staged(&mut conn, id).await?,
        ),
        ("rejected", _) => Err(AppError::field("upload", upload.reason)),
        _ => Err(AppError::Conflict(
            "The file hasn’t been checked yet.".to_owned(),
        )),
    }
}

async fn staged(Path(id): Path<Uuid>, Conn(mut conn): Conn) -> Result<Response, AppError> {
    Ok(show(&import::staged(&mut conn, id).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Confirm {
    digest: String,
    /// What to do with each work, by its address in the file
    #[serde(default)]
    choices: BTreeMap<String, String>,
}

async fn confirm(
    user: User,
    Path(id): Path<Uuid>,
    Conn(mut conn): Conn,
    Json(new): Json<Confirm>,
) -> Result<Response, AppError> {
    let job = conn
        .transaction(async |conn| {
            import::confirm(conn, id, &new.digest, user.id, &new.choices).await
        })
        .await?;
    made(
        StatusCode::ACCEPTED,
        &format!("/api/v1/jobs/{job}"),
        &job_value(&mut conn, job).await?,
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewExport {
    kind: String,
}

async fn export(
    State(state): State<AppState>,
    user: User,
    Conn(mut conn): Conn,
    Json(new): Json<NewExport>,
) -> Result<Response, AppError> {
    let export = conn
        .transaction(async |conn| exports::request(&state, conn, user.id, &new.kind).await)
        .await?;
    made(
        StatusCode::ACCEPTED,
        &format!("/api/v1/exports/{}", export.id),
        &export,
    )
}

async fn exported(
    user: User,
    Path(id): Path<Uuid>,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    Ok(show(&exports::get(&mut conn, id, user.id).await?))
}

async fn export_content(
    State(state): State<AppState>,
    user: User,
    method: Method,
    Path(id): Path<Uuid>,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    Ok(super::signed(
        &exports::link(&state, &mut conn, id, user.id, &method).await?,
    ))
}

async fn all_locations(Conn(mut conn): Conn) -> Result<Response, AppError> {
    Ok(show(
        &json!({ "locations": locations::tree(&mut conn).await? }),
    ))
}

async fn location(Path(id): Path<String>, Conn(mut conn): Conn) -> Result<Response, AppError> {
    let location = locations::get(&mut conn, &id).await?;
    tagged(show(&location), location.version)
}

async fn add_location(
    State(state): State<AppState>,
    user: User,
    Conn(mut conn): Conn,
    Json(values): Json<Values>,
) -> Result<Response, AppError> {
    let result = conn.transaction(async |conn| {
        locations::create(
            conn,
            &state.config.public_url,
            Author::staff(user.id),
            values,
        )
        .await
    });
    let location: Location = result.await?;
    tagged(
        made(
            StatusCode::CREATED,
            &format!("/api/v1/locations/{}", location.id),
            &location,
        )?,
        location.version,
    )
}

async fn change_location(
    State(state): State<AppState>,
    user: User,
    Path(id): Path<String>,
    headers: HeaderMap,
    Conn(mut conn): Conn,
    Json(values): Json<Values>,
) -> Result<Response, AppError> {
    let version = expected(&headers)?;
    let result = conn.transaction(async |conn| {
        locations::update(
            conn,
            &state.config.public_url,
            Author::staff(user.id),
            &id,
            version,
            values,
        )
        .await
    });
    let location = result.await?;
    tagged(show(&location), location.version)
}

async fn copy(Path(id): Path<String>, Conn(mut conn): Conn) -> Result<Response, AppError> {
    let copy = copies::get(&mut conn, &id).await?;
    tagged(show(&copy), copy.version)
}

async fn add_copy(
    State(state): State<AppState>,
    user: User,
    Extension(key): Extension<RequestKey>,
    Conn(mut conn): Conn,
    Json(new): Json<NewCopy>,
) -> Result<Response, AppError> {
    let copy = conn
        .transaction(async |conn| copies::add(&mut desk(&state, conn, &user, &key), &new).await)
        .await?;
    tagged(
        made(
            StatusCode::CREATED,
            &format!("/api/v1/copies/{}", copy.id),
            &copy,
        )?,
        copy.version,
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Versioned {
    id: String,
    version: i32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Moves {
    /// The location's code or ID
    destination: String,
    copies: Vec<Versioned>,
    #[serde(default)]
    reason: String,
}

fn pairs(copies: Vec<Versioned>) -> Vec<(String, i32)> {
    copies
        .into_iter()
        .map(|copy| (copy.id, copy.version))
        .collect()
}

/// Row by row: a copy that someone else has changed doesn't stop the others.
async fn move_copies(
    State(state): State<AppState>,
    user: User,
    Extension(key): Extension<RequestKey>,
    Conn(mut conn): Conn,
    Json(new): Json<Moves>,
) -> Result<Response, AppError> {
    if !(1..=1000).contains(&new.copies.len()) {
        return Err(AppError::field("copies", "Send 1 to 1,000 copies."));
    }
    let results = copies::move_all(
        &mut desk(&state, &mut conn, &user, &key),
        &new.destination,
        &pairs(new.copies),
        &new.reason,
    )
    .await?;
    Ok(show(&json!({ "results": results })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OpenStocktake {
    location: String,
}

async fn open_stocktake(
    State(state): State<AppState>,
    user: User,
    Extension(key): Extension<RequestKey>,
    Conn(mut conn): Conn,
    Json(new): Json<OpenStocktake>,
) -> Result<Response, AppError> {
    let opened = conn
        .transaction(async |conn| {
            stocktake::open(&mut desk(&state, conn, &user, &key), &new.location).await
        })
        .await?;
    made(
        StatusCode::CREATED,
        &format!("/api/v1/stocktakes/{}", opened.id),
        &opened,
    )
}

async fn stocktake(Path(id): Path<Uuid>, Conn(mut conn): Conn) -> Result<Response, AppError> {
    let stocktake = stocktake::get(&mut conn, id).await?;
    let report = stocktake::compare(&mut conn, id).await?;
    Ok(show(
        &json!({ "stocktake": stocktake, "rows": report.rows }),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Scan {
    barcode: String,
    /// The ID of the shelf that the book is on
    #[serde(default)]
    shelf: String,
}

async fn scan(
    State(state): State<AppState>,
    user: User,
    Extension(key): Extension<RequestKey>,
    Path(id): Path<Uuid>,
    Conn(mut conn): Conn,
    Json(new): Json<Scan>,
) -> Result<Response, AppError> {
    let scanned = conn.transaction(async |conn| {
        stocktake::scan(
            &mut desk(&state, conn, &user, &key),
            id,
            &new.barcode,
            &new.shelf,
        )
        .await
    });
    Ok(show(&scanned.await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Close {
    /// The copies to correct, with the versions in the report
    #[serde(default)]
    corrections: Vec<Versioned>,
}

async fn close_stocktake(
    State(state): State<AppState>,
    user: User,
    Extension(key): Extension<RequestKey>,
    Path(id): Path<Uuid>,
    Conn(mut conn): Conn,
    Json(new): Json<Close>,
) -> Result<Response, AppError> {
    let corrections = pairs(new.corrections);
    let closed = conn
        .transaction(async |conn| {
            stocktake::close(&mut desk(&state, conn, &user, &key), id, &corrections).await
        })
        .await?;
    let report = stocktake::compare(&mut conn, id).await?;
    Ok(show(&json!({ "stocktake": closed, "rows": report.rows })))
}

fn upload_value(upload: &Upload) -> Value {
    let mut value = json!(upload);
    if let Some(value) = value.as_object_mut() {
        value.insert("warnings".to_owned(), json!(upload.warnings()));
    }
    value
}

async fn upload(
    State(state): State<AppState>,
    user: User,
    Conn(mut conn): Conn,
    Json(new): Json<NewUpload>,
) -> Result<Response, AppError> {
    if new.size.is_none() {
        return Err(AppError::field("size", "Say how many bytes the file has."));
    }
    let (upload, form) = conn
        .transaction(async |conn| uploads::request(&state, conn, user.id, &new, false).await)
        .await?;
    let mut value = upload_value(&upload);
    if let Some(value) = value.as_object_mut() {
        value.insert("form".to_owned(), json!({ "action": form.action, "fields": form.fields.into_iter().collect::<BTreeMap<_, _>>() }));
    }
    let mut response = made(
        StatusCode::CREATED,
        &format!("/api/v1/uploads/{}", upload.id),
        &value,
    )?;
    // The form lets anyone send a file, so it isn't kept with the key.
    response.extensions_mut().insert(ShownOnce);
    Ok(response)
}

async fn uploaded(Path(id): Path<Uuid>, Conn(mut conn): Conn) -> Result<Response, AppError> {
    Ok(show(&upload_value(&uploads::get(&mut conn, id).await?)))
}

async fn complete(Path(id): Path<Uuid>, Conn(mut conn): Conn) -> Result<Response, AppError> {
    uploads::sent(&mut conn, id).await?;
    let job: Option<Uuid> =
        sql("SELECT id FROM jobs WHERE dedupe_key = $1 ORDER BY created_at, id LIMIT 1")
            .bind(format!("intake:{id}"))
            .value(&mut conn)
            .await?;
    let job = job.ok_or_else(|| {
        AppError::Conflict("This upload has expired, or was checked long ago.".to_owned())
    })?;
    made(
        StatusCode::ACCEPTED,
        &format!("/api/v1/jobs/{job}"),
        &job_value(&mut conn, job).await?,
    )
}

#[derive(Deserialize)]
#[serde(
    tag = "scope",
    rename_all = "lowercase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
enum Suppress {
    /// No files from anywhere for a work
    Work { work: String, reason: String },
    /// One edition of a source, for every work
    Edition {
        provider: String,
        source_edition: String,
        reason: String,
    },
}

async fn suppress(
    user: User,
    Conn(mut conn): Conn,
    Json(new): Json<Suppress>,
) -> Result<Response, AppError> {
    let found = conn
        .transaction(async |conn| match &new {
            Suppress::Work { work, reason } => {
                acquire::suppress(conn, work, user.id, reason).await?;
                acquire::suppression(conn, work, ("", "")).await
            }
            Suppress::Edition {
                provider,
                source_edition,
                reason,
            } => {
                acquire::suppress_edition(conn, provider, source_edition, user.id, reason).await?;
                acquire::suppression(conn, "", (provider, source_edition)).await
            }
        })
        .await?;
    let mut response = show(&found);
    *response.status_mut() = StatusCode::CREATED;
    tagged(response, found.version)
}

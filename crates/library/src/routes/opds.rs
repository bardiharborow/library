//! The catalog for reading apps, <https://specs.opds.io/opds-2.0.html>. Only digital editions are in
//! it, and only those with a file that the reader may download.

use axum::{
    Extension, Router,
    body::Body,
    extract::{RawQuery, Request, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    middleware::{Next, from_fn_with_state},
    response::{IntoResponse, Response},
    routing::get,
};
use diesel_async::AsyncPgConnection;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::home::{Names, entries};
use crate::{
    AppError, AppState,
    auth::{self, User},
    catalogue::{
        collections, language,
        search::{self, Filter, Query, Sort},
        view::{self, Named},
    },
    dates,
    db::Conn,
    error::Problem,
    extract::Path,
    files::assets,
    sql::sql,
};

const FEED: &str = "application/opds+json";
const PUBLICATION: &str = "application/opds-publication+json";
const AUTHENTICATION: &str = "application/opds-authentication+json";
const PAGE: i64 = 30;
const MOST: i64 = 100;
/// What differs between readers
const VARY: &str = "Authorization, Cookie, Accept";

pub fn router(state: &AppState) -> Router<AppState> {
    let protected = Router::new()
        .route("/opds", get(root))
        .route("/opds/", get(root))
        .route("/opds/recent", get(recent))
        .route("/opds/all", get(all))
        .route("/opds/authors", get(authors))
        .route("/opds/authors/{id}", get(by_author))
        .route("/opds/subjects", get(subjects))
        .route("/opds/subjects/{id}", get(by_subject))
        .route("/opds/collections", get(all_collections))
        .route("/opds/collections/{id}", get(by_collection))
        .route("/opds/languages", get(languages))
        .route("/opds/languages/{id}", get(by_language))
        .route("/opds/search", get(find))
        .route("/opds/publications/{id}", get(publication))
        .route("/opds/covers/{id}", get(cover))
        .route("/opds/files/{id}", get(file))
        .route_layer(from_fn_with_state(state.clone(), super::while_open))
        .route_layer(from_fn_with_state(state.clone(), auth::require_reader))
        .route_layer(from_fn_with_state(state.clone(), finish));
    Router::new()
        .route("/opds/auth", get(authentication))
        .merge(protected)
}

/// Adds what every answer needs, and says how to sign in. Reading apps never get a page for that.
async fn finish(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let known = request.headers().get(header::IF_NONE_MATCH).cloned();
    let is_get = request.method() == Method::GET;
    let mut response = next.run(request).await;
    if response.status() == StatusCode::UNAUTHORIZED {
        response.extensions_mut().remove::<Problem>();
        let mut headers = HeaderMap::new();
        headers.append(
            header::WWW_AUTHENTICATE,
            HeaderValue::from_static("Bearer realm=\"Library\", scope=\"opds.read\""),
        );
        let mut body = json!({ "type": "about:blank", "title": "Unauthorized", "status": 401, "code": "unauthenticated" });
        let mut media_type = "application/problem+json";
        if state.config.reader_pairing {
            headers.append(
                header::WWW_AUTHENTICATE,
                HeaderValue::from_static("Basic realm=\"Library reader\", charset=\"UTF-8\""),
            );
            let link = format!(
                "<{}/opds/auth>; rel=\"http://opds-spec.org/auth/document\"; type=\"{AUTHENTICATION}\"",
                state.origin()
            );
            if let Ok(link) = HeaderValue::from_str(&link) {
                headers.append(header::LINK, link);
            }
            (body, media_type) = (document(&state), AUTHENTICATION);
        }
        let body = if is_get {
            body.to_string()
        } else {
            String::new()
        };
        response = (
            StatusCode::UNAUTHORIZED,
            headers,
            [(header::CONTENT_TYPE, media_type)],
            body,
        )
            .into_response();
    }
    let headers = response.headers_mut();
    if !headers.contains_key(header::CACHE_CONTROL) {
        headers.insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("private, no-cache"),
        );
    }
    if !headers.contains_key(header::VARY) {
        headers.insert(header::VARY, HeaderValue::from_static(VARY));
    }
    if response.status() == StatusCode::OK
        && let Some(known) = known
        && response.headers().get(header::ETAG) == Some(&known)
    {
        *response.status_mut() = StatusCode::NOT_MODIFIED;
        response.headers_mut().remove(header::CONTENT_LENGTH);
        *response.body_mut() = Body::empty();
    }
    response
}

/// How to sign in, for apps that don't know. Nothing in it is secret.
fn document(state: &AppState) -> Value {
    json!({
        "id": format!("{}/opds/auth", state.origin()),
        "title": "Library sign-in",
        "description": "Sign in on the library website and pair this reader. Use the generated device credentials.",
        "authentication": [{
            "type": "http://opds-spec.org/auth/basic",
            "labels": { "login": "Device username", "password": "Device password" }
        }]
    })
}

async fn authentication(State(state): State<AppState>) -> Result<Response, AppError> {
    if !state.config.reader_pairing {
        return Err(AppError::NotFound);
    }
    Ok((
        [(header::CONTENT_TYPE, AUTHENTICATION)],
        document(&state).to_string(),
    )
        .into_response())
}

/// Something in the feed's own format, with a tag that changes when it does
fn answer(media_type: &'static str, value: &Value) -> Response {
    let body = value.to_string();
    let tag = format!(
        "\"{}\"",
        crate::s3::hex(Sha256::digest(&body).get(..16).unwrap_or_default())
    );
    (
        [
            (header::CONTENT_TYPE, media_type),
            (header::ETAG, tag.as_str()),
        ],
        body,
    )
        .into_response()
}

fn link(rel: &str, href: &str) -> Value {
    json!({ "rel": rel, "href": href, "type": FEED })
}

/// What every feed starts with
fn feed(origin: &str, title: &str, path: &str) -> Map<String, Value> {
    let search = json!({ "rel": "search", "href": format!("{origin}/opds/search{{?query,title,author}}"), "templated": true, "type": FEED });
    let mut feed = Map::new();
    feed.insert("metadata".to_owned(), json!({ "title": title }));
    feed.insert(
        "links".to_owned(),
        json!([
            link("self", &format!("{origin}{path}")),
            link("start", &format!("{origin}/opds/")),
            search
        ]),
    );
    feed
}

fn push(feed: &mut Map<String, Value>, name: &str, value: Value) {
    if let Some(list) = feed.entry(name).or_insert_with(|| json!([])).as_array_mut() {
        list.push(value);
    }
}

async fn root(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    let origin = state.origin();
    let mut feed = feed(&origin, &state.config.library_name, "/opds/");
    let lists = collections::list(&mut conn, user.librarian).await?;
    for (title, path) in [
        ("Recently added", "recent"),
        ("All digital books", "all"),
        ("Authors", "authors"),
        ("Subjects", "subjects"),
        ("Collections", "collections"),
        ("Languages", "languages"),
    ] {
        if path != "collections" || lists.iter().any(|list| list.works > 0) {
            push(
                &mut feed,
                "navigation",
                json!({ "title": title, "href": format!("{origin}/opds/{path}"), "type": FEED, "rel": "subsection" }),
            );
        }
    }
    Ok(answer(FEED, &Value::Object(feed)))
}

/// A list, as its address has it
struct List<'a> {
    title: String,
    path: &'a str,
    /// What the path already says
    fixed: Option<(Filter, String)>,
    sort: Sort,
    raw: String,
}

fn page_size(raw: &str) -> i64 {
    let size = url::form_urlencoded::parse(raw.as_bytes())
        .find(|(key, _)| key == "limit")
        .and_then(|(_, value)| value.parse().ok());
    size.unwrap_or(PAGE).clamp(1, MOST)
}

#[expect(
    clippy::too_many_lines,
    reason = "builds one answer or query from top to bottom"
)]
async fn list(
    state: &AppState,
    conn: &mut AsyncPgConnection,
    user: &User,
    list: List<'_>,
) -> Result<Response, AppError> {
    let origin = state.origin();
    let size = page_size(&list.raw);
    let mut query = Query::parse(&list.raw);
    query.filters.retain(|(filter, _)| *filter != Filter::State);
    if query.sort.is_none() {
        query.sort = Some(list.sort);
    }
    // What the reader chose, without what the path says
    let chosen = query.clone();
    query.filters.extend(list.fixed.clone());
    let found = search::publications(conn, &query, user.librarian, size).await?;
    let address = |query: &Query, cursor: &str| {
        let query = Query {
            cursor: cursor.to_owned(),
            sort: query.sort.filter(|sort| *sort != list.sort),
            ..query.clone()
        };
        let mut text = query.write();
        if size != PAGE {
            let and = if text.is_empty() { "" } else { "&" };
            text.extend([and, "limit=", &size.to_string()]);
        }
        format!(
            "{origin}{}{}{text}",
            list.path,
            if text.is_empty() { "" } else { "?" }
        )
    };

    let mut feed = feed(&origin, &list.title, list.path);
    let mut metadata =
        json!({ "title": list.title, "numberOfItems": found.total, "itemsPerPage": size });
    if chosen.cursor.is_empty()
        && let Some(metadata) = metadata.as_object_mut()
    {
        metadata.insert("currentPage".to_owned(), json!(1));
    }
    feed.insert("metadata".to_owned(), metadata);
    if let Some(own) = feed.get_mut("links").and_then(|links| links.get_mut(0)) {
        *own = link("self", &address(&chosen, &chosen.cursor));
    }
    if found.found.is_empty() {
        push(
            &mut feed,
            "navigation",
            json!({ "title": "Back to the start", "href": format!("{origin}/opds/"), "type": FEED, "rel": "start" }),
        );
        return Ok(answer(FEED, &Value::Object(feed)));
    }
    if found.total > size {
        push(&mut feed, "links", link("first", &address(&chosen, "")));
        for (rel, cursor) in [
            ("previous", &found.previous),
            ("next", &found.next),
            ("last", &found.last),
        ] {
            if let Some(cursor) = cursor {
                push(&mut feed, "links", link(rel, &address(&chosen, cursor)));
            }
        }
    }
    for publication in describe(state, conn, &found.found).await? {
        push(&mut feed, "publications", publication);
    }

    let mut orders = vec![(Sort::Title, "Title"), (Sort::Acquired, "Recently added")];
    if chosen.has_text() {
        orders.insert(0, (Sort::Relevance, "Best match"));
    }
    let orders = orders.into_iter().map(|(sort, title)| {
        let mut link =
            json!({ "title": title, "href": address(&chosen.with_sort(sort), ""), "type": FEED });
        if Some(sort) == query.sort
            && let Some(link) = link.as_object_mut()
        {
            link.insert("rel".to_owned(), json!("self"));
        }
        link
    });
    push(
        &mut feed,
        "facets",
        json!({ "metadata": { "title": "Order" }, "links": orders.collect::<Vec<_>>() }),
    );
    for (filter, title) in [(Filter::Format, "Format"), (Filter::Language, "Language")] {
        let fixed = list
            .fixed
            .as_ref()
            .is_some_and(|(fixed, _)| *fixed == filter);
        let selected = chosen.selected(filter);
        let links: Vec<Value> = found
            .facets
            .iter()
            .filter(|(known, ..)| *known == filter && !fixed)
            .take(20)
            .map(|(_, value, count)| {
                let mut link = json!({
                    "title": search::value_label(filter, value, value), "href": address(&chosen.toggle(filter, value), ""),
                    "type": FEED, "properties": { "numberOfItems": count }
                });
                if selected.contains(value)
                    && let Some(link) = link.as_object_mut()
                {
                    link.insert("rel".to_owned(), json!("self"));
                }
                link
            })
            .collect();
        // One choice isn't one.
        if links.len() > 1 || !selected.is_empty() && !links.is_empty() {
            push(
                &mut feed,
                "facets",
                json!({ "metadata": { "title": title }, "links": links }),
            );
        }
    }
    Ok(answer(FEED, &Value::Object(feed)))
}

/// The role's name in <https://readium.org/webpub-manifest/schema/metadata.schema.json>
fn role(code: &str) -> &'static str {
    match code {
        "aut" => "author",
        "trl" => "translator",
        "edt" => "editor",
        "ill" => "illustrator",
        "art" => "artist",
        "nrt" => "narrator",
        _ => "contributor",
    }
}

async fn describe(
    state: &AppState,
    conn: &mut AsyncPgConnection,
    found: &[search::Publication],
) -> Result<Vec<Value>, AppError> {
    let editions: Vec<(String, Option<String>)> = found
        .iter()
        .map(|one| (one.work_id.clone(), Some(one.instance_id.clone())))
        .collect();
    let shown = view::publications(conn, &state.config.public_url, &editions).await?;
    let described = found.iter().zip(&shown);
    Ok(described
        .map(|(one, shown)| book(state, one, shown))
        .collect())
}

#[expect(
    clippy::too_many_lines,
    reason = "builds one answer or query from top to bottom"
)]
/// One book in a feed, or on its own
fn book(state: &AppState, one: &search::Publication, shown: &view::Publication) -> Value {
    let origin = state.origin();
    let id = &one.instance_id;
    let record = &shown.record;
    let named = |kind: &str, id: &str, name: &str| {
        let mut value = json!({ "name": name });
        if !id.is_empty()
            && let Some(value) = value.as_object_mut()
        {
            value.insert("identifier".to_owned(), json!(format!("{origin}/id/{id}")));
            if !kind.is_empty() {
                value.insert(
                    "links".to_owned(),
                    json!([{ "href": format!("{origin}/opds/{kind}/{id}"), "type": FEED }]),
                );
            }
        }
        value
    };

    let mut metadata = Map::new();
    let mut set = |name: &str, value: Value| {
        if value != json!("") && value != json!([]) {
            metadata.insert(name.to_owned(), value);
        }
    };
    let own = |own: &str, other: &str| {
        if own.is_empty() {
            other.to_owned()
        } else {
            own.to_owned()
        }
    };
    set("@type", json!("http://schema.org/Book"));
    set("identifier", json!(format!("{origin}/id/{id}")));
    set("title", json!(own(&record.edition_title, &record.title)));
    let subtitle = if record.edition_title.is_empty() {
        &record.subtitle
    } else {
        &record.edition_subtitle
    };
    set("subtitle", json!(subtitle));
    set("modified", json!(dates::utc(&one.modified)));
    set(
        "language",
        json!(
            record
                .languages
                .iter()
                .map(|code| language::to_tag(code))
                .collect::<Vec<_>>()
        ),
    );
    set("publisher", json!(record.publisher));
    // Only whole dates are exact.
    if record.published.len() == 10
        && record
            .published
            .bytes()
            .filter(|byte| *byte == b'-')
            .count()
            == 2
    {
        set("published", json!(record.published));
    }
    set("description", json!(record.summary));
    set(
        "subject",
        shown
            .subjects
            .iter()
            .map(|Named { id, name, .. }| named("subjects", id, name))
            .collect(),
    );
    for role_name in [
        "author",
        "translator",
        "editor",
        "illustrator",
        "artist",
        "narrator",
        "contributor",
    ] {
        let people = shown
            .people
            .iter()
            .filter(|person| role(&person.role_code) == role_name)
            .map(|person| {
                let mut value = named("authors", &person.id, &person.name);
                if role_name == "contributor"
                    && !person.role.is_empty()
                    && let Some(value) = value.as_object_mut()
                {
                    value.insert("role".to_owned(), json!(person.role));
                }
                value
            });
        set(role_name, people.collect());
    }
    let series = shown.series.iter().map(|(series, number)| {
        let mut value = named("", &series.id, &series.name);
        if let (Ok(number), Some(value)) = (number.parse::<u32>(), value.as_object_mut()) {
            value.insert("position".to_owned(), json!(number));
        }
        value
    });
    let series: Vec<Value> = series.collect();
    if !series.is_empty() {
        set("belongsTo", json!({ "series": series }));
    }

    let mut links = vec![
        json!({ "rel": "self", "href": format!("{origin}/opds/publications/{id}"), "type": PUBLICATION }),
    ];
    links.extend(shown.files.iter().map(|(file, media_type)| {
        json!({ "rel": "acquisition", "href": format!("{origin}/opds/files/{file}"), "type": media_type, "title": search::format_label(media_type) })
    }));
    let mut publication = json!({ "metadata": metadata, "links": links });
    if let (Some(cover), Some(publication)) = (&shown.cover, publication.as_object_mut()) {
        let image = json!([{ "href": format!("{origin}/opds/covers/{id}"), "type": "image/jpeg", "width": cover.width, "height": cover.height }]);
        publication.insert("images".to_owned(), image);
    }
    publication
}

async fn recent(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    RawQuery(raw): RawQuery,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    let title = "Recently added".to_owned();
    list(
        &state,
        &mut conn,
        &user,
        List {
            title,
            path: "/opds/recent",
            fixed: None,
            sort: Sort::Acquired,
            raw: raw.unwrap_or_default(),
        },
    )
    .await
}

async fn all(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    RawQuery(raw): RawQuery,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    let title = "All digital books".to_owned();
    list(
        &state,
        &mut conn,
        &user,
        List {
            title,
            path: "/opds/all",
            fixed: None,
            sort: Sort::Title,
            raw: raw.unwrap_or_default(),
        },
    )
    .await
}

async fn find(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    RawQuery(raw): RawQuery,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    let raw = raw.unwrap_or_default();
    let query = Query::parse(&raw);
    let words = [
        query.text.as_str(),
        query.title.as_str(),
        query.author.as_str(),
    ]
    .join(" ");
    let title = if words.trim().is_empty() {
        "Search".to_owned()
    } else {
        format!(
            "Search: {}",
            words.split_whitespace().collect::<Vec<_>>().join(" ")
        )
    };
    let sort = if query.has_text() {
        Sort::Relevance
    } else {
        Sort::Title
    };
    list(
        &state,
        &mut conn,
        &user,
        List {
            title,
            path: "/opds/search",
            fixed: None,
            sort,
            raw,
        },
    )
    .await
}

/// Books that have a name in common. Nobody learns the name without being allowed to see one of them.
async fn by_name(
    (state, user, conn): (&AppState, &User, &mut AsyncPgConnection),
    (kind, filter): (&str, Filter),
    id: String,
    raw: Option<String>,
) -> Result<Response, AppError> {
    let query = Query {
        filters: vec![(filter, id.clone())],
        ..Query::default()
    };
    if search::publications(conn, &query, user.librarian, 1)
        .await?
        .total
        == 0
    {
        return Err(AppError::NotFound);
    }
    let function = if filter == Filter::Creator {
        "agent_name"
    } else {
        "resource_name"
    };
    let name: Option<Option<String>> = sql(format!(
        "SELECT {function}(resource_id) FROM entities WHERE id = $1"
    ))
    .bind(&id)
    .value(conn)
    .await?;
    let path = format!("/opds/{kind}/{id}");
    let title = name.flatten().ok_or(AppError::NotFound)?;
    list(
        state,
        conn,
        user,
        List {
            title,
            path: &path,
            fixed: Some((filter, id)),
            sort: Sort::Title,
            raw: raw.unwrap_or_default(),
        },
    )
    .await
}

async fn by_author(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    Path(id): Path<String>,
    RawQuery(raw): RawQuery,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    by_name(
        (&state, &user, &mut conn),
        ("authors", Filter::Creator),
        id,
        raw,
    )
    .await
}

async fn by_subject(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    Path(id): Path<String>,
    RawQuery(raw): RawQuery,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    by_name(
        (&state, &user, &mut conn),
        ("subjects", Filter::Subject),
        id,
        raw,
    )
    .await
}

async fn by_collection(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    Path(id): Path<String>,
    RawQuery(raw): RawQuery,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    let title = collections::get(&mut conn, &id, user.librarian).await?.name;
    let (path, fixed) = (
        format!("/opds/collections/{id}"),
        Some((Filter::Collection, id)),
    );
    list(
        &state,
        &mut conn,
        &user,
        List {
            title,
            path: &path,
            fixed,
            sort: Sort::Title,
            raw: raw.unwrap_or_default(),
        },
    )
    .await
}

async fn by_language(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    Path(id): Path<String>,
    RawQuery(raw): RawQuery,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    if !language::is_code(&id) {
        return Err(AppError::NotFound);
    }
    let (title, path) = (
        search::value_label(Filter::Language, &id, &id),
        format!("/opds/languages/{id}"),
    );
    list(
        &state,
        &mut conn,
        &user,
        List {
            title,
            path: &path,
            fixed: Some((Filter::Language, id)),
            sort: Sort::Title,
            raw: raw.unwrap_or_default(),
        },
    )
    .await
}

/// A list of links to other lists: title, last part of the address, and number of books if it is known
fn navigation(
    state: &AppState,
    title: &str,
    path: &str,
    items: &[(String, String, Option<i64>)],
    next: Option<String>,
) -> Response {
    let origin = state.origin();
    let mut feed = feed(&origin, title, path);
    for (title, id, count) in items {
        let mut link = json!({ "title": title, "href": format!("{origin}{path}/{id}"), "type": FEED, "rel": "subsection" });
        if let (Some(count), Some(link)) = (count, link.as_object_mut()) {
            link.insert("properties".to_owned(), json!({ "numberOfItems": count }));
        }
        push(&mut feed, "navigation", link);
    }
    if items.is_empty() {
        push(
            &mut feed,
            "navigation",
            json!({ "title": "Back to the start", "href": format!("{origin}/opds/"), "type": FEED, "rel": "start" }),
        );
    }
    if let Some(next) = next {
        push(
            &mut feed,
            "links",
            link("first", &format!("{origin}{path}")),
        );
        push(
            &mut feed,
            "links",
            link("next", &format!("{origin}{path}?{next}")),
        );
    }
    answer(FEED, &Value::Object(feed))
}

async fn names(
    state: &AppState,
    conn: &mut AsyncPgConnection,
    user: &User,
    kind: (&str, &str, &str),
    raw: Option<String>,
) -> Result<Response, AppError> {
    let (title, path, column) = kind;
    let raw = raw.unwrap_or_default();
    let after = url::form_urlencoded::parse(raw.as_bytes())
        .find(|(key, _)| key == "after")
        .map_or_default(|(_, value)| value.into_owned());
    let names = Names {
        librarian: user.librarian,
        digital: true,
        after: after.rsplit_once('~').unwrap_or_default(),
        limit: MOST + 1,
        ..Names::default()
    };
    let mut found = entries(conn, column, names).await?;
    let more = i64::try_from(found.len()).is_ok_and(|count| count > MOST);
    if more {
        found.pop();
    }
    let next = found.last().filter(|_| more).map(|last| {
        url::form_urlencoded::Serializer::new(String::new())
            .append_pair("after", &format!("{}~{}", last.sort, last.id))
            .finish()
    });
    // These count works, and a feed lists editions.
    let items: Vec<_> = found
        .into_iter()
        .map(|entry| (entry.name, entry.id, None))
        .collect();
    Ok(navigation(state, title, path, &items, next))
}

async fn authors(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    RawQuery(raw): RawQuery,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    names(
        &state,
        &mut conn,
        &user,
        ("Authors", "/opds/authors", "agents"),
        raw,
    )
    .await
}

async fn subjects(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    RawQuery(raw): RawQuery,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    names(
        &state,
        &mut conn,
        &user,
        ("Subjects", "/opds/subjects", "subjects"),
        raw,
    )
    .await
}

async fn all_collections(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    let mut items = Vec::new();
    for list in collections::list(&mut conn, user.librarian).await? {
        let query = Query {
            filters: vec![(Filter::Collection, list.id.clone())],
            ..Query::default()
        };
        let total = search::publications(&mut conn, &query, user.librarian, 1)
            .await?
            .total;
        if total > 0 {
            items.push((list.name, list.id, Some(total)));
        }
    }
    Ok(navigation(
        &state,
        "Collections",
        "/opds/collections",
        &items,
        None,
    ))
}

async fn languages(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    let found = search::publications(&mut conn, &Query::default(), user.librarian, 1).await?;
    let items = found
        .facets
        .into_iter()
        .filter(|(filter, ..)| *filter == Filter::Language);
    let items: Vec<_> = items
        .map(|(filter, code, count)| (search::value_label(filter, &code, &code), code, Some(count)))
        .collect();
    Ok(navigation(
        &state,
        "Languages",
        "/opds/languages",
        &items,
        None,
    ))
}

async fn publication(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    Path(id): Path<String>,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    let one = search::publication(&mut conn, &id, user.librarian)
        .await?
        .ok_or(AppError::NotFound)?;
    let mut described = describe(&state, &mut conn, &[one]).await?;
    let publication = described.pop().ok_or(AppError::NotFound)?;
    Ok(answer(PUBLICATION, &publication))
}

async fn cover(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    method: Method,
    Path(id): Path<String>,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    let cover = sql(
        "SELECT id FROM visible_covers WHERE instance_id = $1 AND instance_id IN (SELECT instance_id FROM deliverable_assets)",
    );
    let cover: Option<uuid::Uuid> = cover.bind(&id).value(&mut conn).await?;
    let (url, seconds) = assets::cover_link(
        &state,
        &mut conn,
        cover.ok_or(AppError::NotFound)?,
        &method,
        user.librarian,
    )
    .await?;
    Ok(super::signed_cover(&url, seconds, "Authorization, Cookie"))
}

async fn file(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    method: Method,
    Path(id): Path<String>,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    Ok(super::signed(
        &assets::link(&state, &mut conn, &id, &method, user.librarian).await?,
    ))
}

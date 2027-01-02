//! Lets AI assistants look things up, <https://modelcontextprotocol.io>. Nothing can be changed.

use std::sync::Arc;

use axum::{
    Router,
    extract::Request,
    http::{HeaderValue, StatusCode, header, request::Parts},
    middleware::Next,
    response::Response,
    routing::post,
};
use rmcp::{
    Json, ServerHandler,
    handler::server::{tool::Extension, wrapper::Parameters},
    model::{Implementation, ServerCapabilities, ServerConfig},
    tool, tool_handler, tool_router,
    transport::streamable_http_server::{
        StreamableHttpServerConfig, StreamableHttpService, session::never::NeverSessionManager,
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{
    AppError, AppState,
    auth::User,
    catalogue::{
        Series,
        record::{CARRIERS, CONTENTS, label},
        search::{self, Query, Scope},
        view,
    },
    dates,
    db::{Connection, Deadline},
    extract::Complete,
};

/// Works in one answer
const PAGE: i64 = 24;

pub fn router(state: &AppState) -> Router<AppState> {
    let tools = Tools {
        state: state.clone(),
    };
    let config = StreamableHttpServerConfig::default()
        // Any instance of the app can answer any request.
        .with_legacy_session_mode(false)
        .with_json_response(true)
        // Protects servers that trust whoever can reach them. This one wants a token.
        .disable_allowed_hosts()
        // Refuses all browsers, because no website needs this.
        .enforce_origin_validation();
    let service = StreamableHttpService::new(
        move || Ok(tools.clone()),
        Arc::new(NeverSessionManager::default()),
        config,
    );
    Router::new().route(
        "/mcp",
        post(async move |Complete(request): Complete| service.handle(request).await),
    )
}

/// Tells apps that they need an access token.
pub async fn explain_sign_in(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    if response.status() == StatusCode::UNAUTHORIZED {
        let scheme = HeaderValue::from_static("Bearer realm=\"Library\", scope=\"mcp.read\"");
        response
            .headers_mut()
            .insert(header::WWW_AUTHENTICATE, scheme);
    }
    response
}

// The comments on tools and their fields are sent to assistants. Empty text is left out of answers.

#[derive(Deserialize, JsonSchema)]
struct Search {
    /// Words from the title, people, subjects, series or summary, or an identifier such as an ISBN.
    /// All words have to match. Leave it out to list the newest additions.
    #[serde(default)]
    query: String,
    /// The `next` of the previous answer, with the same query
    #[serde(default)]
    cursor: String,
}

#[derive(Deserialize, JsonSchema)]
struct WorkId {
    /// The work's `id` from another tool
    id: String,
}

#[derive(Serialize, JsonSchema)]
struct Results {
    /// How many works match in all
    total: i64,
    /// The cursor of the next ones, if there are more
    #[serde(skip_serializing_if = "Option::is_none")]
    next: Option<String>,
    works: Vec<Found>,
}

#[derive(Serialize, JsonSchema)]
struct Found {
    id: String,
    title: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    subtitle: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    creators: String,
    /// Such as `1813–2003 · 2 on the shelf · Download: EPUB`
    summary: String,
    /// The work's page on the library's website
    url: String,
}

#[derive(Serialize, JsonSchema)]
struct Person {
    name: String,
    /// Such as author or translator
    role: String,
}

#[derive(Serialize, JsonSchema)]
struct Work {
    id: String,
    title: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    subtitle: String,
    contributors: Vec<Person>,
    /// The title that it shares with its translations and other versions
    #[serde(skip_serializing_if = "String::is_empty")]
    original_title: String,
    /// Other names of the work
    #[serde(skip_serializing_if = "Vec::is_empty")]
    variant_titles: Vec<String>,
    /// ISO 639-2 codes, the main one first
    #[serde(skip_serializing_if = "Vec::is_empty")]
    languages: Vec<String>,
    /// Such as text or spoken word
    #[serde(skip_serializing_if = "Vec::is_empty")]
    content: Vec<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    summary: String,
    subjects: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    genres: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    classifications: Vec<Classification>,
    /// Translations, parts, sequels and other works that are linked to this one
    #[serde(skip_serializing_if = "Vec::is_empty")]
    related_works: Vec<Related>,
    /// The work's page on the library's website
    url: String,
    editions: Vec<Edition>,
}

#[derive(Serialize, JsonSchema)]
struct Classification {
    /// Such as lcc for the Library of Congress, or ddc for Dewey
    scheme: String,
    number: String,
}

#[derive(Serialize, JsonSchema)]
struct Related {
    /// What the other work is to this one, such as “Translation of” if this one is the translation
    relationship: String,
    title: String,
    /// For `get_work`, if the library has it
    #[serde(skip_serializing_if = "Option::is_none")]
    work_id: Option<String>,
}

#[derive(Serialize, JsonSchema)]
#[expect(clippy::struct_field_names, reason = "named as in the catalogue")]
struct Edition {
    /// If it isn't the work's
    #[serde(skip_serializing_if = "String::is_empty")]
    title: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    subtitle: String,
    /// Those who only contributed to this edition
    #[serde(skip_serializing_if = "Vec::is_empty")]
    contributors: Vec<Person>,
    /// Such as 2nd ed.
    #[serde(skip_serializing_if = "String::is_empty")]
    edition: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    responsibility: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    publisher: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    place: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    published: String,
    /// The copyright date
    #[serde(skip_serializing_if = "String::is_empty")]
    copyright: String,
    /// Such as 435 pages
    #[serde(skip_serializing_if = "String::is_empty")]
    extent: String,
    /// Such as volume or online resource
    #[serde(skip_serializing_if = "Vec::is_empty")]
    carriers: Vec<String>,
    /// Each with its number in the series, if it has one
    #[serde(skip_serializing_if = "Vec::is_empty")]
    series: Vec<String>,
    identifiers: Vec<Identifier>,
    /// Physical copies
    copies: Vec<Copy>,
    /// Digital files, which members can download on the website
    files: Vec<File>,
}

#[derive(Serialize, JsonSchema)]
struct Identifier {
    /// Such as isbn or doi
    scheme: String,
    value: String,
    /// Such as paperback
    #[serde(skip_serializing_if = "String::is_empty")]
    note: String,
}

#[derive(Serialize, JsonSchema)]
struct Copy {
    #[serde(skip_serializing_if = "String::is_empty")]
    shelf_mark: String,
    /// Where it is, from the building to the shelf
    location: String,
    /// Such as “On the shelf” or “Missing”
    state: String,
}

#[derive(Serialize, JsonSchema)]
struct File {
    /// Such as EPUB
    format: String,
    size: String,
    /// Opens in a browser where the user is signed in
    url: String,
}

#[derive(Clone)]
struct Tools {
    state: AppState,
}

#[tool_router]
impl Tools {
    /// Searches the library's catalogue, best match first, or lists its newest additions.
    #[tool(annotations(
        title = "Search the catalogue",
        read_only_hint = true,
        open_world_hint = false
    ))]
    async fn search_catalogue(
        &self,
        Extension(request): Extension<Parts>,
        Parameters(search): Parameters<Search>,
    ) -> Result<Json<Results>, String> {
        self.search(&request, &search).await.map(Json).map_err(tell)
    }

    /// Describes a work and its editions, with the copies that the library has, whether they are
    /// available, and digital files.
    #[tool(annotations(title = "Get a work", read_only_hint = true, open_world_hint = false))]
    async fn get_work(
        &self,
        Extension(request): Extension<Parts>,
        Parameters(WorkId { id }): Parameters<WorkId>,
    ) -> Result<Json<Work>, String> {
        self.work(&request, &id).await.map(Json).map_err(tell)
    }
}

#[expect(
    clippy::unused_async_trait_impl,
    reason = "written by the macro, for the trait's async methods"
)]
#[tool_handler]
impl ServerHandler for Tools {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("library", env!("CARGO_PKG_VERSION")))
            .with_instructions(
                "The catalogue of a library with physical and digital books. A work has editions, \
                 which have copies on shelves or files to download. This can't change anything.",
            )
    }
}

/// Logs an error, and words it for the assistant.
fn tell(error: AppError) -> String {
    error.log();
    match error {
        AppError::NotFound => "There is no work with this ID.".to_owned(),
        error => error.to_string(),
    }
}

fn labels(list: &[(&str, &'static str)], codes: &[String]) -> Vec<String> {
    codes
        .iter()
        .map(|code| label(list, code).to_owned())
        .collect()
}

/// Writes a series as in a library catalogue, such as “Classics ; 7”.
fn numbered(series: Series) -> String {
    match series.number.as_str() {
        "" => series.title,
        number => format!("{} ; {number}", series.title),
    }
}

fn people(people: Vec<view::Person>) -> Vec<Person> {
    people
        .into_iter()
        .map(|person| Person {
            name: person.name,
            role: person.role,
        })
        .collect()
}

impl Tools {
    /// Who is asking, and a connection that lasts as long as their request.
    async fn open<'a>(&self, request: &'a Parts) -> Result<(&'a User, Connection), AppError> {
        // Both were added by middleware.
        let user = request.extensions.get::<User>();
        let deadline = request.extensions.get::<Deadline>();
        let (Some(user), Some(deadline)) = (user, deadline) else {
            return Err(AppError::Unauthenticated);
        };
        Ok((user, deadline.connection(&self.state).await?))
    }

    async fn search(&self, request: &Parts, search: &Search) -> Result<Results, AppError> {
        let (user, mut conn) = self.open(request).await?;
        let mut query = Query {
            text: search.query.trim().to_owned(),
            ..Query::default()
        };
        query.cursor.clone_from(&search.cursor);
        if query.text.is_empty() {
            query.sort = Some(search::Sort::Added);
        }
        let scope = Scope {
            librarian: user.librarian,
            digital: false,
            size: PAGE,
            facets: false,
        };
        let found = search::search(&mut conn, &query, scope).await?;
        let works = found.hits.into_iter().map(|hit| Found {
            url: format!("{}/id/{}", self.state.origin(), hit.work_id),
            summary: hit.summary(),
            id: hit.work_id,
            title: hit.title,
            subtitle: hit.subtitle,
            creators: hit.creators,
        });
        Ok(Results {
            total: found.total,
            next: found.next,
            works: works.collect(),
        })
    }

    async fn work(&self, request: &Parts, id: &str) -> Result<Work, AppError> {
        let (user, mut conn) = self.open(request).await?;
        let work = view::work(&mut conn, &self.state.config.public_url, id, user.librarian).await?;
        let origin = self.state.origin();
        let editions = work.editions.into_iter().map(|edition| Edition {
            copies: edition
                .copies
                .into_iter()
                .map(|copy| Copy {
                    state: copy.state_label().to_owned(),
                    shelf_mark: copy.shelf_mark,
                    location: copy.location,
                })
                .collect(),
            files: edition
                .files
                .into_iter()
                .filter(|file| file.state == "active")
                .map(|file| File {
                    format: search::format_label(&file.media_type).to_owned(),
                    size: dates::size(file.size),
                    url: format!("{origin}/files/{}", file.id),
                })
                .collect(),
            contributors: people(edition.people),
            title: edition.record.edition_title,
            subtitle: edition.record.edition_subtitle,
            edition: edition.record.edition,
            responsibility: edition.record.responsibility,
            publisher: edition.record.publisher,
            place: edition.record.place,
            published: edition.record.published,
            extent: edition.record.extent,
            copyright: edition.record.copyright,
            carriers: labels(CARRIERS, &edition.record.carriers),
            series: edition.record.series.into_iter().map(numbered).collect(),
            identifiers: edition
                .record
                .identifiers
                .into_iter()
                .filter(|identifier| !identifier.invalid)
                .map(|identifier| Identifier {
                    scheme: identifier.scheme,
                    value: identifier.value,
                    note: identifier.qualifier,
                })
                .collect(),
        });
        let editions = editions.collect();
        let record = work.record;
        let (genres, subjects): (Vec<_>, Vec<_>) = record
            .subjects
            .iter()
            .cloned()
            .partition(|subject| subject.kind == "genre");
        Ok(Work {
            id: id.to_owned(),
            contributors: people(work.people),
            title: record.full_title(),
            subtitle: record.subtitle,
            original_title: record.hub,
            variant_titles: record.variant_titles,
            languages: record.languages,
            content: labels(CONTENTS, &record.contents),
            summary: record.summary,
            subjects: subjects.into_iter().map(|subject| subject.term).collect(),
            genres: genres.into_iter().map(|subject| subject.term).collect(),
            classifications: record
                .classifications
                .into_iter()
                .map(|classification| Classification {
                    number: classification.number(),
                    scheme: classification.scheme,
                })
                .collect(),
            related_works: work
                .related
                .into_iter()
                .chain(work.versions)
                .map(|related| Related {
                    relationship: related.label.to_owned(),
                    title: related.title,
                    work_id: related.id,
                })
                .collect(),
            url: format!("{origin}/id/{id}"),
            editions,
        })
    }
}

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
use uuid::Uuid;

use super::{account, browse};
use crate::{
    AppError, AppState,
    auth::User,
    catalogue::{
        Contributor, Series,
        record::{CARRIERS, CONTENTS, label},
        store::{self, Filter, PAGE_SIZE},
    },
    db::{Connection, Deadline},
    extract::Complete,
};

pub fn router(state: &AppState) -> Router<AppState> {
    let tools = Tools {
        state: state.clone(),
    };
    let config = StreamableHttpServerConfig::default()
        // Any instance of the app can answer any request.
        .with_legacy_session_mode(false)
        .with_json_response(true)
        // Protects servers that trust whoever can reach them. This one wants a password.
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

/// Tells apps that the password goes in a bearer token.
pub async fn explain_sign_in(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    if response.status() == StatusCode::UNAUTHORIZED {
        let scheme = HeaderValue::from_static("Bearer realm=\"Library\"");
        response
            .headers_mut()
            .insert(header::WWW_AUTHENTICATE, scheme);
    }
    response
}

// The comments on tools and their fields are sent to assistants. Empty text is left out of answers.

#[derive(Deserialize, JsonSchema)]
struct Search {
    /// Words from the title, people, subjects, publisher, series or summary, or an ISBN. All words
    /// have to match. Supports "quoted phrases", `or`, and `-` to exclude a word. Leave it out to
    /// list the newest additions.
    #[serde(default)]
    query: String,
    /// Starts at 1, which is the default.
    page: Option<i64>,
}

#[derive(Deserialize, JsonSchema)]
struct WorkId {
    /// The work's `id` from another tool
    id: Uuid,
}

#[derive(Serialize, JsonSchema)]
struct Results {
    /// How many works match, on all pages
    total: i64,
    page: i64,
    /// The next page, if there is one
    #[serde(skip_serializing_if = "Option::is_none")]
    next_page: Option<i64>,
    works: Vec<Found>,
}

#[derive(Serialize, JsonSchema)]
struct Found {
    id: Uuid,
    title: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    subtitle: String,
    contributors: Vec<Person>,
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
    id: Uuid,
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
    work_id: Option<Uuid>,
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
    call_number: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    location: String,
    /// Such as available, or when it is due back
    availability: String,
    /// Only for librarians
    #[serde(skip_serializing_if = "Option::is_none")]
    barcode: Option<String>,
}

#[derive(Serialize, JsonSchema)]
struct File {
    /// Such as EPUB
    format: String,
    size: String,
    /// Opens in a browser where the user is signed in
    url: String,
}

#[derive(Serialize, JsonSchema)]
struct Account {
    loans: Vec<Loan>,
    holds: Vec<Hold>,
}

#[derive(Serialize, JsonSchema)]
struct Loan {
    /// For `get_work`
    work_id: Uuid,
    title: String,
    /// Such as 2027-01-31
    due: String,
    late: bool,
}

#[derive(Serialize, JsonSchema)]
struct Hold {
    /// For `get_work`
    work_id: Uuid,
    title: String,
    /// When a copy is ready, the last day to pick it up
    #[serde(skip_serializing_if = "Option::is_none")]
    pickup_by: Option<String>,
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
        self.work(&request, id).await.map(Json).map_err(tell)
    }

    /// Lists what the user has on loan and on hold.
    #[tool(annotations(
        title = "List loans and holds",
        read_only_hint = true,
        open_world_hint = false
    ))]
    async fn list_my_loans_and_holds(
        &self,
        Extension(request): Extension<Parts>,
    ) -> Result<Json<Account>, String> {
        self.account(&request).await.map(Json).map_err(tell)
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
                 which have copies to borrow or files to download. This can't change anything: \
                 to place a hold or renew a loan, the user has to go to the website.",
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

fn people(contributors: &[Contributor]) -> Vec<Person> {
    contributors
        .iter()
        .map(|contributor| Person {
            name: contributor.display_name().to_owned(),
            role: contributor.role_label().to_owned(),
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

    fn link(&self, path: &str) -> String {
        format!("{}{path}", self.state.config.public_url)
    }

    async fn search(&self, request: &Parts, search: &Search) -> Result<Results, AppError> {
        let (_, mut conn) = self.open(request).await?;
        let query = search.query.trim();
        let filter = if query.is_empty() {
            Filter::All
        } else {
            Filter::Search(query.to_owned())
        };
        let page = search.page.unwrap_or(1).max(1);
        let found = store::list(&mut conn, &filter, page).await?;
        Ok(Results {
            total: found.total,
            page,
            next_page: (page.saturating_mul(PAGE_SIZE) < found.total).then(|| page + 1),
            works: found
                .works
                .into_iter()
                .map(|work| Found {
                    id: work.id,
                    contributors: people(&work.contributors),
                    title: work.title,
                    subtitle: work.subtitle,
                    url: self.link(&format!("works/{}", work.id)),
                })
                .collect(),
        })
    }

    async fn work(&self, request: &Parts, id: Uuid) -> Result<Work, AppError> {
        let (user, mut conn) = self.open(request).await?;
        let stored = browse::editions(&mut conn, id).await?;
        let record = stored.first().ok_or(AppError::NotFound)?.record.clone();
        let ids: Vec<Uuid> = stored.iter().map(|stored| stored.instance_id).collect();
        let mut copies = browse::copies(&mut conn, &ids, user).await?;
        let mut files = browse::digital(&mut conn, &ids).await?;
        let related_works = browse::related(&mut conn, id, &record)
            .await?
            .into_iter()
            .map(|related| Related {
                relationship: related.label.to_owned(),
                title: related.title,
                work_id: related.work,
            })
            .collect();
        let editions = stored
            .into_iter()
            .map(|stored| Edition {
                copies: copies
                    .remove(&stored.instance_id)
                    .unwrap_or_default()
                    .into_iter()
                    .map(|copy| Copy {
                        call_number: copy.item.call_number,
                        location: copy.item.location,
                        availability: copy.availability,
                        barcode: user.librarian.then_some(copy.item.barcode),
                    })
                    .collect(),
                files: files
                    .remove(&stored.instance_id)
                    .unwrap_or_default()
                    .into_iter()
                    .map(|file| File {
                        format: file.format,
                        size: file.size,
                        url: self.link(&format!("files/{}", file.id)),
                    })
                    .collect(),
                contributors: people(&stored.record.edition_contributors),
                title: stored.record.edition_title,
                subtitle: stored.record.edition_subtitle,
                edition: stored.record.edition,
                responsibility: stored.record.responsibility,
                publisher: stored.record.publisher,
                place: stored.record.place,
                published: stored.record.published,
                extent: stored.record.extent,
                copyright: stored.record.copyright,
                carriers: labels(CARRIERS, &stored.record.carriers),
                series: stored.record.series.into_iter().map(numbered).collect(),
                identifiers: stored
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
            })
            .collect();
        let title = record.full_title();
        let (genres, subjects): (Vec<_>, Vec<_>) =
            record.subjects.into_iter().partition(|s| s.kind == "genre");
        Ok(Work {
            id,
            contributors: people(&record.contributors),
            title,
            subtitle: record.subtitle,
            original_title: record.hub,
            variant_titles: record.variant_titles,
            languages: record.languages,
            content: labels(CONTENTS, &record.contents),
            summary: record.summary,
            subjects: subjects.into_iter().map(|s| s.term).collect(),
            genres: genres.into_iter().map(|s| s.term).collect(),
            classifications: record
                .classifications
                .into_iter()
                .map(|classification| Classification {
                    number: classification.number(),
                    scheme: classification.scheme,
                })
                .collect(),
            related_works,
            url: self.link(&format!("works/{id}")),
            editions,
        })
    }

    async fn account(&self, request: &Parts) -> Result<Account, AppError> {
        let (user, mut conn) = self.open(request).await?;
        let loans = account::loans(&mut conn, &self.state.config, user).await?;
        let holds = account::holds(&mut conn, user).await?;
        Ok(Account {
            loans: loans
                .into_iter()
                .map(|loan| Loan {
                    work_id: loan.work,
                    title: loan.title,
                    due: loan.due.to_string(),
                    late: loan.late,
                })
                .collect(),
            holds: holds
                .into_iter()
                .map(|hold| Hold {
                    work_id: hold.work,
                    title: hold.title,
                    pickup_by: hold.pickup_by.map(|date| date.to_string()),
                })
                .collect(),
        })
    }
}

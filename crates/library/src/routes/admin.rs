//! How the library is set up and how it is doing. Nobody can be made a member here: that is up to the
//! identity provider.

use askama::Template;
use axum::{
    Json, Router,
    extract::{RawQuery, State},
    http::header,
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use diesel_async::{AsyncConnection, AsyncPgConnection};
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use super::{
    imports::{Provider, providers},
    pages::{self, Shell, pages},
};
use crate::{
    AppError, AppState, Config,
    acquire::plan,
    auth::{Access, User, change_event},
    backup,
    db::Conn,
    error::FieldError,
    extract::{Fields, Path},
    filters, jobs,
    monitor::{self, Figures},
    sql::sql,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/admin", get(overview))
        .route("/admin/access", get(access).post(simulate))
        .route("/admin/sources/{id}", post(switch))
        .route("/admin/limits", post(limits))
        .route("/admin/audit", get(audit))
        .route("/admin/devices", get(devices))
        .route("/admin/start/{job}", post(start))
        .route("/admin/open", post(open))
        .route("/admin/diagnostics", get(diagnostics))
}

#[derive(Debug, Deserialize)]
struct Backup {
    started_at: String,
    finished_at: Option<String>,
    state: String,
    size: Option<u64>,
    objects: i32,
    error: String,
}

#[derive(Debug, Deserialize)]
struct Storage {
    files: u64,
    bytes: u64,
    damaged: u64,
    unverified: Option<String>,
    orphans: u64,
}

#[derive(Template)]
#[template(path = "admin.html")]
struct Overview {
    shell: Shell,
    config: Config,
    providers: Vec<Provider>,
    backups: Vec<Backup>,
    storage: Storage,
    figures: Figures,
    concerns: Vec<String>,
    megabytes: String,
    at: String,
    /// When a restored library was made, if it is still closed
    closed: Option<String>,
    errors: Vec<FieldError>,
}

#[derive(Template)]
#[template(path = "access.html")]
struct AccessPage {
    shell: Shell,
    users_group: String,
    librarians_group: String,
    source: String,
    groups: String,
    librarians_only: bool,
    /// What people with these groups could do
    answer: Vec<(&'static str, bool)>,
}

#[derive(Debug, Deserialize)]
struct Entry {
    id: i64,
    at: String,
    actor: Option<String>,
    category: String,
    action: String,
    detail: Value,
}

impl Entry {
    fn details(&self) -> Vec<(String, String)> {
        let text = |value: &Value| {
            value
                .as_str()
                .map_or_else(|| value.to_string(), str::to_owned)
        };
        self.detail
            .as_object()
            .into_iter()
            .flatten()
            .map(|(key, value)| (key.clone(), text(value)))
            .collect()
    }
}

#[derive(Template)]
#[template(path = "audit.html")]
struct Audit {
    shell: Shell,
    entries: Vec<Entry>,
    category: String,
    next: Option<i64>,
}

/// Anyone's reading app. Librarians can end it, but don't see secrets.
#[derive(Debug, Deserialize)]
struct AnyDevice {
    id: Uuid,
    owner: String,
    name: String,
    created_at: String,
    last_used_at: Option<String>,
}

#[derive(Template)]
#[template(path = "admin_devices.html")]
struct Devices {
    shell: Shell,
    devices: Vec<AnyDevice>,
}
pages!(Overview, AccessPage, Audit, Devices);

async fn page(
    state: &AppState,
    conn: &mut AsyncPgConnection,
    shell: Shell,
) -> Result<Overview, AppError> {
    let limits = plan::limits(conn, &state.config.acquisition).await?;
    let closed = backup::closed(conn).await?;
    let figures = monitor::figures(conn).await?;
    Ok(Overview {
        concerns: figures.concerns(),
        figures,
        config: state.config.as_ref().clone(),
        providers: providers(conn).await?,
        backups: sql("SELECT started_at, finished_at, state, size, objects, error FROM backups ORDER BY started_at DESC LIMIT 7").all(conn).await?,
        storage: sql(
            "SELECT count(*) AS files, coalesce(sum(size), 0)::bigint AS bytes, count(*) FILTER (WHERE NOT intact) AS damaged,
                min(verified_at) AS unverified, (SELECT count(*) FROM deletions) AS orphans FROM asset_versions",
        )
        .one(conn)
        .await?,
        megabytes: (limits.daily_bytes / 1_000_000).to_string(),
        at: plan::time_text(limits.daily_at),
        closed: closed.map(|closed| closed.get("recoveryPoint").and_then(Value::as_str).unwrap_or_default().to_owned()),
        errors: Vec::new(),
        shell,
    })
}

/// To send to whoever helps with a problem
async fn diagnostics(
    State(state): State<AppState>,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    let found = monitor::diagnostics(&state, &mut conn).await?;
    let name = "attachment; filename=\"library-diagnostics.json\"";
    Ok(([(header::CONTENT_DISPOSITION, name)], Json(found)).into_response())
}

async fn overview(
    State(state): State<AppState>,
    shell: Shell,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    pages::render(&page(&state, &mut conn, shell).await?)
}

fn access_page(state: &AppState, shell: Shell) -> AccessPage {
    let oidc = &state.config.oidc;
    AccessPage {
        shell,
        users_group: oidc.users_group.clone(),
        librarians_group: oidc.librarians_group.clone(),
        source: format!(
            "{} in {}",
            oidc.groups_pointer,
            match oidc.groups_from {
                crate::config::GroupSource::IdToken => "the ID token",
                crate::config::GroupSource::Userinfo => "the answer of the UserInfo endpoint",
            }
        ),
        groups: String::new(),
        librarians_only: false,
        answer: Vec::new(),
    }
}

async fn access(State(state): State<AppState>, shell: Shell) -> Result<Response, AppError> {
    pages::render(&access_page(&state, shell))
}

/// Says what groups would allow, with the same code that decides about real people.
async fn simulate(
    State(state): State<AppState>,
    shell: Shell,
    fields: Fields,
) -> Result<Response, AppError> {
    let mut page = access_page(&state, shell);
    fields.get("groups").clone_into(&mut page.groups);
    page.librarians_only = fields.has("librariansOnly");
    let groups: Vec<String> = page
        .groups
        .lines()
        .map(|line| line.trim().to_owned())
        .filter(|line| !line.is_empty())
        .collect();
    let access = Access::of(&groups, &state.config.oidc);
    let (member, librarian) = (access != Access::None, access == Access::Librarian);
    page.answer = vec![
        ("Enter the library and search", member),
        (
            "See a published record",
            if page.librarians_only {
                librarian
            } else {
                member
            },
        ),
        (
            "Download its files and see them in reading apps",
            if page.librarians_only {
                librarian
            } else {
                member
            },
        ),
        ("Pair reading apps", member && state.config.reader_pairing),
        ("Change records, copies, files and settings", librarian),
    ];
    pages::render(&page)
}

async fn switch(
    user: User,
    Path(id): Path<String>,
    Conn(mut conn): Conn,
    fields: Fields,
) -> Result<Response, AppError> {
    conn.transaction(async |conn| {
        plan::switch(conn, &id, fields.get("on") == "yes", user.id).await
    })
    .await?;
    Ok(Redirect::to("/admin").into_response())
}

async fn limits(
    State(state): State<AppState>,
    shell: Shell,
    user: User,
    Conn(mut conn): Conn,
    fields: Fields,
) -> Result<Response, AppError> {
    let (megabytes, at) = (fields.get("megabytes"), fields.get("at"));
    let result = conn
        .transaction(async |conn| {
            plan::set_limits(conn, &state.config.acquisition, user.id, megabytes, at).await
        })
        .await;
    match result {
        Ok(()) => Ok(Redirect::to("/admin").into_response()),
        Err(error) => {
            let (status, errors) = pages::form_errors(error)?;
            let (megabytes, at) = (megabytes.to_owned(), at.to_owned());
            pages::render_with(
                status,
                &Overview {
                    megabytes,
                    at,
                    errors,
                    ..page(&state, &mut conn, shell).await?
                },
            )
        }
    }
}

async fn audit(
    shell: Shell,
    RawQuery(raw): RawQuery,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    const PART: usize = 100;
    let raw = raw.unwrap_or_default();
    let param = |name: &str| {
        url::form_urlencoded::parse(raw.as_bytes())
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.into_owned())
    };
    let before = param("before")
        .and_then(|id| id.parse().ok())
        .unwrap_or(i64::MAX);
    let category = param("category").unwrap_or_default();
    let mut entries: Vec<Entry> = sql(
        "SELECT audit.id, at, name AS actor, category, action, detail FROM audit LEFT JOIN users ON users.id = actor
        WHERE audit.id < $1 AND ($2 = '' OR category = $2) ORDER BY audit.id DESC LIMIT 101",
    )
    .bind(before)
    .bind(&category)
    .all(&mut conn)
    .await?;
    let more = entries.len() > PART;
    entries.truncate(PART);
    let next = entries.last().filter(|_| more).map(|entry| entry.id);
    pages::render(&Audit {
        shell,
        entries,
        category,
        next,
    })
}

async fn devices(shell: Shell, Conn(mut conn): Conn) -> Result<Response, AppError> {
    let devices = sql(
        "SELECT devices.id, users.name AS owner, devices.name, devices.created_at, last_used_at FROM devices JOIN users ON users.id = user_id
        WHERE revoked_at IS NULL ORDER BY users.name, devices.created_at LIMIT 1000",
    )
    .all(&mut conn)
    .await?;
    pages::render(&Devices { shell, devices })
}

/// Runs one of the nightly jobs now.
async fn start(
    user: User,
    Path(name): Path<String>,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    let kind = ["backup", "verify", "reconcile", "refresh"]
        .into_iter()
        .find(|kind| *kind == name)
        .ok_or(AppError::NotFound)?;
    let job = jobs::enqueue(
        &mut conn,
        &jobs::New::of(kind, json!({})).once(kind).by(user.id),
    )
    .await?;
    Ok(Redirect::to(&format!("/jobs/{job}")).into_response())
}

/// Lets members into a restored library again.
async fn open(user: User, Conn(mut conn): Conn) -> Result<Response, AppError> {
    conn.transaction(async |conn| {
        backup::open(conn).await?;
        change_event(conn, user.id, "library opened", json!({})).await
    })
    .await?;
    Ok(Redirect::to("/admin").into_response())
}

//! What the library does by itself: looking for files, and taking over descriptions and lists.

use std::collections::BTreeMap;

use askama::Template;
use axum::{
    Router,
    extract::{RawQuery, State},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use diesel_async::{AsyncConnection, AsyncPgConnection};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use super::pages::{self, Shell, pages};
use crate::{
    AppError, AppState,
    acquire::{
        self, Candidate, Doubt, Event, Suppression, Target, Wish,
        plan::{self, Planned},
    },
    auth::User,
    catalogue::{
        import::{self, Staged},
        language, view,
    },
    db::Conn,
    error::FieldError,
    extract::{Fields, Path},
    filters,
    inventory::batch,
    jobs::{self, Status},
    sql::sql,
    worker::schedule,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/imports", get(dashboard))
        .route("/imports/retry", post(retry_all))
        .route("/imports/dry-run", post(dry_run))
        .route("/imports/{id}", get(staged))
        .route("/imports/{id}/confirm", post(confirm))
        .route("/imports/{id}/discard", post(discard))
        .route("/suppressions/{id}/lift", post(lift))
        .route("/jobs", get(list_jobs))
        .route("/jobs/{id}", get(job))
        .route("/jobs/{id}/retry", post(retry_job))
        .route("/works/{id}/acquisition", get(acquisition))
        .route("/works/{id}/acquisition/wish", post(wish))
        .route("/works/{id}/acquisition/suppress", post(suppress))
        .route("/targets/{id}/retry", post(retry))
        .route("/candidates/{id}", post(decide))
        .route("/doubts/{id}", post(settle))
}

/// What a source is doing
#[derive(Debug, Clone, Deserialize)]
pub struct Provider {
    pub id: String,
    pub enabled: bool,
    pub blocked_until: Option<String>,
    pub blocked_reason: String,
    pub last_success: Option<String>,
    pub last_failure: Option<String>,
    pub last_error: String,
}

impl Provider {
    pub fn label(&self) -> &str {
        crate::sources::label(&self.id)
    }

    pub fn health(&self) -> String {
        if !self.enabled {
            return "Turned off".to_owned();
        }
        if self.blocked_until.is_some() {
            return format!("Paused. {}", self.blocked_reason);
        }
        match (&self.last_success, &self.last_failure) {
            (None, None) => "Not asked yet".to_owned(),
            (success, Some(failure))
                if success.as_ref().is_none_or(|success| success < failure) =>
            {
                format!("Failing. {}", self.last_error)
            }
            _ => "Working".to_owned(),
        }
    }
}

pub async fn providers(conn: &mut AsyncPgConnection) -> Result<Vec<Provider>, AppError> {
    sql("SELECT id, enabled, CASE WHEN blocked_until > now() THEN blocked_until END AS blocked_until, blocked_reason,
            last_success, last_failure, last_error FROM providers ORDER BY id")
        .all(conn)
        .await
}

/// A wanted edition in the list
#[derive(Debug, Deserialize)]
struct Row {
    work_id: String,
    title: Option<String>,
    target: Target,
}

/// Two descriptions that may be of the same thing
#[derive(Debug, Deserialize)]
struct Duplicate {
    one: String,
    other: String,
    title: String,
    creators: String,
}

/// The states to filter by, with what they are called
const FILTERS: [(&str, &str, &[&str]); 6] = [
    (
        "waiting",
        "Queued",
        &[
            "queued",
            "matching",
            "preflight",
            "fetching",
            "quarantined",
            "verified",
        ],
    ),
    ("review", "Needs a decision", &["needs_review"]),
    ("later", "Will try again", &["retry_wait"]),
    ("failed", "Failed", &["failed", "blocked"]),
    ("missing", "Not available", &["no_match"]),
    ("done", "Done", &["published", "satisfied"]),
];
const PART: i64 = 100;

#[derive(Template)]
#[template(path = "imports.html")]
struct Dashboard {
    shell: Shell,
    filter: String,
    counts: BTreeMap<String, i64>,
    rows: Vec<Row>,
    providers: Vec<Provider>,
    duplicates: Vec<Duplicate>,
    staged: Vec<Staged>,
    suppressions: Vec<Suppression>,
    next: String,
    used: u64,
    budget: u64,
    ready: bool,
    has_bucket: bool,
}

impl Dashboard {
    fn count(&self, states: &[&str]) -> i64 {
        states
            .iter()
            .filter_map(|state| self.counts.get(*state))
            .sum()
    }
}

#[derive(Template)]
#[template(path = "import.html")]
struct StagedPage {
    shell: Shell,
    import: Staged,
    /// Of a description
    works: import::Preview,
    /// Of a list
    lines: Vec<batch::Line>,
    header: Vec<&'static str>,
    outcomes: Vec<import::Outcome>,
    errors: Vec<FieldError>,
}

#[derive(Template)]
#[template(path = "jobs.html")]
#[expect(clippy::struct_field_names, reason = "named as in the template")]
struct Jobs {
    shell: Shell,
    jobs: Vec<Status>,
    state: String,
}

#[derive(Template)]
#[template(path = "job.html")]
#[expect(clippy::struct_field_names, reason = "named as in the template")]
struct Job {
    shell: Shell,
    job: Status,
    planned: Vec<Planned>,
    bytes: u64,
}

#[derive(Template)]
#[template(path = "acquisition.html")]
struct Acquisition {
    shell: Shell,
    id: String,
    title: String,
    languages: Vec<(String, String)>,
    targets: Vec<Target>,
    candidates: Vec<Candidate>,
    doubts: Vec<Doubt>,
    suppressions: Vec<Suppression>,
    events: Vec<Event>,
    errors: Vec<FieldError>,
}
pages!(Dashboard, StagedPage, Jobs, Job, Acquisition);

fn param(raw: Option<&str>, name: &str) -> String {
    let raw = raw.unwrap_or_default();
    url::form_urlencoded::parse(raw.as_bytes())
        .find(|(key, _)| key == name)
        .map_or_default(|(_, value)| value.into_owned())
}

async fn dashboard(
    State(state): State<AppState>,
    shell: Shell,
    RawQuery(raw): RawQuery,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    let conn = &mut *conn;
    let filter = param(raw.as_deref(), "show");
    let states = FILTERS
        .iter()
        .find(|(key, ..)| *key == filter)
        .map_or(&[][..], |(_, _, states)| states);
    let counts: Vec<(String, i64)> =
        sql("SELECT jsonb_build_array(state, count(*)) FROM targets GROUP BY state")
            .values(conn)
            .await?;
    let rows = sql(
        "SELECT t.work_id, title, to_jsonb(t) AS target FROM targets t LEFT JOIN search_documents s ON s.work_id = t.work_id
        WHERE t.state = ANY ($1) OR cardinality($1) = 0 ORDER BY checked_at DESC NULLS LAST, t.id LIMIT $2",
    )
    .bind(states.iter().map(|state| (*state).to_owned()).collect::<Vec<_>>())
    .bind(PART)
    .all(conn)
    .await?;
    // The same title by the same people. Nobody merges these but a librarian.
    let duplicates = sql(
        "SELECT min(work_id) AS one, max(work_id) AS other, min(title) AS title, max(creators) AS creators
        FROM search_documents, unnest(title_keys) AS key WHERE key <> ''
        GROUP BY key, creator_keys, languages HAVING count(DISTINCT work_id) > 1 ORDER BY key LIMIT 50",
    )
    .all(conn)
    .await?;
    let staged = sql("SELECT id, kind, format, state, '{}'::jsonb AS preview, NULL::jsonb AS results, encode(digest, 'hex') AS digest, created_at
        FROM staged_imports ORDER BY state = 'staged' DESC, created_at DESC LIMIT 20")
        .all(conn)
        .await?;
    let used: Option<u64> = sql(
        "SELECT reserved + used FROM transfer_budget WHERE day = (now() AT TIME ZONE 'UTC')::date",
    )
    .value(conn)
    .await?;
    let config = &state.config.acquisition;
    let next = schedule::next_night(&state, conn).await?;
    let next = next
        .format(&time::format_description::well_known::Rfc3339)
        .map_err(anyhow::Error::new)?;
    pages::render(&Dashboard {
        filter,
        counts: counts.into_iter().collect(),
        rows,
        providers: providers(conn).await?,
        duplicates,
        staged,
        suppressions: acquire::suppressions(conn, None).await?,
        next,
        used: used.unwrap_or(0),
        budget: plan::limits(conn, config).await?.daily_bytes,
        ready: state.s3.is_some() && !config.sources.is_empty(),
        has_bucket: state.s3.is_some(),
        shell,
    })
}

/// Checks everything again that is in the chosen states, a part at a time.
async fn retry_all(user: User, Conn(mut conn): Conn, fields: Fields) -> Result<Response, AppError> {
    let show = fields.get("show");
    let chosen: Vec<Uuid> = fields
        .all("target")
        .filter_map(|id| id.parse().ok())
        .collect();
    conn.transaction(async |conn| {
        for target in &chosen {
            acquire::retry(conn, *target, user.id).await?;
        }
        Ok::<_, AppError>(())
    })
    .await?;
    let show = if FILTERS.iter().any(|(key, ..)| *key == show) {
        show
    } else {
        ""
    };
    Ok(Redirect::to(&format!("/imports?show={show}")).into_response())
}

async fn dry_run(user: User, Conn(mut conn): Conn) -> Result<Response, AppError> {
    let job = jobs::enqueue(
        &mut conn,
        &jobs::New::of("dry_run", json!({}))
            .once("dry_run")
            .by(user.id),
    )
    .await?;
    Ok(Redirect::to(&format!("/jobs/{job}")).into_response())
}

async fn staged_page(
    conn: &mut AsyncPgConnection,
    shell: Shell,
    id: Uuid,
) -> Result<StagedPage, AppError> {
    let import = import::staged(conn, id).await?;
    let mut page = StagedPage {
        works: import::Preview::default(),
        lines: Vec::new(),
        header: Vec::new(),
        outcomes: Vec::new(),
        errors: Vec::new(),
        shell,
        import,
    };
    let read = |value: serde_json::Value| {
        serde_json::from_value::<batch::Preview>(value).map(|preview| preview.lines)
    };
    if page.import.kind == "rdf" {
        page.works =
            serde_json::from_value(page.import.preview.clone()).map_err(anyhow::Error::new)?;
        page.outcomes = page
            .import
            .results
            .clone()
            .and_then(|results| serde_json::from_value(results).ok())
            .unwrap_or_default();
    } else {
        page.header = if page.import.kind == "moves" {
            batch::MOVES.to_vec()
        } else {
            batch::COPIES.to_vec()
        };
        let shown = page
            .import
            .results
            .clone()
            .unwrap_or_else(|| page.import.preview.clone());
        page.lines = read(shown).map_err(anyhow::Error::new)?;
    }
    Ok(page)
}

impl StagedPage {
    fn is_open(&self) -> bool {
        self.import.state == "staged"
    }

    fn failed(&self) -> usize {
        self.lines
            .iter()
            .filter(|line| !line.problem.is_empty())
            .count()
    }
}

async fn staged(
    shell: Shell,
    Path(id): Path<Uuid>,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    pages::render(&staged_page(&mut conn, shell, id).await?)
}

async fn confirm(
    shell: Shell,
    user: User,
    Path(id): Path<Uuid>,
    Conn(mut conn): Conn,
    fields: Fields,
) -> Result<Response, AppError> {
    let works = fields.all("work").map(str::to_owned);
    let choices: BTreeMap<String, String> = works
        .zip(fields.all("choice"))
        .filter(|(_, choice)| *choice != "skip")
        .map(|(work, choice)| (work, choice.to_owned()))
        .collect();
    let result = conn
        .transaction(async |conn| {
            import::confirm(conn, id, fields.get("digest"), user.id, &choices).await
        })
        .await;
    match result {
        Ok(job) => Ok(Redirect::to(&format!("/jobs/{job}")).into_response()),
        Err(error) => {
            let (status, errors) = pages::form_errors(error)?;
            pages::render_with(
                status,
                &StagedPage {
                    errors,
                    ..staged_page(&mut conn, shell, id).await?
                },
            )
        }
    }
}

async fn discard(Path(id): Path<Uuid>, Conn(mut conn): Conn) -> Result<Response, AppError> {
    import::discard(&mut conn, id).await?;
    Ok(Redirect::to("/imports").into_response())
}

const JOB_STATES: [(&str, &str); 6] = [
    ("queued", "Waiting"),
    ("running", "Running"),
    ("retry_wait", "Will try again"),
    ("failed", "Failed"),
    ("partial", "Partly done"),
    ("done", "Done"),
];

pub fn job_state(state: &str) -> &str {
    JOB_STATES
        .iter()
        .find(|(key, _)| *key == state)
        .map_or(state, |(_, label)| label)
}

async fn list_jobs(
    shell: Shell,
    RawQuery(raw): RawQuery,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    let state = param(raw.as_deref(), "state");
    let states: Vec<&str> = JOB_STATES
        .iter()
        .map(|(key, _)| *key)
        .filter(|key| *key == state)
        .collect();
    let jobs = jobs::list(&mut conn, &states, "", 200).await?;
    pages::render(&Jobs { shell, jobs, state })
}

/// Where the result of a job is
fn result_page(job: &Status) -> Option<String> {
    let id = |name: &str| job.payload.get(name).and_then(serde_json::Value::as_str);
    Some(match job.kind.as_str() {
        "lookup" => format!("/lookups/{}", job.id),
        "import" => format!("/imports/{}", id("import")?),
        "intake" => format!("/uploads/{}", id("upload")?),
        "export" => "/exports".to_owned(),
        "acquire" => format!("/works/{}/acquisition", id("work")?),
        "enrich" => format!("/id/{}", id("work")?),
        _ => return None,
    })
}

async fn job(
    shell: Shell,
    Path(id): Path<Uuid>,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    let job = jobs::status(&mut conn, id).await?;
    if matches!(job.state.as_str(), "done" | "partial")
        && let Some(page) = result_page(&job)
    {
        return Ok(Redirect::to(&page).into_response());
    }
    let result = job.result.as_ref().filter(|_| job.kind == "dry_run");
    let field = |name| {
        result
            .and_then(|result| result.get(name))
            .cloned()
            .unwrap_or_default()
    };
    let (planned, bytes) = (
        serde_json::from_value(field("works")).unwrap_or_default(),
        field("bytes").as_u64().unwrap_or(0),
    );
    pages::render(&Job {
        shell,
        job,
        planned,
        bytes,
    })
}

async fn retry_job(Path(id): Path<Uuid>, Conn(mut conn): Conn) -> Result<Response, AppError> {
    jobs::retry(&mut conn, id).await?;
    Ok(Redirect::to(&format!("/jobs/{id}")).into_response())
}

async fn acquisition_page(
    state: &AppState,
    conn: &mut AsyncPgConnection,
    shell: Shell,
    id: &str,
) -> Result<Acquisition, AppError> {
    let work = view::work(conn, &state.config.public_url, id, true).await?;
    let languages = work
        .record
        .languages
        .iter()
        .map(|code| (code.clone(), language::name(code).to_owned()))
        .collect();
    Ok(Acquisition {
        shell,
        id: id.to_owned(),
        title: work.title().clone(),
        languages,
        targets: acquire::targets(conn, id).await?,
        candidates: acquire::candidates(conn, id).await?,
        doubts: acquire::doubts(conn, id).await?,
        suppressions: acquire::suppressions(conn, Some(id)).await?,
        events: acquire::timeline(conn, id).await?,
        errors: Vec::new(),
    })
}

async fn acquisition(
    State(state): State<AppState>,
    shell: Shell,
    Path(id): Path<String>,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    pages::render(&acquisition_page(&state, &mut conn, shell, &id).await?)
}

async fn wish(
    State(state): State<AppState>,
    shell: Shell,
    user: User,
    Path(id): Path<String>,
    Conn(mut conn): Conn,
    fields: Fields,
) -> Result<Response, AppError> {
    let wish = Wish {
        edition: fields.get("edition").trim().to_owned(),
        language: fields.get("language").to_owned(),
        formats: fields.all("formats").map(str::to_owned).collect(),
        complete: fields.has("complete"),
    };
    let result = conn
        .transaction(async |conn| acquire::wish(conn, &state, &id, user.id, &wish).await)
        .await;
    back(&state, &mut conn, shell, &id, result.map(drop)).await
}

async fn suppress(
    State(state): State<AppState>,
    shell: Shell,
    user: User,
    Path(id): Path<String>,
    Conn(mut conn): Conn,
    fields: Fields,
) -> Result<Response, AppError> {
    let result = conn
        .transaction(async |conn| acquire::suppress(conn, &id, user.id, fields.get("reason")).await)
        .await;
    back(&state, &mut conn, shell, &id, result).await
}

async fn back(
    state: &AppState,
    conn: &mut AsyncPgConnection,
    shell: Shell,
    id: &str,
    result: Result<(), AppError>,
) -> Result<Response, AppError> {
    match result {
        Ok(()) => Ok(Redirect::to(&format!("/works/{id}/acquisition")).into_response()),
        Err(error) => {
            let (status, errors) = pages::form_errors(error)?;
            pages::render_with(
                status,
                &Acquisition {
                    errors,
                    ..acquisition_page(state, conn, shell, id).await?
                },
            )
        }
    }
}

async fn lift(
    user: User,
    Path(id): Path<Uuid>,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    let work = conn
        .transaction(async |conn| acquire::lift(conn, id, user.id).await)
        .await?;
    Ok(Redirect::to(&work.map_or_else(
        || "/imports".to_owned(),
        |work| format!("/works/{work}/acquisition"),
    ))
    .into_response())
}

async fn retry(
    user: User,
    Path(id): Path<Uuid>,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    let work: Option<String> = sql("SELECT work_id FROM targets WHERE id = $1")
        .bind(id)
        .value(&mut conn)
        .await?;
    let work = work.ok_or(AppError::NotFound)?;
    conn.transaction(async |conn| acquire::retry(conn, id, user.id).await)
        .await?;
    Ok(Redirect::to(&format!("/works/{work}/acquisition")).into_response())
}

fn choice(fields: &Fields) -> Result<bool, AppError> {
    match fields.get("decision") {
        "yes" => Ok(true),
        "no" => Ok(false),
        _ => Err(AppError::BadRequest("The form has no decision.".to_owned())),
    }
}

async fn decide(
    user: User,
    Path(id): Path<Uuid>,
    Conn(mut conn): Conn,
    fields: Fields,
) -> Result<Response, AppError> {
    let yes = choice(&fields)?;
    let work = conn
        .transaction(async |conn| acquire::decide(conn, id, user.id, yes).await)
        .await?;
    Ok(Redirect::to(&format!("/works/{work}/acquisition")).into_response())
}

async fn settle(
    user: User,
    Path(id): Path<Uuid>,
    Conn(mut conn): Conn,
    fields: Fields,
) -> Result<Response, AppError> {
    let yes = choice(&fields)?;
    let work = conn
        .transaction(async |conn| acquire::settle_doubt(conn, id, user.id, yes).await)
        .await?;
    Ok(Redirect::to(&format!("/works/{work}/acquisition")).into_response())
}

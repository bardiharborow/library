//! Adding and improving records with data from other catalogues.

use std::collections::HashMap;

use askama::Template;
use axum::{
    Extension, Router,
    extract::{DefaultBodyLimit, State},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use diesel_async::{AsyncConnection, AsyncPgConnection};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::Value;
use url::Url;
use uuid::Uuid;

use super::{browse, pages};
use crate::{
    AppError, AppState,
    auth::User,
    catalogue::{Candidate, Field, Record, store},
    covers,
    db::Deadline,
    extract::{Form, Path, Query, Upload},
    files::ScanResult,
    jobs::{self, ImportResult, Job, LookupResult},
    sources,
};

/// Thousands of records, which still fit in memory several times over.
const MAX_IMPORT: usize = 8 * 1024 * 1024;
/// The name of the form field for the cover, which isn't a [`Field`] because it isn't text.
const COVER: &str = "cover";

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/lookup", get(form).post(start))
        .route(
            "/import",
            get(import_form)
                .post(import)
                .layer(DefaultBodyLimit::max(MAX_IMPORT)),
        )
        .route("/jobs/{id}", get(show))
        .route("/jobs/{id}/apply", post(apply))
}

#[derive(Template)]
#[template(path = "lookup.html")]
struct LookupPage {
    user: Option<User>,
    instance: Option<Uuid>,
    work: Option<Uuid>,
    title: String,
    by: String,
    value: String,
    error: String,
}

#[derive(Deserialize)]
struct Target {
    instance: Option<Uuid>,
    work: Option<Uuid>,
}

async fn form(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    user: User,
    Query(target): Query<Target>,
) -> Result<Response, AppError> {
    let mut title = String::new();
    let (mut by, mut value) = ("isbn", String::new());
    if let Some(id) = target.instance {
        let mut conn = deadline.connection(&state).await?;
        let record = store::load(&mut conn, id, false).await?.record;
        (by, value) = ["isbn", "lccn"]
            .into_iter()
            .find_map(|scheme| Some((scheme, record.identifier(scheme)?.to_owned())))
            .unwrap_or_else(|| ("title", record.title.clone()));
        title = record.full_title();
    }
    pages::render(&LookupPage {
        user: Some(user),
        instance: target.instance,
        work: target.work,
        title,
        by: by.to_owned(),
        value,
        error: String::new(),
    })
}

#[derive(Deserialize)]
struct Lookup {
    by: String,
    value: String,
}

async fn start(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    user: User,
    Query(target): Query<Target>,
    Form(lookup): Form<Lookup>,
) -> Result<Response, AppError> {
    let query = match sources::Query::new(&lookup.by, &lookup.value) {
        Ok(query) => query,
        Err(error) => {
            return pages::render(&LookupPage {
                user: Some(user),
                instance: target.instance,
                work: target.work,
                title: String::new(),
                by: lookup.by,
                value: lookup.value,
                error,
            });
        }
    };
    {
        let mut conn = deadline.connection(&state).await?;
        if let Some(id) = target.instance {
            store::load(&mut conn, id, false).await?;
        }
        if let Some(id) = target.work
            && browse::editions(&mut conn, id).await?.is_empty()
        {
            return Err(AppError::NotFound);
        }
    }
    let job = Job::Lookup {
        query,
        instance_id: target.instance,
        work_id: target.work,
    };
    queue(&state, deadline, &job).await
}

/// Adds a job, and shows its progress.
pub async fn queue(state: &AppState, deadline: Deadline, job: &Job) -> Result<Response, AppError> {
    let mut conn = deadline.connection(state).await?;
    let id = jobs::add(&mut conn, job).await?;
    state.new_job.notify_one();
    Ok(Redirect::to(&format!("/jobs/{id}")).into_response())
}

#[derive(Template)]
#[template(path = "import.html")]
struct ImportPage {
    user: Option<User>,
}

async fn import_form(user: User) -> Result<Response, AppError> {
    pages::render(&ImportPage { user: Some(user) })
}

async fn import(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    _: User,
    Upload(file): Upload,
) -> Result<Response, AppError> {
    let xml = String::from_utf8(file.into())
        .map_err(|_error| AppError::Validation("The file isn't UTF-8 text.".to_owned()))?;
    // Postgres can't store this character, and XML doesn't allow it either.
    if xml.contains('\0') || !xml.contains('<') {
        return Err(AppError::Validation(
            "This isn't a MARCXML file.".to_owned(),
        ));
    }
    queue(&state, deadline, &Job::Import { xml }).await
}

#[derive(Template)]
#[template(path = "job.html")]
struct JobPage {
    user: Option<User>,
    heading: &'static str,
    running: bool,
    error: String,
    import: Option<ImportResult>,
    scan: Option<ScanResult>,
}

#[derive(Template)]
#[template(path = "merge.html")]
struct MergePage {
    user: Option<User>,
    job: Uuid,
    adding: bool,
    found: usize,
    errors: Vec<(String, String)>,
    choices: Vec<Choice>,
}

/// A title can belong to many books, so the first step is to say which one it is.
#[derive(Template)]
#[template(path = "matches.html")]
struct MatchesPage {
    user: Option<User>,
    job: Uuid,
    matches: Vec<Match>,
}

struct Match {
    number: usize,
    source: String,
    record: Record,
    contributors: String,
}

#[derive(Deserialize)]
struct Which {
    /// The number of the candidate to use
    r#match: Option<usize>,
}

struct Choice {
    /// The name of the form field
    key: &'static str,
    label: &'static str,
    options: Vec<Alternative>,
}

struct Alternative {
    /// `none`, `current`, or the number of a candidate
    value: String,
    text: String,
    sources: String,
    checked: bool,
    /// Where to see the picture, if this is a cover
    picture: String,
}

fn result<T: DeserializeOwned + Default>(value: Option<Value>) -> Result<T, AppError> {
    let value = value.map(serde_json::from_value).transpose();
    Ok(value.map_err(anyhow::Error::new)?.unwrap_or_default())
}

fn job_of(status: &jobs::Status) -> Result<Job, AppError> {
    Ok(serde_json::from_value(status.payload.clone()).map_err(anyhow::Error::new)?)
}

async fn show(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    user: User,
    Path(id): Path<Uuid>,
    Query(which): Query<Which>,
) -> Result<Response, AppError> {
    let mut conn = deadline.connection(&state).await?;
    let status = jobs::status(&mut conn, id).await?;
    let job = job_of(&status)?;
    let done = status.state == "done";
    if done
        && let Job::Lookup {
            instance_id,
            work_id,
            query,
        } = &job
    {
        let LookupResult {
            mut candidates,
            errors,
        } = result(status.result)?;
        for_work(&mut conn, &mut candidates, *work_id).await?;
        let by_title = matches!(query, sources::Query::Title(_));
        if by_title && which.r#match.is_none() && candidates.len() > 1 {
            return pages::render(&MatchesPage {
                user: Some(user),
                job: status.id,
                matches: matches(candidates),
            });
        }
        let current = match instance_id {
            Some(id) => Some(store::load(&mut conn, *id, false).await?),
            None => None,
        };
        let candidates_used = same_book(&candidates, which.r#match);
        let mut choices = choices(
            &candidates_used,
            current.as_ref().map(|stored| &stored.record),
            work_id.is_some(),
        );
        let cover = current.and_then(|stored| stored.cover);
        choices.extend(cover_choice(&state, &candidates_used, cover));
        return pages::render(&MergePage {
            user: Some(user),
            job: status.id,
            adding: instance_id.is_none(),
            found: candidates.len(),
            errors: errors
                .into_iter()
                .map(|(source, error)| (sources::label(&source).to_owned(), error))
                .collect(),
            choices,
        });
    }
    let mut page = JobPage {
        user: Some(user),
        heading: match job {
            Job::Lookup { .. } => "Look up",
            Job::Import { .. } => "Import",
            Job::Scan => "Scan for files",
            Job::Cover { .. } => "Download a cover",
        },
        running: matches!(status.state.as_str(), "queued" | "running"),
        error: status.error,
        import: None,
        scan: None,
    };
    match job {
        Job::Import { .. } if done => page.import = Some(result(status.result)?),
        Job::Scan if done => page.scan = Some(result(status.result)?),
        _ => {}
    }
    pages::render(&page)
}

/// Prepares candidates for adding an edition to a work, if there is one.
async fn for_work(
    conn: &mut AsyncPgConnection,
    candidates: &mut [Candidate],
    work: Option<Uuid>,
) -> Result<(), AppError> {
    if let Some(id) = work {
        let editions = browse::editions(conn, id).await?;
        let work = &editions.first().ok_or(AppError::NotFound)?.record;
        for candidate in candidates {
            candidate.record = candidate.record.as_edition_of(work);
        }
    }
    Ok(())
}

fn fields(only_instance: bool) -> Vec<Field> {
    if only_instance {
        Field::INSTANCE.to_vec()
    } else {
        Field::all().collect()
    }
}

fn matches(candidates: Vec<Candidate>) -> Vec<Match> {
    let matches = candidates.into_iter().enumerate();
    matches
        .map(|(number, candidate)| {
            let names = candidate.record.contributors.iter();
            let names: Vec<_> = names.map(|c| c.name.as_str()).collect();
            Match {
                number,
                source: sources::label(&candidate.source).to_owned(),
                contributors: names.join("; "),
                record: candidate.record,
            }
        })
        .collect()
}

/// Leaves out records of other books, unless no book was chosen. Keeps each candidate's number.
fn same_book(candidates: &[Candidate], chosen: Option<usize>) -> Vec<(usize, &Candidate)> {
    let candidates_with_numbers = candidates.iter().enumerate();
    let Some(chosen) = chosen else {
        return candidates_with_numbers.collect();
    };
    let known = candidates
        .get(chosen)
        .map_or(&[][..], |book| &book.record.identifiers);
    candidates_with_numbers
        .filter(|(number, candidate)| {
            let mut identifiers = candidate.record.identifiers.iter().filter(|i| !i.invalid);
            *number == chosen
                || identifiers.any(|i| {
                    let mut known = known.iter().filter(|known| !known.invalid);
                    known.any(|known| known.scheme == i.scheme && known.value == i.value)
                })
        })
        .collect()
}

/// Lists the different values that each field could have. What the record has now is preselected,
/// so nothing that a librarian entered is replaced unless they choose to.
fn choices(
    candidates: &[(usize, &Candidate)],
    current: Option<&Record>,
    only_instance: bool,
) -> Vec<Choice> {
    let mut choices = Vec::new();
    for field in fields(only_instance) {
        let mut options: Vec<Alternative> = Vec::new();
        let now = current.map_or_default(|record| record.get(field));
        if !now.is_empty() {
            options.push(Alternative {
                value: "current".to_owned(),
                text: now,
                sources: "Current value".to_owned(),
                checked: true,
                picture: String::new(),
            });
        }
        for (i, candidate) in candidates {
            let text = candidate.record.get(field);
            let source = sources::label(&candidate.source);
            if text.is_empty() {
                continue;
            }
            if let Some(same) = options.iter_mut().find(|option| option.text == text) {
                if !same.sources.contains(source) {
                    same.sources = format!("{}, {source}", same.sources);
                }
            } else {
                options.push(Alternative {
                    value: i.to_string(),
                    text,
                    sources: source.to_owned(),
                    checked: options.is_empty(),
                    picture: String::new(),
                });
            }
        }
        if options.is_empty() {
            continue;
        }
        if field != Field::Title {
            options.push(Alternative {
                value: "none".to_owned(),
                text: String::new(),
                sources: "Leave empty".to_owned(),
                checked: false,
                picture: String::new(),
            });
        }
        choices.push(Choice {
            key: field.key(),
            label: field.label(),
            options,
        });
    }
    choices
}

/// Lists the covers to choose from, like [`choices`] does for the other values.
fn cover_choice(
    state: &AppState,
    candidates: &[(usize, &Candidate)],
    current: Option<Uuid>,
) -> Option<Choice> {
    let option = |value: String, sources: &str, picture: String| Alternative {
        value,
        text: String::new(),
        sources: sources.to_owned(),
        checked: false,
        picture,
    };
    let mut options: Vec<_> = current
        .into_iter()
        .map(|id| {
            let picture = format!("/covers/{id}");
            option("current".to_owned(), "Current cover", picture)
        })
        .collect();
    options.extend(candidates.iter().filter_map(|(i, candidate)| {
        let url = cover_of(state, candidate)?;
        let source = sources::label(&candidate.source);
        Some(option(i.to_string(), source, url.into()))
    }));
    options.first_mut()?.checked = true;
    options.push(option("none".to_owned(), "No cover", String::new()));
    Some(Choice {
        key: COVER,
        label: "Cover",
        options,
    })
}

fn cover_of(state: &AppState, candidate: &Candidate) -> Option<Url> {
    let mut sources = state.sources.iter();
    let source = sources.find(|source| source.id() == candidate.source)?;
    source.cover(candidate)
}

/// The candidate with the number that was picked.
fn picked<'a>(
    candidates: &'a [Candidate],
    pick: &str,
    label: &str,
) -> Result<&'a Candidate, AppError> {
    let candidate = pick.parse().ok().and_then(|i: usize| candidates.get(i));
    candidate.ok_or_else(|| AppError::Validation(format!("Choose a value for {label}.")))
}

async fn apply(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    _: User,
    Path(id): Path<Uuid>,
    Form(picks): Form<HashMap<String, String>>,
) -> Result<Response, AppError> {
    let mut conn = deadline.connection(&state).await?;
    let work = conn
        .transaction(async |conn| {
            let status = jobs::status(conn, id).await?;
            let Job::Lookup {
                instance_id,
                work_id,
                ..
            } = job_of(&status)?
            else {
                return Err(AppError::NotFound);
            };
            let LookupResult { mut candidates, .. } = result(status.result)?;
            for_work(conn, &mut candidates, work_id).await?;
            let mut stored = match instance_id {
                Some(id) => Some(store::load(conn, id, true).await?),
                None => None,
            };
            let (mut record, mut known) = stored
                .as_ref()
                .map_or_default(|stored| (stored.record.clone(), stored.sources.clone()));
            let mut used = Vec::new();
            for field in fields(work_id.is_some()) {
                let pick = picks.get(field.key()).map_or("current", String::as_str);
                if pick == "none" {
                    record.copy(field, &Record::default());
                    known.remove(field.key());
                } else if pick != "current" {
                    let candidate = picked(&candidates, pick, field.label())?;
                    record.copy(field, &candidate.record);
                    known.insert(field.key().to_owned(), candidate.source.clone());
                    if !used.contains(&candidate) {
                        used.push(candidate);
                    }
                }
            }
            let cover = match picks.get(COVER).map_or("current", String::as_str) {
                "current" => None,
                "none" => Some(None),
                pick => {
                    let candidate = picked(&candidates, pick, "Cover")?;
                    Some(cover_of(&state, candidate))
                }
            };
            if record.title.is_empty() && work_id.is_none() {
                return Err(AppError::Validation("Choose a title.".to_owned()));
            }

            let instance_id = if let Some(stored) = &mut stored {
                stored.record = record;
                stored.sources = known;
                store::update(conn, stored).await?;
                stored.instance_id
            } else {
                if !store::matching(conn, &record).await?.is_empty() {
                    return Err(AppError::Conflict(
                        "The library already has an edition with this ISBN or LCCN. Search for it \
                         to add another copy."
                            .to_owned(),
                    ));
                }
                store::create(conn, &record, &known, work_id).await?
            };
            for candidate in used {
                store::keep_original(conn, instance_id, candidate).await?;
            }
            match cover {
                None => {}
                Some(None) => covers::set(conn, instance_id, None).await?,
                Some(Some(url)) => {
                    jobs::add(conn, &Job::Cover { instance_id, url }).await?;
                }
            }
            Ok(store::load(conn, instance_id, false).await?.work_id)
        })
        .await?;
    // In case there is a cover to download.
    state.new_job.notify_one();
    Ok(Redirect::to(&format!("/works/{work}")).into_response())
}

//! Downloads, and matching files in the bucket to the catalogue.

use askama::Template;
use axum::{
    Extension, Router,
    extract::State,
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use diesel::prelude::*;
use diesel_async::{AsyncConnection, AsyncPgConnection, RunQueryDsl};
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

use super::{browse::format_size, ids::Table, lookup, pages};
use crate::{
    AppError, AppState,
    auth::User,
    catalogue::{Candidate, store},
    covers,
    db::Deadline,
    extract::{Form, Path, Query},
    files::{self, UploadForm},
    jobs::Job,
    schema::{digital_files, instances, works},
};

pub fn members() -> Router<AppState> {
    Router::new().route("/files/{id}", get(download))
}

pub fn librarians() -> Router<AppState> {
    Router::new()
        .route("/files", get(review))
        .route("/files/scan", post(scan))
        .route("/files/upload", get(upload_form))
        .route("/files/uploaded", get(uploaded))
        .route("/files/{id}/attach", post(attach))
        .route("/files/{id}/create", post(create))
        .route("/files/{id}/ignore", post(ignore))
        .route("/files/{id}/delete", get(confirm_delete).post(delete))
}

pub async fn download(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    user: User,
    Path(uuid): Path<Uuid>,
) -> Result<Response, AppError> {
    let files = state.files.as_ref().ok_or(AppError::NotFound)?;
    let (key, instance_id): (String, Option<i64>) = {
        let mut conn = deadline.connection(&state).await?;
        digital_files::table
            .filter(digital_files::uuid.eq(uuid))
            .filter(digital_files::present)
            .select((digital_files::object_key, digital_files::instance_id))
            .first(&mut conn)
            .await
            .optional()?
            .ok_or(AppError::NotFound)?
    };
    // Files that nobody has reviewed yet may not be meant for members.
    if instance_id.is_none() && !user.librarian {
        return Err(AppError::NotFound);
    }
    let link = files.link(&key).await?;
    Ok(Redirect::temporary(link.as_str()).into_response())
}

#[derive(Template)]
#[template(path = "files.html")]
struct FilesPage {
    user: Option<User>,
    enabled: bool,
    files: Vec<Unmatched>,
}

struct Unmatched {
    uuid: Uuid,
    key: String,
    size: String,
    title: String,
    contributors: String,
}

async fn review(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    user: User,
) -> Result<Response, AppError> {
    let mut conn = deadline.connection(&state).await?;
    let rows: Vec<(Uuid, String, i64, Option<Value>)> = digital_files::table
        .filter(digital_files::instance_id.is_null())
        .filter(digital_files::present)
        .filter(digital_files::ignored.eq(false))
        .order(digital_files::object_key)
        .limit(100)
        .select((
            digital_files::uuid,
            digital_files::object_key,
            digital_files::size,
            digital_files::candidate,
        ))
        .load(&mut conn)
        .await?;
    let files = rows
        .into_iter()
        .map(|(uuid, key, size, candidate)| {
            let record = candidate
                .and_then(|value| serde_json::from_value::<Candidate>(value).ok())
                .map_or_default(|candidate| candidate.record);
            let names: Vec<_> = record
                .contributors
                .iter()
                .map(|c| c.name.as_str())
                .collect();
            Unmatched {
                uuid,
                key,
                size: format_size(size),
                contributors: names.join("; "),
                title: record.title,
            }
        })
        .collect();
    pages::render(&FilesPage {
        user: Some(user),
        enabled: state.files.is_some(),
        files,
    })
}

async fn scan(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    _: User,
) -> Result<Response, AppError> {
    if state.files.is_none() {
        return Err(no_bucket());
    }
    lookup::queue(&state, deadline, &Job::Scan).await
}

fn no_bucket() -> AppError {
    AppError::Conflict("No bucket is set up.".to_owned())
}

#[derive(Template)]
#[template(path = "upload.html")]
struct UploadPage {
    user: Option<User>,
    /// The title and number of the edition that the file is for
    edition: Option<(String, i64)>,
    form: UploadForm,
    accept: String,
}

#[derive(Deserialize)]
struct Target {
    instance: Option<Uuid>,
}

async fn upload_form(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    user: User,
    Query(target): Query<Target>,
) -> Result<Response, AppError> {
    let bucket = state.files.as_ref().ok_or_else(no_bucket)?;
    let edition = match target.instance {
        Some(uuid) => {
            let mut conn = deadline.connection(&state).await?;
            let id = Table::Instances.id(&mut conn, uuid).await?;
            let stored = store::load(&mut conn, id, false).await?;
            Some((stored.record.title, id))
        }
        None => None,
    };
    let redirect = state
        .config
        .public_url
        .join("/files/uploaded")
        .map_err(anyhow::Error::new)?;
    let form = bucket.upload_form(&redirect, target.instance).await?;
    let origin = form.action.origin().ascii_serialization();
    let page = UploadPage {
        user: Some(user),
        edition,
        form,
        accept: files::accepted(),
    };
    pages::render_with_form_to(&page, &origin)
}

#[derive(Deserialize)]
struct Uploaded {
    key: String,
}

/// Where the bucket sends the browser after an upload.
///
/// Other sites can link here too, but that does no more than a scan would. In particular, only the
/// file's folder decides which edition it belongs to.
async fn uploaded(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    user: User,
    Query(uploaded): Query<Uploaded>,
) -> Result<Response, AppError> {
    if files::media_type(&uploaded.key).is_none() {
        return Err(AppError::Validation(format!(
            "The file is in the bucket, but the library only lists these kinds: {}.",
            files::accepted().replace(',', ", ")
        )));
    }
    let bucket = state.files.as_ref().ok_or_else(no_bucket)?;
    if let Ok(key) = object_store::path::Path::parse(&uploaded.key)
        && let Some(instance) = bucket.edition(&key)
        && files::add(&state, &key).await?
    {
        let mut conn = deadline.connection(&state).await?;
        let work: Option<Uuid> = instances::table
            .inner_join(works::table)
            .filter(instances::uuid.eq(instance))
            .select(works::uuid)
            .first(&mut conn)
            .await
            .optional()?;
        // Without its edition, the file waits for review.
        let page = work.map_or_else(|| "/files".to_owned(), |uuid| format!("/works/{uuid}"));
        return Ok(Redirect::to(&page).into_response());
    }
    scan(State(state), Extension(deadline), user).await
}

#[derive(Deserialize)]
struct Attach {
    /// An edition's number
    instance: String,
}

async fn attach(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    _: User,
    Path(uuid): Path<Uuid>,
    Form(form): Form<Attach>,
) -> Result<Response, AppError> {
    let mut conn = deadline.connection(&state).await?;
    let id = Table::DigitalFiles.id(&mut conn, uuid).await?;
    let known = match form.instance.trim().parse::<i64>() {
        Ok(number) => instances::table
            .find(number)
            .select(instances::id)
            .first::<i64>(&mut conn)
            .await
            .optional()?,
        Err(_) => None,
    };
    let instance_id = known.ok_or_else(|| {
        AppError::Validation("No edition has this number. It is shown on the work’s page.".into())
    })?;
    let updated = diesel::update(digital_files::table.find(id))
        .set((
            digital_files::instance_id.eq(instance_id),
            digital_files::ignored.eq(false),
        ))
        .execute(&mut conn)
        .await?;
    if updated == 0 {
        return Err(AppError::NotFound);
    }
    covers::use_from_file(&mut conn, id, None).await?;
    Ok(Redirect::to("/files").into_response())
}

/// Adds a work from the metadata inside the file.
async fn create(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    _: User,
    Path(uuid): Path<Uuid>,
) -> Result<Response, AppError> {
    let mut conn = deadline.connection(&state).await?;
    let id = Table::DigitalFiles.id(&mut conn, uuid).await?;
    let work = conn
        .transaction(async |conn| {
            let candidate: Option<Value> = digital_files::table
                .find(id)
                // Otherwise, a double click would add it twice.
                .filter(digital_files::instance_id.is_null())
                .select(digital_files::candidate)
                .for_update()
                .first(conn)
                .await
                .optional()?
                .ok_or(AppError::NotFound)?;
            let candidate: Candidate = candidate
                .map(serde_json::from_value)
                .transpose()
                .map_err(anyhow::Error::new)?
                .ok_or_else(|| AppError::Conflict("This file has no title inside it.".into()))?;
            let sources = store::all_from(&candidate.record, &candidate.source);
            let instance_id = store::create(conn, &candidate.record, &sources, None).await?;
            store::keep_original(conn, instance_id, &candidate).await?;
            diesel::update(digital_files::table.find(id))
                .set(digital_files::instance_id.eq(instance_id))
                .execute(conn)
                .await?;
            covers::use_from_file(conn, id, None).await?;
            Ok::<_, AppError>(store::load(conn, instance_id, false).await?.work_uuid)
        })
        .await?;
    Ok(Redirect::to(&format!("/works/{work}")).into_response())
}

async fn ignore(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    _: User,
    Path(uuid): Path<Uuid>,
) -> Result<Response, AppError> {
    let mut conn = deadline.connection(&state).await?;
    let id = Table::DigitalFiles.id(&mut conn, uuid).await?;
    diesel::update(digital_files::table.find(id))
        .set(digital_files::ignored.eq(true))
        .execute(&mut conn)
        .await?;
    Ok(Redirect::to("/files").into_response())
}

#[derive(Template)]
#[template(path = "delete_file.html")]
struct DeletePage {
    user: Option<User>,
    uuid: Uuid,
    key: String,
    size: String,
    /// The UUID and title of the work that the file belongs to
    work: Option<(Uuid, String)>,
    back: String,
}

async fn confirm_delete(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    user: User,
    Path(uuid): Path<Uuid>,
) -> Result<Response, AppError> {
    if state.files.is_none() {
        return Err(no_bucket());
    }
    let mut conn = deadline.connection(&state).await?;
    let (key, size, work) = find(&mut conn, uuid).await?;
    pages::render(&DeletePage {
        user: Some(user),
        uuid,
        key,
        size: format_size(size),
        back: page_with(work.as_ref()),
        work,
    })
}

async fn delete(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    _: User,
    Path(uuid): Path<Uuid>,
) -> Result<Response, AppError> {
    let bucket = state.files.as_ref().ok_or_else(no_bucket)?;
    let (key, _, work) = {
        let mut conn = deadline.connection(&state).await?;
        find(&mut conn, uuid).await?
    };
    // First, because a scan would find the file again if only its row were deleted.
    bucket.delete(&key).await?;
    let mut conn = deadline.connection(&state).await?;
    diesel::delete(digital_files::table.filter(digital_files::uuid.eq(uuid)))
        .execute(&mut conn)
        .await?;
    Ok(Redirect::to(&page_with(work.as_ref())).into_response())
}

/// Returns a file's key and size, and the UUID and title of its work.
async fn find(
    conn: &mut AsyncPgConnection,
    uuid: Uuid,
) -> Result<(String, i64, Option<(Uuid, String)>), AppError> {
    digital_files::table
        .left_join(instances::table.inner_join(works::table))
        .filter(digital_files::uuid.eq(uuid))
        .select((
            digital_files::object_key,
            digital_files::size,
            (works::uuid, works::title).nullable(),
        ))
        .first(conn)
        .await
        .optional()?
        .ok_or(AppError::NotFound)
}

/// The page that lists a file.
fn page_with(work: Option<&(Uuid, String)>) -> String {
    work.map_or_else(|| "/files".to_owned(), |(uuid, _)| format!("/works/{uuid}"))
}

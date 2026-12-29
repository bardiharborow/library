//! Downloads, and matching files in the bucket to the catalogue.

use askama::Template;
use axum::{
    Extension, Router,
    extract::State,
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use diesel::prelude::*;
use diesel_async::{AsyncConnection, RunQueryDsl};
use serde::Deserialize;
use serde_json::Value;

use super::{browse::format_size, lookup, pages};
use crate::{
    AppError, AppState,
    auth::User,
    catalogue::{Candidate, store},
    db::Deadline,
    extract::{Form, Path},
    jobs::Job,
    schema::{digital_files, instances},
};

pub fn members() -> Router<AppState> {
    Router::new().route("/files/{id}", get(download))
}

pub fn librarians() -> Router<AppState> {
    Router::new()
        .route("/files", get(review))
        .route("/files/scan", post(scan))
        .route("/files/{id}/attach", post(attach))
        .route("/files/{id}/create", post(create))
        .route("/files/{id}/ignore", post(ignore))
}

pub async fn download(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    user: User,
    Path(id): Path<i64>,
) -> Result<Response, AppError> {
    let files = state.files.as_ref().ok_or(AppError::NotFound)?;
    let (key, instance_id): (String, Option<i64>) = {
        let mut conn = deadline.connection(&state).await?;
        digital_files::table
            .find(id)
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
    id: i64,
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
    let rows: Vec<(i64, String, i64, Option<Value>)> = digital_files::table
        .filter(digital_files::instance_id.is_null())
        .filter(digital_files::present)
        .filter(digital_files::ignored.eq(false))
        .order(digital_files::object_key)
        .limit(100)
        .select((
            digital_files::id,
            digital_files::object_key,
            digital_files::size,
            digital_files::candidate,
        ))
        .load(&mut conn)
        .await?;
    let files = rows
        .into_iter()
        .map(|(id, key, size, candidate)| {
            let record = candidate
                .and_then(|value| serde_json::from_value::<Candidate>(value).ok())
                .map_or_default(|candidate| candidate.record);
            let names: Vec<_> = record
                .contributors
                .iter()
                .map(|c| c.name.as_str())
                .collect();
            Unmatched {
                id,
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
        return Err(AppError::Conflict("No bucket is set up.".to_owned()));
    }
    lookup::queue(&state, deadline, &Job::Scan).await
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
    Path(id): Path<i64>,
    Form(form): Form<Attach>,
) -> Result<Response, AppError> {
    let mut conn = deadline.connection(&state).await?;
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
    Ok(Redirect::to("/files").into_response())
}

/// Adds a work from the metadata inside the file.
async fn create(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    _: User,
    Path(id): Path<i64>,
) -> Result<Response, AppError> {
    let mut conn = deadline.connection(&state).await?;
    let work_id = conn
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
            Ok::<_, AppError>(store::load(conn, instance_id, false).await?.work_id)
        })
        .await?;
    Ok(Redirect::to(&format!("/works/{work_id}")).into_response())
}

async fn ignore(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    _: User,
    Path(id): Path<i64>,
) -> Result<Response, AppError> {
    let mut conn = deadline.connection(&state).await?;
    diesel::update(digital_files::table.find(id))
        .set(digital_files::ignored.eq(true))
        .execute(&mut conn)
        .await?;
    Ok(Redirect::to("/files").into_response())
}

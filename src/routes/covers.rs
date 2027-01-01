//! Showing covers, and choosing them by hand.

use askama::Template;
use axum::{
    Extension, Router,
    extract::{DefaultBodyLimit, State},
    http::header,
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use diesel::prelude::*;
use diesel_async::{AsyncConnection, RunQueryDsl};
use uuid::Uuid;

use super::{ids::Table, pages};
use crate::{
    AppError, AppState,
    auth::User,
    catalogue::store,
    covers::{self, MAX_FILE},
    db::Deadline,
    extract::{Path, Upload},
    schema::{covers as covers_table, instances},
};

pub fn members() -> Router<AppState> {
    Router::new().route("/covers/{id}", get(show))
}

pub fn librarians() -> Router<AppState> {
    Router::new()
        .route(
            "/instances/{id}/cover",
            get(form)
                .post(upload)
                // The rest of the form needs a little space too.
                .layer(DefaultBodyLimit::max(MAX_FILE + 4096)),
        )
        .route("/instances/{id}/cover/delete", post(delete))
}

pub async fn show(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    _: User,
    Path(uuid): Path<Uuid>,
) -> Result<Response, AppError> {
    let mut conn = deadline.connection(&state).await?;
    // Those of files that nobody has reviewed yet may not be meant for members.
    let jpeg: Vec<u8> = covers_table::table
        .inner_join(instances::table)
        .filter(covers_table::uuid.eq(uuid))
        .select(covers_table::jpeg)
        .first(&mut conn)
        .await
        .optional()?
        .ok_or(AppError::NotFound)?;
    let headers = [
        (header::CONTENT_TYPE, "image/jpeg"),
        // A new picture gets a new UUID.
        (
            header::CACHE_CONTROL,
            "private, max-age=31536000, immutable",
        ),
    ];
    Ok((headers, jpeg).into_response())
}

#[derive(Template)]
#[template(path = "cover.html")]
struct CoverPage {
    user: Option<User>,
    instance: Uuid,
    title: String,
    number: i64,
    cover: Option<Uuid>,
}

async fn form(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    user: User,
    Path(uuid): Path<Uuid>,
) -> Result<Response, AppError> {
    let mut conn = deadline.connection(&state).await?;
    let id = Table::Instances.id(&mut conn, uuid).await?;
    let stored = store::load(&mut conn, id, false).await?;
    pages::render(&CoverPage {
        user: Some(user),
        instance: uuid,
        title: stored.record.title,
        number: id,
        cover: stored.cover,
    })
}

async fn upload(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    _: User,
    Path(uuid): Path<Uuid>,
    Upload(file): Upload,
) -> Result<Response, AppError> {
    let jpeg = covers::convert(file.into()).await.map_err(|error| {
        tracing::info!("a cover was refused: {error:#}");
        AppError::Validation(
            "This picture can’t be read. Choose a JPEG, PNG, GIF or WebP file of up to 33 megapixels."
                .to_owned(),
        )
    })?;
    change(&state, deadline, uuid, Some(jpeg)).await
}

async fn delete(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    _: User,
    Path(uuid): Path<Uuid>,
) -> Result<Response, AppError> {
    change(&state, deadline, uuid, None).await
}

async fn change(
    state: &AppState,
    deadline: Deadline,
    uuid: Uuid,
    jpeg: Option<Vec<u8>>,
) -> Result<Response, AppError> {
    let mut conn = deadline.connection(state).await?;
    let id = Table::Instances.id(&mut conn, uuid).await?;
    let work = conn
        .transaction(async |conn| {
            let cover = match jpeg {
                Some(jpeg) => Some(covers::add(conn, &jpeg).await?),
                None => None,
            };
            covers::set(conn, id, cover).await?;
            Ok::<_, AppError>(store::load(conn, id, false).await?.work_uuid)
        })
        .await?;
    Ok(Redirect::to(&format!("/works/{work}")).into_response())
}

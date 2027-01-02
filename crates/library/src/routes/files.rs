//! Sending files to the library, and looking after those it has.

use askama::Template;
use axum::{
    Router,
    extract::{RawQuery, State},
    http::{Method, StatusCode},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use diesel_async::{AsyncConnection, AsyncPgConnection};
use uuid::Uuid;

use super::pages::{self, Shell, pages};
use crate::{
    AppError, AppState,
    auth::User,
    db::Conn,
    error::FieldError,
    extract::{Fields, Path},
    files::{
        assets::{self, Asset},
        exports::{self, Export},
        uploads::{self, NewUpload, Purpose, Upload},
    },
    filters,
    graph::Author,
    s3::UploadForm,
    sql::sql,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/uploads", get(list))
        .route("/uploads/new", get(new).post(request))
        .route("/uploads/{id}", get(show))
        .route("/uploads/{id}/sent", get(sent))
        .route("/uploads/{id}/accept", post(accept))
        .route("/uploads/{id}/reject", post(reject))
        .route("/exports", get(all_exports).post(export))
        .route("/exports/{id}/file", get(download))
        .route("/assets/{id}", get(asset))
        .route("/assets/{id}/withdraw", post(withdraw))
        .route("/assets/{id}/restore", post(restore))
        .route("/assets/{id}/purge", post(purge))
        .route("/instances/{id}/cover/remove", post(remove_cover))
}

#[derive(Template)]
#[template(path = "upload_new.html")]
struct NewPage {
    shell: Shell,
    purpose: Purpose,
    instance: String,
    formats: Vec<(&'static str, &'static str)>,
    max_size: u64,
    errors: Vec<FieldError>,
}

#[derive(Template)]
#[template(path = "upload_send.html")]
struct Send {
    shell: Shell,
    upload: Upload,
    form: UploadForm,
    extension: &'static str,
    minutes: u64,
    expires: i64,
}

#[derive(Template)]
#[template(path = "upload.html")]
struct Shown {
    shell: Shell,
    upload: Upload,
    work: Option<String>,
}

#[derive(Template)]
#[template(path = "uploads.html")]
struct Uploads {
    shell: Shell,
    uploads: Vec<Upload>,
}

#[derive(Template)]
#[template(path = "exports.html")]
struct Exports {
    shell: Shell,
    exports: Vec<Export>,
}

#[derive(Template)]
#[template(path = "asset.html")]
struct AssetPage {
    shell: Shell,
    asset: Asset,
    title: String,
    errors: Vec<FieldError>,
}
pages!(NewPage, Send, Shown, Uploads, Exports, AssetPage);

fn what(purpose: Purpose) -> &'static str {
    match purpose {
        Purpose::Book => "a digital book",
        Purpose::Cover => "a cover",
        Purpose::Rdf => "descriptions as RDF",
        Purpose::Copies => "a list of copies",
        Purpose::Moves => "a list of moves",
    }
}

fn new_page(
    state: &AppState,
    shell: Shell,
    purpose: &str,
    instance: String,
) -> Result<NewPage, AppError> {
    let purpose = Purpose::parse(purpose).ok_or(AppError::NotFound)?;
    state.bucket()?;
    let storage = state.config.storage.as_ref().ok_or(AppError::NotFound)?;
    Ok(NewPage {
        shell,
        purpose,
        instance,
        formats: purpose.formats(),
        max_size: purpose.max_size(storage),
        errors: Vec::new(),
    })
}

async fn new(
    State(state): State<AppState>,
    shell: Shell,
    RawQuery(raw): RawQuery,
) -> Result<Response, AppError> {
    let raw = raw.unwrap_or_default();
    let param = |name: &str| {
        url::form_urlencoded::parse(raw.as_bytes())
            .find(|(key, _)| key == name)
            .map_or_default(|(_, value)| value.into_owned())
    };
    pages::render(&new_page(
        &state,
        shell,
        &param("purpose"),
        param("instance"),
    )?)
}

/// The bucket only takes what was announced, so the type comes first and the file second.
async fn request(
    State(state): State<AppState>,
    shell: Shell,
    user: User,
    Conn(mut conn): Conn,
    fields: Fields,
) -> Result<Response, AppError> {
    let mut page = new_page(
        &state,
        shell,
        fields.get("purpose"),
        fields.get("instance").to_owned(),
    )?;
    let new = NewUpload {
        purpose: page.purpose,
        media_type: fields.get("mediaType").to_owned(),
        instance: Some(page.instance.clone()).filter(|instance| !instance.is_empty()),
        file_name: String::new(),
        size: None,
    };
    match uploads::request(&state, &mut conn, user.id, &new, true).await {
        Ok((upload, form)) => {
            let extension = page
                .formats
                .iter()
                .find(|(media_type, _)| *media_type == upload.media_type)
                .map_or("", |(_, extension)| extension);
            let minutes = state
                .config
                .storage
                .as_ref()
                .map_or(0, |storage| storage.upload_form.as_secs() / 60);
            let expires = upload.expires_at.unix_timestamp();
            pages::render_draft(&Send {
                shell: page.shell.with_uploads(),
                upload,
                form,
                extension,
                minutes,
                expires,
            })
        }
        Err(error) => {
            let (status, errors) = pages::form_errors(error)?;
            page.errors = errors;
            pages::render_with(status, &page)
        }
    }
}

/// The bucket sends the browser here once it has the file.
async fn sent(Path(id): Path<Uuid>, Conn(mut conn): Conn) -> Result<Response, AppError> {
    uploads::sent(&mut conn, id).await?;
    Ok(Redirect::to(&format!("/uploads/{id}")).into_response())
}

async fn show(
    shell: Shell,
    Path(id): Path<Uuid>,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    let upload = uploads::get(&mut conn, id).await?;
    if upload.state == "accepted"
        && matches!(
            upload.purpose,
            Purpose::Rdf | Purpose::Copies | Purpose::Moves
        )
    {
        return Ok(Redirect::to(&format!("/imports/{}", upload.result)).into_response());
    }
    let work = match &upload.instance_id {
        Some(instance) => {
            sql("SELECT work_id FROM instances WHERE id = $1")
                .bind(instance)
                .value(&mut conn)
                .await?
        }
        None => None,
    };
    pages::render(&Shown {
        shell,
        upload,
        work,
    })
}

async fn list(shell: Shell, Conn(mut conn): Conn) -> Result<Response, AppError> {
    pages::render(&Uploads {
        shell,
        uploads: uploads::list(&mut conn).await?,
    })
}

async fn accept(
    user: User,
    Path(id): Path<Uuid>,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    conn.transaction(async |conn| uploads::accept(conn, id, user.id).await)
        .await?;
    Ok(Redirect::to(&format!("/uploads/{id}")).into_response())
}

async fn reject(
    Path(id): Path<Uuid>,
    Conn(mut conn): Conn,
    fields: Fields,
) -> Result<Response, AppError> {
    uploads::reject(&mut conn, id, fields.get("reason")).await?;
    Ok(Redirect::to(&format!("/uploads/{id}")).into_response())
}

async fn all_exports(shell: Shell, user: User, Conn(mut conn): Conn) -> Result<Response, AppError> {
    pages::render(&Exports {
        shell,
        exports: exports::list(&mut conn, user.id).await?,
    })
}

async fn export(
    State(state): State<AppState>,
    user: User,
    Conn(mut conn): Conn,
    fields: Fields,
) -> Result<Response, AppError> {
    conn.transaction(async |conn| {
        exports::request(&state, conn, user.id, fields.get("kind")).await
    })
    .await?;
    Ok(Redirect::to("/exports").into_response())
}

async fn download(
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

async fn asset_page(
    conn: &mut AsyncPgConnection,
    shell: Shell,
    id: &str,
) -> Result<AssetPage, AppError> {
    let work: Option<String> =
        sql("SELECT work_id FROM assets JOIN items ON items.id = item_id JOIN instances ON instances.id = instance_id WHERE assets.id = $1")
            .bind(id)
            .value(conn)
            .await?;
    let work = work.ok_or(AppError::NotFound)?;
    let asset = assets::of_work(conn, &work, true)
        .await?
        .into_iter()
        .find(|asset| asset.id == id)
        .ok_or(AppError::NotFound)?;
    let title: Option<String> = sql("SELECT title FROM search_documents WHERE work_id = $1")
        .bind(&work)
        .value(conn)
        .await?;
    Ok(AssetPage {
        shell,
        asset,
        title: title.unwrap_or_default(),
        errors: Vec::new(),
    })
}

async fn asset(
    shell: Shell,
    Path(id): Path<String>,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    pages::render(&asset_page(&mut conn, shell, &id).await?)
}

async fn back(
    conn: &mut AsyncPgConnection,
    shell: Shell,
    id: &str,
    result: Result<(), AppError>,
) -> Result<Response, AppError> {
    match result {
        Ok(()) => Ok(Redirect::to(&format!("/assets/{id}")).into_response()),
        Err(error) => {
            let (status, errors) = pages::form_errors(error)?;
            pages::render_with(
                status,
                &AssetPage {
                    errors,
                    ..asset_page(conn, shell, id).await?
                },
            )
        }
    }
}

async fn withdraw(
    State(state): State<AppState>,
    shell: Shell,
    user: User,
    Path(id): Path<String>,
    Conn(mut conn): Conn,
    fields: Fields,
) -> Result<Response, AppError> {
    let (origin, author, reason) = (
        &state.config.public_url,
        Author::staff(user.id),
        fields.get("reason"),
    );
    let result = conn
        .transaction(async |conn| assets::withdraw(conn, origin, author, &id, reason).await)
        .await;
    back(&mut conn, shell, &id, result).await
}

async fn restore(
    State(state): State<AppState>,
    shell: Shell,
    user: User,
    Path(id): Path<String>,
    Conn(mut conn): Conn,
    fields: Fields,
) -> Result<Response, AppError> {
    let (origin, author, reason) = (
        &state.config.public_url,
        Author::staff(user.id),
        fields.get("reason"),
    );
    let result = conn
        .transaction(async |conn| assets::restore(conn, origin, author, &id, reason).await)
        .await;
    back(&mut conn, shell, &id, result).await
}

async fn purge(
    shell: Shell,
    user: User,
    Path(id): Path<String>,
    Conn(mut conn): Conn,
    fields: Fields,
) -> Result<Response, AppError> {
    if fields.get("confirm") != id {
        let errors = vec![FieldError::new("confirm", "Type the file’s ID to confirm.")];
        let page = asset_page(&mut conn, shell, &id).await?;
        return pages::render_with(
            StatusCode::UNPROCESSABLE_ENTITY,
            &AssetPage { errors, ..page },
        );
    }
    match assets::purge(&mut conn, user.id, &id, fields.get("reason")).await {
        Ok(job) => Ok(Redirect::to(&format!("/jobs/{job}")).into_response()),
        Err(error) => back(&mut conn, shell, &id, Err(error)).await,
    }
}

async fn remove_cover(Path(id): Path<String>, Conn(mut conn): Conn) -> Result<Response, AppError> {
    assets::remove_cover(&mut conn, &id).await?;
    Ok(Redirect::to(&format!("/id/{id}")).into_response())
}

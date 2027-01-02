//! Lists that librarians put together.

use askama::Template;
use axum::{
    Router,
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use diesel_async::AsyncConnection;

use super::pages::{self, Shell, pages};
use crate::{
    AppError, AppState,
    auth::User,
    catalogue::collections::{self, Collection},
    db::Conn,
    error::FieldError,
    extract::{Fields, Path},
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/collections", get(list).post(create))
        .route("/collections/{id}", get(edit).post(save))
        .route("/collections/{id}/delete", post(delete))
        .route("/works/{id}/collections", post(assign))
}

#[derive(Template)]
#[template(path = "collections.html")]
#[expect(clippy::struct_field_names, reason = "named as in the template")]
struct Collections {
    shell: Shell,
    collections: Vec<Collection>,
    /// The one that is being changed
    id: String,
    name: String,
    description: String,
    hidden: bool,
    errors: Vec<FieldError>,
}
pages!(Collections);

async fn list(shell: Shell, Conn(mut conn): Conn) -> Result<Response, AppError> {
    let (id, name, description, errors) = (String::new(), String::new(), String::new(), Vec::new());
    pages::render(&Collections {
        shell,
        collections: collections::list(&mut conn, true).await?,
        id,
        name,
        description,
        hidden: false,
        errors,
    })
}

async fn edit(
    shell: Shell,
    Path(id): Path<String>,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    let one = collections::get(&mut conn, &id, true).await?;
    let errors = Vec::new();
    let (name, description, hidden) = (one.name, one.description, one.librarians_only);
    pages::render(&Collections {
        shell,
        collections: Vec::new(),
        id,
        name,
        description,
        hidden,
        errors,
    })
}

async fn create(
    shell: Shell,
    user: User,
    conn: Conn,
    fields: Fields,
) -> Result<Response, AppError> {
    store(shell, user, conn, fields, None).await
}

async fn save(
    shell: Shell,
    user: User,
    Path(id): Path<String>,
    conn: Conn,
    fields: Fields,
) -> Result<Response, AppError> {
    store(shell, user, conn, fields, Some(id)).await
}

async fn store(
    shell: Shell,
    user: User,
    Conn(mut conn): Conn,
    fields: Fields,
    id: Option<String>,
) -> Result<Response, AppError> {
    let (name, description, hidden) = (
        fields.get("name"),
        fields.get("description"),
        fields.has("librariansOnly"),
    );
    let result = conn
        .transaction(async |conn| {
            collections::save(conn, user.id, id.as_deref(), name, description, hidden).await
        })
        .await;
    match result {
        Ok(_) => Ok(Redirect::to("/collections").into_response()),
        Err(error) => {
            let (status, errors) = pages::form_errors(error)?;
            let collections = if id.is_some() {
                Vec::new()
            } else {
                collections::list(&mut conn, true).await?
            };
            let (name, description) = (name.to_owned(), description.to_owned());
            pages::render_with(
                status,
                &Collections {
                    shell,
                    collections,
                    id: id.unwrap_or_default(),
                    name,
                    description,
                    hidden,
                    errors,
                },
            )
        }
    }
}

async fn delete(
    user: User,
    Path(id): Path<String>,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    conn.transaction(async |conn| collections::delete(conn, user.id, &id).await)
        .await?;
    Ok(Redirect::to("/collections").into_response())
}

async fn assign(
    user: User,
    Path(id): Path<String>,
    Conn(mut conn): Conn,
    fields: Fields,
) -> Result<Response, AppError> {
    let ids: Vec<String> = fields.all("collection").map(str::to_owned).collect();
    conn.transaction(async |conn| collections::assign(conn, user.id, &id, &ids).await)
        .await?;
    Ok(Redirect::to(&format!("/id/{id}")).into_response())
}

//! Choosing how a person is shown, and merging duplicates.

use askama::Template;
use axum::{
    Extension, Router,
    extract::State,
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use diesel_async::AsyncConnection;
use serde::Deserialize;
use uuid::Uuid;

use super::pages;
use crate::{
    AppError, AppState,
    auth::User,
    catalogue::{
        agents::{self, Agent, Alike},
        record::clean,
    },
    db::Deadline,
    extract::{Form, Path},
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/agents/{id}/edit", get(edit).post(rename))
        .route("/agents/{id}/merge", post(merge))
        .route("/agents/{id}/separate", post(separate))
}

#[derive(Template)]
#[template(path = "agent.html")]
struct AgentPage {
    user: Option<User>,
    agent: Agent,
    alike: Vec<Alike>,
    merged: Vec<(Uuid, String)>,
}

async fn edit(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    user: User,
    Path(uuid): Path<Uuid>,
) -> Result<Response, AppError> {
    let mut conn = deadline.connection(&state).await?;
    let agent = agents::find(&mut conn, uuid).await?;
    pages::render(&AgentPage {
        user: Some(user),
        alike: agents::alike(&mut conn, agent.id).await?,
        merged: agents::merged(&mut conn, agent.id).await?,
        agent,
    })
}

#[derive(Deserialize)]
struct NameForm {
    name: String,
}

async fn rename(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    _: User,
    Path(uuid): Path<Uuid>,
    Form(form): Form<NameForm>,
) -> Result<Response, AppError> {
    let mut conn = deadline.connection(&state).await?;
    let agent = agents::find(&mut conn, uuid).await?;
    let name = clean(&form.name, false);
    conn.transaction(async |conn| agents::rename(conn, agent.id, &name).await)
        .await?;
    Ok(Redirect::to(&format!("/agents/{}", agent.uuid)).into_response())
}

#[derive(Deserialize)]
struct OtherForm {
    other: Uuid,
}

async fn merge(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    _: User,
    Path(uuid): Path<Uuid>,
    Form(form): Form<OtherForm>,
) -> Result<Response, AppError> {
    let mut conn = deadline.connection(&state).await?;
    let agent = agents::find(&mut conn, uuid).await?;
    conn.transaction(async |conn| agents::merge(conn, agent.id, form.other).await)
        .await?;
    Ok(Redirect::to(&format!("/agents/{}/edit", agent.uuid)).into_response())
}

async fn separate(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    _: User,
    Path(uuid): Path<Uuid>,
    Form(form): Form<OtherForm>,
) -> Result<Response, AppError> {
    let mut conn = deadline.connection(&state).await?;
    let agent = agents::find(&mut conn, uuid).await?;
    conn.transaction(async |conn| agents::separate(conn, agent.id, form.other).await)
        .await?;
    Ok(Redirect::to(&format!("/agents/{}/edit", agent.uuid)).into_response())
}

//! A member's own loans, holds and app passwords.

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
use time::Date;
use uuid::Uuid;

use super::{ids::Table, pages};
use crate::{
    AppError, AppState, Config,
    auth::{self, User},
    catalogue::record::clean,
    circulation,
    db::Deadline,
    extract::{Form, Path},
    schema::{app_passwords, covers, holds, instances, items, loans, works},
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/account", get(account))
        .route("/account/app-passwords", post(add_password))
        .route("/account/app-passwords/{id}/delete", post(delete_password))
        .route("/loans/{id}/renew", post(renew))
        .route("/instances/{id}/hold", post(place_hold))
        .route("/holds/{id}/cancel", post(cancel_hold))
}

#[derive(Template)]
#[template(path = "account.html")]
struct AccountPage {
    user: Option<User>,
    loans: Vec<Loan>,
    holds: Vec<Hold>,
    passwords: Vec<(Uuid, String)>,
    /// Only shown once, right after it was made
    new_password: String,
    opds_url: String,
    mcp_url: String,
}

pub struct Loan {
    uuid: Uuid,
    pub work: Uuid,
    cover: Option<Uuid>,
    pub title: String,
    pub due: Date,
    pub late: bool,
    renewable: bool,
}

pub struct Hold {
    uuid: Uuid,
    pub work: Uuid,
    cover: Option<Uuid>,
    pub title: String,
    pub pickup_by: Option<Date>,
}

/// A work, its edition's cover and its title
type Book = (Uuid, Option<Uuid>, String);

/// What the user has on loan, soonest due first.
pub async fn loans(
    conn: &mut AsyncPgConnection,
    config: &Config,
    user: &User,
) -> Result<Vec<Loan>, AppError> {
    let today = circulation::today();
    let on_loan: Vec<(Uuid, Book, Date, i32)> = loans::table
        .inner_join(
            items::table.inner_join(
                instances::table
                    .inner_join(works::table)
                    .left_join(covers::table),
            ),
        )
        .filter(loans::user_id.eq(user.id))
        .filter(loans::returned_on.is_null())
        .order((loans::due_on, loans::id))
        .select((
            loans::uuid,
            (works::uuid, covers::uuid.nullable(), works::title),
            loans::due_on,
            loans::renewals,
        ))
        .load(conn)
        .await?;
    Ok(on_loan
        .into_iter()
        .map(|(uuid, (work, cover, title), due, renewals)| Loan {
            uuid,
            work,
            cover,
            title,
            due,
            late: due < today,
            renewable: renewals < config.max_renewals.into(),
        })
        .collect())
}

/// What the user is waiting for or can pick up, oldest first.
pub async fn holds(conn: &mut AsyncPgConnection, user: &User) -> Result<Vec<Hold>, AppError> {
    let waiting: Vec<(Uuid, Book, Option<Date>)> = holds::table
        .inner_join(
            instances::table
                .inner_join(works::table)
                .left_join(covers::table),
        )
        .filter(holds::user_id.eq(user.id))
        .order(holds::id)
        .select((
            holds::uuid,
            (works::uuid, covers::uuid.nullable(), works::title),
            holds::pickup_by,
        ))
        .load(conn)
        .await?;
    Ok(waiting
        .into_iter()
        .map(|(uuid, (work, cover, title), pickup_by)| Hold {
            uuid,
            work,
            cover,
            title,
            pickup_by,
        })
        .collect())
}

async fn page(
    conn: &mut AsyncPgConnection,
    config: &Config,
    user: User,
    new_password: String,
) -> Result<Response, AppError> {
    let passwords = app_passwords::table
        .filter(app_passwords::user_id.eq(user.id))
        .order(app_passwords::id)
        .select((app_passwords::uuid, app_passwords::label))
        .load(conn)
        .await?;
    pages::render(&AccountPage {
        loans: loans(conn, config, &user).await?,
        holds: holds(conn, &user).await?,
        user: Some(user),
        passwords,
        new_password,
        opds_url: format!("{}opds", config.public_url),
        mcp_url: format!("{}mcp", config.public_url),
    })
}

async fn account(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    user: User,
) -> Result<Response, AppError> {
    let mut conn = deadline.connection(&state).await?;
    page(&mut conn, &state.config, user, String::new()).await
}

#[derive(Deserialize)]
struct NewPassword {
    label: String,
}

async fn add_password(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    user: User,
    Form(form): Form<NewPassword>,
) -> Result<Response, AppError> {
    let label = clean(&form.label, false);
    if label.is_empty() {
        return Err(AppError::Validation(
            "Enter the app’s name, so that you can recognise it later.".to_owned(),
        ));
    }
    let password = auth::new_token();
    let mut conn = deadline.connection(&state).await?;
    diesel::insert_into(app_passwords::table)
        .values((
            app_passwords::token_hash.eq(auth::hash(&password)),
            app_passwords::user_id.eq(user.id),
            app_passwords::label.eq(label),
        ))
        .execute(&mut conn)
        .await?;
    page(&mut conn, &state.config, user, password).await
}

async fn delete_password(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    user: User,
    Path(uuid): Path<Uuid>,
) -> Result<Response, AppError> {
    let mut conn = deadline.connection(&state).await?;
    let own = app_passwords::table
        .filter(app_passwords::uuid.eq(uuid))
        .filter(app_passwords::user_id.eq(user.id));
    if diesel::delete(own).execute(&mut conn).await? == 0 {
        return Err(AppError::NotFound);
    }
    Ok(Redirect::to("/account").into_response())
}

async fn renew(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    user: User,
    Path(uuid): Path<Uuid>,
) -> Result<Response, AppError> {
    let mut conn = deadline.connection(&state).await?;
    let id = Table::Loans.id(&mut conn, uuid).await?;
    conn.transaction(async |conn| {
        circulation::renew(conn, &state.config, id, user.id, circulation::today()).await
    })
    .await?;
    Ok(Redirect::to("/account").into_response())
}

async fn place_hold(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    user: User,
    Path(uuid): Path<Uuid>,
) -> Result<Response, AppError> {
    let mut conn = deadline.connection(&state).await?;
    let id = Table::Instances.id(&mut conn, uuid).await?;
    conn.transaction(async |conn| {
        circulation::place_hold(conn, &state.config, id, user.id, circulation::today()).await
    })
    .await?;
    Ok(Redirect::to("/account").into_response())
}

async fn cancel_hold(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    user: User,
    Path(uuid): Path<Uuid>,
) -> Result<Response, AppError> {
    let mut conn = deadline.connection(&state).await?;
    let id = Table::Holds.id(&mut conn, uuid).await?;
    conn.transaction(async |conn| {
        circulation::cancel_hold(conn, &state.config, id, user.id, circulation::today()).await
    })
    .await?;
    Ok(Redirect::to("/account").into_response())
}

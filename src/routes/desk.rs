//! Where librarians lend copies and take them back.

use askama::Template;
use axum::{
    Extension, Router,
    extract::State,
    response::Response,
    routing::{get, post},
};
use diesel::prelude::*;
use diesel_async::{AsyncConnection, AsyncPgConnection, RunQueryDsl};
use serde::Deserialize;
use time::Date;
use uuid::Uuid;

use super::pages;
use crate::{
    AppError, AppState,
    auth::User,
    circulation,
    db::Deadline,
    extract::Form,
    schema::{holds, instances, items, loans, users, works},
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/desk", get(desk))
        .route("/desk/lend", post(lend))
        .route("/desk/return", post(give_back))
}

#[derive(Template)]
#[template(path = "desk.html")]
struct DeskPage {
    user: Option<User>,
    notice: String,
    error: String,
    /// Who the last copy was lent to, so that they can borrow several
    member: Option<Uuid>,
    members: Vec<(Uuid, String, String)>,
    pickups: Vec<Row>,
    loans: Vec<Row>,
}

struct Row {
    work: Uuid,
    title: String,
    barcode: String,
    member: String,
    date: Date,
    late: bool,
}

async fn page(
    conn: &mut AsyncPgConnection,
    user: User,
    member: Option<Uuid>,
    outcome: Result<String, AppError>,
) -> Result<Response, AppError> {
    let (notice, error) = match outcome {
        Ok(notice) => (notice, String::new()),
        // Shown next to the form, which is quicker to correct than a separate page.
        Err(AppError::Conflict(error) | AppError::Validation(error)) => (String::new(), error),
        Err(error) => return Err(error),
    };
    let today = circulation::today();
    let row = |(work, title, barcode, member, date): (Uuid, String, String, String, Date)| Row {
        work,
        title,
        barcode,
        member,
        late: date < today,
        date,
    };
    let pickups = holds::table
        .inner_join(items::table)
        .inner_join(users::table)
        .inner_join(instances::table.inner_join(works::table))
        .order((holds::pickup_by, holds::created_at, holds::id))
        .select((
            works::id,
            works::full_title,
            items::barcode,
            users::name,
            holds::pickup_by.assume_not_null(),
        ))
        .load(conn)
        .await?;
    let on_loan = loans::table
        .inner_join(items::table.inner_join(instances::table.inner_join(works::table)))
        .inner_join(users::table)
        .filter(loans::returned_on.is_null())
        .order((loans::due_on, loans::lent_on, loans::id))
        .select((
            works::id,
            works::full_title,
            items::barcode,
            users::name,
            loans::due_on,
        ))
        .load(conn)
        .await?;
    let members = users::table
        .order((users::name, users::id))
        .select((users::id, users::name, users::email))
        .load(conn)
        .await?;
    pages::render(&DeskPage {
        user: Some(user),
        notice,
        error,
        member,
        members,
        pickups: pickups.into_iter().map(row).collect(),
        loans: on_loan.into_iter().map(row).collect(),
    })
}

async fn desk(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    user: User,
) -> Result<Response, AppError> {
    let mut conn = deadline.connection(&state).await?;
    page(&mut conn, user, None, Ok(String::new())).await
}

#[derive(Deserialize)]
struct Lend {
    barcode: String,
    member: Uuid,
}

async fn lend(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    user: User,
    Form(form): Form<Lend>,
) -> Result<Response, AppError> {
    let mut conn = deadline.connection(&state).await?;
    let barcode = crate::catalogue::record::clean(&form.barcode, false);
    let due = conn
        .transaction(async |conn| {
            let today = circulation::today();
            circulation::lend(conn, &state.config, &barcode, form.member, today).await
        })
        .await;
    let outcome = due.map(|due| format!("Lent {barcode}. It is due on {due}."));
    page(&mut conn, user, Some(form.member), outcome).await
}

#[derive(Deserialize)]
struct Return {
    barcode: String,
}

async fn give_back(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    user: User,
    Form(form): Form<Return>,
) -> Result<Response, AppError> {
    let mut conn = deadline.connection(&state).await?;
    let barcode = crate::catalogue::record::clean(&form.barcode, false);
    let returned = conn
        .transaction(async |conn| {
            circulation::give_back(conn, &state.config, &barcode, circulation::today()).await
        })
        .await;
    let outcome = returned.map(|returned| match returned.waiting {
        Some(name) => format!("Returned “{}”. Set it aside for {name}.", returned.title),
        None => format!("Returned “{}”.", returned.title),
    });
    page(&mut conn, user, None, outcome).await
}

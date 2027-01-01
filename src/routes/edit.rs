//! Editing records and copies by hand.

use std::collections::HashMap;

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
use uuid::Uuid;

use super::{ids::Table, pages};
use crate::{
    AppError, AppState,
    auth::User,
    catalogue::{
        Field, Record,
        record::{CARRIERS, clean},
        store::{self, MANUAL, Sources, Stored},
    },
    circulation::{self, Item, ItemDetails, STATUSES},
    db::Deadline,
    extract::{Form, Path, Query},
    schema::{instances, items, works},
    sources,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/instances/new", get(new).post(create))
        .route("/instances/{id}/edit", get(edit).post(update))
        .route("/instances/{id}/delete", post(delete))
        .route("/works/{id}/delete", post(delete_work))
        .route("/instances/{id}/items", get(new_item).post(add_item))
        .route("/items/{id}/edit", get(edit_item).post(change_item))
        .route("/items/{id}/delete", post(delete_item))
}

type Values = HashMap<String, String>;

#[derive(Template)]
#[template(path = "edit.html")]
struct EditPage {
    user: Option<User>,
    heading: &'static str,
    action: String,
    /// The instance that can be deleted
    instance: Option<Uuid>,
    groups: Vec<(&'static str, Vec<Input>)>,
    errors: usize,
}

struct Input {
    field: Field,
    value: String,
    error: String,
    source: String,
    carriers: &'static [(&'static str, &'static str)],
}

/// Reads all the fields that were sent. Mistakes are listed with the text as it was typed.
fn read(record: &mut Record, fields: &[Field], values: &Values) -> HashMap<Field, String> {
    let mut errors = HashMap::new();
    for field in fields {
        let value = values.get(field.key()).map_or("", String::as_str);
        if let Err(error) = record.set(*field, value) {
            errors.insert(*field, error);
        }
    }
    errors
}

fn inputs(
    fields: &[Field],
    record: &Record,
    known: &Sources,
    values: Option<&Values>,
    errors: &HashMap<Field, String>,
) -> Vec<Input> {
    fields
        .iter()
        .map(|field| Input {
            field: *field,
            value: match values {
                Some(values) => values.get(field.key()).cloned().unwrap_or_default(),
                None => record.get(*field),
            },
            error: errors.get(field).cloned().unwrap_or_default(),
            source: known
                .get(field.key())
                .map_or_default(|source| sources::label(source).to_owned()),
            carriers: if *field == Field::Carrier {
                CARRIERS
            } else {
                &[]
            },
        })
        .collect()
}

fn groups(
    record: &Record,
    known: &Sources,
    values: Option<&Values>,
    errors: &HashMap<Field, String>,
    with_work: bool,
) -> Vec<(&'static str, Vec<Input>)> {
    let mut groups = Vec::new();
    if with_work {
        let work = inputs(&Field::WORK, record, known, values, errors);
        groups.push(("Work, shared by all its editions", work));
    }
    let instance = inputs(&Field::INSTANCE, record, known, values, errors);
    groups.push(("This edition", instance));
    groups
}

#[derive(Deserialize)]
struct New {
    /// The work to add an edition to
    work: Option<Uuid>,
}

fn new_page(
    user: User,
    work: Option<Uuid>,
    groups: Vec<(&'static str, Vec<Input>)>,
    errors: usize,
) -> EditPage {
    EditPage {
        user: Some(user),
        heading: if work.is_some() {
            "Add an edition"
        } else {
            "Add a work"
        },
        action: work.map_or_else(
            || "/instances/new".to_owned(),
            |id| format!("/instances/new?work={id}"),
        ),
        instance: None,
        groups,
        errors,
    }
}

async fn new(user: User, Query(new): Query<New>) -> Result<Response, AppError> {
    let mut record = Record::default();
    record.carrier.push_str("nc");
    let groups = groups(
        &record,
        &Sources::new(),
        None,
        &HashMap::new(),
        new.work.is_none(),
    );
    pages::render(&new_page(user, new.work, groups, 0))
}

async fn create(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    user: User,
    Query(new): Query<New>,
    Form(values): Form<Values>,
) -> Result<Response, AppError> {
    let mut record = Record::default();
    let mut errors = read(&mut record, &Field::INSTANCE, &values);
    if new.work.is_none() {
        errors.extend(read(&mut record, &Field::WORK, &values));
    }
    if !errors.is_empty() {
        let groups = groups(
            &record,
            &Sources::new(),
            Some(&values),
            &errors,
            new.work.is_none(),
        );
        return pages::render(&new_page(user, new.work, groups, errors.len()));
    }
    let mut conn = deadline.connection(&state).await?;
    let work = conn
        .transaction(async |conn| {
            let work_id = match new.work {
                Some(uuid) => Some(Table::Works.id(conn, uuid).await?),
                None => None,
            };
            let sources = store::all_from(&record, MANUAL);
            let id = store::create(conn, &record, &sources, work_id).await?;
            Ok::<_, AppError>(store::load(conn, id, false).await?.work_uuid)
        })
        .await?;
    Ok(Redirect::to(&format!("/works/{work}")).into_response())
}

async fn edit(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    user: User,
    Path(uuid): Path<Uuid>,
) -> Result<Response, AppError> {
    let mut conn = deadline.connection(&state).await?;
    let id = Table::Instances.id(&mut conn, uuid).await?;
    let stored = store::load(&mut conn, id, false).await?;
    pages::render(&edit_page(user, &stored, None, &HashMap::new()))
}

fn edit_page(
    user: User,
    stored: &Stored,
    values: Option<&Values>,
    errors: &HashMap<Field, String>,
) -> EditPage {
    EditPage {
        user: Some(user),
        heading: "Edit",
        action: format!("/instances/{}/edit", stored.instance_uuid),
        instance: Some(stored.instance_uuid),
        groups: groups(&stored.record, &stored.sources, values, errors, true),
        errors: errors.len(),
    }
}

async fn update(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    user: User,
    Path(uuid): Path<Uuid>,
    Form(values): Form<Values>,
) -> Result<Response, AppError> {
    let mut conn = deadline.connection(&state).await?;
    let id = Table::Instances.id(&mut conn, uuid).await?;
    let result = conn
        .transaction(async |conn| {
            let mut stored = store::load(conn, id, true).await?;
            let fields: Vec<_> = Field::all().collect();
            let mut record = stored.record.clone();
            let errors = read(&mut record, &fields, &values);
            if errors.is_empty() {
                for field in fields {
                    if record.get(field) != stored.record.get(field) {
                        stored
                            .sources
                            .insert(field.key().to_owned(), MANUAL.to_owned());
                    }
                }
                stored.record = record;
                store::update(conn, &stored).await?;
            }
            Ok::<_, AppError>((stored, errors))
        })
        .await?;
    let (stored, errors) = result;
    if errors.is_empty() {
        Ok(Redirect::to(&format!("/works/{}", stored.work_uuid)).into_response())
    } else {
        pages::render(&edit_page(user, &stored, Some(&values), &errors))
    }
}

async fn delete(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    _: User,
    Path(uuid): Path<Uuid>,
) -> Result<Response, AppError> {
    let mut conn = deadline.connection(&state).await?;
    let id = Table::Instances.id(&mut conn, uuid).await?;
    conn.transaction(async |conn| store::delete(conn, id).await)
        .await?;
    Ok(Redirect::to("/").into_response())
}

async fn delete_work(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    _: User,
    Path(uuid): Path<Uuid>,
) -> Result<Response, AppError> {
    let mut conn = deadline.connection(&state).await?;
    let id = Table::Works.id(&mut conn, uuid).await?;
    conn.transaction(async |conn| store::delete_work(conn, id).await)
        .await?;
    Ok(Redirect::to("/").into_response())
}

#[derive(Template)]
#[template(path = "item.html")]
struct ItemPage {
    user: Option<User>,
    heading: &'static str,
    action: String,
    /// The copy that can be deleted
    item: Option<Uuid>,
    title: String,
    barcode: String,
    call_number: String,
    location: String,
    status: String,
    statuses: &'static [(&'static str, &'static str)],
}

#[derive(Deserialize)]
struct ItemForm {
    barcode: String,
    call_number: String,
    location: String,
    status: String,
}

impl From<ItemForm> for ItemDetails {
    fn from(form: ItemForm) -> Self {
        Self {
            barcode: clean(&form.barcode, false),
            call_number: clean(&form.call_number, false),
            location: clean(&form.location, false),
            status: form.status,
        }
    }
}

async fn new_item(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    user: User,
    Path(uuid): Path<Uuid>,
) -> Result<Response, AppError> {
    let mut conn = deadline.connection(&state).await?;
    let id = Table::Instances.id(&mut conn, uuid).await?;
    let record = store::load(&mut conn, id, false).await?.record;
    pages::render(&ItemPage {
        user: Some(user),
        heading: "Add a copy",
        action: format!("/instances/{uuid}/items"),
        item: None,
        title: record.title,
        barcode: String::new(),
        call_number: if record.lcc.is_empty() {
            record.ddc
        } else {
            record.lcc
        },
        location: String::new(),
        status: "available".to_owned(),
        statuses: STATUSES,
    })
}

async fn add_item(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    _: User,
    Path(uuid): Path<Uuid>,
    Form(form): Form<ItemForm>,
) -> Result<Response, AppError> {
    let details = form.into();
    let mut conn = deadline.connection(&state).await?;
    let id = Table::Instances.id(&mut conn, uuid).await?;
    conn.transaction(async |conn| {
        circulation::add_item(conn, &state.config, id, &details, circulation::today()).await
    })
    .await?;
    to_work(&mut conn, id).await
}

async fn edit_item(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    user: User,
    Path(uuid): Path<Uuid>,
) -> Result<Response, AppError> {
    let mut conn = deadline.connection(&state).await?;
    let item: Item = items::table
        .filter(items::uuid.eq(uuid))
        .select(Item::as_select())
        .first(&mut conn)
        .await
        .optional()?
        .ok_or(AppError::NotFound)?;
    let title = store::load(&mut conn, item.instance_id, false)
        .await?
        .record
        .title;
    pages::render(&ItemPage {
        user: Some(user),
        heading: "Edit a copy",
        action: format!("/items/{uuid}/edit"),
        item: Some(uuid),
        title,
        barcode: item.barcode,
        call_number: item.call_number,
        location: item.location,
        status: item.status,
        statuses: STATUSES,
    })
}

async fn change_item(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    _: User,
    Path(uuid): Path<Uuid>,
    Form(form): Form<ItemForm>,
) -> Result<Response, AppError> {
    let details = form.into();
    let mut conn = deadline.connection(&state).await?;
    let id = Table::Items.id(&mut conn, uuid).await?;
    let instance_id = conn
        .transaction(async |conn| {
            circulation::change_item(conn, &state.config, id, &details, circulation::today()).await
        })
        .await?;
    to_work(&mut conn, instance_id).await
}

async fn delete_item(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    _: User,
    Path(uuid): Path<Uuid>,
) -> Result<Response, AppError> {
    let mut conn = deadline.connection(&state).await?;
    let id = Table::Items.id(&mut conn, uuid).await?;
    let instance_id = conn
        .transaction(async |conn| {
            circulation::delete_item(conn, &state.config, id, circulation::today()).await
        })
        .await?;
    to_work(&mut conn, instance_id).await
}

async fn to_work(
    conn: &mut diesel_async::AsyncPgConnection,
    instance_id: i64,
) -> Result<Response, AppError> {
    let work: Uuid = instances::table
        .inner_join(works::table)
        .filter(instances::id.eq(instance_id))
        .select(works::uuid)
        .first(conn)
        .await?;
    Ok(Redirect::to(&format!("/works/{work}")).into_response())
}

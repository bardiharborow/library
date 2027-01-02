//! Shelves and copies. Scanners work like keyboards that press Enter, so every scan is a small form.

use askama::Template;
use axum::{
    Extension, Router,
    extract::{RawQuery, State},
    http::{StatusCode, header},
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
    filters,
    graph::{self, Author, Kind},
    guard::RequestKey,
    inventory::{
        barcode,
        batch::{self, Batch},
        copies::{self, Action, Copy, Desk, MoveRow, Movement, NewCopy, RowResult},
        locations::{self, Location, Values},
        stocktake::{self, Finding, Report, Stocktake},
    },
    sql::sql,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/inventory", get(overview))
        .route("/inventory/find", get(find))
        .route("/inventory/move", get(start_move).post(scan_or_move))
        .route("/inventory/batch", get(batches))
        .route("/inventory/templates/{kind}", get(template))
        .route("/inventory/copies.csv", get(export))
        .route("/inventory/labels", get(labels))
        .route("/locations/new", get(new_location).post(create_location))
        .route("/locations/{id}", get(location).post(update_location))
        .route("/copies/{id}", get(copy))
        .route("/copies/{id}/act", post(act))
        .route("/copies/{id}/edit", post(edit_copy))
        .route("/copies/{id}/barcode", post(replace_barcode))
        .route("/instances/{id}/copies/new", get(new_copy).post(add_copy))
        .route("/stocktakes", get(stocktakes).post(open))
        .route("/stocktakes/{id}", get(stocktake))
        .route("/stocktakes/{id}/scans", post(scan))
        .route("/stocktakes/{id}/close", post(close))
        .route("/stocktakes/{id}/abandon", post(abandon))
        .route("/stocktakes/{id}/report.csv", get(report))
}

#[derive(Template)]
#[template(path = "inventory.html")]
struct Overview {
    shell: Shell,
    locations: Vec<Location>,
    states: Vec<(String, i64)>,
    problem: String,
    code: String,
}

#[derive(Template)]
#[template(path = "location.html")]
struct LocationPage {
    shell: Shell,
    /// Missing for a new one
    location: Option<Location>,
    values: Values,
    copies: Vec<Copy>,
    parents: Vec<Location>,
    errors: Vec<FieldError>,
}

#[derive(Template)]
#[template(path = "copy.html")]
struct CopyPage {
    shell: Shell,
    copy: Copy,
    history: Vec<Movement>,
    old: Vec<(String, String)>,
    locations: Vec<Location>,
    errors: Vec<FieldError>,
    added: bool,
}

#[derive(Template)]
#[template(path = "copy_new.html")]
struct NewCopyPage {
    shell: Shell,
    instance: String,
    title: String,
    values: NewCopy,
    locations: Vec<Location>,
    errors: Vec<FieldError>,
}

#[derive(Template)]
#[template(path = "move.html")]
struct MovePage {
    shell: Shell,
    destination: Option<Location>,
    rows: Vec<MoveRow>,
    reason: String,
    errors: Vec<FieldError>,
    /// What came of moving
    results: Vec<RowResult>,
    notice: String,
}

#[derive(Template)]
#[template(path = "stocktakes.html")]
#[expect(clippy::struct_field_names, reason = "named as in the template")]
struct Stocktakes {
    shell: Shell,
    stocktakes: Vec<Stocktake>,
    locations: Vec<Location>,
    errors: Vec<FieldError>,
}

#[derive(Template)]
#[template(path = "stocktake.html")]
struct StocktakePage {
    shell: Shell,
    stocktake: Stocktake,
    report: Report,
    /// The shelf that was scanned last, by its ID
    shelf: String,
    shelf_path: String,
    notice: String,
    errors: Vec<FieldError>,
}

#[derive(Template)]
#[template(path = "batch.html")]
struct Batches {
    shell: Shell,
    has_bucket: bool,
}

/// What is printed on a label
struct Label {
    code: String,
    /// The bars as an SVG path, with their width
    bars: Option<(String, usize)>,
    lines: Vec<String>,
}

#[derive(Template)]
#[template(path = "labels.html")]
struct Labels {
    shell: Shell,
    labels: Vec<Label>,
}
pages!(
    Overview,
    LocationPage,
    CopyPage,
    NewCopyPage,
    MovePage,
    Stocktakes,
    StocktakePage,
    Batches,
    Labels
);

fn desk<'a>(
    state: &'a AppState,
    conn: &'a mut AsyncPgConnection,
    user: &User,
    key: String,
) -> Desk<'a> {
    Desk {
        conn,
        origin: &state.config.public_url,
        author: Author::staff(user.id),
        library: &state.config.library_name,
        key: Some(key),
    }
}

fn param(raw: Option<String>, name: &str) -> String {
    let raw = raw.unwrap_or_default();
    url::form_urlencoded::parse(raw.as_bytes())
        .find(|(key, _)| key == name)
        .map_or_default(|(_, value)| value.into_owned())
}

async fn in_use(conn: &mut AsyncPgConnection) -> Result<Vec<Location>, AppError> {
    let mut all = locations::tree(conn).await?;
    all.retain(|location| location.active);
    Ok(all)
}

#[expect(
    clippy::similar_names,
    reason = "these are the words that the catalogue uses"
)]
async fn show_overview(
    conn: &mut AsyncPgConnection,
    shell: Shell,
    code: String,
    problem: String,
) -> Result<Response, AppError> {
    let states: Vec<(String, i64)> =
        sql("SELECT jsonb_build_array(state, count(*)) FROM copies GROUP BY state ORDER BY state")
            .values(conn)
            .await?;
    let states = states
        .into_iter()
        .map(|(state, count)| (copies::state_label(&state).to_owned(), count))
        .collect();
    let status = if problem.is_empty() {
        StatusCode::OK
    } else {
        StatusCode::NOT_FOUND
    };
    pages::render_with(
        status,
        &Overview {
            locations: locations::tree(conn).await?,
            states,
            problem,
            code,
            shell,
        },
    )
}

async fn overview(shell: Shell, Conn(mut conn): Conn) -> Result<Response, AppError> {
    show_overview(&mut conn, shell, String::new(), String::new()).await
}

async fn find(
    shell: Shell,
    RawQuery(raw): RawQuery,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    let code = param(raw, "code");
    if let Some(copy) = copies::by_barcode(&mut conn, &code).await? {
        return Ok(Redirect::to(&format!("/copies/{}", copy.id)).into_response());
    }
    if let Some(location) = locations::by_code(&mut conn, &code).await? {
        return Ok(Redirect::to(&format!("/locations/{}", location.id)).into_response());
    }
    let problem = match crate::catalogue::record::normalize_isbn(&code) {
        Some(_) => {
            "This is an ISBN, which every copy of an edition has. Scan the library’s own label."
        }
        None => "No copy or location has this code.",
    };
    show_overview(&mut conn, shell, code, problem.to_owned()).await
}

async fn location_page(
    conn: &mut AsyncPgConnection,
    shell: Shell,
    id: Option<&str>,
) -> Result<LocationPage, AppError> {
    let parents = in_use(conn).await?;
    let Some(id) = id else {
        return Ok(LocationPage {
            shell,
            location: None,
            values: Values::default(),
            copies: Vec::new(),
            parents,
            errors: Vec::new(),
        });
    };
    let location = locations::get(conn, id).await?;
    let values = Values {
        name: Some(location.name.clone()),
        code: Some(location.code.clone()),
        sort_key: Some(location.sort_key.clone()),
        parent_id: location.parent_id.clone(),
        scan_code: Some(location.scan_code.clone()),
        active: Some(location.active),
        intake: Some(location.intake),
    };
    let copies = copies::in_location(conn, id).await?;
    Ok(LocationPage {
        shell,
        location: Some(location),
        values,
        copies,
        parents,
        errors: Vec::new(),
    })
}

impl LocationPage {
    fn parent(&self) -> &str {
        self.values.parent_id.as_deref().unwrap_or_default()
    }

    #[expect(clippy::ref_option, reason = "templates pass references")]
    fn text(value: &Option<String>) -> &str {
        value.as_deref().unwrap_or_default()
    }
}

/// The values of the form. An unchecked box isn't sent.
fn location_values(fields: &Fields) -> Values {
    let text = |name: &str| Some(fields.get(name).to_owned());
    Values {
        name: text("name"),
        code: text("code"),
        sort_key: text("sortKey"),
        parent_id: text("parentId"),
        scan_code: text("scanCode"),
        active: Some(fields.has("active") || !fields.has("version")),
        intake: Some(fields.has("intake")),
    }
}

async fn new_location(
    shell: Shell,
    RawQuery(raw): RawQuery,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    let mut page = location_page(&mut conn, shell, None).await?;
    page.values.parent_id = Some(param(raw, "in"));
    pages::render(&page)
}

async fn create_location(
    State(state): State<AppState>,
    shell: Shell,
    user: User,
    Conn(mut conn): Conn,
    fields: Fields,
) -> Result<Response, AppError> {
    let values = location_values(&fields);
    let given = values.clone();
    let result = conn
        .transaction(async |conn| {
            locations::create(
                conn,
                &state.config.public_url,
                Author::staff(user.id),
                given,
            )
            .await
        })
        .await;
    match result {
        Ok(location) => Ok(Redirect::to(&format!("/locations/{}", location.id)).into_response()),
        Err(error) => {
            let (status, errors) = pages::form_errors(error)?;
            let page = location_page(&mut conn, shell, None).await?;
            pages::render_with(
                status,
                &LocationPage {
                    values,
                    errors,
                    ..page
                },
            )
        }
    }
}

async fn location(
    shell: Shell,
    Path(id): Path<String>,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    pages::render(&location_page(&mut conn, shell, Some(&id)).await?)
}

fn version(fields: &Fields) -> Result<i32, AppError> {
    fields
        .get("version")
        .parse()
        .map_err(|_error| AppError::BadRequest("The form has no version.".to_owned()))
}

async fn update_location(
    State(state): State<AppState>,
    shell: Shell,
    user: User,
    Path(id): Path<String>,
    Conn(mut conn): Conn,
    fields: Fields,
) -> Result<Response, AppError> {
    let (values, version) = (location_values(&fields), version(&fields)?);
    let given = values.clone();
    let result = conn
        .transaction(async |conn| {
            locations::update(
                conn,
                &state.config.public_url,
                Author::staff(user.id),
                &id,
                version,
                given,
            )
            .await
        })
        .await;
    match result {
        Ok(_) => Ok(Redirect::to(&format!("/locations/{id}")).into_response()),
        Err(error) => {
            let (status, errors) = pages::form_errors(error)?;
            let page = location_page(&mut conn, shell, Some(&id)).await?;
            pages::render_with(
                status,
                &LocationPage {
                    values,
                    errors,
                    ..page
                },
            )
        }
    }
}

async fn copy_page(
    conn: &mut AsyncPgConnection,
    shell: Shell,
    id: &str,
) -> Result<CopyPage, AppError> {
    Ok(CopyPage {
        copy: copies::get(conn, id).await?,
        history: copies::history(conn, id).await?,
        old: copies::old_barcodes(conn, id).await?,
        locations: in_use(conn).await?,
        errors: Vec::new(),
        added: false,
        shell,
    })
}

impl CopyPage {
    fn actions(&self) -> Vec<Action> {
        Action::ALL
            .into_iter()
            .filter(|action| action.applies_to(&self.copy.state))
            .collect()
    }
}

async fn copy(
    shell: Shell,
    Path(id): Path<String>,
    RawQuery(raw): RawQuery,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    let added = raw.is_some_and(|raw| raw.starts_with("added"));
    pages::render(&CopyPage {
        added,
        ..copy_page(&mut conn, shell, &id).await?
    })
}

/// Back to the copy, or the page again with what is wrong
async fn done(
    conn: &mut AsyncPgConnection,
    shell: Shell,
    id: &str,
    result: Result<Copy, AppError>,
) -> Result<Response, AppError> {
    match result {
        Ok(_) => Ok(Redirect::to(&format!("/copies/{id}")).into_response()),
        Err(error) => {
            let (status, errors) = pages::form_errors(error)?;
            pages::render_with(
                status,
                &CopyPage {
                    errors,
                    ..copy_page(conn, shell, id).await?
                },
            )
        }
    }
}

async fn act(
    State(state): State<AppState>,
    shell: Shell,
    user: User,
    Extension(RequestKey(key)): Extension<RequestKey>,
    Path(id): Path<String>,
    Conn(mut conn): Conn,
    fields: Fields,
) -> Result<Response, AppError> {
    let version = version(&fields)?;
    let action = Action::ALL
        .into_iter()
        .find(|action| action.key() == fields.get("action"));
    let action = action.ok_or_else(|| AppError::field("action", "Choose what happened."))?;
    let result = conn
        .transaction(async |conn| {
            copies::act(
                &mut desk(&state, conn, &user, key),
                &id,
                version,
                action,
                fields.get("location"),
                fields.get("reason"),
            )
            .await
        })
        .await;
    done(&mut conn, shell, &id, result).await
}

async fn edit_copy(
    State(state): State<AppState>,
    shell: Shell,
    user: User,
    Extension(RequestKey(key)): Extension<RequestKey>,
    Path(id): Path<String>,
    Conn(mut conn): Conn,
    fields: Fields,
) -> Result<Response, AppError> {
    let version = version(&fields)?;
    let result = conn
        .transaction(async |conn| {
            let (mark, condition, note) = (
                fields.get("shelfMark"),
                fields.get("condition"),
                fields.get("note"),
            );
            copies::edit(
                &mut desk(&state, conn, &user, key),
                &id,
                version,
                mark,
                condition,
                note,
            )
            .await
        })
        .await;
    done(&mut conn, shell, &id, result).await
}

async fn replace_barcode(
    State(state): State<AppState>,
    shell: Shell,
    user: User,
    Extension(RequestKey(key)): Extension<RequestKey>,
    Path(id): Path<String>,
    Conn(mut conn): Conn,
    fields: Fields,
) -> Result<Response, AppError> {
    let version = version(&fields)?;
    let result = conn
        .transaction(async |conn| {
            copies::replace_barcode(
                &mut desk(&state, conn, &user, key),
                &id,
                version,
                fields.get("barcode"),
                fields.get("why"),
            )
            .await
        })
        .await;
    done(&mut conn, shell, &id, result).await
}

async fn new_copy_page(
    conn: &mut AsyncPgConnection,
    shell: Shell,
    instance: &str,
) -> Result<NewCopyPage, AppError> {
    graph::get_active(conn, instance, Kind::Instance).await?;
    let title: Option<String> =
        sql("SELECT title FROM instances JOIN search_documents USING (work_id) WHERE id = $1")
            .bind(instance)
            .value(conn)
            .await?;
    Ok(NewCopyPage {
        shell,
        instance: instance.to_owned(),
        title: title.unwrap_or_default(),
        values: NewCopy::default(),
        locations: in_use(conn).await?,
        errors: Vec::new(),
    })
}

async fn new_copy(
    State(state): State<AppState>,
    shell: Shell,
    Path(id): Path<String>,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    let mut page = new_copy_page(&mut conn, shell, &id).await?;
    let work: Option<String> = sql("SELECT work_id FROM instances WHERE id = $1")
        .bind(&id)
        .value(&mut conn)
        .await?;
    let work = work.ok_or(AppError::NotFound)?;
    let description = crate::catalogue::mapping::Description::load(
        &mut conn,
        &state.config.public_url,
        &work,
        Some(&id),
    )
    .await?;
    page.values.shelf_mark = description.record().call_number();
    pages::render(&page)
}

async fn add_copy(
    State(state): State<AppState>,
    shell: Shell,
    user: User,
    Extension(RequestKey(key)): Extension<RequestKey>,
    Path(id): Path<String>,
    Conn(mut conn): Conn,
    fields: Fields,
) -> Result<Response, AppError> {
    let value = |name: &str| fields.get(name).to_owned();
    let values = NewCopy {
        instance: id.clone(),
        barcode: value("barcode"),
        location: value("location"),
        shelf_mark: value("shelfMark"),
        condition: value("condition"),
        note: value("note"),
        state: String::new(),
    };
    let result = conn
        .transaction(async |conn| copies::add(&mut desk(&state, conn, &user, key), &values).await)
        .await;
    match result {
        Ok(copy) => Ok(Redirect::to(&format!("/copies/{}?added", copy.id)).into_response()),
        Err(error) => {
            let (status, errors) = pages::form_errors(error)?;
            pages::render_with(
                status,
                &NewCopyPage {
                    values,
                    errors,
                    ..new_copy_page(&mut conn, shell, &id).await?
                },
            )
        }
    }
}

async fn start_move(
    shell: Shell,
    RawQuery(raw): RawQuery,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    let to = param(raw, "to");
    let destination = if to.is_empty() {
        None
    } else {
        locations::by_code(&mut conn, &to).await?
    };
    let empty = (
        Vec::new(),
        String::new(),
        Vec::new(),
        Vec::new(),
        String::new(),
    );
    let (rows, reason, errors, results, notice) = empty;
    pages::render(&MovePage {
        shell,
        destination,
        rows,
        reason,
        errors,
        results,
        notice,
    })
}

/// Adds a scan to the list in the form, or moves everything in it.
#[expect(
    clippy::similar_names,
    reason = "these are the words that the catalogue uses"
)]
async fn scan_or_move(
    State(state): State<AppState>,
    shell: Shell,
    user: User,
    Extension(RequestKey(key)): Extension<RequestKey>,
    Conn(mut conn): Conn,
    fields: Fields,
) -> Result<Response, AppError> {
    let conn = &mut *conn;
    let mut codes: Vec<String> = fields
        .all("barcode")
        .map(barcode::normalize)
        .filter(|code| !code.is_empty())
        .collect();
    let to = fields.get("to");
    let mut destination = if to.is_empty() {
        None
    } else {
        locations::by_code(conn, to).await?
    };
    let (mut errors, mut notice) = (Vec::new(), String::new());
    let action = fields.get("action");
    if let Some(removed) = action.strip_prefix("remove ") {
        codes.retain(|code| code != removed);
        notice = format!("{removed} was taken off the list.");
    }
    // Several codes can be pasted at once.
    let scanned: Vec<String> = fields
        .get("scan")
        .split(['\n', '\r', ',', ';'])
        .map(barcode::normalize)
        .filter(|code| !code.is_empty())
        .collect();
    for code in scanned {
        if let Some(found) = locations::by_code(conn, &code).await? {
            notice = format!("Moving to {}.", found.path);
            destination = Some(found);
        } else if destination.is_none() {
            errors.push(FieldError::new(
                "scan",
                "Scan the label of the shelf first, or enter its code.",
            ));
            break;
        } else if codes.contains(&code) {
            notice = format!("{code} is on the list already.");
        } else {
            notice = format!("{code} was added.");
            codes.push(code);
        }
    }
    let mut results = Vec::new();
    if action == "move" && errors.is_empty() {
        let Some(shelf) = &destination else {
            return Err(AppError::field(
                "scan",
                "Scan the label of the shelf first, or enter its code.",
            ));
        };
        // These are the versions that the preview showed.
        let chosen: Vec<(String, i32)> = fields
            .all("copy")
            .filter_map(|copy| copy.rsplit_once(':'))
            .filter_map(|(id, version)| Some((id.to_owned(), version.parse().ok()?)))
            .collect();
        results = copies::move_all(
            &mut desk(&state, conn, &user, key),
            &shelf.id,
            &chosen,
            fields.get("reason"),
        )
        .await?;
        let moved: Vec<&String> = results
            .iter()
            .filter(|row| row.problem.is_empty())
            .map(|row| &row.barcode)
            .collect();
        codes.retain(|code| !moved.contains(&code));
        notice = format!("{} of {} were moved.", moved.len(), results.len());
    }
    let rows = match &destination {
        Some(destination) => copies::preview_move(conn, destination, &codes).await?,
        None => Vec::new(),
    };
    let status = if errors.is_empty() {
        StatusCode::OK
    } else {
        StatusCode::UNPROCESSABLE_ENTITY
    };
    let page = MovePage {
        shell,
        destination,
        rows,
        reason: fields.get("reason").to_owned(),
        errors,
        results,
        notice,
    };
    if action == "move" || !page.errors.is_empty() {
        pages::render_with(status, &page)
    } else {
        pages::render_draft(&page)
    }
}

async fn stocktakes(shell: Shell, Conn(mut conn): Conn) -> Result<Response, AppError> {
    let (stocktakes, locations) = (stocktake::list(&mut conn).await?, in_use(&mut conn).await?);
    pages::render(&Stocktakes {
        shell,
        stocktakes,
        locations,
        errors: Vec::new(),
    })
}

async fn open(
    State(state): State<AppState>,
    shell: Shell,
    user: User,
    Extension(RequestKey(key)): Extension<RequestKey>,
    Conn(mut conn): Conn,
    fields: Fields,
) -> Result<Response, AppError> {
    let result = conn
        .transaction(async |conn| {
            stocktake::open(&mut desk(&state, conn, &user, key), fields.get("location")).await
        })
        .await;
    match result {
        Ok(stocktake) => Ok(Redirect::to(&format!("/stocktakes/{}", stocktake.id)).into_response()),
        Err(error) => {
            let (status, errors) = pages::form_errors(error)?;
            let (stocktakes, locations) =
                (stocktake::list(&mut conn).await?, in_use(&mut conn).await?);
            pages::render_with(
                status,
                &Stocktakes {
                    shell,
                    stocktakes,
                    locations,
                    errors,
                },
            )
        }
    }
}

async fn stocktake_page(
    conn: &mut AsyncPgConnection,
    shell: Shell,
    id: Uuid,
) -> Result<StocktakePage, AppError> {
    let stocktake = stocktake::get(conn, id).await?;
    let report = match &stocktake.report {
        Some(report) => report.clone(),
        None => stocktake::compare(conn, id).await?,
    };
    Ok(StocktakePage {
        shell,
        stocktake,
        report,
        shelf: String::new(),
        shelf_path: String::new(),
        notice: String::new(),
        errors: Vec::new(),
    })
}

async fn stocktake(
    shell: Shell,
    Path(id): Path<Uuid>,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    pages::render(&stocktake_page(&mut conn, shell, id).await?)
}

#[expect(
    clippy::similar_names,
    reason = "these are the words that the catalogue uses"
)]
async fn scan(
    State(state): State<AppState>,
    shell: Shell,
    user: User,
    Extension(RequestKey(key)): Extension<RequestKey>,
    Path(id): Path<Uuid>,
    Conn(mut conn): Conn,
    fields: Fields,
) -> Result<Response, AppError> {
    let conn = &mut *conn;
    let shelf = fields.get("shelf");
    match stocktake::scan(
        &mut desk(&state, conn, &user, key),
        id,
        fields.get("code"),
        shelf,
    )
    .await
    {
        Ok(scanned) => {
            let page = stocktake_page(conn, shell, id).await?;
            let what = if scanned.title.is_empty() {
                scanned.barcode
            } else {
                format!("{} ({})", scanned.title, scanned.barcode)
            };
            pages::render(&StocktakePage {
                shelf: scanned.shelf.unwrap_or_else(|| shelf.to_owned()),
                shelf_path: scanned.shelf_path,
                notice: format!("{what}: {}", scanned.message),
                ..page
            })
        }
        Err(error) => {
            let (status, errors) = pages::form_errors(error)?;
            let page = stocktake_page(conn, shell, id).await?;
            pages::render_with(
                status,
                &StocktakePage {
                    shelf: shelf.to_owned(),
                    errors,
                    ..page
                },
            )
        }
    }
}

async fn close(
    State(state): State<AppState>,
    shell: Shell,
    user: User,
    Extension(RequestKey(key)): Extension<RequestKey>,
    Path(id): Path<Uuid>,
    Conn(mut conn): Conn,
    fields: Fields,
) -> Result<Response, AppError> {
    let confirmed: Vec<(String, i32)> = fields
        .all("correct")
        .filter_map(|copy| copy.rsplit_once(':'))
        .filter_map(|(id, version)| Some((id.to_owned(), version.parse().ok()?)))
        .collect();
    match stocktake::close(&mut desk(&state, &mut conn, &user, key), id, &confirmed).await {
        Ok(_) => Ok(Redirect::to(&format!("/stocktakes/{id}")).into_response()),
        Err(error) => {
            let (status, errors) = pages::form_errors(error)?;
            pages::render_with(
                status,
                &StocktakePage {
                    errors,
                    ..stocktake_page(&mut conn, shell, id).await?
                },
            )
        }
    }
}

async fn abandon(Path(id): Path<Uuid>, Conn(mut conn): Conn) -> Result<Response, AppError> {
    stocktake::abandon(&mut conn, id).await?;
    Ok(Redirect::to("/stocktakes").into_response())
}

fn csv(name: &str, content: Vec<u8>) -> Response {
    let disposition = format!("attachment; filename=\"{name}\"");
    (
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (header::CONTENT_DISPOSITION, disposition.as_str()),
        ],
        content,
    )
        .into_response()
}

async fn report(Path(id): Path<Uuid>, Conn(mut conn): Conn) -> Result<Response, AppError> {
    let stocktake = stocktake::get(&mut conn, id).await?;
    let report = match stocktake.report {
        Some(report) => report,
        None => stocktake::compare(&mut conn, id).await?,
    };
    let rows = report.rows.iter().map(|row| {
        [
            row.finding.label(),
            &row.barcode,
            &row.title,
            &row.listed,
            &row.found,
            &row.correction,
            &row.outcome,
        ]
        .map(str::to_owned)
    });
    let header = [
        "finding",
        "barcode",
        "title",
        "listed_in",
        "found_in",
        "correction",
        "outcome",
    ];
    let content = batch::write(&header, rows.collect::<Vec<_>>())?;
    let day = stocktake.closed_at.unwrap_or(stocktake.opened_at);
    Ok(csv(
        &format!(
            "stocktake-{}.csv",
            day.split('T').next().unwrap_or_default()
        ),
        content,
    ))
}

async fn batches(State(state): State<AppState>, shell: Shell) -> Result<Response, AppError> {
    pages::render(&Batches {
        shell,
        has_bucket: state.s3.is_some(),
    })
}

async fn template(Path(kind): Path<String>) -> Result<Response, AppError> {
    let batch = match kind.as_str() {
        "copies.csv" => Batch::Copies,
        "moves.csv" => Batch::Moves,
        _ => return Err(AppError::NotFound),
    };
    Ok(csv(&kind, batch::template(batch)?))
}

async fn export(Conn(mut conn): Conn) -> Result<Response, AppError> {
    Ok(csv("copies.csv", batch::export(&mut conn).await?))
}

async fn labels(
    shell: Shell,
    RawQuery(raw): RawQuery,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    let conn = &mut *conn;
    let (copy, location, shelves) = (
        param(raw.clone(), "copy"),
        param(raw.clone(), "location"),
        param(raw, "shelves"),
    );
    let label = |code: &str, lines: Vec<String>| Label {
        code: code.to_owned(),
        bars: barcode::bars(code),
        lines,
    };
    let of_copy = |copy: &Copy| {
        label(
            &copy.barcode,
            vec![copy.shelf_mark.clone(), copy.title.clone()],
        )
    };
    let labels = if !shelves.is_empty() {
        let all = in_use(conn).await?;
        let inside = |location: &&Location| {
            shelves == "all"
                || location.id == shelves
                || location.parent_id.as_ref() == Some(&shelves)
        };
        all.iter()
            .filter(inside)
            .map(|location| {
                label(
                    &location.scan_code,
                    vec![location.name.clone(), location.path.clone()],
                )
            })
            .collect()
    } else if !copy.is_empty() {
        vec![of_copy(&copies::get(conn, &copy).await?)]
    } else if !location.is_empty() {
        copies::in_location(conn, &location)
            .await?
            .iter()
            .map(of_copy)
            .collect()
    } else {
        return Err(AppError::NotFound);
    };
    pages::render(&Labels { shell, labels })
}

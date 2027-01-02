//! The page about connecting reading apps.

use askama::Template;
use axum::{
    Router,
    extract::State,
    http::{HeaderValue, header},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use axum_extra::extract::CookieJar;
use uuid::Uuid;

use super::pages::{self, Shell, pages};
use crate::{
    AppError, AppState,
    auth::User,
    db::Conn,
    devices::{self, Credentials, Device},
    error::FieldError,
    extract::{Fields, Path},
    filters,
    guard::ShownOnce,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/devices", get(list))
        .route("/devices/new", get(new).post(create))
        .route("/devices/{id}/revoke", post(revoke))
}

#[derive(Template)]
#[template(path = "devices.html")]
#[expect(clippy::struct_field_names, reason = "named as in the template")]
struct Devices {
    shell: Shell,
    devices: Vec<Device>,
    feed: String,
    pairing: bool,
    native: bool,
}

#[derive(Template)]
#[template(path = "device_new.html")]
struct NewDevice {
    shell: Shell,
    name: String,
    errors: Vec<FieldError>,
}

#[derive(Template)]
#[template(path = "device_secret.html")]
struct Secret {
    shell: Shell,
    feed: String,
    credentials: Credentials,
}
pages!(Devices, NewDevice, Secret);

fn feed(state: &AppState) -> String {
    format!("{}/opds/", state.origin())
}

async fn list(
    State(state): State<AppState>,
    shell: Shell,
    user: User,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    pages::render(&Devices {
        devices: devices::list(&mut conn, user.id, &state.config).await?,
        feed: feed(&state),
        pairing: state.config.reader_pairing,
        native: state.config.oidc.api_audience.is_some(),
        shell,
    })
}

/// Where the sign-in that pairing needs leads to.
async fn new(
    State(state): State<AppState>,
    shell: Shell,
    user: User,
    jar: CookieJar,
) -> Result<Response, AppError> {
    let cookie = jar
        .get("pairing")
        .map_or_default(|cookie| cookie.value().to_owned());
    if devices::pairing(&cookie, user.id, &state.config).is_none() {
        return Ok(Redirect::to("/devices").into_response());
    }
    pages::render(&NewDevice {
        shell,
        name: String::new(),
        errors: Vec::new(),
    })
}

async fn create(
    State(state): State<AppState>,
    shell: Shell,
    user: User,
    jar: CookieJar,
    Conn(mut conn): Conn,
    fields: Fields,
) -> Result<Response, AppError> {
    let cookie = jar
        .get("pairing")
        .map_or_default(|cookie| cookie.value().to_owned());
    let grant = devices::pairing(&cookie, user.id, &state.config)
        .filter(|_| state.config.reader_pairing)
        .ok_or_else(|| {
            AppError::Conflict(
                "Start with “Pair reader” on the page about reader devices.".to_owned(),
            )
        })?;
    match devices::create(&mut conn, &user, grant, fields.get("name")).await {
        Ok(credentials) => {
            let mut response = pages::render(&Secret {
                shell,
                feed: feed(&state),
                credentials,
            })?;
            response
                .headers_mut()
                .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            response.extensions_mut().insert(ShownOnce);
            Ok(response)
        }
        Err(error) => {
            let (status, errors) = pages::form_errors(error)?;
            pages::render_with(
                status,
                &NewDevice {
                    shell,
                    name: fields.get("name").to_owned(),
                    errors,
                },
            )
        }
    }
}

async fn revoke(
    State(state): State<AppState>,
    user: User,
    Conn(mut conn): Conn,
    Path(id): Path<Uuid>,
    fields: Fields,
) -> Result<Response, AppError> {
    let token = devices::revoke(&mut conn, &user, id, &state.config).await?;
    drop(conn);
    if let Some(token) = token {
        state.oidc.revoke(&token).await;
    }
    let to = if fields.get("from") == "admin" && user.librarian {
        "/admin/devices"
    } else {
        "/devices"
    };
    Ok(Redirect::to(to).into_response())
}

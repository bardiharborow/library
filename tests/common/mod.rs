//! Helpers shared by the test files.

#![allow(
    dead_code,
    reason = "each test file compiles its own copy of this module, and may not use all of it"
)]

use std::{num::NonZeroU32, pin::Pin};

use app::schema::users;
use app::{
    AppState, Config, auth,
    config::OidcConfig,
    db::{self, Pool},
    oidc::Identity,
    router,
};
use axum::{
    Router,
    body::Body,
    http::{HeaderMap, Request, Response, StatusCode, header},
};
use bb8::CustomizeConnection;
use diesel::prelude::*;
use diesel_async::{AsyncConnection, AsyncPgConnection, RunQueryDsl, pooled_connection::PoolError};
use http_body_util::BodyExt;
use serde_json::Value;
use tower::ServiceExt;
use uuid::Uuid;

/// An app whose database changes are rolled back when it is dropped.
///
/// Its single connection stays inside one transaction, so a handler that holds two
/// connections at once will time out here.
///
/// An SQL error also rolls back everything before it, because Postgres then rejects further
/// queries in the transaction and the pool replaces the connection.
pub async fn test_app() -> Router {
    test_app_with(test_config()).await
}

pub async fn test_app_with(config: Config) -> Router {
    router(test_state(config).await)
}

/// The state of an app like [`test_app`]'s, for tests that also need to look behind it.
pub async fn test_state(config: Config) -> AppState {
    db::migrate(&config).await.unwrap();
    let pool = test_pool(&config);
    AppState::new(config, pool).unwrap()
}

pub fn test_config() -> Config {
    // Loading .env into the process would race with other test threads.
    let url = match std::env::var("DATABASE_URL") {
        Ok(url) => url,
        Err(std::env::VarError::NotPresent) => dotenvy::dotenv_iter()
            .expect("tests need DATABASE_URL or .env, see README.md")
            .map(|entry| entry.expect("invalid .env"))
            .find_map(|(key, value)| (key == "DATABASE_URL").then_some(value))
            .expect("missing DATABASE_URL in .env"),
        Err(error) => panic!("invalid DATABASE_URL: {error}"),
    };
    let mut config = Config::new(
        url,
        ORIGIN.parse().unwrap(),
        // Nothing listens on this port.
        OidcConfig::new(
            "http://127.0.0.1:1".to_owned(),
            "library".to_owned(),
            "secret".to_owned(),
        ),
    );
    config.database_pool_size = NonZeroU32::MIN;
    config
}

pub fn test_pool(config: &Config) -> Pool {
    db::pool_builder(config)
        .connection_customizer(Box::new(RollBack))
        .build_unchecked(db::manager(config))
}

/// Puts every connection in a transaction that is never committed, including any that the
/// pool opens later to replace a broken one.
#[derive(Debug)]
struct RollBack;

impl CustomizeConnection<AsyncPgConnection, PoolError> for RollBack {
    fn on_acquire<'a>(
        &'a self,
        conn: &'a mut AsyncPgConnection,
    ) -> Pin<Box<dyn Future<Output = Result<(), PoolError>> + Send + 'a>> {
        Box::pin(async { Ok(conn.begin_test_transaction().await?) })
    }
}

pub async fn send(app: &Router, request: Request<Body>) -> Response<Body> {
    app.clone().oneshot(request).await.unwrap()
}

pub async fn get(app: &Router, path: &str) -> Response<Body> {
    send(app, Request::get(path).body(Body::empty()).unwrap()).await
}

pub const ORIGIN: &str = "http://library.test";

/// Signs someone in without an identity provider.
pub async fn sign_in(state: &AppState, name: &str, librarian: bool) -> Client {
    let mut conn = state.db.get().await.unwrap();
    let identity = Identity {
        issuer: "https://id.example.com".to_owned(),
        subject: name.to_owned(),
        name: name.to_owned(),
        email: format!("{name}@example.com"),
        librarian,
    };
    let token = auth::sign_in(&mut conn, &identity, &state.config)
        .await
        .unwrap();
    let id = users::table
        .filter(users::subject.eq(name))
        .select(users::id)
        .first(&mut conn)
        .await
        .unwrap();
    Client {
        app: router(state.clone()),
        cookie: format!("session={token}"),
        id,
    }
}

/// A browser with a signed-in user.
pub struct Client {
    pub app: Router,
    pub cookie: String,
    pub id: Uuid,
}

impl Client {
    pub async fn send(&self, request: axum::http::request::Builder, body: impl Into<Body>) -> Page {
        let request = request
            .header(header::COOKIE, &self.cookie)
            .header(header::ACCEPT, "text/html,*/*")
            .body(body.into())
            .unwrap();
        Page::read(send(&self.app, request).await).await
    }

    pub async fn get(&self, path: &str) -> Page {
        self.send(Request::get(path), String::new()).await
    }

    pub async fn post(&self, path: &str, form: &[(&str, &str)]) -> Page {
        let body = url::form_urlencoded::Serializer::new(String::new())
            .extend_pairs(form)
            .finish();
        let request = Request::post(path)
            .header(header::ORIGIN, ORIGIN)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
        self.send(request, body).await
    }
}

#[derive(Debug)]
pub struct Page {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: String,
}

impl Page {
    pub async fn read(response: Response<Body>) -> Self {
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        Self {
            status,
            headers,
            // Pictures aren't text.
            body: String::from_utf8_lossy(&bytes).into_owned(),
        }
    }

    pub fn location(&self) -> &str {
        let location = self.headers.get(header::LOCATION);
        let location = location.unwrap_or_else(|| panic!("no redirect: {self:?}"));
        location.to_str().unwrap()
    }

    #[track_caller]
    pub fn assert_contains(&self, text: &str) {
        assert!(self.body.contains(text), "{text:?} is not in {}", self.body);
    }
}

/// A PNG with a single color.
pub fn picture(width: u32, height: u32) -> Vec<u8> {
    let mut file = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(width, height)
        .write_to(&mut file, image::ImageFormat::Png)
        .unwrap();
    file.into_inner()
}

/// The addresses of the covers on a page.
pub fn covers(page: &Page) -> Vec<String> {
    let parts = page.body.split("src=\"/covers/").skip(1);
    parts
        .map(|rest| format!("/covers/{}", rest.split('"').next().unwrap()))
        .collect()
}

/// The UUID at the end of a path, such as a work's.
pub fn last_id(path: &str) -> Uuid {
    path.rsplit('/').next().unwrap().parse().unwrap()
}

/// The UUID of the last instance on a work's page.
pub fn last_instance(page: &Page) -> Uuid {
    let (rest, _) = page.body.rsplit_once("/marcxml\"").unwrap();
    last_id(rest)
}

pub async fn json_body(response: Response<Body>) -> Value {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

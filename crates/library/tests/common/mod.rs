//! Helpers shared by the test files.

#![allow(
    dead_code,
    clippy::unused_async,
    reason = "each test file compiles its own copy of this module, and may not use all of it, and the pool needs a runtime"
)]

pub mod bucket;
pub mod html;
pub mod samples;
pub mod schema;
pub mod web;

use app::{
    AppState, Config, auth,
    config::OidcConfig,
    db::{self, Pool},
    graph::Author,
    oidc::Evidence,
    sql::sql,
};
use axum::{
    Router,
    body::Body,
    http::{HeaderMap, Request, Response, StatusCode, header},
};
use diesel_async::{AsyncConnection, AsyncPgConnection, SimpleAsyncConnection};
use http_body_util::BodyExt;
use serde_json::Value;
use tokio::sync::OnceCell;
use tower::ServiceExt;
use url::Url;
use uuid::Uuid;

pub const ORIGIN: &str = "http://library.test";

pub fn origin() -> Url {
    ORIGIN.parse().unwrap()
}

/// The server to make databases on.
fn server() -> Url {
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
    url.parse().expect("invalid DATABASE_URL")
}

fn database(name: &str) -> String {
    let mut url = server();
    url.set_path(name);
    url.to_string()
}

pub fn config(database_url: String) -> Config {
    Config::new(
        database_url,
        origin(),
        // Nothing listens on this port.
        OidcConfig::new(
            "http://127.0.0.1:1".to_owned(),
            "library".to_owned(),
            "secret".to_owned(),
        ),
        [7; 32],
    )
}

async fn admin() -> AsyncPgConnection {
    AsyncPgConnection::establish(server().as_str())
        .await
        .unwrap()
}

/// A migrated database to copy, made once by each test program.
async fn template() -> &'static str {
    static TEMPLATE: OnceCell<String> = OnceCell::const_new();
    TEMPLATE
        .get_or_init(|| async {
            let mut conn = admin().await;
            // From earlier runs. Those that are in use can't be dropped.
            let old: Vec<String> = sql(
                "SELECT datname::text FROM pg_database WHERE datname LIKE 'library_test_%'
                AND NOT EXISTS (SELECT FROM pg_stat_activity WHERE pg_stat_activity.datname = pg_database.datname)
                AND to_timestamp(split_part(datname, '_', 3)::bigint) < now() - interval '1 minute'",
            )
            .values(&mut conn)
            .await
            .unwrap();
            for name in old {
                let _ = conn.batch_execute(&format!("DROP DATABASE IF EXISTS \"{name}\"")).await;
            }
            let name = new_name();
            conn.batch_execute(&format!("CREATE DATABASE \"{name}\"")).await.unwrap();
            db::migrate(&config(database(&name))).await.unwrap();
            name
        })
        .await
}

fn new_name() -> String {
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs();
    format!("library_test_{now}_{}", Uuid::new_v4().simple())
}

/// An empty database of its own, so that tests can run at the same time and commit.
pub async fn test_config() -> Config {
    let template = template().await;
    let name = new_name();
    let mut conn = admin().await;
    // Postgres copies faster from a file than through its log for small databases.
    let create = format!("CREATE DATABASE \"{name}\" TEMPLATE \"{template}\" STRATEGY FILE_COPY");
    conn.batch_execute(&create).await.unwrap();
    config(database(&name))
}

pub async fn test_pool() -> Pool {
    db::pool(&test_config().await)
}

/// Someone to make changes as.
pub async fn add_user(conn: &mut AsyncPgConnection, name: &str) -> Uuid {
    sql("INSERT INTO users (issuer, subject, name, email) VALUES ('https://id.example.com', $1, $1, $1 || '@example.com') RETURNING id")
        .bind(name)
        .value(conn)
        .await
        .unwrap()
        .unwrap()
}

pub async fn librarian(conn: &mut AsyncPgConnection) -> Author {
    Author::staff(add_user(conn, "librarian").await)
}

pub async fn state_for(config: Config) -> AppState {
    let pool = db::pool(&config);
    AppState::new(config, pool).unwrap()
}

pub async fn test_state() -> AppState {
    state_for(test_config().await).await
}

/// Sends a request to the app without a socket.
pub async fn send(app: &Router, request: Request<Body>) -> Response<Body> {
    app.clone().oneshot(request).await.unwrap()
}

/// A browser that is signed in, without having been at a provider.
#[derive(Clone)]
pub struct Client {
    pub app: Router,
    pub cookie: String,
    pub csrf: String,
    pub id: Uuid,
}

pub async fn sign_in(state: &AppState, name: &str, librarian: bool) -> Client {
    let mut groups = vec!["library_users".to_owned()];
    if librarian {
        groups.push("library_librarians".to_owned());
    }
    let evidence = Evidence {
        issuer: state.config.oidc.issuer.clone(),
        subject: name.to_owned(),
        name: name.to_owned(),
        email: format!("{name}@example.com"),
        groups,
        refresh_token: None,
        id_token: None,
        provider_session: None,
    };
    let mut conn = state.db.get().await.unwrap();
    let (id, grant) = auth::save_grant(&mut conn, &evidence, &state.config)
        .await
        .unwrap();
    let (token, _) = auth::sign_in(&mut conn, grant, &state.config)
        .await
        .unwrap();
    let cookie = format!("{}={token}", auth::session_name(&state.config));
    Client {
        app: app::router(state.clone()),
        csrf: csrf(state, &cookie).await,
        cookie,
        id,
    }
}

/// What forms have to send in the session of a cookie.
pub async fn csrf(state: &AppState, cookie: &str) -> String {
    let jar = axum_extra::extract::CookieJar::from_headers(&HeaderMap::from_iter([(
        header::COOKIE,
        cookie.parse().unwrap(),
    )]));
    let mut conn = state.db.get().await.unwrap();
    auth::session_csrf(&mut conn, &jar, &state.config)
        .await
        .unwrap()
        .unwrap_or_default()
}

impl Client {
    pub async fn send(&self, request: axum::http::request::Builder, body: impl Into<Body>) -> Page {
        let request = request
            .header(header::COOKIE, &self.cookie)
            .body(body.into())
            .unwrap();
        Page::read(send(&self.app, request).await).await
    }

    pub async fn get(&self, path: &str) -> Page {
        self.send(
            Request::get(path).header(header::ACCEPT, "text/html,*/*"),
            String::new(),
        )
        .await
    }

    /// Sends a form from one of the library's own pages.
    pub async fn post(&self, path: &str, form: &[(&str, &str)]) -> Page {
        let body = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("csrf", &self.csrf)
            .extend_pairs(form)
            .finish();
        let request = Request::post(path)
            .header(header::ACCEPT, "text/html,*/*")
            .header(header::ORIGIN, ORIGIN)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
        self.send(request, body).await
    }

    pub async fn api(
        &self,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: Value,
    ) -> Page {
        let mut request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::ORIGIN, ORIGIN)
            .header("x-csrf-token", &self.csrf);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let body = if body.is_null() {
            String::new()
        } else {
            request = request.header(header::CONTENT_TYPE, "application/json");
            body.to_string()
        };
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

    #[track_caller]
    pub fn location(&self) -> &str {
        let location = self.headers.get(header::LOCATION);
        let location = location.unwrap_or_else(|| panic!("no redirect: {self:?}"));
        location.to_str().unwrap()
    }

    #[track_caller]
    pub fn expect(self, status: u16) -> Self {
        assert_eq!(self.status.as_u16(), status, "{}", self.body);
        self
    }

    #[track_caller]
    pub fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or_else(|_| panic!("not JSON: {self:?}"))
    }

    #[track_caller]
    pub fn assert_contains(&self, text: &str) {
        assert!(self.body.contains(text), "{text:?} is not in {}", self.body);
    }

    #[track_caller]
    pub fn assert_lacks(&self, text: &str) {
        assert!(!self.body.contains(text), "{text:?} is in {}", self.body);
    }

    /// Names and values of the cookies that a response sets.
    pub fn cookies(&self) -> Vec<String> {
        let cookies = self.headers.get_all(header::SET_COOKIE).iter();
        cookies
            .map(|cookie| {
                cookie
                    .to_str()
                    .unwrap()
                    .split(';')
                    .next()
                    .unwrap()
                    .to_owned()
            })
            .collect()
    }
}

/// An app with a bucket and an internet of its own.
pub async fn world() -> (AppState, bucket::Bucket, web::Web) {
    let (bucket, web) = (bucket::Bucket::start().await, web::Web::start().await);
    let mut config = test_config().await;
    web.attach(&mut config);
    config.storage = Some(bucket.storage());
    config.backup = Some(bucket.backup());
    let mut state = state_for(config).await;
    bucket.attach(&mut state);
    (state, bucket, web)
}

/// Does what the worker would, until nothing of these kinds is due.
pub async fn work(state: &AppState, kinds: &[&str]) {
    while app::worker::step(state, kinds).await.unwrap() {}
}

/// Every kind of job that follows from a change
pub const USUAL: &[&str] = &[
    "lookup", "reindex", "import", "intake", "export", "purge", "repair", "acquire", "enrich",
];

/// A published work with a printed edition. Returns the IDs of both.
pub async fn add_work(
    state: &AppState,
    author: Author,
    fields: &[(app::catalogue::Field, &str)],
    digital: bool,
) -> (String, String) {
    use app::{catalogue::mapping, graph};
    let mut record = app::catalogue::Record::default();
    for (field, value) in fields {
        record.set(*field, value).unwrap();
    }
    let mut conn = state.db.get().await.unwrap();
    let conn = &mut *conn;
    conn.transaction(async |conn| {
        let mut change = graph::ChangeSet::new("add");
        change.local_only = true;
        let new = mapping::NewWork {
            record: &record,
            state: graph::State::Published,
            digital,
            original: None,
            work: None,
        };
        let ids = mapping::create(conn, &state.config.public_url, &mut change, new).await?;
        graph::commit(conn, &state.config.public_url, author, &change).await?;
        Ok::<_, app::AppError>(ids)
    })
    .await
    .unwrap()
}

/// What triggers counted must be what counting everything again finds.
pub async fn holdings_are_right(conn: &mut AsyncPgConnection) {
    let all = "SELECT coalesce(jsonb_agg(h ORDER BY work_id), '[]')::text FROM holdings AS h
        UNION ALL SELECT coalesce(jsonb_agg(h ORDER BY instance_id), '[]')::text FROM digital_holdings AS h";
    let counted: Vec<String> = sql(all).values(conn).await.unwrap();
    conn.batch_execute("DELETE FROM holdings; SELECT count_holdings(ARRAY(SELECT id FROM entities WHERE kind = 'work'))")
        .await
        .unwrap();
    let again: Vec<String> = sql(all).values(conn).await.unwrap();
    assert_eq!(counted, again);
    assert!(
        counted.iter().any(|rows| rows.contains("work_id")),
        "nothing to compare"
    );
}

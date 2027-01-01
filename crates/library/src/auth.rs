//! Who is making a request, and what they may do.

use anyhow::Context;
use axum::{
    extract::{FromRequestParts, Request, State},
    http::{HeaderMap, Method, header, request::Parts},
    middleware::Next,
    response::{IntoResponse, Response},
};
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD};
use diesel::{dsl::now, prelude::*};
use diesel_async::{AsyncPgConnection, RunQueryDsl};
use sha2::{Digest, Sha256};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::{
    AppError, AppState, Config,
    db::Deadline,
    oidc::Identity,
    schema::{app_passwords, sessions, users},
};

const SESSION_COOKIE: &str = "session";

/// The signed-in user. Handlers can only extract it behind [`require_member`],
/// [`require_librarian`] or [`require_app_password`].
#[derive(Debug, Clone, Queryable, Selectable)]
#[diesel(table_name = users, check_for_backend(diesel::pg::Pg))]
pub struct User {
    pub id: Uuid,
    pub name: String,
    pub email: String,
    pub librarian: bool,
}

#[expect(
    clippy::unused_async_trait_impl,
    reason = "the trait's method is async"
)]
impl<S: Send + Sync> FromRequestParts<S> for User {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        // Fails safe if a route is missing its middleware.
        let user = parts.extensions.get::<Self>().cloned();
        user.ok_or(AppError::Unauthenticated)
    }
}

pub async fn require_member(
    State(state): State<AppState>,
    mut request: Request,
    next: Next,
) -> Response {
    // Borrowing the request itself across an await isn't possible, because its body isn't `Sync`.
    let session = Credentials::from_session(&request);
    match session_user(&state, session).await {
        Ok(user) => {
            request.extensions_mut().insert(user);
            next.run(request).await
        }
        Err(e) => e.into_response(),
    }
}

pub async fn require_librarian(
    State(state): State<AppState>,
    mut request: Request,
    next: Next,
) -> Response {
    // Borrowing the request itself across an await isn't possible, because its body isn't `Sync`.
    let session = Credentials::from_session(&request);
    match session_user(&state, session).await {
        Ok(user) if user.librarian => {
            request.extensions_mut().insert(user);
            next.run(request).await
        }
        Ok(_) => AppError::Forbidden("This page is only for librarians.").into_response(),
        Err(e) => e.into_response(),
    }
}

/// For apps that can't sign in through a browser. Expects an app password, either as a bearer token
/// or over HTTP Basic with any username.
pub async fn require_app_password(
    State(state): State<AppState>,
    mut request: Request,
    next: Next,
) -> Response {
    let credentials = Credentials::from_app(&request);
    let result = async {
        let token_hash = credentials.token_hash()?;
        let mut conn = credentials.connection(&state).await?;
        app_passwords::table
            .inner_join(users::table)
            .filter(app_passwords::token_hash.eq(token_hash))
            .select(User::as_select())
            .first(&mut conn)
            .await
            .optional()?
            .ok_or(AppError::Unauthenticated)
    };
    match result.await {
        Ok(user) => {
            request.extensions_mut().insert::<User>(user);
            next.run(request).await
        }
        Err(e) => e.into_response(),
    }
}

/// Stops other sites from submitting forms on behalf of a signed-in user. Browsers send `Origin`
/// with every request that changes something.
pub async fn check_origin(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let safe = matches!(*request.method(), Method::GET | Method::HEAD);
    let origin = state.config.public_url.origin().ascii_serialization();
    let origins = request.headers().get_all(header::ORIGIN);
    if safe || origins.iter().eq([origin.as_str()]) {
        next.run(request).await
    } else {
        AppError::Forbidden(
            "This request came from another site. If it didn't, PUBLIC_URL doesn't match the \
             address in your browser.",
        )
        .into_response()
    }
}

async fn session_user(state: &AppState, credentials: Credentials) -> Result<User, AppError> {
    let token_hash = credentials.token_hash()?;
    let mut conn = credentials.connection(state).await?;
    sessions::table
        .inner_join(users::table)
        .filter(sessions::token_hash.eq(token_hash))
        .filter(sessions::expires_at.gt(now))
        .select(User::as_select())
        .first(&mut conn)
        .await
        .optional()?
        .ok_or(AppError::Unauthenticated)
}

/// What a request offers to prove who sent it.
struct Credentials {
    token: Option<String>,
    deadline: Option<Deadline>,
}

impl Credentials {
    fn from_session(request: &Request) -> Self {
        let jar = CookieJar::from_headers(request.headers());
        Self {
            token: jar.get(SESSION_COOKIE).map(|c| c.value().to_owned()),
            deadline: request.extensions().get().copied(),
        }
    }

    fn from_app(request: &Request) -> Self {
        Self {
            token: app_password(request.headers()),
            deadline: request.extensions().get().copied(),
        }
    }

    fn token_hash(&self) -> Result<Vec<u8>, AppError> {
        let token = self.token.as_deref();
        token.map(hash).ok_or(AppError::Unauthenticated)
    }

    async fn connection(&self, state: &AppState) -> Result<crate::db::Connection, AppError> {
        let deadline = self.deadline.context("the request has no deadline")?;
        deadline.connection(state).await
    }
}

fn app_password(headers: &HeaderMap) -> Option<String> {
    let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let (scheme, credentials) = value.split_once(' ')?;
    if scheme.eq_ignore_ascii_case("bearer") {
        return Some(credentials.trim().to_owned());
    }
    if !scheme.eq_ignore_ascii_case("basic") {
        return None;
    }
    let decoded = base64::prelude::BASE64_STANDARD
        .decode(credentials.trim())
        .ok()?;
    let decoded = String::from_utf8(decoded).ok()?;
    Some(decoded.split_once(':')?.1.to_owned())
}

/// Creates or updates the user, and starts a session. Returns the session's token.
pub async fn sign_in(
    conn: &mut AsyncPgConnection,
    identity: &Identity,
    config: &Config,
) -> Result<String, AppError> {
    let details = (
        users::name.eq(&identity.name),
        users::email.eq(&identity.email),
        users::librarian.eq(identity.librarian),
    );
    let user_id: Uuid = diesel::insert_into(users::table)
        .values((
            users::issuer.eq(&identity.issuer),
            users::subject.eq(&identity.subject),
            details,
        ))
        .on_conflict((users::issuer, users::subject))
        .do_update()
        .set(details)
        .returning(users::id)
        .get_result(conn)
        .await?;
    let token = new_token();
    diesel::insert_into(sessions::table)
        .values((
            sessions::token_hash.eq(hash(&token)),
            sessions::user_id.eq(user_id),
            sessions::expires_at
                .eq(OffsetDateTime::now_utc() + Duration::days(config.session_days.into())),
        ))
        .execute(conn)
        .await?;
    Ok(token)
}

pub async fn sign_out(conn: &mut AsyncPgConnection, jar: &CookieJar) -> Result<(), AppError> {
    if let Some(token) = jar.get(SESSION_COOKIE) {
        diesel::delete(sessions::table.filter(sessions::token_hash.eq(hash(token.value()))))
            .execute(conn)
            .await?;
    }
    Ok(())
}

pub async fn delete_expired_sessions(conn: &mut AsyncPgConnection) -> Result<(), AppError> {
    diesel::delete(sessions::table.filter(sessions::expires_at.le(now)))
        .execute(conn)
        .await?;
    Ok(())
}

pub fn session_cookie(token: String, config: &Config) -> Cookie<'static> {
    cookie(
        SESSION_COOKIE,
        token,
        "/",
        Duration::days(config.session_days.into()),
        config,
    )
}

/// Replaces a cookie with one that the browser deletes at once.
pub fn no_session_cookie(config: &Config) -> Cookie<'static> {
    cookie(SESSION_COOKIE, String::new(), "/", Duration::ZERO, config)
}

pub(crate) fn cookie(
    name: &'static str,
    value: String,
    path: &'static str,
    max_age: Duration,
    config: &Config,
) -> Cookie<'static> {
    Cookie::build((name, value))
        .path(path)
        .max_age(max_age)
        .http_only(true)
        // Sent when following a link from another site, but not with its forms.
        .same_site(SameSite::Lax)
        .secure(config.public_url.scheme() == "https")
        .build()
}

/// 256 random bits, which can't be guessed.
pub fn new_token() -> String {
    BASE64_URL_SAFE_NO_PAD.encode(rand::random::<[u8; 32]>())
}

pub fn hash(token: &str) -> Vec<u8> {
    Sha256::digest(token).to_vec()
}

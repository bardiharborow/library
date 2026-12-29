//! Signing in and out.

use axum::{
    Extension, Router,
    extract::State,
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use axum_extra::extract::CookieJar;
use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD};
use diesel_async::AsyncConnection;
use serde::Deserialize;
use time::Duration;
use url::Url;

use super::pages;
use crate::{AppError, AppState, auth, db::Deadline, extract::Query, oidc::Attempt};

const ATTEMPT_COOKIE: &str = "sign-in";
const ATTEMPT_PATH: &str = "/auth";

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/auth/login", get(login))
        .route("/auth/callback", get(callback))
        .route("/auth/logout", post(logout))
        .route("/signed-out", get(signed_out))
}

#[derive(Deserialize)]
struct Login {
    #[serde(default)]
    next: String,
}

async fn login(
    State(state): State<AppState>,
    Query(login): Query<Login>,
    jar: CookieJar,
) -> Result<Response, AppError> {
    let next = local_path(&state.config.public_url, &login.next);
    let (url, attempt) = state.oidc.start(next).await?;
    let attempt = serde_json::to_vec(&attempt).map_err(anyhow::Error::new)?;
    let cookie = auth::cookie(
        ATTEMPT_COOKIE,
        BASE64_URL_SAFE_NO_PAD.encode(attempt),
        ATTEMPT_PATH,
        Duration::minutes(15),
        &state.config,
    );
    Ok((jar.add(cookie), Redirect::to(url.as_str())).into_response())
}

/// Only returns to this site, or a link could sign people in and then take them elsewhere.
fn local_path(public_url: &Url, next: &str) -> String {
    let url = public_url.join(next).ok();
    let Some(url) = url.filter(|url| url.origin() == public_url.origin()) else {
        return "/".to_owned();
    };
    // With more than one slash at the start, a browser would read this as another host.
    let path = url.path().trim_start_matches('/');
    match url.query() {
        Some(query) => format!("/{path}?{query}"),
        None => format!("/{path}"),
    }
}

#[derive(Deserialize)]
struct Callback {
    #[serde(default)]
    state: String,
    code: Option<String>,
    error: Option<String>,
}

async fn callback(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    Query(callback): Query<Callback>,
    jar: CookieJar,
) -> Result<Response, AppError> {
    let attempt = jar
        .get(ATTEMPT_COOKIE)
        .and_then(|cookie| BASE64_URL_SAFE_NO_PAD.decode(cookie.value()).ok())
        .and_then(|json| serde_json::from_slice::<Attempt>(&json).ok())
        // Otherwise, a link could sign someone in to another person's account.
        .filter(|attempt| attempt.state == callback.state)
        .ok_or_else(|| {
            AppError::SignIn("It took too long, or it was started in another browser.".to_owned())
        })?;
    if let Some(error) = callback.error {
        tracing::warn!("the identity provider refused a sign-in: {error:?}");
        return Err(AppError::SignIn(
            "The sign-in service refused it.".to_owned(),
        ));
    }
    let code = callback
        .code
        .ok_or_else(|| AppError::SignIn("The sign-in service sent no code.".to_owned()))?;
    let identity = state.oidc.finish(code, &attempt).await.map_err(|error| {
        tracing::warn!("sign-in failed: {error:#}");
        AppError::SignIn("The sign-in service’s answer couldn’t be checked.".to_owned())
    })?;

    let mut conn = deadline.connection(&state).await?;
    let token = conn
        .transaction(async |conn| {
            // The old session would otherwise stay valid without anyone knowing its token.
            auth::sign_out(conn, &jar).await?;
            auth::sign_in(conn, &identity, &state.config).await
        })
        .await?;
    let expired = auth::cookie(
        ATTEMPT_COOKIE,
        String::new(),
        ATTEMPT_PATH,
        Duration::ZERO,
        &state.config,
    );
    let jar = jar
        .add(expired)
        .add(auth::session_cookie(token, &state.config));
    Ok((jar, Redirect::to(&attempt.next)).into_response())
}

async fn logout(
    State(state): State<AppState>,
    Extension(deadline): Extension<Deadline>,
    jar: CookieJar,
) -> Result<Response, AppError> {
    let mut conn = deadline.connection(&state).await?;
    auth::sign_out(&mut conn, &jar).await?;
    let jar = jar.add(auth::no_session_cookie(&state.config));
    Ok((jar, Redirect::to("/signed-out")).into_response())
}

async fn signed_out() -> Result<Response, AppError> {
    pages::message(
        "Signed out",
        "You are signed out of the library. You may still be signed in to the service that you \
         signed in with.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sign_in_only_returns_to_this_site() {
        let public_url = "https://library.example.com".parse().unwrap();
        for (next, expected) in [
            ("/works/1?a=b", "/works/1?a=b"),
            ("", "/"),
            ("https://evil.example", "/"),
            ("//evil.example/a", "/"),
            ("/\\evil.example", "/"),
            ("/.//evil.example", "/evil.example"),
            ("/.///evil.example", "/evil.example"),
            ("/.//\\/evil.example", "/evil.example"),
            ("/a//b?c=//d", "/a//b?c=//d"),
            ("javascript:alert(1)", "/"),
            ("https://library.example.com:444/a", "/"),
        ] {
            assert_eq!(local_path(&public_url, next), expected, "{next}");
        }
    }
}

//! Signing in and out.

use axum::{
    Router,
    extract::State,
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use axum_extra::extract::CookieJar;
use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD};
use diesel_async::AsyncConnection;
use serde::Deserialize;
use serde_json::json;
use time::Duration;
use url::Url;

use super::pages::{self, Shell, pages};
use crate::{
    AppError, AppState,
    auth::{self, Access, User},
    db::Conn,
    extract::{Form, Query},
    guard,
    oidc::{Attempt, Purpose},
    sql::sql,
};

const ATTEMPT_COOKIE: &str = "sign-in";
const ATTEMPT_PATH: &str = "/oidc";

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/sign-in", get(sign_in))
        .route("/oidc/callback", get(callback))
        .route("/oidc/backchannel-logout", post(signed_out_elsewhere))
        .route("/sign-out", post(sign_out))
        .route("/signed-out", get(signed_out))
}

/// For signed-in users.
pub fn members() -> Router<AppState> {
    Router::new()
        .route("/sign-out-everywhere", post(sign_out_everywhere))
        .route("/devices/pair", get(pair))
}

#[derive(Deserialize)]
struct SignIn {
    #[serde(default)]
    next: String,
}

async fn sign_in(
    State(state): State<AppState>,
    Query(query): Query<SignIn>,
    jar: CookieJar,
) -> Result<Response, AppError> {
    let next = local_path(&state.config.public_url, &query.next);
    start(&state, jar, Purpose::SignIn, next).await
}

/// Connecting a reading app needs a fresh sign-in, so that an unlocked computer isn't enough.
async fn pair(
    State(state): State<AppState>,
    user: User,
    jar: CookieJar,
) -> Result<Response, AppError> {
    if !state.config.reader_pairing {
        return Err(AppError::NotFound);
    }
    start(
        &state,
        jar,
        Purpose::Pair { user: user.id },
        "/devices/new".to_owned(),
    )
    .await
}

async fn start(
    state: &AppState,
    jar: CookieJar,
    purpose: Purpose,
    next: String,
) -> Result<Response, AppError> {
    let (url, attempt) = state.oidc.start(purpose, next).await.map_err(|error| {
        tracing::error!("can't start a sign-in: {error:#}");
        AppError::Dependency(
            "The sign-in service doesn’t answer. Try again in a few minutes.".to_owned(),
        )
    })?;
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
pub fn local_path(public_url: &Url, next: &str) -> String {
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
    Query(callback): Query<Callback>,
    jar: CookieJar,
    Conn(mut conn): Conn,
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
    let evidence = state.oidc.finish(code, &attempt).await.map_err(|error| {
        tracing::warn!("sign-in failed: {error:#}");
        AppError::SignIn("The sign-in service’s answer couldn’t be checked.".to_owned())
    })?;
    let refused = Access::of(&evidence.groups, &state.config.oidc) == Access::None;

    let config = &state.config;
    let expired = auth::cookie(
        ATTEMPT_COOKIE,
        String::new(),
        ATTEMPT_PATH,
        Duration::ZERO,
        config,
    );
    let done = jar.clone().add(expired);
    if let Purpose::Pair { user } = attempt.purpose {
        // The new grant waits for the device that it's for, and belongs to this browser's session.
        let pairing = conn
            .transaction(async |conn| {
                let (signed_in, grant) = auth::save_grant(conn, &evidence, config).await?;
                if signed_in != user {
                    return Err(AppError::SignIn(
                        "You signed in as someone else. Try again with the same account."
                            .to_owned(),
                    ));
                }
                if refused {
                    return Err(AppError::Forbidden(
                        "Your account can no longer use the library.",
                    ));
                }
                Ok(grant)
            })
            .await?;
        let value =
            crate::secrets::sign(&config.secret_key, "pairing", &format!("{user} {pairing}"));
        let cookie = auth::cookie(
            "pairing",
            format!("{pairing}.{value}"),
            "/",
            Duration::minutes(15),
            config,
        );
        return Ok((done.add(cookie), Redirect::to(&attempt.next)).into_response());
    }

    let session = conn
        .transaction(async |conn| {
            // The old session would otherwise stay valid without anyone knowing its token.
            auth::sign_out(conn, &jar, config).await?;
            let (user, grant) = auth::save_grant(conn, &evidence, config).await?;
            if refused {
                auth::security_event(conn, Some(user), "sign_in_refused", json!({})).await?;
                return Ok(None);
            }
            auth::security_event(conn, Some(user), "signed_in", json!({})).await?;
            auth::sign_in(conn, grant, config).await.map(Some)
        })
        .await?;
    let Some((token, expires_at)) = session else {
        return Err(AppError::Forbidden(auth::NOT_A_MEMBER));
    };
    let jar = done.add(auth::session_cookie(token, expires_at, config));
    Ok((jar, Redirect::to(&attempt.next)).into_response())
}

#[derive(Deserialize)]
struct SignOut {
    #[serde(default)]
    csrf: String,
}

async fn sign_out(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
    Conn(mut conn): Conn,
    Form(form): Form<SignOut>,
) -> Result<Response, AppError> {
    guard::check_origin(&headers, &state.config)?;
    // Without a session, there is nothing to protect.
    if let Some(csrf) = auth::session_csrf(&mut conn, &jar, &state.config).await?
        && csrf != form.csrf
    {
        return Err(AppError::Forbidden(
            "This form is from an earlier sign-in. Load the page again.",
        ));
    }
    let ended = auth::sign_out(&mut conn, &jar, &state.config).await?;
    drop(conn);
    if let Some(token) = &ended.refresh_token {
        state.oidc.revoke(token).await;
    }
    let provider = state.oidc.logout_url(ended.id_token.as_deref()).await;
    Ok(ended_response(&state, jar, provider))
}

async fn sign_out_everywhere(
    State(state): State<AppState>,
    user: User,
    jar: CookieJar,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    let config = &state.config;
    let ended = conn
        .transaction(async |conn| {
            let ended = auth::sign_out(conn, &jar, config).await?;
            auth::sign_out_everywhere(conn, user.id).await?;
            Ok::<_, AppError>(ended)
        })
        .await?;
    drop(conn);
    if let Some(token) = &ended.refresh_token {
        state.oidc.revoke(token).await;
    }
    let provider = state.oidc.logout_url(ended.id_token.as_deref()).await;
    Ok(ended_response(&state, jar, provider))
}

/// The link to the provider has personal data, so it goes into a cookie and not the address.
fn ended_response(state: &AppState, jar: CookieJar, provider: Option<Url>) -> Response {
    let mut jar = jar.add(auth::no_session_cookie(&state.config));
    if let Some(url) = provider {
        let value = BASE64_URL_SAFE_NO_PAD.encode(url.as_str());
        jar = jar.add(auth::cookie(
            "provider-sign-out",
            value,
            "/signed-out",
            Duration::minutes(5),
            &state.config,
        ));
    }
    // Not `"cookies"`, which would also sign people out of other apps on the same domain.
    let clear = [(
        "clear-site-data",
        HeaderValue::from_static("\"cache\", \"storage\""),
    )];
    (
        StatusCode::SEE_OTHER,
        clear,
        jar,
        [(header::LOCATION, "/signed-out")],
    )
        .into_response()
}

#[derive(askama::Template)]
#[template(path = "signed_out.html")]
struct SignedOut {
    shell: Shell,
    provider: String,
}
pages!(SignedOut);

async fn signed_out(shell: Shell, jar: CookieJar) -> Result<Response, AppError> {
    let url = jar
        .get("provider-sign-out")
        .and_then(|cookie| BASE64_URL_SAFE_NO_PAD.decode(cookie.value()).ok());
    let url = url.and_then(|url| Url::parse(&String::from_utf8(url).ok()?).ok());
    let provider = url.filter(|url| matches!(url.scheme(), "https" | "http"));
    pages::render(&SignedOut {
        provider: provider.map_or_default(String::from),
        shell,
    })
}

#[derive(Deserialize)]
struct LogoutToken {
    logout_token: String,
}

/// The provider says that someone has signed out there.
async fn signed_out_elsewhere(
    State(state): State<AppState>,
    Conn(mut conn): Conn,
    Form(form): Form<LogoutToken>,
) -> Result<Response, AppError> {
    let (subject, session) =
        state
            .oidc
            .logout_token(&form.logout_token)
            .await
            .map_err(|error| {
                tracing::warn!("refused a logout notification: {error:#}");
                AppError::BadRequest("invalid logout token".to_owned())
            })?;
    sql(
        "DELETE FROM sessions USING grants, users
        WHERE grants.id = grant_id AND users.id = user_id AND issuer = $1
            AND ($2::text IS NULL OR subject = $2) AND ($3::text IS NULL OR provider_session = $3)",
    )
    .bind(&state.config.oidc.issuer)
    .bind(subject)
    .bind(session)
    .run(&mut conn)
    .await?;
    Ok(StatusCode::OK.into_response())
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

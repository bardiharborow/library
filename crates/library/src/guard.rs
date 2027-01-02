//! Checks for every request that changes something on behalf of a signed-in browser: that it comes
//! from the library's own pages, and that it has an effect only once.

use axum::{
    body::{Body, Bytes},
    extract::{FromRequest, Request, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use http_body_util::BodyExt;
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::{
    AppError, AppState, Config,
    auth::{User, hex},
    db::Deadline,
    extract::Complete,
    sql::sql,
};

/// The most that a request can hold. Files go to the bucket instead.
pub const MAX_BODY: usize = 2 * 1024 * 1024;
/// Larger responses are only remembered by their status.
const MAX_REPLAY: usize = 1024 * 1024;

/// A response extension for answers with a secret, which must not be kept or shown again.
#[derive(Debug, Clone, Copy)]
pub struct ShownOnce;

/// Browsers send `Origin` with every request that changes something.
pub fn check_origin(headers: &HeaderMap, config: &Config) -> Result<(), AppError> {
    let origin = config.public_url.origin().ascii_serialization();
    if headers.get_all(header::ORIGIN).iter().eq([origin.as_str()]) {
        Ok(())
    } else {
        Err(AppError::Forbidden(
            "This request came from another site. If it didn't, PUBLIC_URL doesn't match the \
             address in your browser.",
        ))
    }
}

/// Needs the user, so it has to run after the middleware that finds them.
pub async fn guard(
    State(state): State<AppState>,
    user: User,
    request: Request,
    next: Next,
) -> Response {
    if matches!(*request.method(), Method::GET | Method::HEAD) {
        return next.run(request).await;
    }
    match check(&state, &user, request, next).await {
        Ok(response) => response,
        Err(error) => error.into_response(),
    }
}

async fn check(
    state: &AppState,
    user: &User,
    request: Request,
    next: Next,
) -> Result<Response, AppError> {
    check_origin(request.headers(), &state.config)?;
    let Complete(request) = Complete::from_request(request, state).await?;
    let (parts, body) = request.into_parts();
    let body = body.collect().await.map_err(anyhow::Error::new)?.to_bytes();
    let is_form = parts
        .headers
        .get(header::CONTENT_TYPE)
        .is_some_and(|value| {
            value
                .as_bytes()
                .starts_with(b"application/x-www-form-urlencoded")
        });
    let mut fields: Vec<(String, String)> = Vec::new();
    if is_form {
        fields = url::form_urlencoded::parse(&body).into_owned().collect();
    }
    let value = |header: &str, field: &str| {
        let header = parts
            .headers
            .get(header)
            .and_then(|value| value.to_str().ok());
        let field = fields
            .iter()
            .find(|(name, _)| name == field)
            .map(|(_, value)| value.as_str());
        header.or(field).unwrap_or("").to_owned()
    };
    // Other sites can't read it, so they can't send it.
    if value("x-csrf-token", "csrf") != user.csrf {
        return Err(AppError::Forbidden(
            "This form is from an earlier sign-in. Go back, load the page again and repeat the change.",
        ));
    }
    let key = value("idempotency-key", "key");
    if key.len() > 200 {
        return Err(AppError::BadRequest(
            "The idempotency key is too long.".to_owned(),
        ));
    }
    let deadline = parts.extensions.get::<Deadline>().copied();
    let route = format!("{} {}", parts.method, parts.uri.path());
    let mut digest = Sha256::new();
    digest.update(parts.uri.query().unwrap_or(""));
    if is_form {
        for (name, value) in fields.iter().filter(|(name, _)| name != "csrf") {
            digest.update(name.len().to_be_bytes());
            digest.update(name);
            digest.update(value.len().to_be_bytes());
            digest.update(value);
        }
    } else {
        digest.update(&body);
    }
    let digest = digest.finalize().to_vec();
    let mut request = Request::from_parts(parts, Body::from(body));
    request.extensions_mut().insert(RequestKey(key.clone()));
    if key.is_empty() {
        return Ok(next.run(request).await);
    }

    let deadline = deadline.ok_or_else(|| anyhow::anyhow!("the request has no deadline"))?;
    if let Some(replay) = begin(state, deadline, user, &route, &key, digest).await? {
        return Ok(replay);
    }
    let response = next.run(request).await;
    finish(state, user, &route, &key, response).await
}

/// The key that a request was sent with, or nothing. A request extension.
#[derive(Debug, Clone, Default)]
pub struct RequestKey(pub String);

/// Marks an answer that only shows a form again. The form can still be sent with other values.
#[derive(Clone)]
pub struct NothingDone;

/// Claims a key. Returns the earlier answer if the request was sent before.
async fn begin(
    state: &AppState,
    deadline: Deadline,
    user: &User,
    route: &str,
    key: &str,
    digest: Vec<u8>,
) -> Result<Option<Response>, AppError> {
    #[derive(Deserialize)]
    struct Earlier {
        same: bool,
        status: Option<u16>,
        location: Option<String>,
        etag: Option<String>,
        content_type: Option<String>,
        policy: Option<String>,
        body: Option<String>,
    }
    let mut conn = deadline.connection(state).await?;
    let claimed = sql(
        "INSERT INTO idempotency_keys AS known (actor, route, key, digest) VALUES ($1, $2, $3, $4)
        ON CONFLICT (actor, route, key) DO UPDATE SET created_at = now()
            -- The process that was working on it must have stopped.
            WHERE known.status IS NULL AND known.digest = excluded.digest
                AND known.created_at < now() - interval '2 minutes'",
    )
    .bind(user.id)
    .bind(route)
    .bind(key)
    .bind(digest.clone())
    .run(&mut conn)
    .await?;
    if claimed == 1 {
        return Ok(None);
    }
    let earlier: Option<Earlier> = sql(
        "SELECT digest = $4 AS same, status, location, etag, content_type, policy, encode(body, 'hex') AS body
        FROM idempotency_keys WHERE actor = $1 AND route = $2 AND key = $3",
    )
    .bind(user.id)
    .bind(route)
    .bind(key)
    .bind(digest)
    .optional(&mut conn)
    .await?;
    let running = || AppError::Conflict("The same request is still running.".to_owned());
    let Some(earlier) = earlier else {
        return Err(running());
    };
    if !earlier.same {
        return Err(AppError::Conflict(
            "This form was already sent with other values. Load the page again to send another."
                .to_owned(),
        ));
    }
    let status = earlier.status.ok_or_else(running)?;
    let status = StatusCode::from_u16(status).map_err(anyhow::Error::new)?;
    let Some(body) = earlier.body else {
        return Err(AppError::Conflict(
            "This was already done. Its answer can’t be shown again.".to_owned(),
        ));
    };
    let mut response = (status, hex(&body)).into_response();
    response.headers_mut().remove(header::CONTENT_TYPE);
    for (name, value) in [
        (header::LOCATION, earlier.location),
        (header::ETAG, earlier.etag),
        (header::CONTENT_TYPE, earlier.content_type),
        (header::CONTENT_SECURITY_POLICY, earlier.policy),
    ] {
        if let Some(value) = value {
            response
                .headers_mut()
                .insert(name, value.parse().map_err(anyhow::Error::new)?);
        }
    }
    response
        .headers_mut()
        .insert("idempotency-replayed", HeaderValue::from_static("true"));
    Ok(Some(response))
}

/// Remembers the answer, unless nothing came of the request.
async fn finish(
    state: &AppState,
    user: &User,
    route: &str,
    key: &str,
    response: Response,
) -> Result<Response, AppError> {
    let mut conn = state.db.get().await?;
    let status = response.status();
    if !status.is_success() && !status.is_redirection()
        || response.extensions().get::<NothingDone>().is_some()
    {
        sql("DELETE FROM idempotency_keys WHERE actor = $1 AND route = $2 AND key = $3")
            .bind(user.id)
            .bind(route)
            .bind(key)
            .run(&mut conn)
            .await?;
        return Ok(response);
    }
    let (parts, body) = response.into_parts();
    let body: Bytes = body.collect().await.map_err(anyhow::Error::new)?.to_bytes();
    let secret = parts.extensions.get::<ShownOnce>().is_some();
    let kept = (!secret && body.len() <= MAX_REPLAY).then(|| body.to_vec());
    let header = |name| {
        parts
            .headers
            .get(name)
            .and_then(|value: &HeaderValue| value.to_str().ok())
            .map(str::to_owned)
    };
    sql("UPDATE idempotency_keys SET status = $4::smallint, location = $5, etag = $6, content_type = $7, body = $8, policy = $9
        WHERE actor = $1 AND route = $2 AND key = $3")
    .bind(user.id)
    .bind(route)
    .bind(key)
    .bind(i32::from(status.as_u16()))
    .bind(header(header::LOCATION))
    .bind(header(header::ETAG))
    .bind(header(header::CONTENT_TYPE))
    .bind(kept)
    .bind(header(header::CONTENT_SECURITY_POLICY))
    .run(&mut conn)
    .await?;
    Ok(Response::from_parts(parts, Body::from(body)))
}

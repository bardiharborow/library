#![cfg(test)]
#![allow(
    clippy::large_futures,
    clippy::string_slice,
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::as_conversions,
    clippy::format_push_string,
    clippy::format_collect,
    clippy::items_after_statements,
    reason = "these only matter outside tests"
)]

mod common;

use app::{AppState, router, security_txt::SecurityTxt};
use axum::{
    body::Body,
    http::{Request, Response, StatusCode, header},
};
use http_body_util::BodyExt;
use std::time::Duration;
use time::macros::date;

use common::{ORIGIN, Page, send, state_for, test_config, test_state};

async fn test_app() -> axum::Router {
    router(test_state().await)
}

async fn get(app: &axum::Router, path: &str) -> Response<Body> {
    send(app, Request::get(path).body(Body::empty()).unwrap()).await
}

/// Like a request from a signed-in browser, whether or not the session exists.
async fn get_with_session(app: &axum::Router, path: &str) -> Response<Body> {
    let request = Request::get(path).header("cookie", "session=x");
    send(app, request.body(Body::empty()).unwrap()).await
}

async fn post(app: &axum::Router, path: &str) -> Response<Body> {
    let request = Request::post(path).header("origin", ORIGIN);
    send(app, request.body(Body::empty()).unwrap()).await
}

async fn assert_error(response: Response<Body>, status: StatusCode, message: &str) {
    let page = Page::read(response).await.expect(status.as_u16());
    assert_eq!(page.headers["content-type"], "application/problem+json");
    let problem = page.json();
    assert_eq!(
        (&problem["title"], &problem["status"]),
        (&message.into(), &status.as_u16().into())
    );
    assert_eq!(
        problem["correlationId"],
        page.headers["x-request-id"].to_str().unwrap()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn health_check_succeeds_with_a_request_id() {
    let app = test_app().await;
    let response = get(&app, "/healthz").await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert!(response.headers().contains_key("x-request-id"));
}

#[tokio::test(flavor = "multi_thread")]
async fn responses_have_security_headers() {
    let app = test_app().await;
    for path in ["/healthz", "/nope"] {
        let response = get(&app, path).await;
        for (name, value) in [
            (
                "content-security-policy",
                "default-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
            ),
            ("x-content-type-options", "nosniff"),
            ("cache-control", "private, no-cache"),
            ("cross-origin-resource-policy", "same-origin"),
            ("strict-transport-security", "max-age=31536000"),
            ("cross-origin-opener-policy", "same-origin-allow-popups"),
            ("referrer-policy", "same-origin"),
            (
                "permissions-policy",
                "camera=(), geolocation=(), microphone=()",
            ),
        ] {
            assert_eq!(response.headers()[name], value, "{name} on {path}");
        }
        // Only sent if Sentry is on.
        assert!(!response.headers().contains_key("reporting-endpoints"));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn security_txt_has_the_contact_and_an_expiry_date() {
    let mut config = test_config().await;
    config.security_txt = Some(SecurityTxt {
        contact: "mailto:security@example.com".parse().unwrap(),
        expires: date!(2030 - 01 - 31),
    });
    let app = router(state_for(config).await);
    let response = get(&app, "/.well-known/security.txt").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()[header::CONTENT_TYPE],
        "text/plain; charset=utf-8"
    );

    let body = response.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(
        body,
        "Contact: mailto:security@example.com\nExpires: 2030-01-31T00:00:00Z\n"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn security_txt_is_a_404_without_a_contact() {
    let app = test_app().await;
    let response = get(&app, "/.well-known/security.txt").await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test(flavor = "multi_thread")]
async fn unknown_route_is_a_problem() {
    let app = test_app().await;
    let response = get(&app, "/nope").await;
    assert_error(response, StatusCode::NOT_FOUND, "not found").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn wrong_method_is_a_problem() {
    let app = test_app().await;
    let response = post(&app, "/healthz").await;
    assert_error(
        response,
        StatusCode::METHOD_NOT_ALLOWED,
        "method not allowed",
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ready_when_the_database_is_up() {
    let app = test_app().await;
    let response = get(&app, "/readyz").await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
}

#[tokio::test(flavor = "multi_thread")]
async fn pool_and_request_timeouts_are_problems() {
    let mut config = test_config().await;
    config.pool_timeout = Duration::from_millis(300);
    config.database_pool_size = std::num::NonZeroU32::MIN;
    let pool = app::db::pool(&config);
    let _held = pool.get().await.unwrap();
    let app = router(AppState::new(config.clone(), pool.clone()).unwrap());
    assert_error(
        get_with_session(&app, "/devices").await,
        StatusCode::SERVICE_UNAVAILABLE,
        "service unavailable",
    )
    .await;
    config.request_timeout = Duration::from_millis(30);
    let app = router(AppState::new(config, pool.clone()).unwrap());
    assert_error(
        get_with_session(&app, "/devices").await,
        StatusCode::SERVICE_UNAVAILABLE,
        "request timed out",
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn caller_cannot_choose_the_request_id() {
    let app = test_app().await;
    let request = axum::http::Request::get("/healthz")
        .header("x-request-id", "client-id")
        .body(Body::empty())
        .unwrap();
    let response = common::send(&app, request).await;
    assert_ne!(response.headers()["x-request-id"], "client-id");
    assert_eq!(response.headers()["x-request-id"].len(), 36);
}

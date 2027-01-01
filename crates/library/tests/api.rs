#![cfg(test)]

mod common;

use app::{AppState, router, security_txt::SecurityTxt};
use axum::{
    body::Body,
    http::{Request, Response, StatusCode, header},
};
use http_body_util::BodyExt;
use serde_json::json;
use std::time::Duration;
use time::macros::date;

use common::{ORIGIN, get, json_body, send, test_app, test_app_with, test_config};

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
    assert_eq!(response.status(), status);
    assert_eq!(json_body(response).await, json!({ "error": message }));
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
            ("cache-control", "no-store"),
            ("cross-origin-resource-policy", "same-origin"),
            ("strict-transport-security", "max-age=31536000"),
            ("cross-origin-opener-policy", "same-origin-allow-popups"),
            ("referrer-policy", "strict-origin-when-cross-origin"),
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
    let mut config = test_config();
    config.security_txt = Some(SecurityTxt {
        contact: "mailto:security@example.com".parse().unwrap(),
        expires: date!(2030 - 01 - 31),
    });
    let app = test_app_with(config).await;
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
async fn unknown_route_is_a_json_404() {
    let app = test_app().await;
    let response = get(&app, "/nope").await;
    assert_error(response, StatusCode::NOT_FOUND, "not found").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn wrong_method_is_a_json_405() {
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
async fn pool_and_request_timeouts_return_json() {
    let mut config = test_config();
    config.pool_timeout = Duration::from_millis(300);
    let pool = common::test_pool(&config);
    let _held = pool.get().await.unwrap();
    let app = router(AppState::new(config.clone(), pool.clone()).unwrap());
    assert_error(
        get_with_session(&app, "/agents/00000000-0000-0000-0000-000000000000").await,
        StatusCode::SERVICE_UNAVAILABLE,
        "service unavailable",
    )
    .await;
    config.request_timeout = Duration::from_millis(30);
    let app = router(AppState::new(config, pool.clone()).unwrap());
    assert_error(
        get_with_session(&app, "/agents/00000000-0000-0000-0000-000000000000").await,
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

#[tokio::test(flavor = "multi_thread")]
async fn statement_budget_shrinks_after_waiting_and_resets_on_checkout() {
    use diesel::{dsl::sql, select, sql_types::BigInt};
    use diesel_async::{RunQueryDsl, SimpleAsyncConnection};

    let mut config = test_config();
    config.request_timeout = Duration::from_secs(3);
    let pool = common::test_pool(&config);
    let mut held = pool.get().await.unwrap();
    // Expose the active statement timeout through the test connection only.
    held.batch_execute(
        "CREATE TEMP VIEW agents AS
             SELECT '00000000-0000-0000-0000-000000000000'::uuid AS id, 'person' AS kind,
                 'budget ' || setting AS name, ''::text AS uri,
                 ''::text AS dates, ''::text AS short_name, ''::text AS preferred_name,
                 NULL::uuid AS merged_into, 'budget ' || setting AS display_name
             FROM pg_settings WHERE name = 'statement_timeout';
         CREATE TEMP VIEW users AS SELECT '00000000-0000-0000-0000-000000000000'::uuid AS id, ''::text AS name, ''::text AS email,
             false AS librarian;
         CREATE TEMP VIEW sessions AS SELECT sha256('x') AS token_hash, id AS user_id,
             'infinity'::timestamptz AS expires_at FROM users",
    )
    .await
    .unwrap();
    let app = router(AppState::new(config, pool.clone()).unwrap());
    let (response, ()) = tokio::join!(
        biased;
        get_with_session(&app, "/agents/00000000-0000-0000-0000-000000000000"),
        async {
            tokio::time::sleep(Duration::from_millis(150)).await;
            drop(held);
        }
    );
    let page = common::Page::read(response).await;
    assert_eq!(page.status, StatusCode::OK, "{}", page.body);
    let (_, budget) = page.body.split_once("<h1>budget ").unwrap();
    let budget: u64 = budget.split('<').next().unwrap().parse().unwrap();
    assert!((1..=2900).contains(&budget), "{budget}");
    let mut conn = pool.get().await.unwrap();
    let reset = select(sql::<BigInt>(
        "(SELECT setting::bigint FROM pg_settings WHERE name = 'statement_timeout')",
    ))
    .get_result::<i64>(&mut conn)
    .await
    .unwrap();
    assert_eq!(reset, 25_000);
}

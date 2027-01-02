//! Tests of signing in and of what it allows, against a small identity provider.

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
#[path = "common/provider.rs"]
mod provider;

use app::{AppState, config::GroupSource, router, sql::sql};
use axum::{
    body::Body,
    http::{Request, StatusCode, header},
};
use serde_json::{Value, json};
use time::OffsetDateTime;

use common::{Client, ORIGIN, csrf, send, sign_in, state_for, test_state};
use provider::{Provider, Refresh, visit};

async fn client(state: &AppState, cookie: String) -> Client {
    Client {
        app: router(state.clone()),
        csrf: csrf(state, &cookie).await,
        cookie,
        id: uuid::Uuid::nil(),
    }
}

/// Makes what is known about everyone's groups older.
async fn age_evidence(state: &AppState, hours: i32) {
    let mut conn = state.db.get().await.unwrap();
    sql("UPDATE grants SET evidence_at = now() - make_interval(hours => $1), retry_at = '-infinity'")
        .bind(hours)
        .run(&mut conn)
        .await
        .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn people_sign_in_and_out() {
    let provider = Provider::start().await;
    let state = state_for(provider.config().await).await;

    let page = visit(&state, "/devices?a=b", "").await;
    assert_eq!(page.location(), "/sign-in?next=%2Fdevices%3Fa%3Db");

    let page = provider.sign_in(&state).await;
    assert_eq!(page.location(), "/devices");
    for cookie in page.headers.get_all(header::SET_COOKIE) {
        let cookie = cookie.to_str().unwrap();
        assert!(cookie.contains("HttpOnly; SameSite=Lax"), "{cookie}");
    }
    let session = provider.session(&state).await;
    let browser = client(&state, session.clone()).await;
    browser
        .get("/devices")
        .await
        .expect(200)
        .assert_contains("Sign out Ada");

    // Without the token, and then with it
    let request = Request::post("/sign-out")
        .header(header::COOKIE, &session)
        .header(header::ORIGIN, ORIGIN)
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
    let page = send(
        &router(state.clone()),
        request.body("csrf=wrong".into()).unwrap(),
    )
    .await;
    assert_eq!(page.status(), StatusCode::FORBIDDEN);
    let page = browser.post("/sign-out", &[]).await;
    assert_eq!(page.location(), "/signed-out");
    assert_eq!(page.headers["clear-site-data"], "\"cache\", \"storage\"");
    assert!(page.cookies().contains(&"session=".to_owned()));
    let page = visit(&state, "/signed-out", &page.cookies().join("; ")).await;
    page.assert_contains(&format!("{}/end?client_id=library", provider.url));
    assert_eq!(
        visit(&state, "/devices", &session).await.location(),
        "/sign-in?next=%2Fdevices"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn cookies_are_bound_to_the_host_over_https() {
    let provider = Provider::start().await;
    let mut config = provider.config().await;
    config.public_url = "https://library.test".parse().unwrap();
    let state = state_for(config).await;
    let page = visit(&state, "/sign-in", "").await;
    let cookie = page.headers[header::SET_COOKIE].to_str().unwrap();
    assert!(cookie.contains("; Secure"), "{cookie}");
    assert_eq!(app::auth::session_name(&state.config), "__Host-session");
}

#[tokio::test(flavor = "multi_thread")]
async fn only_members_get_in() {
    let provider = Provider::start().await;
    let state = state_for(provider.config().await).await;
    for (claims, allowed) in [
        (json!({"groups": ["library_users"]}), true),
        (
            json!({"groups": ["other", "library_users", "library_librarians"]}),
            true,
        ),
        (json!({"groups": ["library_librarians"]}), false),
        (json!({"groups": ["LIBRARY_USERS"]}), false),
        (json!({"groups": []}), false),
        (json!({}), false),
        (json!({"groups": "library_users"}), false),
        (json!({"groups": {"library_users": true}}), false),
        (json!({"groups": ["library_users", 1]}), false),
        (
            json!({"groups": ["library_users"], "hasgroups": true}),
            false,
        ),
        (
            json!({"groups": ["library_users"], "_claim_names": {"groups": "a"}}),
            false,
        ),
    ] {
        provider.set(|behaviour| behaviour.claims = claims.clone());
        let page = provider.sign_in(&state).await;
        let signed_in = page
            .cookies()
            .iter()
            .any(|cookie| cookie.starts_with("session="));
        assert_eq!(signed_in, allowed, "{claims}");
        assert_eq!(
            page.status == StatusCode::SEE_OTHER,
            allowed,
            "{claims}: {page:?}"
        );
        if !allowed {
            assert_eq!(page.status, StatusCode::FORBIDDEN);
            page.assert_contains("isn’t in the group");
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn groups_come_from_one_place() {
    let provider = Provider::start().await;
    let mut config = provider.config().await;
    config.oidc.groups_from = GroupSource::Userinfo;
    let state = state_for(config).await;
    // The ID token has the group, but that isn't where the library looks.
    provider.set(|behaviour| behaviour.userinfo = json!({"sub": "123"}));
    assert_eq!(provider.sign_in(&state).await.status, StatusCode::FORBIDDEN);
    provider
        .set(|behaviour| behaviour.userinfo = json!({"sub": "other", "groups": ["library_users"]}));
    assert_eq!(
        provider.sign_in(&state).await.status,
        StatusCode::BAD_REQUEST
    );
    provider
        .set(|behaviour| behaviour.userinfo = json!({"sub": "123", "groups": ["library_users"]}));
    provider.session(&state).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn tokens_that_fail_a_check_are_refused() {
    let provider = Provider::start().await;
    let state = state_for(provider.config().await).await;
    let now = OffsetDateTime::now_utc().unix_timestamp();
    let member = |changes: Value| {
        let mut claims = json!({"groups": ["library_users"]});
        claims
            .as_object_mut()
            .unwrap()
            .extend(changes.as_object().unwrap().clone());
        claims
    };
    for claims in [
        json!({"nonce": "other"}),
        json!({"nonce": null}),
        json!({"exp": now - 90}),
        json!({"iat": now + 90}),
        json!({"nbf": now + 90}),
        json!({"aud": "another-app"}),
        json!({"azp": "another-app"}),
        json!({"iss": "https://evil.example"}),
    ] {
        provider.set(|behaviour| behaviour.claims = member(claims.clone()));
        let page = provider.sign_in(&state).await;
        assert_eq!(page.status, StatusCode::BAD_REQUEST, "{claims}");
        assert!(page.cookies().is_empty(), "{claims}");
        page.assert_contains("Sign-in failed");
    }
    // Clocks can be off by a minute.
    provider.set(|behaviour| behaviour.claims = member(json!({"exp": now - 30, "iat": now + 30})));
    provider.session(&state).await;

    provider.set(|behaviour| {
        behaviour.claims = member(json!({}));
        behaviour.signs_with = 1;
    });
    assert_eq!(
        provider.sign_in(&state).await.status,
        StatusCode::BAD_REQUEST
    );
    // The provider replaces its key.
    provider.set(|behaviour| behaviour.publishes = 1);
    provider.session(&state).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn answers_must_match_the_browser_that_asked() {
    let provider = Provider::start().await;
    let state = state_for(provider.config().await).await;
    let (token, cookie) = provider.start_sign_in(&state, "/sign-in", "").await;
    let (_, other_cookie) = provider.start_sign_in(&state, "/sign-in", "").await;
    let good = format!("/oidc/callback?code=good-code&state={token}");
    for (path, cookie) in [
        (good.as_str(), ""),
        (good.as_str(), other_cookie.as_str()),
        (good.as_str(), "sign-in=nonsense"),
        ("/oidc/callback?code=good-code&state=other", cookie.as_str()),
        ("/oidc/callback?code=good-code", cookie.as_str()),
        ("/oidc/callback", ""),
        (&format!("/oidc/callback?state={token}"), cookie.as_str()),
        (
            &format!("/oidc/callback?error=access_denied&state={token}"),
            cookie.as_str(),
        ),
        (
            &format!("/oidc/callback?code=bad-code&state={token}"),
            cookie.as_str(),
        ),
    ] {
        let page = visit(&state, path, cookie).await;
        assert_eq!(page.status, StatusCode::BAD_REQUEST, "{path} {cookie}");
        assert!(!page.cookies().iter().any(|c| c.starts_with("session=")));
    }
    // Only returns to pages of this site
    let (token, cookie) = provider
        .start_sign_in(&state, "/sign-in?next=https://evil.example/", "")
        .await;
    let path = format!("/oidc/callback?code=good-code&state={token}");
    assert_eq!(visit(&state, &path, &cookie).await.location(), "/");
}

#[tokio::test(flavor = "multi_thread")]
async fn groups_are_checked_again() {
    let provider = Provider::start().await;
    let state = state_for(provider.config().await).await;
    provider.set(|behaviour| {
        behaviour.refresh = Refresh::Works;
        behaviour.claims = json!({"groups": ["library_users", "library_librarians"]});
    });
    let browser = client(&state, provider.session(&state).await).await;
    let refreshes = || provider.set(|behaviour| behaviour.refreshes);
    browser.get("/devices").await.expect(200);
    assert_eq!(refreshes(), 0);

    // Still a member
    age_evidence(&state, 2).await;
    browser
        .get("/devices")
        .await
        .expect(200)
        .assert_contains("Administration");
    browser.get("/devices").await.expect(200);
    assert_eq!(refreshes(), 1);

    // No longer a librarian, but still a member
    provider.set(|behaviour| behaviour.claims = json!({"groups": ["library_users"]}));
    age_evidence(&state, 2).await;
    browser
        .get("/devices")
        .await
        .expect(200)
        .assert_lacks("Administration");

    // The provider is down for a while, and isn't asked each time.
    provider.set(|behaviour| behaviour.refresh = Refresh::Down);
    age_evidence(&state, 23).await;
    let before = refreshes();
    browser.get("/devices").await.expect(200);
    browser.get("/devices").await.expect(200);
    assert_eq!(refreshes(), before + 1);
    // Too long
    age_evidence(&state, 24).await;
    browser.get("/devices").await.expect(303);

    // The provider ends the grant.
    provider.set(|behaviour| behaviour.refresh = Refresh::Works);
    let browser = client(&state, provider.session(&state).await).await;
    browser.get("/devices").await.expect(200);
    provider.set(|behaviour| behaviour.refresh = Refresh::Rejects);
    age_evidence(&state, 2).await;
    browser.get("/devices").await.expect(303);

    // The membership ends.
    provider.set(|behaviour| behaviour.refresh = Refresh::Works);
    let browser = client(&state, provider.session(&state).await).await;
    provider.set(|behaviour| behaviour.claims = json!({"groups": []}));
    age_evidence(&state, 2).await;
    browser.get("/devices").await.expect(303);

    // The refreshed answer is about someone else.
    provider.set(|behaviour| behaviour.claims = json!({"groups": ["library_users"]}));
    let browser = client(&state, provider.session(&state).await).await;
    provider.set(|behaviour| behaviour.claims = json!({"sub": "456", "groups": ["library_users"]}));
    age_evidence(&state, 2).await;
    browser.get("/devices").await.expect(303);
}

#[tokio::test(flavor = "multi_thread")]
async fn tokens_of_sessions_change() {
    let state = test_state().await;
    let browser = sign_in(&state, "ada", false).await;
    let mut conn = state.db.get().await.unwrap();
    let age = "UPDATE sessions SET rotated_at = rotated_at - interval '2 hours'";
    sql(age).run(&mut conn).await.unwrap();
    let page = browser.get("/devices").await.expect(200);
    let new = Client {
        cookie: page.cookies().remove(0),
        ..browser.clone()
    };
    assert_ne!(new.cookie, browser.cookie);
    // Requests that were already on their way
    assert!(
        browser
            .get("/devices")
            .await
            .expect(200)
            .cookies()
            .is_empty()
    );

    // The browser never got the new token, and gets another.
    sql(age).run(&mut conn).await.unwrap();
    let page = browser.get("/devices").await.expect(200);
    let newest = Client {
        cookie: page.cookies().remove(0),
        ..browser.clone()
    };
    newest.get("/devices").await.expect(200);
    // It did this time, so the old one ends.
    sql("UPDATE sessions SET rotated_at = rotated_at - interval '2 minutes'")
        .run(&mut conn)
        .await
        .unwrap();
    browser.get("/devices").await.expect(303);
    newest.get("/devices").await.expect(200);
    newest
        .post("/devices/00000000-0000-0000-0000-000000000000/revoke", &[])
        .await
        .expect(404);

    sql("UPDATE sessions SET expires_at = now()")
        .run(&mut conn)
        .await
        .unwrap();
    newest.get("/devices").await.expect(303);
    // A form from an old session isn't applied, and leads to the sign-in page by a link.
    let page = newest.post("/sign-out-everywhere", &[]).await.expect(401);
    page.assert_contains("href=\"/sign-in\"");
    app::auth::clean_up(&mut conn, &state.config).await.unwrap();
    let left: i64 = sql("SELECT count(*) FROM sessions")
        .value(&mut conn)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(left, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn other_sites_cannot_submit_forms() {
    let state = test_state().await;
    let user = sign_in(&state, "ada", false).await;
    let path = "/devices/00000000-0000-0000-0000-000000000000/revoke";
    for origins in [
        &[][..],
        &["https://evil.example"],
        &["null"],
        &[ORIGIN, ORIGIN],
    ] {
        let mut request = Request::post(path)
            .header(header::COOKIE, &user.cookie)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
        for origin in origins {
            request = request.header(header::ORIGIN, *origin);
        }
        let body = Body::from(format!("csrf={}", user.csrf));
        let response = send(&user.app, request.body(body).unwrap()).await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{origins:?}");
    }
    let stranger = Client {
        csrf: sign_in(&state, "bob", false).await.csrf,
        ..user.clone()
    };
    stranger.post(path, &[]).await.expect(403);
    // With everything right, it gets as far as looking for the device.
    user.post(path, &[]).await.expect(404);
}

#[tokio::test(flavor = "multi_thread")]
async fn providers_can_end_sessions() {
    let provider = Provider::start().await;
    let state = state_for(provider.config().await).await;
    let now = OffsetDateTime::now_utc().unix_timestamp();
    let notify = async |header: Value, changes: Value| {
        let mut claims = json!({
            "iss": provider.url, "aud": "library", "iat": now, "exp": now + 60, "jti": "1", "sub": "123",
            "events": {"http://schemas.openid.net/event/backchannel-logout": {}},
        });
        claims
            .as_object_mut()
            .unwrap()
            .extend(changes.as_object().unwrap().clone());
        let token = provider.sign(0, header, claims);
        let request = Request::post("/oidc/backchannel-logout")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from(format!("logout_token={token}")))
            .unwrap();
        send(&router(state.clone()), request).await.status()
    };
    let header = json!({"alg": "EdDSA", "kid": "0", "typ": "logout+jwt"});
    let browser = client(&state, provider.session(&state).await).await;
    for (header, changes) in [
        (json!({"alg": "none", "typ": "logout+jwt"}), json!({})),
        (
            json!({"alg": "EdDSA", "kid": "0", "typ": "at+jwt"}),
            json!({}),
        ),
        (header.clone(), json!({"events": {}})),
        (header.clone(), json!({"nonce": "1"})),
        (header.clone(), json!({"aud": "other"})),
    ] {
        assert_eq!(
            notify(header.clone(), changes.clone()).await,
            StatusCode::BAD_REQUEST,
            "{header} {changes}"
        );
    }
    assert_eq!(
        notify(header.clone(), json!({"sid": "another"})).await,
        StatusCode::OK
    );
    browser.get("/devices").await.expect(200);
    assert_eq!(notify(header, json!({"sid": "s1"})).await, StatusCode::OK);
    browser.get("/devices").await.expect(303);
}

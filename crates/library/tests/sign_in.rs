//! Tests of signing in, against a small identity provider.

#![cfg(test)]

mod common;

use std::sync::{Arc, Mutex};

use app::{AppState, Config, router};
use axum::{
    Form, Json, Router,
    body::Body,
    extract::State,
    http::{HeaderMap, Request, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use base64::{
    Engine,
    prelude::{BASE64_STANDARD, BASE64_URL_SAFE_NO_PAD},
};
use openidconnect::{
    JsonWebKeyId, PrivateSigningKey,
    core::{CoreEdDsaPrivateSigningKey, CoreJwsSigningAlgorithm},
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use time::OffsetDateTime;

use common::{ORIGIN, Page, send, sign_in, test_config, test_state};

/// What the provider does at its token endpoint.
#[derive(Default)]
struct Behaviour {
    /// Replaces claims in the ID token. Null removes one.
    claims: Value,
    /// From the authorization request
    challenge: String,
    nonce: String,
    wrong_key: bool,
}

#[derive(Clone)]
struct Provider {
    url: String,
    keys: Arc<[CoreEdDsaPrivateSigningKey; 2]>,
    behaviour: Arc<Mutex<Behaviour>>,
}

fn new_key() -> CoreEdDsaPrivateSigningKey {
    // The start of every Ed25519 private key in PKCS #8 form.
    let mut der = vec![48, 46, 2, 1, 0, 48, 5, 6, 3, 43, 101, 112, 4, 34, 4, 32];
    der.extend(rand::random::<[u8; 32]>());
    let body = BASE64_STANDARD.encode(der);
    let pem = format!("-----BEGIN PRIVATE KEY-----\n{body}\n-----END PRIVATE KEY-----\n");
    let id = JsonWebKeyId::new("1".to_owned());
    CoreEdDsaPrivateSigningKey::from_ed25519_pem(&pem, Some(id)).unwrap()
}

impl Provider {
    async fn start() -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let provider = Self {
            url: format!("http://{}", listener.local_addr().unwrap()),
            keys: Arc::new([new_key(), new_key()]),
            behaviour: Arc::default(),
        };
        let app = Router::new()
            .route("/.well-known/openid-configuration", get(discovery))
            .route("/keys", get(keys))
            .route("/token", post(token))
            .with_state(provider.clone());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        provider
    }

    fn config(&self) -> Config {
        let mut config = test_config();
        config.oidc.issuer.clone_from(&self.url);
        config
    }

    fn set(&self, change: impl FnOnce(&mut Behaviour)) {
        change(&mut self.behaviour.lock().unwrap());
    }
}

async fn discovery(State(provider): State<Provider>) -> Json<Value> {
    let url = &provider.url;
    Json(json!({
        "issuer": url,
        "authorization_endpoint": format!("{url}/authorize"),
        "token_endpoint": format!("{url}/token"),
        "jwks_uri": format!("{url}/keys"),
        "response_types_supported": ["code"],
        "subject_types_supported": ["public"],
        "id_token_signing_alg_values_supported": ["EdDSA"],
    }))
}

async fn keys(State(provider): State<Provider>) -> Json<Value> {
    Json(json!({"keys": [provider.keys[0].as_verification_key()]}))
}

async fn token(
    State(provider): State<Provider>,
    headers: HeaderMap,
    Form(form): Form<std::collections::HashMap<String, String>>,
) -> Response {
    let behaviour = provider.behaviour.lock().unwrap();
    let challenge = BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(&form["code_verifier"]));
    let client = format!("Basic {}", BASE64_STANDARD.encode("library:secret"));
    if form["code"] != "good-code"
        || challenge != behaviour.challenge
        || headers[header::AUTHORIZATION] != client
        || form["redirect_uri"] != format!("{ORIGIN}/auth/callback")
    {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"error": "invalid_grant"})),
        )
            .into_response();
    }

    let now = OffsetDateTime::now_utc().unix_timestamp();
    let mut claims = json!({
        "iss": provider.url, "sub": "123", "aud": "library", "iat": now, "exp": now + 60,
        "nonce": behaviour.nonce, "name": "Ada", "email": "ada@example.com",
    });
    if let Value::Object(changes) = &behaviour.claims {
        for (key, value) in changes {
            claims[key] = value.clone();
        }
        claims.as_object_mut().unwrap().retain(|_, v| !v.is_null());
    }
    let encode = |value: Value| BASE64_URL_SAFE_NO_PAD.encode(value.to_string());
    let message = format!(
        "{}.{}",
        encode(json!({"alg": "EdDSA", "kid": "1"})),
        encode(claims)
    );
    let signature = provider.keys[usize::from(behaviour.wrong_key)]
        .sign(&CoreJwsSigningAlgorithm::EdDsa, message.as_bytes())
        .unwrap();
    let id_token = format!("{message}.{}", BASE64_URL_SAFE_NO_PAD.encode(signature));
    Json(json!({"access_token": "a", "token_type": "Bearer", "id_token": id_token})).into_response()
}

/// Only the name and value of each cookie that a response sets.
fn cookies(page: &Page) -> Vec<String> {
    page.headers
        .get_all(header::SET_COOKIE)
        .iter()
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

async fn visit(state: &AppState, path: &str, cookie: &str) -> Page {
    let request = Request::get(path)
        .header(header::COOKIE, cookie)
        .header(header::ACCEPT, "text/html")
        .body(Body::empty())
        .unwrap();
    Page::read(send(&router(state.clone()), request).await).await
}

/// Goes to the provider. Returns the state parameter and the cookie to come back with.
async fn start(state: &AppState, provider: &Provider, next: &str) -> (String, String) {
    let page = visit(state, &format!("/auth/login?next={next}"), "").await;
    let location: url::Url = page.location().parse().unwrap();
    assert!(
        location
            .as_str()
            .starts_with(&format!("{}/authorize?", provider.url))
    );
    let query: std::collections::HashMap<_, _> = location.query_pairs().into_owned().collect();
    assert_eq!(query["response_type"], "code");
    assert_eq!(query["client_id"], "library");
    assert_eq!(query["code_challenge_method"], "S256");
    assert_eq!(query["scope"], "openid profile email");
    assert_eq!(query["redirect_uri"], format!("{ORIGIN}/auth/callback"));
    provider.set(|behaviour| {
        behaviour.challenge.clone_from(&query["code_challenge"]);
        behaviour.nonce.clone_from(&query["nonce"]);
    });
    (query["state"].clone(), cookies(&page).remove(0))
}

async fn finish(state: &AppState, provider: &Provider) -> Page {
    let (token, cookie) = start(state, provider, "/account").await;
    visit(
        state,
        &format!("/auth/callback?code=good-code&state={token}"),
        &cookie,
    )
    .await
}

fn session(page: &Page) -> String {
    let session = cookies(page)
        .into_iter()
        .find(|c| c.starts_with("session="));
    session.unwrap_or_else(|| panic!("not signed in: {page:?}"))
}

#[tokio::test(flavor = "multi_thread")]
async fn people_sign_in_and_out() {
    let provider = Provider::start().await;
    let state = test_state(provider.config()).await;

    let page = visit(&state, "/account?a=b", "").await;
    assert_eq!(page.location(), "/auth/login?next=%2Faccount%3Fa%3Db");

    let page = finish(&state, &provider).await;
    assert_eq!(page.location(), "/account");
    let attributes = page.headers.get_all(header::SET_COOKIE).iter();
    for cookie in attributes {
        let cookie = cookie.to_str().unwrap();
        assert!(cookie.contains("HttpOnly; SameSite=Lax"), "{cookie}");
    }
    let session = session(&page);
    let page = visit(&state, "/account", &session).await;
    assert_eq!(page.status, StatusCode::OK);
    page.assert_contains("Ada");
    // Not a librarian without the claim.
    let page = visit(&state, "/desk", &session).await;
    assert_eq!(page.status, StatusCode::FORBIDDEN);

    let request = Request::post("/auth/logout")
        .header(header::COOKIE, &session)
        .header(header::ORIGIN, ORIGIN)
        .body(Body::empty())
        .unwrap();
    let page = Page::read(send(&router(state.clone()), request).await).await;
    assert_eq!(page.location(), "/signed-out");
    assert_eq!(cookies(&page), ["session="]);
    let page = visit(&state, "/account", &session).await;
    assert_eq!(page.location(), "/auth/login?next=%2Faccount");
}

#[tokio::test(flavor = "multi_thread")]
async fn cookies_need_https_if_the_site_has_it() {
    let provider = Provider::start().await;
    let mut config = provider.config();
    config.public_url = "https://library.test".parse().unwrap();
    let state = test_state(config).await;
    let page = visit(&state, "/auth/login", "").await;
    let cookie = page.headers[header::SET_COOKIE].to_str().unwrap();
    assert!(cookie.contains("; Secure"), "{cookie}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_claim_makes_someone_a_librarian_until_it_is_gone() {
    let provider = Provider::start().await;
    let state = test_state(provider.config()).await;
    for (claims, status) in [
        (json!({"groups": ["staff", "librarian"]}), StatusCode::OK),
        (json!({"groups": ["staff"]}), StatusCode::FORBIDDEN),
        (json!({"groups": "librarian"}), StatusCode::OK),
        (
            json!({"groups": {"librarian": true}}),
            StatusCode::FORBIDDEN,
        ),
        (json!({}), StatusCode::FORBIDDEN),
    ] {
        provider.set(|behaviour| behaviour.claims = claims.clone());
        let session = session(&finish(&state, &provider).await);
        let page = visit(&state, "/desk", &session).await;
        assert_eq!(page.status, status, "{claims}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_email_address_only_counts_once_verified() {
    let provider = Provider::start().await;
    let mut config = provider.config();
    config.oidc.librarian_claim = "email".to_owned();
    config.oidc.librarian_value = "ada@example.com".to_owned();
    let state = test_state(config).await;
    for (verified, status) in [
        (json!(null), StatusCode::FORBIDDEN),
        (json!(false), StatusCode::FORBIDDEN),
        (json!(true), StatusCode::OK),
    ] {
        provider.set(|behaviour| behaviour.claims = json!({"email_verified": verified}));
        let session = session(&finish(&state, &provider).await);
        assert_eq!(visit(&state, "/desk", &session).await.status, status);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn tokens_that_fail_a_check_are_refused() {
    let provider = Provider::start().await;
    let state = test_state(provider.config()).await;
    let past = OffsetDateTime::now_utc().unix_timestamp() - 60;
    for claims in [
        json!({"nonce": "other"}),
        json!({"nonce": null}),
        json!({"exp": past}),
        json!({"aud": "another-app"}),
        json!({"iss": "https://evil.example"}),
    ] {
        provider.set(|behaviour| behaviour.claims = claims.clone());
        let page = finish(&state, &provider).await;
        assert_eq!(page.status, StatusCode::BAD_REQUEST, "{claims}");
        assert_eq!(cookies(&page), [""; 0], "{claims}");
        page.assert_contains("Sign-in failed");
    }
    provider.set(|behaviour| {
        behaviour.claims = Value::Null;
        behaviour.wrong_key = true;
    });
    let page = finish(&state, &provider).await;
    assert_eq!(page.status, StatusCode::BAD_REQUEST);
    provider.set(|behaviour| behaviour.wrong_key = false);
    assert_eq!(finish(&state, &provider).await.location(), "/account");
}

#[tokio::test(flavor = "multi_thread")]
async fn answers_must_match_the_browser_that_asked() {
    let provider = Provider::start().await;
    let state = test_state(provider.config()).await;
    let (token, cookie) = start(&state, &provider, "/").await;
    let (_, other_cookie) = start(&state, &provider, "/").await;
    let good = format!("/auth/callback?code=good-code&state={token}");
    for (path, cookie) in [
        (good.as_str(), ""),
        (good.as_str(), other_cookie.as_str()),
        (good.as_str(), "sign-in=nonsense"),
        ("/auth/callback?code=good-code&state=other", cookie.as_str()),
        ("/auth/callback?code=good-code", cookie.as_str()),
        ("/auth/callback", ""),
        (&format!("/auth/callback?state={token}"), cookie.as_str()),
        (
            &format!("/auth/callback?error=access_denied&state={token}"),
            cookie.as_str(),
        ),
        (
            &format!("/auth/callback?code=bad-code&state={token}"),
            cookie.as_str(),
        ),
    ] {
        let page = visit(&state, path, cookie).await;
        assert_eq!(page.status, StatusCode::BAD_REQUEST, "{path} {cookie}");
        assert!(!cookies(&page).iter().any(|c| c.starts_with("session=")));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn sign_in_does_not_lead_to_other_sites() {
    let provider = Provider::start().await;
    let state = test_state(provider.config()).await;
    let (token, cookie) = start(&state, &provider, "https://evil.example/").await;
    let path = format!("/auth/callback?code=good-code&state={token}");
    assert_eq!(visit(&state, &path, &cookie).await.location(), "/");
}

#[tokio::test(flavor = "multi_thread")]
async fn sessions_end() {
    use app::schema::sessions;
    use diesel::{ExpressionMethods, QueryDsl, dsl::now};
    use diesel_async::RunQueryDsl;

    let state = test_state(test_config()).await;
    let ada = sign_in(&state, "ada", false).await;
    let bob = sign_in(&state, "bob", false).await;
    {
        let mut conn = state.db.get().await.unwrap();
        diesel::update(sessions::table.filter(sessions::user_id.eq(ada.id)))
            .set(sessions::expires_at.eq(now))
            .execute(&mut conn)
            .await
            .unwrap();
    }
    assert_eq!(ada.get("/account").await.status, StatusCode::SEE_OTHER);
    app::jobs::clean_up(&state).await.unwrap();
    assert_eq!(bob.get("/account").await.status, StatusCode::OK);
    let mut conn = state.db.get().await.unwrap();
    let left: Vec<uuid::Uuid> = sessions::table
        .select(sessions::user_id)
        .load(&mut conn)
        .await
        .unwrap();
    assert_eq!(left, [bob.id]);
}

const MEMBER_ROUTES: &[(&str, &str)] = &[
    ("GET", "/"),
    ("GET", "/account"),
    ("GET", "/agents/00000000-0000-0000-0000-000000000000"),
    ("GET", "/agents/00000000-0000-0000-0000-000000000000/about"),
    ("GET", "/series/00000000-0000-0000-0000-000000000000"),
    ("GET", "/subjects/00000000-0000-0000-0000-000000000000"),
    ("GET", "/works/00000000-0000-0000-0000-000000000000"),
    ("GET", "/covers/00000000-0000-0000-0000-000000000000"),
    (
        "GET",
        "/instances/00000000-0000-0000-0000-000000000000/marcxml",
    ),
    ("GET", "/files/00000000-0000-0000-0000-000000000000"),
    ("POST", "/account/app-passwords"),
    (
        "POST",
        "/account/app-passwords/00000000-0000-0000-0000-000000000000/delete",
    ),
    ("POST", "/loans/00000000-0000-0000-0000-000000000000/renew"),
    (
        "POST",
        "/instances/00000000-0000-0000-0000-000000000000/hold",
    ),
    ("POST", "/holds/00000000-0000-0000-0000-000000000000/cancel"),
];

const LIBRARIAN_ROUTES: &[(&str, &str)] = &[
    ("GET", "/agents/00000000-0000-0000-0000-000000000000/edit"),
    ("POST", "/agents/00000000-0000-0000-0000-000000000000/edit"),
    ("POST", "/agents/00000000-0000-0000-0000-000000000000/merge"),
    (
        "POST",
        "/agents/00000000-0000-0000-0000-000000000000/separate",
    ),
    ("GET", "/desk"),
    ("POST", "/desk/lend"),
    ("POST", "/desk/return"),
    (
        "GET",
        "/instances/00000000-0000-0000-0000-000000000000/cover",
    ),
    (
        "POST",
        "/instances/00000000-0000-0000-0000-000000000000/cover",
    ),
    (
        "POST",
        "/instances/00000000-0000-0000-0000-000000000000/cover/delete",
    ),
    ("GET", "/files"),
    ("POST", "/files/scan"),
    ("GET", "/files/upload"),
    ("GET", "/files/uploaded"),
    ("POST", "/files/00000000-0000-0000-0000-000000000000/attach"),
    ("POST", "/files/00000000-0000-0000-0000-000000000000/create"),
    ("POST", "/files/00000000-0000-0000-0000-000000000000/ignore"),
    ("GET", "/files/00000000-0000-0000-0000-000000000000/delete"),
    ("POST", "/files/00000000-0000-0000-0000-000000000000/delete"),
    ("GET", "/import"),
    ("POST", "/import"),
    ("GET", "/instances/new"),
    ("POST", "/instances/new"),
    (
        "GET",
        "/instances/00000000-0000-0000-0000-000000000000/edit",
    ),
    (
        "POST",
        "/instances/00000000-0000-0000-0000-000000000000/edit",
    ),
    (
        "POST",
        "/instances/00000000-0000-0000-0000-000000000000/delete",
    ),
    (
        "GET",
        "/instances/00000000-0000-0000-0000-000000000000/items",
    ),
    (
        "POST",
        "/instances/00000000-0000-0000-0000-000000000000/items",
    ),
    ("GET", "/items/00000000-0000-0000-0000-000000000000/edit"),
    ("POST", "/items/00000000-0000-0000-0000-000000000000/edit"),
    ("POST", "/items/00000000-0000-0000-0000-000000000000/delete"),
    ("GET", "/jobs/00000000-0000-0000-0000-000000000000"),
    ("POST", "/jobs/00000000-0000-0000-0000-000000000000/apply"),
    ("GET", "/lookup"),
    ("POST", "/lookup"),
    ("POST", "/works/00000000-0000-0000-0000-000000000000/delete"),
];

const APP_ROUTES: &[(&str, &str)] = &[
    ("POST", "/mcp"),
    ("GET", "/opds"),
    ("GET", "/opds/publications"),
    ("GET", "/opds/files/00000000-0000-0000-0000-000000000000"),
    ("GET", "/opds/covers/00000000-0000-0000-0000-000000000000"),
];

const PUBLIC_ROUTES: &[&str] = &[
    "/.well-known/security.txt",
    "/auth/callback",
    "/auth/login",
    "/auth/logout",
    "/fonts/bricolage-grotesque.woff2",
    "/fonts/figtree.woff2",
    "/healthz",
    "/icon.svg",
    "/readyz",
    "/signed-out",
    "/style.css",
];

#[tokio::test(flavor = "multi_thread")]
async fn every_route_checks_the_role() {
    let state = test_state(test_config()).await;
    let member = sign_in(&state, "member", false).await;
    let app = router(state);
    let request = |method: &str, path: &str, cookie: &str| {
        Request::builder()
            .method(method)
            .uri(path)
            .header(header::COOKIE, cookie)
            .header(header::ORIGIN, ORIGIN)
            .body(Body::empty())
            .unwrap()
    };
    for (method, path) in MEMBER_ROUTES.iter().chain(LIBRARIAN_ROUTES) {
        let response = send(&app, request(method, path, "session=wrong")).await;
        assert_eq!(
            response.status(),
            StatusCode::UNAUTHORIZED,
            "{method} {path}"
        );
    }
    for (method, path) in LIBRARIAN_ROUTES {
        let response = send(&app, request(method, path, &member.cookie)).await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{method} {path}");
    }
    for (method, path) in MEMBER_ROUTES {
        let response = send(&app, request(method, path, &member.cookie)).await;
        assert_ne!(response.status(), StatusCode::FORBIDDEN, "{method} {path}");
    }
    // A session isn't enough, or another site could make a browser use these.
    for (method, path) in APP_ROUTES {
        let response = send(&app, request(method, path, &member.cookie)).await;
        assert_eq!(
            response.status(),
            StatusCode::UNAUTHORIZED,
            "{method} {path}"
        );
    }
}

/// Fails when a route is added but not listed above, so that its role is tested too.
#[test]
fn every_route_is_listed() {
    let mut listed: Vec<&str> = MEMBER_ROUTES
        .iter()
        .chain(LIBRARIAN_ROUTES)
        .chain(APP_ROUTES)
        .map(|(_, path)| *path)
        .chain(PUBLIC_ROUTES.iter().copied())
        .collect();
    listed.sort_unstable();
    listed.dedup();
    let mut found = Vec::new();
    for file in std::fs::read_dir("src/routes").unwrap() {
        let source = std::fs::read_to_string(file.unwrap().path()).unwrap();
        for call in source.split(".route(").skip(1) {
            let path = call.split('"').nth(1).unwrap();
            found.push(path.replace("{id}", "00000000-0000-0000-0000-000000000000"));
        }
    }
    found.sort_unstable();
    found.dedup();
    assert_eq!(found, listed);
}

#[tokio::test(flavor = "multi_thread")]
async fn other_sites_cannot_submit_forms() {
    let state = test_state(test_config()).await;
    let user = sign_in(&state, "ada", false).await;
    let app = router(state);
    for origins in [
        &[][..],
        &["https://evil.example"],
        &["null"],
        &[ORIGIN, ORIGIN],
    ] {
        let mut request = Request::post("/instances/00000000-0000-0000-0000-000000000000/hold")
            .header(header::COOKIE, &user.cookie);
        for origin in origins {
            request = request.header(header::ORIGIN, *origin);
        }
        let response = send(&app, request.body(Body::empty()).unwrap()).await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{origins:?}");
    }
    // With the right origin, it gets as far as looking for the instance.
    let page = user
        .post("/instances/00000000-0000-0000-0000-000000000000/hold", &[])
        .await;
    assert_eq!(page.status, StatusCode::NOT_FOUND);
}

//! A small identity provider.

#![allow(
    dead_code,
    clippy::needless_pass_by_value,
    reason = "each test file uses other parts"
)]

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use app::{AppState, Config};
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

use crate::common::{ORIGIN, Page, send, test_config};

/// What the provider does at its token endpoint.
#[derive(Default)]
pub struct Behaviour {
    /// Replaces claims in the ID token. Null removes one.
    pub claims: Value,
    pub userinfo: Value,
    /// From the authorization request
    challenge: String,
    nonce: String,
    /// Which of the keys signs, and which one is published
    pub signs_with: usize,
    pub publishes: usize,
    pub refresh: Refresh,
    /// The only refresh token that is accepted, if they are given out
    current: String,
    pub refreshes: usize,
    pub revoked: Vec<String>,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum Refresh {
    /// The provider can't do it.
    #[default]
    Unsupported,
    Works,
    Down,
    Rejects,
}

#[derive(Clone)]
pub struct Provider {
    pub url: String,
    keys: Arc<[CoreEdDsaPrivateSigningKey; 2]>,
    pub behaviour: Arc<Mutex<Behaviour>>,
}

fn new_key(id: &str) -> CoreEdDsaPrivateSigningKey {
    // The start of every Ed25519 private key in PKCS #8 form.
    let mut der = vec![48, 46, 2, 1, 0, 48, 5, 6, 3, 43, 101, 112, 4, 34, 4, 32];
    der.extend(rand::random::<[u8; 32]>());
    let body = BASE64_STANDARD.encode(der);
    let pem = format!("-----BEGIN PRIVATE KEY-----\n{body}\n-----END PRIVATE KEY-----\n");
    CoreEdDsaPrivateSigningKey::from_ed25519_pem(&pem, Some(JsonWebKeyId::new(id.to_owned())))
        .unwrap()
}

impl Provider {
    pub async fn start() -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let provider = Self {
            url: format!("http://{}", listener.local_addr().unwrap()),
            keys: Arc::new([new_key("0"), new_key("1")]),
            behaviour: Arc::default(),
        };
        let app = Router::new()
            .route("/.well-known/openid-configuration", get(discovery))
            .route("/keys", get(keys))
            .route("/token", post(token))
            .route("/userinfo", get(userinfo))
            .route("/revoke", post(revoke))
            .with_state(provider.clone());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        provider
    }

    /// Someone in `library_users`.
    pub async fn config(&self) -> Config {
        self.set(|behaviour| behaviour.claims = json!({"groups": ["library_users"]}));
        let mut config = test_config().await;
        config.oidc.issuer.clone_from(&self.url);
        config.oidc.api_audience = Some(format!("{ORIGIN}/opds/"));
        config.oidc.native_clients = vec!["reader-app".to_owned()];
        config.reader_pairing = true;
        config
    }

    pub fn set<T>(&self, change: impl FnOnce(&mut Behaviour) -> T) -> T {
        change(&mut self.behaviour.lock().unwrap())
    }

    /// Signs any token.
    pub fn sign(&self, key: usize, header: Value, claims: Value) -> String {
        let encode = |value: Value| BASE64_URL_SAFE_NO_PAD.encode(value.to_string());
        let message = format!("{}.{}", encode(header), encode(claims));
        let signature = self.keys[key]
            .sign(&CoreJwsSigningAlgorithm::EdDsa, message.as_bytes())
            .unwrap();
        format!("{message}.{}", BASE64_URL_SAFE_NO_PAD.encode(signature))
    }

    /// An access token for a registered reading app. Null removes a claim.
    pub fn access_token(&self, changes: Value) -> String {
        let now = OffsetDateTime::now_utc().unix_timestamp();
        let claims = json!({
            "iss": self.url, "sub": "123", "aud": format!("{ORIGIN}/opds/"), "client_id": "reader-app",
            "iat": now, "exp": now + 300, "jti": "1", "scope": "openid opds.read", "groups": ["library_users"],
        });
        self.sign(
            0,
            json!({"alg": "EdDSA", "kid": "0", "typ": "at+jwt"}),
            changed(claims, &changes),
        )
    }

    fn id_token(&self, behaviour: &Behaviour, nonce: bool) -> String {
        let now = OffsetDateTime::now_utc().unix_timestamp();
        let mut claims = json!({
            "iss": self.url, "sub": "123", "aud": "library", "iat": now, "exp": now + 60, "sid": "s1",
            "name": "Ada", "email": "ada@example.com",
        });
        if nonce {
            claims["nonce"] = behaviour.nonce.clone().into();
        }
        let key = behaviour.signs_with;
        let header = json!({"alg": "EdDSA", "kid": key.to_string()});
        self.sign(key, header, changed(claims, &behaviour.claims))
    }

    /// Goes to the provider. Returns the state parameter and the cookies to come back with.
    pub async fn start_sign_in(
        &self,
        state: &AppState,
        path: &str,
        cookie: &str,
    ) -> (String, String) {
        let page = visit(state, path, cookie).await;
        let location: url::Url = page.location().parse().unwrap();
        assert!(
            location
                .as_str()
                .starts_with(&format!("{}/authorize?", self.url)),
            "{location}"
        );
        let query: HashMap<_, _> = location.query_pairs().into_owned().collect();
        assert_eq!(query["response_type"], "code");
        assert_eq!(query["client_id"], "library");
        assert_eq!(query["code_challenge_method"], "S256");
        assert_eq!(query["redirect_uri"], format!("{ORIGIN}/oidc/callback"));
        if path == "/devices/pair" {
            assert_eq!(query["prompt"], "login");
        }
        self.set(|behaviour| {
            behaviour.challenge.clone_from(&query["code_challenge"]);
            behaviour.nonce.clone_from(&query["nonce"]);
        });
        let cookies = [vec![cookie.to_owned()], page.cookies()].concat();
        (query["state"].clone(), cookies.join("; "))
    }

    /// Signs in, and returns the page that the provider led back to.
    pub async fn sign_in(&self, state: &AppState) -> Page {
        let (token, cookie) = self
            .start_sign_in(state, "/sign-in?next=/devices", "")
            .await;
        visit(
            state,
            &format!("/oidc/callback?code=good-code&state={token}"),
            &cookie,
        )
        .await
    }

    /// Signs in, and returns the session's cookie.
    pub async fn session(&self, state: &AppState) -> String {
        let page = self.sign_in(state).await;
        let session = page
            .cookies()
            .into_iter()
            .find(|cookie| cookie.starts_with("session="));
        session.unwrap_or_else(|| panic!("not signed in: {page:?}"))
    }
}

fn changed(mut claims: Value, changes: &Value) -> Value {
    for (key, value) in changes.as_object().into_iter().flatten() {
        claims[key] = value.clone();
    }
    claims
        .as_object_mut()
        .unwrap()
        .retain(|_, value| !value.is_null());
    claims
}

pub async fn visit(state: &AppState, path: &str, cookie: &str) -> Page {
    let request = Request::get(path)
        .header(header::COOKIE, cookie)
        .header(header::ACCEPT, "text/html")
        .body(Body::empty())
        .unwrap();
    Page::read(send(&app::router(state.clone()), request).await).await
}

async fn discovery(State(provider): State<Provider>) -> Json<Value> {
    let url = &provider.url;
    Json(json!({
        "issuer": url,
        "authorization_endpoint": format!("{url}/authorize"),
        "token_endpoint": format!("{url}/token"),
        "userinfo_endpoint": format!("{url}/userinfo"),
        "revocation_endpoint": format!("{url}/revoke"),
        "end_session_endpoint": format!("{url}/end"),
        "jwks_uri": format!("{url}/keys"),
        "response_types_supported": ["code"],
        "subject_types_supported": ["public"],
        "id_token_signing_alg_values_supported": ["EdDSA"],
    }))
}

async fn keys(State(provider): State<Provider>) -> Json<Value> {
    let published = provider.set(|behaviour| behaviour.publishes);
    Json(json!({"keys": [provider.keys[published].as_verification_key()]}))
}

async fn userinfo(State(provider): State<Provider>, headers: HeaderMap) -> Json<Value> {
    assert_eq!(headers[header::AUTHORIZATION], "Bearer access");
    Json(provider.set(|behaviour| behaviour.userinfo.clone()))
}

async fn revoke(
    State(provider): State<Provider>,
    Form(form): Form<HashMap<String, String>>,
) -> StatusCode {
    provider.set(|behaviour| behaviour.revoked.push(form["token"].clone()));
    StatusCode::OK
}

async fn token(
    State(provider): State<Provider>,
    headers: HeaderMap,
    Form(form): Form<HashMap<String, String>>,
) -> Response {
    let mut behaviour = provider.behaviour.lock().unwrap();
    let refused =
        |error: &str| (StatusCode::BAD_REQUEST, Json(json!({"error": error}))).into_response();
    let client = format!("Basic {}", BASE64_STANDARD.encode("library:secret"));
    if headers[header::AUTHORIZATION] != client {
        return refused("invalid_client");
    }
    let first = form["grant_type"] == "authorization_code";
    if first {
        let challenge = BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(&form["code_verifier"]));
        if form["code"] != "good-code"
            || challenge != behaviour.challenge
            || form["redirect_uri"] != format!("{ORIGIN}/oidc/callback")
        {
            return refused("invalid_grant");
        }
    } else {
        behaviour.refreshes += 1;
        match behaviour.refresh {
            Refresh::Down => return StatusCode::BAD_GATEWAY.into_response(),
            // Each refresh token works once.
            Refresh::Works if form["refresh_token"] == behaviour.current => {}
            _ => return refused("invalid_grant"),
        }
    }
    let id_token = provider.id_token(&behaviour, first);
    let mut answer =
        json!({"access_token": "access", "token_type": "Bearer", "id_token": id_token});
    if behaviour.refresh != Refresh::Unsupported {
        behaviour.current = format!("refresh-{}", rand::random::<u64>());
        answer["refresh_token"] = behaviour.current.clone().into();
    }
    Json(answer).into_response()
}

//! Signs people in with an `OpenID` Connect provider, using the authorization code flow and PKCE.

use std::time::Duration;

use anyhow::{Context, anyhow, ensure};
use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD};
use futures_util::{TryFutureExt, future::BoxFuture};
use openidconnect::{
    AsyncHttpClient, AuthorizationCode, ClientId, ClientSecret, CsrfToken, HttpRequest,
    HttpResponse, IssuerUrl, Nonce, PkceCodeChallenge, PkceCodeVerifier, RedirectUrl, Scope,
    TokenResponse,
    core::{CoreAuthenticationFlow, CoreClient, CoreProviderMetadata},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::{sync::Mutex, time::Instant};
use url::Url;

use crate::{
    catalogue::record::clean,
    config::{Config, OidcConfig},
};

/// How long to reuse the provider's settings when sending people to it.
const METADATA_TTL: Duration = Duration::from_secs(300);
const MAX_RESPONSE: usize = 1024 * 1024;

pub struct Oidc {
    config: OidcConfig,
    redirect_url: Url,
    http: Http,
    metadata: Mutex<Option<(Instant, CoreProviderMetadata)>>,
}

/// Kept in a cookie while the browser is at the provider.
#[derive(Debug, Serialize, Deserialize)]
pub struct Attempt {
    pub state: String,
    nonce: String,
    verifier: String,
    /// The page to return to
    pub next: String,
}

/// What the provider says about someone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub issuer: String,
    pub subject: String,
    pub name: String,
    pub email: String,
    pub librarian: bool,
}

impl Oidc {
    /// The HTTP client mustn't follow redirects, or a provider could send it anywhere.
    pub fn new(config: &Config, http: reqwest::Client) -> anyhow::Result<Self> {
        Ok(Self {
            config: config.oidc.clone(),
            redirect_url: config.public_url.join("auth/callback")?,
            http: Http(http),
            metadata: Mutex::new(None),
        })
    }

    /// Returns the provider's sign-in page, and what is needed to check its answer.
    pub async fn start(&self, next: String) -> anyhow::Result<(Url, Attempt)> {
        let client = CoreClient::from_provider_metadata(
            self.metadata().await?,
            ClientId::new(self.config.client_id.clone()),
            None,
        )
        .set_redirect_uri(RedirectUrl::from_url(self.redirect_url.clone()));
        let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
        let mut request = client.authorize_url(
            CoreAuthenticationFlow::AuthorizationCode,
            CsrfToken::new_random,
            Nonce::new_random,
        );
        for scope in self.config.scopes.split_whitespace() {
            // The library always adds this one.
            if scope != "openid" {
                request = request.add_scope(Scope::new(scope.to_owned()));
            }
        }
        let (url, state, nonce) = request.set_pkce_challenge(challenge).url();
        let attempt = Attempt {
            state: state.into_secret(),
            nonce: nonce.secret().clone(),
            verifier: verifier.into_secret(),
            next,
        };
        Ok((url, attempt))
    }

    /// Exchanges the code for the user's identity. The caller has already checked the state.
    pub async fn finish(&self, code: String, attempt: &Attempt) -> anyhow::Result<Identity> {
        // Always fresh, in case the provider has changed its keys.
        let metadata = self.discover().await?;
        let client = CoreClient::from_provider_metadata(
            metadata,
            ClientId::new(self.config.client_id.clone()),
            Some(ClientSecret::new(self.config.client_secret.clone())),
        )
        .set_redirect_uri(RedirectUrl::from_url(self.redirect_url.clone()));
        let response = client
            .exchange_code(AuthorizationCode::new(code))
            .context("the provider has no token endpoint")?
            .set_pkce_verifier(PkceCodeVerifier::new(attempt.verifier.clone()))
            .request_async(&self.http)
            .await
            .context("failed to exchange the authorization code")?;
        let token = response
            .id_token()
            .context("the provider sent no ID token")?;
        let claims = token
            .claims(
                &client.id_token_verifier(),
                &Nonce::new(attempt.nonce.clone()),
            )
            .context("invalid ID token")?;

        // The token has just been verified, so this only gives access to custom claims.
        let token = token.to_string();
        let payload = token.split('.').nth(1).context("malformed ID token")?;
        let raw: Value = serde_json::from_slice(&BASE64_URL_SAFE_NO_PAD.decode(payload)?)?;
        let text = |name: &str| clean(raw.get(name).and_then(Value::as_str).unwrap_or(""), false);
        let subject = claims.subject().to_string();
        let email = text("email");
        let name = [text("name"), text("preferred_username"), email.clone()]
            .into_iter()
            .find(|name| !name.is_empty());
        Ok(Identity {
            issuer: claims.issuer().to_string(),
            name: name.unwrap_or_else(|| subject.clone()),
            librarian: self.is_librarian(&raw),
            subject,
            email,
        })
    }

    fn is_librarian(&self, claims: &Value) -> bool {
        // Otherwise, someone could register with a librarian's address.
        if self.config.librarian_claim == "email"
            && claims.get("email_verified") != Some(&Value::Bool(true))
        {
            return false;
        }
        let expected = self.config.librarian_value.as_str();
        match claims.get(&self.config.librarian_claim) {
            Some(Value::Array(values)) => values.iter().any(|v| v.as_str() == Some(expected)),
            Some(value) => value.as_str() == Some(expected),
            None => false,
        }
    }

    async fn metadata(&self) -> anyhow::Result<CoreProviderMetadata> {
        let mut cached = self.metadata.lock().await;
        if let Some((fetched, metadata)) = &*cached
            && fetched.elapsed() < METADATA_TTL
        {
            return Ok(metadata.clone());
        }
        let metadata = self.discover().await?;
        *cached = Some((Instant::now(), metadata.clone()));
        Ok(metadata)
    }

    async fn discover(&self) -> anyhow::Result<CoreProviderMetadata> {
        let issuer = IssuerUrl::new(self.config.issuer.clone()).context("invalid issuer URL")?;
        CoreProviderMetadata::discover_async(issuer, &self.http)
            .await
            .context("failed to fetch the identity provider's settings")
    }
}

/// The error type that the library needs.
#[derive(Debug, thiserror::Error)]
#[error("{0:#}")]
struct HttpError(anyhow::Error);

/// A named type, because the compiler can't prove that a closure works for every lifetime.
struct Http(reqwest::Client);

impl<'c> AsyncHttpClient<'c> for Http {
    type Error = HttpError;
    type Future = BoxFuture<'c, Result<HttpResponse, HttpError>>;

    fn call(&'c self, request: HttpRequest) -> Self::Future {
        let send = async move {
            let request = reqwest::Request::try_from(request)?;
            let response = self.0.execute(request).await?;
            let mut answer = HttpResponse::new(Vec::new());
            *answer.status_mut() = response.status();
            *answer.headers_mut() = response.headers().clone();
            *answer.body_mut() = read_limited(response, MAX_RESPONSE).await?;
            anyhow::Ok(answer)
        };
        Box::pin(send.map_err(HttpError))
    }
}

/// Reads a response, unless it is unreasonably large.
pub(crate) async fn read_limited(
    mut response: reqwest::Response,
    limit: usize,
) -> anyhow::Result<Vec<u8>> {
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        ensure!(
            body.len() + chunk.len() <= limit,
            anyhow!("the response is larger than {limit} bytes")
        );
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

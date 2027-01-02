//! Signs people in with an `OpenID` Connect provider, using the authorization code flow and PKCE,
//! and asks it again later what groups they are in.

use std::time::Duration;

use anyhow::{Context, anyhow, bail, ensure};
use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD};
use chrono::{DateTime, TimeDelta, Utc};
use futures_util::{TryFutureExt, future::BoxFuture};
use openidconnect::{
    AdditionalProviderMetadata, AsyncHttpClient, AuthorizationCode, ClientId, ClientSecret,
    CsrfToken, HttpRequest, HttpResponse, IssuerUrl, JsonWebKey, Nonce, OAuth2TokenResponse,
    PkceCodeChallenge, PkceCodeVerifier, ProviderMetadata, RedirectUrl, RefreshToken,
    RequestTokenError, Scope, TokenResponse,
    core::{
        CoreAuthDisplay, CoreAuthPrompt, CoreAuthenticationFlow, CoreClaimName, CoreClaimType,
        CoreClient, CoreClientAuthMethod, CoreErrorResponseType, CoreGrantType, CoreIdToken,
        CoreIdTokenVerifier, CoreJsonWebKey, CoreJweContentEncryptionAlgorithm,
        CoreJweKeyManagementAlgorithm, CoreJwsSigningAlgorithm, CoreResponseMode, CoreResponseType,
        CoreSubjectIdentifierType,
    },
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::{sync::Mutex, time::Instant};
use url::Url;
use uuid::Uuid;

use crate::{
    catalogue::record::clean,
    config::{Config, GroupSource, OidcConfig},
};

/// How long to reuse the provider's settings and keys.
const METADATA_TTL: Duration = Duration::from_secs(300);
/// How often an unknown key can make the library look for new ones.
const KEY_REFRESH: Duration = Duration::from_secs(30);
const MAX_RESPONSE: usize = 1024 * 1024;
/// How far the provider's clock can be off, in seconds
const SKEW: i64 = 60;
pub const CALLBACK: &str = "/oidc/callback";

/// Settings that the core specification doesn't have.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Extra {
    end_session_endpoint: Option<Url>,
    revocation_endpoint: Option<Url>,
}
impl AdditionalProviderMetadata for Extra {}

type Metadata = ProviderMetadata<
    Extra,
    CoreAuthDisplay,
    CoreClientAuthMethod,
    CoreClaimName,
    CoreClaimType,
    CoreGrantType,
    CoreJweContentEncryptionAlgorithm,
    CoreJweKeyManagementAlgorithm,
    CoreJsonWebKey,
    CoreResponseMode,
    CoreResponseType,
    CoreSubjectIdentifierType,
>;

pub struct Oidc {
    config: OidcConfig,
    redirect_url: Url,
    signed_out_url: Url,
    http: Http,
    metadata: Mutex<Option<(Instant, Metadata)>>,
}

/// What a sign-in is for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Purpose {
    SignIn,
    /// To connect a reading app. Only the person who started it can.
    Pair {
        user: Uuid,
    },
}

/// Kept in a cookie while the browser is at the provider.
#[derive(Debug, Serialize, Deserialize)]
pub struct Attempt {
    pub state: String,
    nonce: String,
    verifier: String,
    /// The page to return to
    pub next: String,
    pub purpose: Purpose,
}

/// What the provider says about someone, at the time that it says so.
#[derive(Clone, PartialEq, Eq)]
pub struct Evidence {
    pub issuer: String,
    pub subject: String,
    pub name: String,
    pub email: String,
    /// Empty if the provider didn't say, which gives no access.
    pub groups: Vec<String>,
    pub refresh_token: Option<String>,
    pub id_token: Option<String>,
    pub provider_session: Option<String>,
}

/// What an access token from a reading app says.
#[derive(Debug, Clone)]
pub struct AccessToken {
    pub issuer: String,
    pub subject: String,
    pub groups: Vec<String>,
    /// In seconds since 1970
    pub issued_at: i64,
    pub scopes: Vec<String>,
}

/// Why groups couldn't be checked again.
#[derive(Debug, thiserror::Error)]
pub enum RefreshError {
    /// The provider said no, so the grant is over.
    #[error("the identity provider rejected a grant")]
    Rejected,
    #[error("the identity provider didn't answer as expected")]
    Unavailable(#[source] anyhow::Error),
}

impl Oidc {
    /// The HTTP client mustn't follow redirects, or a provider could send it anywhere.
    pub fn new(config: &Config, http: reqwest::Client) -> anyhow::Result<Self> {
        Ok(Self {
            config: config.oidc.clone(),
            redirect_url: config.public_url.join(CALLBACK)?,
            signed_out_url: config.public_url.join("/signed-out")?,
            http: Http(http),
            metadata: Mutex::new(None),
        })
    }

    /// Returns the provider's sign-in page, and what is needed to check its answer.
    pub async fn start(&self, purpose: Purpose, next: String) -> anyhow::Result<(Url, Attempt)> {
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
        if matches!(purpose, Purpose::Pair { .. }) {
            request = request
                .add_prompt(CoreAuthPrompt::Login)
                .set_max_age(Duration::ZERO);
        }
        let (url, state, nonce) = request.set_pkce_challenge(challenge).url();
        let attempt = Attempt {
            state: state.into_secret(),
            nonce: nonce.secret().clone(),
            verifier: verifier.into_secret(),
            next,
            purpose,
        };
        Ok((url, attempt))
    }

    /// Exchanges the code for the user's identity. The caller has already checked the state.
    pub async fn finish(&self, code: String, attempt: &Attempt) -> anyhow::Result<Evidence> {
        // Always fresh, in case the provider has changed its keys.
        let metadata = self.discover().await?;
        let client = CoreClient::from_provider_metadata(
            metadata.clone(),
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
        let nonce = Nonce::new(attempt.nonce.clone());
        let raw = self.check(token, &client.id_token_verifier(), |sent| match sent {
            Some(sent) if sent.secret() == nonce.secret() => Ok(()),
            _ => Err("wrong nonce".to_owned()),
        })?;
        if matches!(attempt.purpose, Purpose::Pair { .. })
            && let Some(at) = raw.get("auth_time").and_then(Value::as_i64)
        {
            ensure!(
                at > Utc::now().timestamp() - 15 * 60,
                "the provider didn't ask to sign in again"
            );
        }
        let refresh_token = response.refresh_token().map(|token| token.secret().clone());
        let access_token = response.access_token().secret();
        self.evidence(
            &metadata,
            raw,
            Some(token.to_string()),
            access_token,
            refresh_token,
        )
        .await
    }

    /// Asks the provider whether anything has changed.
    pub async fn refresh(
        &self,
        refresh_token: &str,
        subject: &str,
    ) -> Result<Evidence, RefreshError> {
        let metadata = self.metadata().await.map_err(RefreshError::Unavailable)?;
        let client = CoreClient::from_provider_metadata(
            metadata.clone(),
            ClientId::new(self.config.client_id.clone()),
            Some(ClientSecret::new(self.config.client_secret.clone())),
        );
        let token = RefreshToken::new(refresh_token.to_owned());
        let request = client
            .exchange_refresh_token(&token)
            .map_err(|error| RefreshError::Unavailable(error.into()))?;
        let response = request
            .request_async(&self.http)
            .await
            .map_err(|error| match error {
                RequestTokenError::ServerResponse(response)
                    if *response.error() == CoreErrorResponseType::InvalidGrant =>
                {
                    RefreshError::Rejected
                }
                error => RefreshError::Unavailable(anyhow::Error::new(error)),
            })?;
        // Providers may send a new token, and then the old one stops working.
        let refresh_token = response
            .refresh_token()
            .map_or_else(|| refresh_token.to_owned(), |token| token.secret().clone());
        let access_token = response.access_token().secret();
        let result = async {
            let (raw, id_token) = match (response.id_token(), self.config.groups_from) {
                (Some(token), _) => {
                    let raw = self.check(token, &client.id_token_verifier(), |_| Ok(()))?;
                    (raw, Some(token.to_string()))
                }
                (None, GroupSource::Userinfo) => (
                    serde_json::json!({"iss": self.config.issuer, "sub": subject}),
                    None,
                ),
                (None, GroupSource::IdToken) => bail!("the provider sent no new ID token"),
            };
            self.evidence(&metadata, raw, id_token, access_token, Some(refresh_token))
                .await
        };
        let evidence = result.await.map_err(RefreshError::Unavailable)?;
        if evidence.subject != subject {
            tracing::warn!("the identity provider answered for someone else");
            return Err(RefreshError::Rejected);
        }
        Ok(evidence)
    }

    /// Verifies an ID token and returns its claims, including those that the library doesn't know.
    fn check(
        &self,
        token: &CoreIdToken,
        verifier: &CoreIdTokenVerifier<'_>,
        nonce: impl FnOnce(Option<&Nonce>) -> Result<(), String>,
    ) -> anyhow::Result<Value> {
        let skew = TimeDelta::seconds(SKEW);
        let verifier = verifier
            .clone()
            .set_time_fn(move || Utc::now() - skew)
            .set_issue_time_verifier_fn(move |at: DateTime<Utc>| {
                if at > Utc::now() + skew {
                    Err("issued in the future".to_owned())
                } else {
                    Ok(())
                }
            });
        token.claims(&verifier, nonce).context("invalid ID token")?;
        // The token has just been verified, so this only gives access to custom claims.
        let raw = payload(&token.to_string())?;
        if let Some(party) = raw.get("azp") {
            ensure!(
                party.as_str() == Some(&self.config.client_id),
                "the ID token is for another app"
            );
        }
        if let Some(from) = raw.get("nbf").and_then(Value::as_i64) {
            ensure!(
                from <= Utc::now().timestamp() + SKEW,
                "the ID token isn't valid yet"
            );
        }
        Ok(raw)
    }

    async fn evidence(
        &self,
        metadata: &Metadata,
        claims: Value,
        id_token: Option<String>,
        access_token: &str,
        refresh_token: Option<String>,
    ) -> anyhow::Result<Evidence> {
        let subject = claims
            .get("sub")
            .and_then(Value::as_str)
            .context("no subject")?
            .to_owned();
        let info = match self.config.groups_from {
            GroupSource::IdToken => None,
            GroupSource::Userinfo => Some(self.userinfo(metadata, access_token, &subject).await?),
        };
        let source = info.as_ref().unwrap_or(&claims);
        let text = |name: &str| {
            let value = claims.get(name).or_else(|| info.as_ref()?.get(name));
            clean(value.and_then(Value::as_str).unwrap_or(""), false)
        };
        let email = text("email");
        let name = [text("name"), text("preferred_username"), email.clone()]
            .into_iter()
            .find(|name| !name.is_empty());
        Ok(Evidence {
            issuer: self.config.issuer.clone(),
            name: name.unwrap_or_else(|| subject.clone()),
            groups: self.groups(source),
            provider_session: claims.get("sid").and_then(Value::as_str).map(str::to_owned),
            subject,
            email,
            refresh_token,
            id_token,
        })
    }

    async fn userinfo(
        &self,
        metadata: &Metadata,
        access_token: &str,
        subject: &str,
    ) -> anyhow::Result<Value> {
        let endpoint = metadata
            .userinfo_endpoint()
            .context("the provider has no UserInfo endpoint")?;
        let response = self
            .http
            .0
            .get(endpoint.url().clone())
            .bearer_auth(access_token)
            .send()
            .await?;
        let response = response
            .error_for_status()
            .map_err(reqwest::Error::without_url)?;
        let info: Value = serde_json::from_slice(&read_limited(response, MAX_RESPONSE).await?)?;
        // Otherwise, a token that was swapped could bring someone else's groups.
        ensure!(
            info.get("sub").and_then(Value::as_str) == Some(subject),
            "UserInfo is about someone else"
        );
        Ok(info)
    }

    /// The groups in a set of claims. None if they are missing, malformed or incomplete.
    fn groups(&self, claims: &Value) -> Vec<String> {
        groups(claims, &self.config.groups_pointer)
    }

    /// Checks an access token from an app that is registered with the provider,
    /// <https://www.rfc-editor.org/rfc/rfc9068.html>.
    pub async fn access_token(&self, token: &str) -> anyhow::Result<AccessToken> {
        let audience = self
            .config
            .api_audience
            .as_deref()
            .context("OIDC_API_AUDIENCE is not set")?;
        let claims = self
            .signed(token, &["at+jwt", "application/at+jwt"], audience)
            .await?;
        let client = claims
            .get("client_id")
            .or_else(|| claims.get("azp"))
            .and_then(Value::as_str);
        ensure!(
            client.is_some_and(|client| self
                .config
                .native_clients
                .iter()
                .any(|known| known == client)),
            "the access token is for an unknown app"
        );
        let number = |name: &str| claims.get(name).and_then(Value::as_i64);
        ensure!(number("exp").is_some(), "the access token doesn't expire");
        let scopes = claims.get("scope").and_then(Value::as_str).unwrap_or("");
        Ok(AccessToken {
            issuer: self.config.issuer.clone(),
            subject: claims
                .get("sub")
                .and_then(Value::as_str)
                .context("no subject")?
                .to_owned(),
            groups: self.groups(&claims),
            issued_at: number("iat").context("the access token has no issue time")?,
            scopes: scopes.split_whitespace().map(str::to_owned).collect(),
        })
    }

    /// Checks a message that someone signed out at the provider. Returns their subject and session,
    /// <https://openid.net/specs/openid-connect-backchannel-1_0.html>.
    pub async fn logout_token(
        &self,
        token: &str,
    ) -> anyhow::Result<(Option<String>, Option<String>)> {
        let claims = self
            .signed(token, &["logout+jwt", "JWT"], &self.config.client_id)
            .await?;
        let event = "/events/http:~1~1schemas.openid.net~1event~1backchannel-logout";
        ensure!(
            claims.pointer(event).is_some_and(Value::is_object),
            "not a logout token"
        );
        ensure!(
            claims.get("nonce").is_none(),
            "a logout token can't have a nonce"
        );
        let text = |name: &str| claims.get(name).and_then(Value::as_str).map(str::to_owned);
        let (subject, session) = (text("sub"), text("sid"));
        ensure!(
            subject.is_some() || session.is_some(),
            "the logout token names nobody"
        );
        Ok((subject, session))
    }

    /// Verifies a signed token that isn't an ID token.
    async fn signed(&self, token: &str, types: &[&str], audience: &str) -> anyhow::Result<Value> {
        #[derive(Deserialize)]
        struct Header {
            alg: CoreJwsSigningAlgorithm,
            kid: Option<String>,
            typ: Option<String>,
            crit: Option<Value>,
        }
        let mut parts = token.split('.');
        let (Some(header), Some(_), Some(signature), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            bail!("malformed token");
        };
        let header: Header = serde_json::from_slice(&BASE64_URL_SAFE_NO_PAD.decode(header)?)?;
        let typ = header.typ.unwrap_or_default();
        ensure!(
            types.iter().any(|known| known.eq_ignore_ascii_case(&typ)),
            "wrong type of token"
        );
        ensure!(header.crit.is_none(), "the token needs unknown extensions");
        // Only keys that are the provider's alone. Anyone who knows a shared secret could sign.
        ensure!(
            !matches!(
                header.alg,
                CoreJwsSigningAlgorithm::None
                    | CoreJwsSigningAlgorithm::HmacSha256
                    | CoreJwsSigningAlgorithm::HmacSha384
                    | CoreJwsSigningAlgorithm::HmacSha512
            ),
            "the token isn't signed with a key of the provider"
        );
        let signature = BASE64_URL_SAFE_NO_PAD.decode(signature)?;
        let message = token.rsplit_once('.').map_or("", |(message, _)| message);

        let find = |metadata: &Metadata| {
            let keys = metadata.jwks().keys().clone();
            keys.into_iter().find(|key| match &header.kid {
                Some(id) => key.key_id().is_some_and(|known| known.as_str() == id),
                None => true,
            })
        };
        let key = match find(&self.metadata().await?) {
            Some(key) => key,
            // The provider may have changed its keys.
            None => find(&self.fresh_metadata().await?).context("unknown key")?,
        };
        key.verify_signature(&header.alg, message.as_bytes(), &signature)
            .context("invalid signature")?;

        let claims = payload(token)?;
        let now = Utc::now().timestamp();
        let number = |name: &str| claims.get(name).and_then(Value::as_i64);
        ensure!(
            claims.get("iss").and_then(Value::as_str) == Some(&self.config.issuer),
            "wrong issuer"
        );
        let audiences = match claims.get("aud") {
            Some(Value::String(one)) => vec![one.as_str()],
            Some(Value::Array(all)) => all.iter().filter_map(Value::as_str).collect(),
            _ => Vec::new(),
        };
        ensure!(
            audiences.contains(&audience),
            "the token is for something else"
        );
        ensure!(
            number("exp").is_none_or(|at| at > now - SKEW),
            "the token has expired"
        );
        ensure!(
            number("nbf").is_none_or(|at| at <= now + SKEW),
            "the token isn't valid yet"
        );
        ensure!(
            number("iat").is_none_or(|at| at <= now + SKEW),
            "the token is from the future"
        );
        Ok(claims)
    }

    /// Where to end the session at the provider, if it has such a page.
    pub async fn logout_url(&self, id_token: Option<&str>) -> Option<Url> {
        let mut url = self
            .metadata()
            .await
            .ok()?
            .additional_metadata()
            .end_session_endpoint
            .clone()?;
        {
            let mut query = url.query_pairs_mut();
            query.append_pair("client_id", &self.config.client_id);
            query.append_pair("post_logout_redirect_uri", self.signed_out_url.as_str());
            if let Some(token) = id_token {
                query.append_pair("id_token_hint", token);
            }
        }
        Some(url)
    }

    /// Ends a grant at the provider, if it can. It's over for the library either way.
    pub async fn revoke(&self, refresh_token: &str) {
        let result = async {
            let metadata = self.metadata().await?;
            let Some(url) = metadata.additional_metadata().revocation_endpoint.clone() else {
                return Ok(());
            };
            let body = url::form_urlencoded::Serializer::new(String::new())
                .append_pair("token", refresh_token)
                .append_pair("token_type_hint", "refresh_token")
                .finish();
            self.http
                .0
                .post(url)
                .basic_auth(
                    encode(&self.config.client_id),
                    Some(encode(&self.config.client_secret)),
                )
                .header("content-type", "application/x-www-form-urlencoded")
                .body(body)
                .send()
                .await?
                .error_for_status()?;
            anyhow::Ok(())
        };
        if let Err(error) = result.await {
            tracing::warn!("failed to revoke a grant at the identity provider: {error:#}");
        }
    }

    async fn metadata(&self) -> anyhow::Result<Metadata> {
        self.cached(METADATA_TTL).await
    }

    async fn fresh_metadata(&self) -> anyhow::Result<Metadata> {
        self.cached(KEY_REFRESH).await
    }

    async fn cached(&self, max_age: Duration) -> anyhow::Result<Metadata> {
        let mut cached = self.metadata.lock().await;
        if let Some((fetched, metadata)) = &*cached
            && fetched.elapsed() < max_age
        {
            return Ok(metadata.clone());
        }
        let metadata = self.discover().await?;
        *cached = Some((Instant::now(), metadata.clone()));
        Ok(metadata)
    }

    async fn discover(&self) -> anyhow::Result<Metadata> {
        let issuer = IssuerUrl::new(self.config.issuer.clone()).context("invalid issuer URL")?;
        Metadata::discover_async(issuer, &self.http)
            .await
            .context("failed to fetch the identity provider's settings")
    }
}

/// RFC 6749 wants both parts of the client's credentials encoded like a form.
fn encode(text: &str) -> String {
    url::form_urlencoded::byte_serialize(text.as_bytes()).collect()
}

fn payload(token: &str) -> anyhow::Result<Value> {
    let payload = token.split('.').nth(1).context("malformed token")?;
    Ok(serde_json::from_slice(
        &BASE64_URL_SAFE_NO_PAD.decode(payload)?,
    )?)
}

fn groups(claims: &Value, pointer: &str) -> Vec<String> {
    // Providers that have too many groups to list say where to ask instead. Following such a link
    // would let a token choose whom to trust.
    let name = pointer.trim_start_matches('/');
    let elsewhere = claims
        .get("_claim_names")
        .is_some_and(|names| names.get(name).is_some());
    if elsewhere || claims.get("hasgroups").is_some() {
        tracing::warn!("the identity provider left out the groups, because there are too many");
        return Vec::new();
    }
    let Some(Value::Array(values)) = claims.pointer(pointer) else {
        return Vec::new();
    };
    let all: Option<Vec<_>> = values
        .iter()
        .map(|v| v.as_str().map(str::to_owned))
        .collect();
    all.unwrap_or_default()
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn groups_must_be_a_complete_list() {
        let pointer = "/groups";
        assert_eq!(groups(&json!({"groups": ["a", "b"]}), pointer), ["a", "b"]);
        assert_eq!(
            groups(&json!({"roles": {"library": ["a"]}}), "/roles/library"),
            ["a"]
        );
        for claims in [
            json!({}),
            json!({"groups": "a"}),
            json!({"groups": ["a", 1]}),
            json!({"groups": {"a": true}}),
            json!({"groups": ["a"], "hasgroups": true}),
            json!({"groups": ["a"], "_claim_names": {"groups": "src1"}, "_claim_sources": {"src1": {"endpoint": "https://evil.example"}}}),
        ] {
            assert!(groups(&claims, pointer).is_empty(), "{claims}");
        }
    }
}

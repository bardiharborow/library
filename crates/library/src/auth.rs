//! Who is making a request, and what they may do. All of it follows from the groups that the
//! identity provider reports.

use std::{
    net::{IpAddr, SocketAddr},
    time::Duration,
};

use axum::{
    extract::{ConnectInfo, FromRequestParts, Request, State},
    http::{HeaderMap, Method, header, request::Parts},
    middleware::Next,
    response::{IntoResponse, Response},
};
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use base64::{Engine, prelude::BASE64_STANDARD};
use diesel_async::{AsyncConnection, AsyncPgConnection};
use serde::Deserialize;
use serde_json::json;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::{
    AppError, AppState, Config,
    config::OidcConfig,
    db::Conn,
    oidc::{Evidence, RefreshError},
    secrets::{self, hash, new_token},
    sql::sql,
};

/// How often a session gets a new token
const ROTATE_AFTER: &str = "1 hour";
/// How long to wait before asking a provider again that didn't answer
const RETRY_AFTER: &str = "5 minutes";
/// Failed attempts with device credentials that one address or device may make in `FAILURE_WINDOW`
const MAX_FAILURES: i64 = 10;
const FAILURE_WINDOW: u32 = 300;
/// What access tokens of reading apps must allow
const READER_SCOPE: &str = "opds.read";

/// The signed-in user. Handlers can only extract it behind one of this module's middlewares.
#[derive(Debug, Clone)]
pub struct User {
    /// Nil for a reading app's user who has never used the website
    pub id: Uuid,
    pub name: String,
    pub librarian: bool,
    pub channel: Channel,
    /// What the site's own forms have to send along
    pub csrf: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    Web,
    /// An app with an access token from the provider
    Native,
    /// A paired device
    Device,
}

#[expect(
    clippy::unused_async_trait_impl,
    reason = "the trait's method is async"
)]
impl<S: Send + Sync> FromRequestParts<S> for User {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        // Fails safe if a route is missing its middleware.
        let user = parts.extensions.get::<Self>().cloned();
        user.ok_or(AppError::Unauthenticated)
    }
}

/// What someone's groups allow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    None,
    Member,
    Librarian,
}

impl Access {
    pub fn of(groups: &[String], config: &OidcConfig) -> Self {
        let has = |name: &str| groups.iter().any(|group| group == name);
        match (has(&config.users_group), has(&config.librarians_group)) {
            // Librarians have to be members too.
            (false, _) => Self::None,
            (true, false) => Self::Member,
            (true, true) => Self::Librarian,
        }
    }
}

pub const NOT_A_MEMBER: &str = "Your account isn’t in the group that can use the library. Ask whoever runs the library to add you.";

pub async fn require_member(
    State(state): State<AppState>,
    conn: Conn,
    request: Request,
    next: Next,
) -> Response {
    require(state, conn, request, next, false).await
}

pub async fn require_librarian(
    State(state): State<AppState>,
    conn: Conn,
    request: Request,
    next: Next,
) -> Response {
    require(state, conn, request, next, true).await
}

async fn require(
    state: AppState,
    Conn(mut conn): Conn,
    mut request: Request,
    next: Next,
    librarian: bool,
) -> Response {
    let jar = CookieJar::from_headers(request.headers());
    let token = jar
        .get(session_name(&state.config))
        .map(|cookie| cookie.value().to_owned());
    let session = match session(&state, &mut conn, token.as_deref()).await {
        Ok(session) => session,
        Err(error) => return error.into_response(),
    };
    if librarian && !session.user.librarian {
        return AppError::Forbidden("This page is only for librarians.").into_response();
    }
    // Handlers check one out themselves. A request that held two could starve the others.
    drop(conn);
    request.extensions_mut().insert(session.user);
    let mut response = next.run(request).await;
    // A handler that signs out has already set it.
    if let Some(token) = session.new_token
        && !response.headers().contains_key(header::SET_COOKIE)
        && let Ok(cookie) = session_cookie(token, session.expires_at, &state.config)
            .to_string()
            .parse()
    {
        response.headers_mut().append(header::SET_COOKIE, cookie);
    }
    response
}

struct Session {
    user: User,
    /// If the browser should use another token from now on
    new_token: Option<String>,
    expires_at: OffsetDateTime,
}

#[derive(Deserialize)]
struct SessionRow {
    id: Uuid,
    grant_id: Uuid,
    user_id: Uuid,
    name: String,
    groups: Vec<String>,
    evidence_age: f64,
    /// Whether the request used the token before the current one
    previous: bool,
    confirmed: bool,
    rotate: bool,
    #[serde(with = "time::serde::rfc3339")]
    expires_at: OffsetDateTime,
}

/// The session that a token belongs to. Asks the provider for the user's groups if they are old.
async fn session(
    state: &AppState,
    conn: &mut AsyncPgConnection,
    token: Option<&str>,
) -> Result<Session, AppError> {
    let token_hash = hash(token.ok_or(AppError::Unauthenticated)?);
    let find = async |conn: &mut AsyncPgConnection| -> Result<SessionRow, AppError> {
        sql(format!(
            "SELECT sessions.id, grant_id, user_id, name, groups, expires_at, confirmed,
                extract(epoch FROM now() - evidence_at)::float8 AS evidence_age,
                token_hash <> $1 AS previous,
                CASE WHEN token_hash = $1 THEN rotated_at < now() - interval '{ROTATE_AFTER}'
                    ELSE rotated_at < now() - interval '1 minute' END AS rotate
            FROM sessions JOIN grants ON grants.id = grant_id JOIN users ON users.id = user_id
            WHERE expires_at > now() AND grants.created_at > revoked_before AND (token_hash = $1
                OR previous_hash = $1 AND (NOT confirmed OR rotated_at > now() - interval '1 minute'))"
        ))
        .bind(token_hash.clone())
        .optional(conn)
        .await?
        .ok_or(AppError::Unauthenticated)
    };
    let mut row = find(conn).await?;
    let oidc = &state.config.oidc;
    if row.evidence_age >= oidc.group_recheck.as_secs_f64() {
        recheck(state, conn, row.grant_id).await?;
        // It may have ended the session.
        row = find(conn).await?;
        if row.evidence_age >= oidc.group_max.as_secs_f64() {
            sql("DELETE FROM sessions WHERE id = $1")
                .bind(row.id)
                .run(conn)
                .await?;
            return Err(AppError::Unauthenticated);
        }
    }
    let access = Access::of(&row.groups, oidc);
    if access == Access::None {
        return Err(AppError::Forbidden(NOT_A_MEMBER));
    }

    let mut new_token = None;
    if row.rotate {
        let token = self::new_token();
        // Of several requests at once, only one changes the token.
        let changed = sql(
            "UPDATE sessions SET token_hash = $2, previous_hash = $3, rotated_at = now(), confirmed = false
            WHERE id = $1 AND (token_hash = $3 OR previous_hash = $3 AND NOT confirmed)",
        )
        .bind(row.id)
        .bind(hash(&token))
        .bind(token_hash)
        .run(conn)
        .await?;
        new_token = (changed == 1).then_some(token);
    } else if !row.previous && !row.confirmed {
        sql("UPDATE sessions SET confirmed = true WHERE id = $1")
            .bind(row.id)
            .run(conn)
            .await?;
    }
    Ok(Session {
        user: User {
            id: row.user_id,
            name: row.name,
            librarian: access == Access::Librarian,
            channel: Channel::Web,
            csrf: secrets::sign(&state.config.secret_key, "csrf", &row.id.to_string()),
        },
        new_token,
        expires_at: row.expires_at,
    })
}

/// Asks the provider about someone again, unless it has just failed to answer or another request is
/// already asking. Ends what depends on the grant if it's over.
pub async fn recheck(
    state: &AppState,
    conn: &mut AsyncPgConnection,
    grant: Uuid,
) -> Result<(), AppError> {
    #[derive(Deserialize)]
    struct Grant {
        user_id: Uuid,
        subject: String,
        refresh_token: Option<String>,
    }
    let recheck = state.config.oidc.group_recheck.as_secs_f64();
    conn.transaction(async |conn| {
        // Providers may replace a token each time, so requests have to take turns.
        let locked: Option<Uuid> = sql(
            "SELECT id FROM grants WHERE id = $1 AND refresh_token IS NOT NULL AND retry_at <= now()
                AND evidence_at <= now() - make_interval(secs => $2) FOR UPDATE SKIP LOCKED",
        )
        .bind(grant)
        .bind(recheck)
        .value_locked(conn)
        .await?;
        if locked.is_none() {
            return Ok(());
        }
        let row: Grant = sql(
            "SELECT user_id, subject, encode(refresh_token, 'hex') AS refresh_token
            FROM grants JOIN users ON users.id = user_id WHERE grants.id = $1",
        )
        .bind(grant)
        .one(conn)
        .await?;
        let sealed = hex(row.refresh_token.as_deref().unwrap_or(""));
        let opened = secrets::open(&state.config.secret_key, &sealed).map(String::from_utf8);
        let Ok(Ok(token)) = opened else {
            tracing::warn!("a stored grant can't be read, so its user has to sign in again");
            sql("UPDATE grants SET refresh_token = NULL WHERE id = $1").bind(grant).run(conn).await?;
            return Ok(());
        };
        match state.oidc.refresh(&token, &row.subject).await {
            Ok(evidence) => {
                let key = &state.config.secret_key;
                let token = seal(key, evidence.refresh_token.as_deref())?;
                sql("UPDATE grants SET groups = $2, evidence_at = now(), retry_at = '-infinity',
                    refresh_token = coalesce($3, refresh_token) WHERE id = $1")
                .bind(grant)
                .bind(evidence.groups.clone())
                .bind(token)
                .run(conn)
                .await?;
                if Access::of(&evidence.groups, &state.config.oidc) == Access::None {
                    end_access(conn, row.user_id, "membership_lost").await?;
                }
            }
            Err(RefreshError::Rejected) => {
                sql("UPDATE devices SET revoked_at = now() WHERE grant_id = $1 AND revoked_at IS NULL")
                    .bind(grant)
                    .run(conn)
                    .await?;
                sql("DELETE FROM sessions WHERE grant_id = $1").bind(grant).run(conn).await?;
                // Also stops it from counting as recent evidence.
                sql("UPDATE grants SET refresh_token = NULL, groups = '{}' WHERE id = $1").bind(grant).run(conn).await?;
                security_event(conn, Some(row.user_id), "grant_rejected", json!({})).await?;
            }
            Err(error @ RefreshError::Unavailable(_)) => {
                tracing::warn!(%error, "failed to check groups");
                sql(format!("UPDATE grants SET retry_at = now() + interval '{RETRY_AFTER}' WHERE id = $1"))
                    .bind(grant)
                    .run(conn)
                    .await?;
            }
        }
        Ok(())
    })
    .await
}

/// Ends every session and device of someone who may no longer use the library.
async fn end_access(
    conn: &mut AsyncPgConnection,
    user: Uuid,
    action: &str,
) -> Result<(), AppError> {
    sql("DELETE FROM sessions USING grants WHERE grants.id = grant_id AND user_id = $1")
        .bind(user)
        .run(conn)
        .await?;
    sql("UPDATE devices SET revoked_at = now() WHERE user_id = $1 AND revoked_at IS NULL")
        .bind(user)
        .run(conn)
        .await?;
    security_event(conn, Some(user), action, json!({})).await
}

pub async fn security_event(
    conn: &mut AsyncPgConnection,
    actor: Option<Uuid>,
    action: &str,
    detail: serde_json::Value,
) -> Result<(), AppError> {
    audit(conn, "security", actor, action, detail).await
}

/// Something that staff changed outside the graph, which has its own history. Kept for a year.
pub async fn change_event(
    conn: &mut AsyncPgConnection,
    actor: Uuid,
    action: &str,
    detail: serde_json::Value,
) -> Result<(), AppError> {
    audit(conn, "change", Some(actor), action, detail).await
}

async fn audit(
    conn: &mut AsyncPgConnection,
    category: &str,
    actor: Option<Uuid>,
    action: &str,
    detail: serde_json::Value,
) -> Result<(), AppError> {
    sql("INSERT INTO audit (actor, category, action, detail) VALUES ($1, $2, $3, $4)")
        .bind(actor)
        .bind(category)
        .bind(action)
        .bind(detail)
        .run(conn)
        .await?;
    Ok(())
}

/// For reading apps. They send an access token from the provider, or a paired device's credentials.
pub async fn require_reader(
    State(state): State<AppState>,
    peer: Peer,
    Conn(mut conn): Conn,
    mut request: Request,
    next: Next,
) -> Response {
    let credentials = Credentials::from_headers(request.headers());
    let cookie = CookieJar::from_headers(request.headers());
    let token = cookie
        .get(session_name(&state.config))
        .map(|cookie| cookie.value().to_owned());
    let method = request.method().clone();
    let user = match credentials {
        Some(Credentials::Bearer(token)) => native(&state, &mut conn, &token, READER_SCOPE).await,
        Some(Credentials::Basic { username, secret }) if state.config.reader_pairing => {
            device(&state, &mut conn, peer.0, &method, &username, &secret).await
        }
        Some(_) => Err(AppError::Unauthenticated),
        // Lets signed-in members look at the feeds in their browser.
        None => session(&state, &mut conn, token.as_deref())
            .await
            .map(|session| session.user),
    };
    drop(conn);
    match user {
        Ok(user) => {
            request.extensions_mut().insert(user);
            next.run(request).await
        }
        Err(error) => error.into_response(),
    }
}

/// For assistants, which also use access tokens from the provider.
pub async fn require_token(
    State(state): State<AppState>,
    Conn(mut conn): Conn,
    mut request: Request,
    next: Next,
) -> Response {
    let user = match Credentials::from_headers(request.headers()) {
        Some(Credentials::Bearer(token)) => native(&state, &mut conn, &token, "mcp.read").await,
        _ => Err(AppError::Unauthenticated),
    };
    drop(conn);
    match user {
        Ok(user) => {
            request.extensions_mut().insert(user);
            next.run(request).await
        }
        Err(error) => error.into_response(),
    }
}

async fn native(
    state: &AppState,
    conn: &mut AsyncPgConnection,
    token: &str,
    scope: &str,
) -> Result<User, AppError> {
    #[derive(Deserialize)]
    struct Known {
        id: Uuid,
        name: String,
        revoked: bool,
    }
    let token = state.oidc.access_token(token).await.map_err(|error| {
        tracing::info!("refused an access token: {error:#}");
        AppError::Unauthenticated
    })?;
    if !token.scopes.iter().any(|known| known == scope) {
        return Err(AppError::Forbidden("The access token doesn’t allow this."));
    }
    let issued =
        OffsetDateTime::from_unix_timestamp(token.issued_at).map_err(anyhow::Error::new)?;
    let known: Option<Known> = sql(
        "SELECT id, name, revoked_before >= $3 AS revoked FROM users WHERE issuer = $1 AND subject = $2",
    )
    .bind(token.issuer)
    .bind(token.subject)
    .bind(issued)
    .optional(conn)
    .await?;
    if known.as_ref().is_some_and(|known| known.revoked) {
        return Err(AppError::Unauthenticated);
    }
    if Access::of(&token.groups, &state.config.oidc) == Access::None {
        return Err(AppError::Forbidden(NOT_A_MEMBER));
    }
    let (id, name) = known.map_or_else(
        || (Uuid::nil(), String::new()),
        |known| (known.id, known.name),
    );
    Ok(User {
        id,
        name,
        librarian: false,
        channel: Channel::Native,
        csrf: String::new(),
    })
}

async fn device(
    state: &AppState,
    conn: &mut AsyncPgConnection,
    address: Option<IpAddr>,
    method: &Method,
    username: &str,
    secret: &str,
) -> Result<User, AppError> {
    #[derive(Deserialize)]
    struct Device {
        id: Uuid,
        user_id: Uuid,
        name: String,
        /// The grant to ask about. A device without one relies on its owner's latest sign-in.
        grant_id: Option<Uuid>,
        matches: bool,
    }
    if !matches!(*method, Method::GET | Method::HEAD) {
        return Err(AppError::Forbidden("Reading apps can only read."));
    }
    let username: String = username.chars().take(100).collect();
    let keys: Vec<String> = [
        Some(format!("device:{username}")),
        address.map(|address| format!("address:{address}")),
    ]
    .into_iter()
    .flatten()
    .collect();
    let most: Option<i64> = sql(
        "SELECT max(failures) FROM (SELECT count(*) AS failures FROM failed_attempts
            WHERE key = ANY ($1) AND at > now() - make_interval(secs => $2) GROUP BY key) AS counts",
    )
    .bind(keys.clone())
    .bind(f64::from(FAILURE_WINDOW))
    .value(conn)
    .await?
    .flatten();
    if most.unwrap_or(0) >= MAX_FAILURES {
        return Err(AppError::Throttled {
            retry_after: FAILURE_WINDOW.into(),
        });
    }
    let find = async |conn: &mut AsyncPgConnection| -> Result<Option<Device>, AppError> {
        // Secrets are random, so comparing their hashes tells nothing about them.
        sql("SELECT devices.id, devices.user_id, users.name, secret_hash = $2 AS matches,
                coalesce((SELECT id FROM grants WHERE id = grant_id AND refresh_token IS NOT NULL),
                    (SELECT id FROM grants WHERE user_id = devices.user_id AND created_at > revoked_before
                    ORDER BY evidence_at DESC LIMIT 1)) AS grant_id
            FROM devices JOIN users ON users.id = devices.user_id
            WHERE username = $1 AND revoked_at IS NULL AND devices.created_at > revoked_before
                AND coalesce(last_used_at, devices.created_at) > now() - make_interval(days => $3)")
        .bind(username.as_str())
        .bind(hash(secret))
        .bind(i32::from(state.config.device_unused_days))
        .optional(conn)
        .await
    };
    let Some(device) = find(conn).await?.filter(|device| device.matches) else {
        sql("INSERT INTO failed_attempts (key) SELECT unnest($1)")
            .bind(keys)
            .run(conn)
            .await?;
        return Err(AppError::Unauthenticated);
    };
    let evidence = async |conn: &mut AsyncPgConnection,
                          grant: Uuid|
           -> Result<Option<(f64, Vec<String>)>, AppError> {
        sql("SELECT jsonb_build_array(extract(epoch FROM now() - evidence_at)::float8, to_jsonb(groups)) FROM grants WHERE id = $1")
            .bind(grant)
            .value(conn)
            .await
    };
    let oidc = &state.config.oidc;
    let grant = device.grant_id.ok_or(AppError::Unauthenticated)?;
    let (mut age, mut groups) = evidence(conn, grant)
        .await?
        .ok_or(AppError::Unauthenticated)?;
    if age >= oidc.group_recheck.as_secs_f64() {
        recheck(state, conn, grant).await?;
        if find(conn).await?.is_none() {
            return Err(AppError::Unauthenticated);
        }
        (age, groups) = evidence(conn, grant)
            .await?
            .ok_or(AppError::Unauthenticated)?;
    }
    // The device isn't revoked. Signing in on the website makes it work again.
    if age >= oidc.group_max.as_secs_f64() {
        return Err(AppError::Unauthenticated);
    }
    if Access::of(&groups, oidc) == Access::None {
        return Err(AppError::Forbidden(NOT_A_MEMBER));
    }
    // Not for every page and cover
    sql("UPDATE devices SET last_used_at = now()
        WHERE id = $1 AND (last_used_at IS NULL OR last_used_at < now() - interval '5 minutes')")
    .bind(device.id)
    .run(conn)
    .await?;
    Ok(User {
        id: device.user_id,
        name: device.name,
        // Devices can only read what every member can, whoever they belong to.
        librarian: false,
        channel: Channel::Device,
        csrf: String::new(),
    })
}

enum Credentials {
    Bearer(String),
    Basic { username: String, secret: String },
}

impl Credentials {
    fn from_headers(headers: &HeaderMap) -> Option<Self> {
        let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
        let (scheme, credentials) = value.split_once(' ').unwrap_or((value, ""));
        let credentials = credentials.trim();
        if scheme.eq_ignore_ascii_case("basic") {
            let decoded = BASE64_STANDARD.decode(credentials).ok();
            let decoded = decoded
                .and_then(|decoded| String::from_utf8(decoded).ok())
                .unwrap_or_default();
            let (username, secret) = decoded.split_once(':').unwrap_or_default();
            return Some(Self::Basic {
                username: username.to_owned(),
                secret: secret.to_owned(),
            });
        }
        // Anything else is refused as an invalid token.
        Some(Self::Bearer(credentials.to_owned()))
    }
}

/// The address of whoever sent a request, if it is known.
#[derive(Debug, Clone, Copy)]
pub struct Peer(pub Option<IpAddr>);

#[expect(
    clippy::unused_async_trait_impl,
    reason = "the trait's method is async"
)]
impl FromRequestParts<AppState> for Peer {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let peer = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map(|info| info.0.ip().to_canonical());
        let trusted = |address: IpAddr| {
            state
                .config
                .trusted_proxies
                .iter()
                .any(|network| network.contains(address))
        };
        let Some(mut client) = peer.filter(|peer| trusted(*peer)) else {
            return Ok(Self(peer));
        };
        // Each proxy adds who it heard from at the end, and only the trusted ones tell the truth.
        let forwarded = parts.headers.get_all("x-forwarded-for");
        let forwarded = forwarded.iter().filter_map(|value| value.to_str().ok());
        let addresses: Vec<&str> = forwarded.flat_map(|value| value.split(',')).collect();
        for address in addresses.into_iter().rev() {
            let Ok(address) = address.trim().parse::<IpAddr>() else {
                break;
            };
            client = address.to_canonical();
            if !trusted(client) {
                break;
            }
        }
        Ok(Self(Some(client)))
    }
}

/// Saves who signed in and what the provider said. Returns the user and the grant.
pub async fn save_grant(
    conn: &mut AsyncPgConnection,
    evidence: &Evidence,
    config: &Config,
) -> Result<(Uuid, Uuid), AppError> {
    let user: Uuid = sql(
        "INSERT INTO users (issuer, subject, name, email) VALUES ($1, $2, $3, $4)
        ON CONFLICT (issuer, subject) DO UPDATE SET name = excluded.name, email = excluded.email
        RETURNING id",
    )
    .bind(&evidence.issuer)
    .bind(&evidence.subject)
    .bind(&evidence.name)
    .bind(&evidence.email)
    .value(conn)
    .await?
    .ok_or(AppError::Unauthenticated)?;
    let key = &config.secret_key;
    let grant = sql(
        "INSERT INTO grants (user_id, refresh_token, id_token, provider_session, groups, evidence_at, created_at)
        VALUES ($1, $2, $3, $4, $5, clock_timestamp(), clock_timestamp()) RETURNING id",
    )
    .bind(user)
    .bind(seal(key, evidence.refresh_token.as_deref())?)
    .bind(seal(key, evidence.id_token.as_deref())?)
    .bind(evidence.provider_session.as_deref())
    .bind(evidence.groups.clone())
    .value(conn)
    .await?;
    Ok((user, grant.ok_or(AppError::Unauthenticated)?))
}

/// Starts a session. Returns its token and when it ends.
pub async fn sign_in(
    conn: &mut AsyncPgConnection,
    grant: Uuid,
    config: &Config,
) -> Result<(String, OffsetDateTime), AppError> {
    let token = new_token();
    let expires_at = OffsetDateTime::now_utc() + time::Duration::days(config.session_days.into());
    sql("INSERT INTO sessions (token_hash, grant_id, expires_at) VALUES ($1, $2, $3)")
        .bind(hash(&token))
        .bind(grant)
        .bind(expires_at)
        .run(conn)
        .await?;
    Ok((token, expires_at))
}

/// What is left to do at the provider after a session has ended.
#[derive(Default)]
pub struct Ended {
    pub refresh_token: Option<String>,
    pub id_token: Option<String>,
}

/// What forms have to send along in the browser's session, if it has one.
pub async fn session_csrf(
    conn: &mut AsyncPgConnection,
    jar: &CookieJar,
    config: &Config,
) -> Result<Option<String>, AppError> {
    let Some(cookie) = jar.get(session_name(config)) else {
        return Ok(None);
    };
    let id: Option<Uuid> =
        sql("SELECT id FROM sessions WHERE token_hash = $1 OR previous_hash = $1")
            .bind(hash(cookie.value()))
            .value(conn)
            .await?;
    Ok(id.map(|id| secrets::sign(&config.secret_key, "csrf", &id.to_string())))
}

/// Ends the browser's session, if it has one.
pub async fn sign_out(
    conn: &mut AsyncPgConnection,
    jar: &CookieJar,
    config: &Config,
) -> Result<Ended, AppError> {
    let Some(cookie) = jar.get(session_name(config)) else {
        return Ok(Ended::default());
    };
    let grant: Option<Uuid> =
        sql("DELETE FROM sessions WHERE token_hash = $1 OR previous_hash = $1 RETURNING grant_id")
            .bind(hash(cookie.value()))
            .value(conn)
            .await?;
    let Some(grant) = grant else {
        return Ok(Ended::default());
    };
    let tokens: Option<(Option<String>, Option<String>)> =
        sql("SELECT jsonb_build_array(encode(refresh_token, 'hex'), encode(id_token, 'hex')) FROM grants WHERE id = $1")
            .bind(grant)
            .value(conn)
            .await?;
    // The groups stay, because a paired device may rely on them for a while.
    sql("UPDATE grants SET refresh_token = NULL, id_token = NULL WHERE id = $1")
        .bind(grant)
        .run(conn)
        .await?;
    let (refresh_token, id_token) = tokens.unwrap_or_default();
    let open = |sealed: Option<String>| {
        let plain = secrets::open(&config.secret_key, &hex(&sealed?)).ok()?;
        String::from_utf8(plain).ok()
    };
    Ok(Ended {
        refresh_token: open(refresh_token),
        id_token: open(id_token),
    })
}

/// Ends every session and device of a user, and refuses access tokens from before now.
pub async fn sign_out_everywhere(conn: &mut AsyncPgConnection, user: Uuid) -> Result<(), AppError> {
    sql("UPDATE users SET revoked_before = clock_timestamp() WHERE id = $1")
        .bind(user)
        .run(conn)
        .await?;
    end_access(conn, user, "signed_out_everywhere").await?;
    // None of them counts any more, so the tokens needn't be kept.
    sql(
        "UPDATE grants SET refresh_token = NULL, id_token = NULL, groups = '{}' WHERE user_id = $1",
    )
    .bind(user)
    .run(conn)
    .await?;
    Ok(())
}

fn seal(key: &[u8; 32], token: Option<&str>) -> anyhow::Result<Option<Vec<u8>>> {
    token
        .map(|token| secrets::seal(key, token.as_bytes()))
        .transpose()
}

/// Reads what `encode(…, 'hex')` wrote.
pub(crate) fn hex(text: &str) -> Vec<u8> {
    let digits = text.chars().filter_map(|digit| digit.to_digit(16));
    let digits: Vec<u8> = digits
        .filter_map(|digit| u8::try_from(digit).ok())
        .collect();
    digits
        .as_chunks::<2>()
        .0
        .iter()
        .map(|[high, low]| high << 4 | low)
        .collect()
}

/// Browsers only accept this name over HTTPS, and only if the cookie is for this host alone.
pub fn session_name(config: &Config) -> &'static str {
    if secure(config) {
        "__Host-session"
    } else {
        "session"
    }
}

fn secure(config: &Config) -> bool {
    config.public_url.scheme() == "https"
}

pub fn session_cookie(
    token: String,
    expires_at: OffsetDateTime,
    config: &Config,
) -> Cookie<'static> {
    cookie(
        session_name(config),
        token,
        "/",
        expires_at - OffsetDateTime::now_utc(),
        config,
    )
}

/// Replaces a cookie with one that the browser deletes at once.
pub fn no_session_cookie(config: &Config) -> Cookie<'static> {
    cookie(
        session_name(config),
        String::new(),
        "/",
        time::Duration::ZERO,
        config,
    )
}

pub(crate) fn cookie(
    name: &'static str,
    value: String,
    path: &'static str,
    max_age: time::Duration,
    config: &Config,
) -> Cookie<'static> {
    Cookie::build((name, value))
        .path(path)
        .max_age(max_age)
        .http_only(true)
        // Sent when following a link from another site, but not with its forms.
        .same_site(SameSite::Lax)
        .secure(secure(config))
        .build()
}

/// Deletes what has expired.
pub async fn clean_up(conn: &mut AsyncPgConnection, config: &Config) -> Result<(), AppError> {
    sql("DELETE FROM sessions WHERE expires_at <= now()")
        .run(conn)
        .await?;
    sql("DELETE FROM failed_attempts WHERE at < now() - interval '1 hour'")
        .run(conn)
        .await?;
    sql("DELETE FROM idempotency_keys WHERE created_at < now() - interval '25 hours'")
        .run(conn)
        .await?;
    sql(
        "UPDATE devices SET revoked_at = now() WHERE revoked_at IS NULL
        AND coalesce(last_used_at, created_at) <= now() - make_interval(days => $1)",
    )
    .bind(i32::from(config.device_unused_days))
    .run(conn)
    .await?;
    sql("DELETE FROM devices WHERE revoked_at < now() - interval '30 days'")
        .run(conn)
        .await?;
    // The latest evidence counts for devices that have no grant of their own.
    let max = Duration::as_secs_f64(&config.oidc.group_max);
    sql("DELETE FROM grants WHERE id NOT IN (SELECT grant_id FROM sessions)
            AND id NOT IN (SELECT grant_id FROM devices WHERE grant_id IS NOT NULL AND revoked_at IS NULL)
            AND evidence_at < now() - make_interval(secs => $1)")
    .bind(max)
    .run(conn)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn librarians_must_be_members() {
        let config = OidcConfig::new(String::new(), String::new(), String::new());
        let access = |groups: &[&str]| {
            Access::of(
                &groups.iter().map(ToString::to_string).collect::<Vec<_>>(),
                &config,
            )
        };
        assert_eq!(access(&[]), Access::None);
        assert_eq!(access(&["library_librarians"]), Access::None);
        assert_eq!(access(&["Library_users"]), Access::None);
        assert_eq!(access(&["other", "library_users"]), Access::Member);
        assert_eq!(
            access(&["library_librarians", "library_users"]),
            Access::Librarian
        );
    }

    #[test]
    fn hex_is_read() {
        assert_eq!(hex("00ff1a"), [0, 255, 26]);
    }
}

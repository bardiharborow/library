//! Catalogues on the internet that can describe a book. Only what a librarian looks up, or what the
//! library is about to add, is ever sent to them.

pub mod enrich;
pub mod lc;
pub mod lookup;
pub mod openlibrary;
pub mod wikidata;

use std::{net::SocketAddr, time::Duration};

use reqwest::{
    StatusCode,
    dns::{Name, Resolve, Resolving},
    header::{ACCEPT, CONTENT_TYPE, LOCATION, RETRY_AFTER},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use time::OffsetDateTime;
use url::Url;

use crate::{
    AppState,
    catalogue::{
        Candidate, Classification, Record,
        record::{clean, normalize_isbn, normalize_lccn},
    },
    oidc::read_limited,
    sql::sql,
};

/// Wikidata's answers are the largest, because it can't leave out what isn't needed.
const MAX_RESPONSE: usize = 16 * 1024 * 1024;
/// Popular books have hundreds.
const MAX_SUBJECTS: usize = 10;
const MAX_REDIRECTS: usize = 5;
/// How long a request waits for its turn
const PATIENCE: Duration = Duration::from_secs(30);
const WAIT: &str = "The source asks us to wait.";
/// A site that asks for proof of being human wants no programs, so it is left alone for a while.
const CHALLENGED: Duration = Duration::from_hours(6);

/// Where the catalogues are. Only tests change this.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoints {
    pub openlibrary: Url,
    pub lc: Url,
    /// The catalogue that answers in MARC
    pub lc_catalog: Url,
    /// The digital collections
    pub lc_collections: Url,
    pub wikidata: Url,
    /// Replaces the time between requests
    pub interval: Option<Duration>,
}

impl Default for Endpoints {
    fn default() -> Self {
        #[expect(clippy::expect_used, reason = "the addresses are right here")]
        let url = |address: &str| address.parse().expect("valid address");
        Self {
            openlibrary: url("https://openlibrary.org/"),
            lc: url("https://id.loc.gov/"),
            lc_catalog: url("https://lx2.loc.gov/"),
            lc_collections: url("https://www.loc.gov/"),
            wikidata: url("https://www.wikidata.org/"),
            interval: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Provider {
    #[serde(rename = "openlibrary")]
    OpenLibrary,
    Lc,
    /// The same library, with limits of its own
    LcCatalog,
    Wikidata,
    Gutenberg,
    LcOpenAccess,
}

impl Provider {
    /// Those that describe books
    pub const METADATA: [Self; 3] = [Self::OpenLibrary, Self::Lc, Self::Wikidata];
    pub const ALL: [Self; 6] = [
        Self::OpenLibrary,
        Self::Lc,
        Self::LcCatalog,
        Self::Wikidata,
        Self::Gutenberg,
        Self::LcOpenAccess,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::OpenLibrary => "openlibrary",
            Self::Lc => "lc",
            Self::LcCatalog => "lc_catalog",
            Self::Wikidata => "wikidata",
            Self::Gutenberg => "gutenberg",
            Self::LcOpenAccess => "lc_open_access",
        }
    }

    pub fn parse(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|provider| provider.key() == key)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::OpenLibrary => "Open Library",
            Self::Lc => "Library of Congress",
            Self::LcCatalog => "Library of Congress catalog",
            Self::Wikidata => "Wikidata",
            Self::Gutenberg => "Project Gutenberg",
            Self::LcOpenAccess => "LC Open Access Books",
        }
    }

    /// The shortest time between requests, below what each site allows
    fn interval(self, identified: bool) -> Duration {
        match self {
            Self::OpenLibrary | Self::Lc => Duration::from_secs(1),
            // It blocks clients for an hour after 30 requests in a minute.
            Self::LcCatalog => Duration::from_secs(3),
            // 200 requests in a minute, or 10 from clients that don't say who they are
            Self::Wikidata => Duration::from_millis(if identified { 300 } else { 6000 }),
            // Ten in a minute, where twenty are allowed
            Self::LcOpenAccess => Duration::from_secs(6),
            Self::Gutenberg => Duration::from_secs(2),
        }
    }
}

/// The name of a source for people, whatever wrote it.
pub fn label(key: &str) -> &str {
    match key {
        "staff" | "system" => "Entered by hand",
        "import" => "Imported file",
        "upload" => "The file",
        _ => match Provider::parse(key) {
            Some(provider) => provider.label(),
            None => key,
        },
    }
}

/// Why a source gave no answer. That isn't the same as having nothing.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Failure {
    #[error("An administrator has turned this source off.")]
    Disabled,
    #[error("The source asks us to wait.")]
    Throttled,
    #[error("{0}")]
    Blocked(String),
    #[error("{0}")]
    Unavailable(String),
    #[error("The source answered in a form that we don’t understand.")]
    Malformed(String),
}

impl Failure {
    pub fn malformed(error: impl std::fmt::Display) -> Self {
        Self::Malformed(error.to_string())
    }

    pub fn code(&self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::Throttled => "rate_limited",
            Self::Blocked(_) => "access_challenge",
            Self::Unavailable(_) => "unavailable",
            Self::Malformed(_) => "schema_changed",
        }
    }

    /// Whether asking again soon could help
    pub fn is_temporary(&self) -> bool {
        matches!(self, Self::Throttled | Self::Unavailable(_))
    }
}

impl From<crate::AppError> for Failure {
    fn from(error: crate::AppError) -> Self {
        tracing::warn!(error = ?error, "the database failed while asking a source");
        Self::Unavailable("The library’s own database didn’t answer.".to_owned())
    }
}

/// What to look for. Numbers are in the form that their schemes define.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", tag = "by", content = "value")]
pub enum Query {
    Isbn(String),
    Lccn(String),
    Doi(String),
    OpenLibrary(String),
    Wikidata(String),
    /// The path of a work or an edition at id.loc.gov, such as `resources/works/1234`
    Lc(String),
    Gutenberg(String),
    Title {
        title: String,
        creator: String,
        language: String,
    },
}

impl Query {
    /// Checks what someone typed. The error is written for them.
    pub fn new(scheme: &str, text: &str) -> Result<Self, String> {
        let text = clean(text, false);
        let found = match scheme {
            "isbn" => normalize_isbn(&text).map(Self::Isbn),
            "lccn" => normalize_lccn(&text).map(Self::Lccn),
            "doi" => doi(&text).map(Self::Doi),
            "openlibrary" => open_library(&text).map(Self::OpenLibrary),
            "wikidata" => wikidata_id(&text).map(Self::Wikidata),
            "lc" => lc_path(&text).map(Self::Lc),
            "gutenberg" => gutenberg(&text).map(Self::Gutenberg),
            _ => return Err("This kind of number isn’t supported.".to_owned()),
        };
        found.ok_or_else(|| format!("“{text}” isn’t a valid {}.", scheme_label(scheme)))
    }

    /// Recognizes any number or address. Returns nothing for other text, such as a title.
    pub fn detect(text: &str) -> Option<Self> {
        let text = clean(text, false);
        let explicit = [
            wikidata_id(&text).map(Self::Wikidata),
            lc_path(&text).map(Self::Lc),
            open_library(&text).map(Self::OpenLibrary),
            text.contains("gutenberg.org/")
                .then(|| gutenberg(&text))
                .flatten()
                .map(Self::Gutenberg),
            normalize_isbn(&text).map(Self::Isbn),
            doi(&text).map(Self::Doi),
        ];
        // Years and short numbers are more likely part of a title.
        let digits = text.bytes().filter(u8::is_ascii_digit).count();
        let plain = text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b" -/".contains(&byte));
        let lccn = || {
            (digits >= 8 && plain)
                .then(|| normalize_lccn(&text))
                .flatten()
                .map(Self::Lccn)
        };
        explicit.into_iter().flatten().next().or_else(lccn)
    }

    pub fn title(title: &str, creator: &str, language: &str) -> Option<Self> {
        let title = clean(title, false);
        (!title.is_empty()).then(|| Self::Title {
            title,
            creator: clean(creator, false),
            language: language.to_owned(),
        })
    }

    pub fn scheme(&self) -> &'static str {
        match self {
            Self::Isbn(_) => "isbn",
            Self::Lccn(_) => "lccn",
            Self::Doi(_) => "doi",
            Self::OpenLibrary(_) => "openlibrary",
            Self::Wikidata(_) => "wikidata",
            Self::Lc(_) => "lc",
            Self::Gutenberg(_) => "gutenberg",
            Self::Title { .. } => "title",
        }
    }

    pub fn value(&self) -> String {
        match self {
            Self::Isbn(value)
            | Self::Lccn(value)
            | Self::Doi(value)
            | Self::OpenLibrary(value)
            | Self::Wikidata(value)
            | Self::Lc(value)
            | Self::Gutenberg(value) => value.clone(),
            Self::Title { title, creator, .. } if creator.is_empty() => title.clone(),
            Self::Title { title, creator, .. } => format!("{title}, {creator}"),
        }
    }

    /// Identifies the query in the cache.
    fn key(&self) -> String {
        match self {
            Self::Title {
                title,
                creator,
                language,
            } => {
                format!(
                    "title:{}|{}|{language}",
                    title.to_lowercase(),
                    creator.to_lowercase()
                )
            }
            _ => format!("{}:{}", self.scheme(), self.value()),
        }
    }
}

pub const SCHEMES: &[(&str, &str)] = &[
    ("isbn", "ISBN"),
    ("lccn", "LCCN"),
    ("doi", "DOI"),
    ("openlibrary", "Open Library ID"),
    ("wikidata", "Wikidata ID"),
    ("lc", "Library of Congress address"),
    ("gutenberg", "Project Gutenberg number"),
];

pub fn scheme_label(scheme: &str) -> &'static str {
    SCHEMES
        .iter()
        .find(|(key, _)| *key == scheme)
        .map_or("title", |(_, label)| label)
}

fn last_part(text: &str) -> &str {
    text.trim_end_matches('/').rsplit('/').next().unwrap_or("")
}

fn doi(text: &str) -> Option<String> {
    let lower = text.to_lowercase();
    let start = lower.find("10.")?;
    let (before, doi) = lower.split_at_checked(start)?;
    let wrapper = [
        "",
        "doi:",
        "doi: ",
        "https://doi.org/",
        "http://doi.org/",
        "https://dx.doi.org/",
        "http://dx.doi.org/",
    ];
    let (prefix, suffix) = doi.split_once('/')?;
    let registrant = prefix.strip_prefix("10.")?;
    let valid = wrapper.contains(&before)
        && registrant.len() >= 4
        && registrant
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b'.')
        && !suffix.is_empty()
        && !suffix.contains(char::is_whitespace);
    valid.then(|| doi.to_owned())
}

fn open_library(text: &str) -> Option<String> {
    let last = last_part(text)
        .split('.')
        .next()
        .unwrap_or("")
        .to_uppercase();
    let last = if last.starts_with("OL") {
        last
    } else {
        text.split('/').rev().nth(1).unwrap_or("").to_uppercase()
    };
    let digits = last.strip_prefix("OL")?.strip_suffix(['M', 'W'])?;
    (!digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())).then(|| last.clone())
}

fn wikidata_id(text: &str) -> Option<String> {
    let last = last_part(text).to_uppercase();
    let digits = last.strip_prefix('Q')?;
    (!digits.is_empty() && digits.len() < 12 && digits.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| last.clone())
}

fn lc_path(text: &str) -> Option<String> {
    let path = text
        .strip_prefix("http://")
        .or_else(|| text.strip_prefix("https://"))
        .unwrap_or(text);
    let path = path.strip_prefix("id.loc.gov/")?;
    let path = path
        .split(['.', '?', '#'])
        .next()
        .unwrap_or("")
        .trim_end_matches('/');
    let id = path
        .strip_prefix("resources/works/")
        .or_else(|| path.strip_prefix("resources/instances/"))?;
    (!id.is_empty() && id.bytes().all(|byte| byte.is_ascii_alphanumeric())).then(|| path.to_owned())
}

fn gutenberg(text: &str) -> Option<String> {
    let number = last_part(text)
        .split('.')
        .next()
        .unwrap_or("")
        .trim_start_matches('#');
    (!number.is_empty() && number.len() < 8 && number.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| number.trim_start_matches('0').to_owned())
        .filter(|number| !number.is_empty())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Work,
    Instance,
}

impl Level {
    pub fn label(self) -> &'static str {
        match self {
            Self::Work => "Describes the work",
            Self::Instance => "Describes an edition",
        }
    }
}

/// What another catalogue calls the same thing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Link {
    pub provider: String,
    pub kind: String,
    pub id: String,
}

/// A description that a source has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Found {
    pub candidate: Candidate,
    pub level: Level,
    /// Why this could be what was looked for
    pub basis: String,
    #[serde(default)]
    pub links: Vec<Link>,
}

/// Says why a record matches, and never claims more than is known.
fn basis(query: &Query, record: &Record) -> String {
    let same = |scheme: &str, value: &str| {
        record
            .identifiers
            .iter()
            .any(|id| id.scheme == scheme && id.value == value && !id.invalid)
    };
    match query {
        Query::Isbn(isbn) if same("isbn", isbn) => "The record has this ISBN.".to_owned(),
        Query::Lccn(lccn) if same("lccn", lccn) => "The record has this LCCN.".to_owned(),
        Query::Isbn(_) | Query::Lccn(_) => {
            "The source linked this number to the record, which doesn’t state it itself.".to_owned()
        }
        Query::Title { creator, .. } if creator.is_empty() => {
            "Only the title is similar.".to_owned()
        }
        Query::Title { .. } => "The title and the creator are similar.".to_owned(),
        _ => "This is the record with the number you entered.".to_owned(),
    }
}

/// Asks one source, or remembers what it said before.
pub async fn ask(
    state: &AppState,
    provider: Provider,
    query: &Query,
) -> Result<Vec<Found>, Failure> {
    /// Changes when the connectors understand more
    const SCHEMA: i32 = 1;
    let key = query.key();
    let mut conn = state.db.get().await.map_err(crate::AppError::from)?;
    let known: Option<Value> = sql(
        "SELECT records FROM provider_cache WHERE provider = $1 AND query = $2 AND schema_version = $3 AND expires_at > now()",
    )
    .bind(provider.key())
    .bind(&key)
    .bind(SCHEMA)
    .value(&mut conn)
    .await?;
    drop(conn);
    if let Some(found) = known.and_then(|known| serde_json::from_value(known).ok()) {
        return Ok(found);
    }
    let found = match provider {
        Provider::OpenLibrary => openlibrary::search(state, query).await,
        Provider::Lc => lc::search(state, query).await,
        Provider::Wikidata => wikidata::search(state, query).await,
        _ => return Ok(Vec::new()),
    };
    // Only real answers are remembered. A time limit or a refusal says nothing about the book.
    let found = found.inspect_err(|failure| {
        if let Failure::Malformed(cause) = failure {
            tracing::error!(
                provider = provider.key(),
                cause,
                "a source has changed its answers"
            );
        }
    })?;
    let hours = if found.is_empty() { 6 } else { 24 };
    let mut conn = state.db.get().await.map_err(crate::AppError::from)?;
    sql(
        "INSERT INTO provider_cache (provider, query, schema_version, records, expires_at)
        VALUES ($1, $2, $3, $4, now() + make_interval(hours => $5))
        ON CONFLICT (provider, query, schema_version) DO UPDATE SET records = excluded.records,
            fetched_at = now(), expires_at = excluded.expires_at",
    )
    .bind(provider.key())
    .bind(key)
    .bind(SCHEMA)
    .bind(serde_json::to_value(&found).map_err(Failure::malformed)?)
    .bind(hours)
    .run(&mut conn)
    .await?;
    Ok(found)
}

/// Waits for a provider's turn, which every process of the library shares.
async fn take_turn(state: &AppState, provider: Provider) -> Result<(), Failure> {
    let identified = state.config.metadata_contact.is_some();
    let interval = state
        .config
        .endpoints
        .interval
        .unwrap_or_else(|| provider.interval(identified));
    let mut conn = state.db.get().await.map_err(crate::AppError::from)?;
    let wait: Option<f64> = sql(
        "UPDATE providers SET next_at = greatest(next_at, clock_timestamp()) + make_interval(secs => $2)
        WHERE id = $1 AND enabled AND coalesce(blocked_until < now(), true)
            AND next_at < clock_timestamp() + make_interval(secs => $3)
        RETURNING extract(epoch FROM next_at - clock_timestamp())::float8 - $2",
    )
    .bind(provider.key())
    .bind(interval.as_secs_f64())
    .bind(PATIENCE.as_secs_f64())
    .value(&mut conn)
    .await?;
    if let Some(wait) = wait {
        drop(conn);
        tokio::time::sleep(Duration::try_from_secs_f64(wait).unwrap_or_default()).await;
        return Ok(());
    }
    let refused: Option<(bool, String)> = sql(
        "SELECT jsonb_build_array(enabled, CASE WHEN blocked_until > now() THEN blocked_reason ELSE '' END) FROM providers WHERE id = $1",
    )
    .bind(provider.key())
    .value(&mut conn)
    .await?;
    Err(match refused {
        Some((true, reason)) if reason.is_empty() || reason == WAIT => Failure::Throttled,
        Some((true, reason)) => Failure::Blocked(reason),
        _ => Failure::Disabled,
    })
}

async fn block(
    state: &AppState,
    provider: Provider,
    until: Duration,
    reason: &str,
) -> Result<(), Failure> {
    let mut conn = state.db.get().await.map_err(crate::AppError::from)?;
    sql("UPDATE providers SET blocked_until = now() + make_interval(secs => $2), blocked_reason = $3,
            last_failure = now(), last_error = $3 WHERE id = $1")
    .bind(provider.key())
    .bind(until.as_secs_f64())
    .bind(reason)
    .run(&mut conn)
    .await?;
    Ok(())
}

async fn note(state: &AppState, provider: Provider, error: Option<&str>) -> Result<(), Failure> {
    let mut conn = state.db.get().await.map_err(crate::AppError::from)?;
    sql(
        "UPDATE providers SET last_success = CASE WHEN $2 = '' THEN now() ELSE last_success END,
            last_failure = CASE WHEN $2 <> '' THEN now() ELSE last_failure END,
            last_error = CASE WHEN $2 <> '' THEN $2 ELSE last_error END WHERE id = $1",
    )
    .bind(provider.key())
    .bind(error.unwrap_or(""))
    .run(&mut conn)
    .await?;
    Ok(())
}

/// What a source answered, and where it finally was.
pub struct Answer {
    pub url: Url,
    pub body: Vec<u8>,
}

/// Fetches something from a provider's own site. Returns nothing if it isn't there.
pub async fn get(
    state: &AppState,
    provider: Provider,
    url: Url,
    accept: &str,
) -> Result<Option<Answer>, Failure> {
    get_within(state, provider, url, accept, Redirects::Follow).await
}

/// Asks where something is, without going there. Returns nothing if the provider doesn't have it.
pub async fn locate(
    state: &AppState,
    provider: Provider,
    url: Url,
) -> Result<Option<Url>, Failure> {
    Ok(get_within(state, provider, url, "*/*", Redirects::Report)
        .await?
        .map(|answer| answer.url))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Redirects {
    Follow,
    Report,
}

/// Some sites only redirect from HTTP to HTTPS, or name themselves with HTTP.
fn is_upgrade(from: &Url, to: &Url) -> bool {
    from.scheme() == "https"
        && to.scheme() == "http"
        && from.host() == to.host()
        && to.port().is_none()
}

async fn get_within(
    state: &AppState,
    provider: Provider,
    mut url: Url,
    accept: &str,
    redirects: Redirects,
) -> Result<Option<Answer>, Failure> {
    for _ in 0..=MAX_REDIRECTS {
        take_turn(state, provider).await?;
        let response = match state
            .outside
            .get(url.clone())
            .header(ACCEPT, accept)
            .send()
            .await
        {
            Ok(response) => response,
            Err(error) => {
                let reason = if error.is_timeout() {
                    "The source took too long."
                } else {
                    "The source can’t be reached."
                };
                tracing::warn!(provider = provider.key(), error = %error.without_url(), "a source failed");
                note(state, provider, Some(reason)).await?;
                return Err(Failure::Unavailable(reason.to_owned()));
            }
        };
        let status = response.status();
        let header = |name| {
            response
                .headers()
                .get(name)
                .and_then(|value| value.to_str().ok())
        };
        if status.is_redirection() {
            let next = header(LOCATION).and_then(|location| url.join(location).ok());
            let next = next.ok_or_else(|| Failure::malformed("a redirect leads nowhere"))?;
            if !(url.origin() == next.origin() || is_upgrade(&url, &next)) {
                return Err(Failure::malformed("a redirect leads to another site"));
            }
            let secure = is_upgrade(&url, &next);
            url = next;
            if secure {
                let _ = url.set_scheme("https");
            }
            if redirects == Redirects::Report {
                note(state, provider, None).await?;
                return Ok(Some(Answer {
                    url,
                    body: Vec::new(),
                }));
            }
            continue;
        }
        let is_page = header(CONTENT_TYPE).is_some_and(|value| value.starts_with("text/html"));
        match status {
            StatusCode::NOT_FOUND | StatusCode::GONE => {
                note(state, provider, None).await?;
                return Ok(None);
            }
            StatusCode::TOO_MANY_REQUESTS | StatusCode::SERVICE_UNAVAILABLE => {
                let wait = header(RETRY_AFTER)
                    .and_then(retry_after)
                    .unwrap_or(Duration::from_secs(60));
                block(
                    state,
                    provider,
                    wait.clamp(Duration::from_secs(1), Duration::from_hours(24)),
                    WAIT,
                )
                .await?;
                return Err(Failure::Throttled);
            }
            StatusCode::FORBIDDEN | StatusCode::UNAUTHORIZED => {
                let reason = "The source refuses requests from programs.";
                block(state, provider, CHALLENGED, reason).await?;
                return Err(Failure::Blocked(reason.to_owned()));
            }
            status if !status.is_success() => {
                let reason = format!("The source answered with the status {}.", status.as_u16());
                note(state, provider, Some(&reason)).await?;
                return Err(Failure::Unavailable(reason));
            }
            // An answer for people where a program asked is a challenge, whatever its status.
            _ if is_page && !accept.contains("html") && accept != "*/*" => {
                let reason = "The source answered with a page for people.";
                block(state, provider, CHALLENGED, reason).await?;
                return Err(Failure::Blocked(reason.to_owned()));
            }
            _ => {}
        }
        let Ok(body) = read_limited(response, MAX_RESPONSE).await else {
            return Err(Failure::Unavailable(
                "The answer broke off, or was too large.".to_owned(),
            ));
        };
        note(state, provider, None).await?;
        return Ok(Some(Answer { url, body }));
    }
    Err(Failure::malformed("there are too many redirects"))
}

/// Seconds, or a date.
fn retry_after(value: &str) -> Option<Duration> {
    if let Ok(seconds) = value.trim().parse() {
        return Some(Duration::from_secs(seconds));
    }
    let at =
        OffsetDateTime::parse(value.trim(), &time::format_description::well_known::Rfc2822).ok()?;
    Duration::try_from(at - OffsetDateTime::now_utc()).ok()
}

async fn json(state: &AppState, provider: Provider, url: Url) -> Result<Value, Failure> {
    Ok(maybe_json(state, provider, url)
        .await?
        .map_or(Value::Null, |(_, value)| value))
}

async fn maybe_json(
    state: &AppState,
    provider: Provider,
    url: Url,
) -> Result<Option<(Url, Value)>, Failure> {
    let Some(answer) = get(state, provider, url, "application/json").await? else {
        return Ok(None);
    };
    let value = serde_json::from_slice(&answer.body).map_err(Failure::malformed)?;
    Ok(Some((answer.url, value)))
}

/// Refuses names that lead into the operator's own network, whoever controls them.
#[derive(Debug, Clone, Copy)]
pub struct PublicOnly;

impl Resolve for PublicOnly {
    fn resolve(&self, name: Name) -> Resolving {
        Box::pin(async move {
            let found: Vec<SocketAddr> =
                tokio::net::lookup_host((name.as_str(), 0)).await?.collect();
            if found.iter().any(|address| !is_public(address.ip())) {
                return Err(format!("{} leads to a private address", name.as_str()).into());
            }
            Ok(Box::<dyn Iterator<Item = _> + Send>::from(Box::new(
                found.into_iter(),
            )))
        })
    }
}

fn is_public(address: std::net::IpAddr) -> bool {
    use std::net::IpAddr;
    match address.to_canonical() {
        IpAddr::V4(v4) => {
            let [a, b, ..] = v4.octets();
            !(v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.is_broadcast()
                || v4.is_documentation()
                || v4.is_multicast()
                || a == 0
                || a >= 240
                || (a == 100 && (64..128).contains(&b))
                || (a == 198 && (18..20).contains(&b)))
        }
        IpAddr::V6(v6) => {
            let first = v6.segments().first().copied().unwrap_or(0);
            // Only 2000::/3 is assigned to the public internet.
            (0x2000..0x4000).contains(&first) && !v6.is_multicast()
        }
    }
}

/// Classes of the Library of Congress and Dewey. Either can be empty.
fn classes(lcc: String, ddc: String) -> Vec<Classification> {
    [("lcc", lcc), ("ddc", ddc)]
        .into_iter()
        .map(|(scheme, class)| Classification {
            scheme: scheme.to_owned(),
            class,
            item: String::new(),
        })
        .collect()
}

fn text<'a>(value: &'a Value, field: &str) -> &'a str {
    value.get(field).and_then(Value::as_str).unwrap_or_default()
}

fn list<'a>(value: &'a Value, field: &str) -> impl Iterator<Item = &'a Value> + use<'a> {
    value
        .get(field)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_recognized() {
        let isbn = Query::Isbn("9780141439518".to_owned());
        for (text, expected) in [
            ("0-14-143951-3", Some(isbn.clone())),
            (" 9780141439518 ", Some(isbn)),
            ("2003269461", Some(Query::Lccn("2003269461".to_owned()))),
            (
                "https://doi.org/10.1000/ABC",
                Some(Query::Doi("10.1000/abc".to_owned())),
            ),
            (
                "doi:10.1000/abc",
                Some(Query::Doi("10.1000/abc".to_owned())),
            ),
            ("OL66513W", Some(Query::OpenLibrary("OL66513W".to_owned()))),
            (
                "https://openlibrary.org/books/OL1M/Emma",
                Some(Query::OpenLibrary("OL1M".to_owned())),
            ),
            (
                "https://www.wikidata.org/wiki/Q170583",
                Some(Query::Wikidata("Q170583".to_owned())),
            ),
            (
                "http://id.loc.gov/resources/works/123.html",
                Some(Query::Lc("resources/works/123".to_owned())),
            ),
            (
                "https://www.gutenberg.org/ebooks/158",
                Some(Query::Gutenberg("158".to_owned())),
            ),
            ("Emma", None),
            ("1984", None),
            ("Catch-22", None),
            ("https://example.com/Q1x", None),
        ] {
            assert_eq!(Query::detect(text), expected, "{text}");
        }
        assert!(
            Query::new("isbn", "9780141439519")
                .unwrap_err()
                .contains("isn’t a valid ISBN")
        );
        assert!(Query::new("lc", "http://example.com/resources/works/1").is_err());
        assert!(Query::title(" ", "x", "").is_none());
    }

    #[test]
    fn private_addresses_are_refused() {
        for address in [
            "127.0.0.1",
            "10.1.2.3",
            "169.254.169.254",
            "192.168.0.1",
            "100.64.0.1",
            "::1",
            "fd00::1",
            "fe80::1",
            "::ffff:10.0.0.1",
            "0.0.0.0",
        ] {
            assert!(!is_public(address.parse().unwrap()), "{address}");
        }
        for address in ["140.147.1.1", "2001:4860::1"] {
            assert!(is_public(address.parse().unwrap()), "{address}");
        }
    }

    #[test]
    fn redirects_stay_within_the_source() {
        let url = |text: &str| -> Url { text.parse().unwrap() };
        assert!(is_upgrade(
            &url("https://id.loc.gov/a"),
            &url("http://id.loc.gov/b")
        ));
        for other in [
            "http://id.loc.gov:8080/",
            "http://example.com/",
            "https://id.loc.gov/",
        ] {
            assert!(!is_upgrade(&url("https://id.loc.gov/a"), &url(other)));
        }
        assert_eq!(retry_after("120"), Some(Duration::from_secs(120)));
        assert_eq!(retry_after("soon"), None);
    }
}

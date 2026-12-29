use std::{
    env,
    fmt::Display,
    net::{IpAddr, Ipv4Addr, SocketAddr},
    num::NonZeroU32,
    str::FromStr,
    time::Duration,
};

use anyhow::{Context, anyhow, bail, ensure};
use sentry::types::Dsn;
use url::Url;

use crate::security_txt::SecurityTxt;

/// Application settings, read from environment variables once at startup.
// No `Debug`, because `database_url` can contain a password.
#[derive(Clone)]
pub struct Config {
    /// `HOST` and `PORT`
    pub addr: SocketAddr,
    /// `DATABASE_URL` (required)
    pub database_url: String,
    /// `DATABASE_POOL_SIZE`
    pub database_pool_size: NonZeroU32,
    /// `REQUEST_TIMEOUT_SECS`.
    pub request_timeout: Duration,
    /// `DATABASE_POOL_TIMEOUT_SECS`. By default, always shorter than `REQUEST_TIMEOUT_SECS`.
    pub pool_timeout: Duration,
    /// `DATABASE_STATEMENT_TIMEOUT_SECS`. By default, follows `REQUEST_TIMEOUT_SECS`.
    pub statement_timeout: Duration,
    /// `MIGRATION_WAIT_TIMEOUT_SECS`. How long to wait for another instance to migrate.
    pub migration_wait_timeout: Duration,
    /// `MIGRATION_LOCK_TIMEOUT_SECS`
    pub migration_lock_timeout: Duration,
    /// `MIGRATION_STATEMENT_TIMEOUT_SECS`
    pub migration_statement_timeout: Duration,
    /// `SHUTDOWN_TIMEOUT_SECS`
    pub shutdown_timeout: Duration,
    /// `LOG_FORMAT`
    pub log_format: LogFormat,
    /// `SECURITY_CONTACT` and `SECURITY_CONTACT_EXPIRES`. There is no `security.txt` without them.
    pub security_txt: Option<SecurityTxt>,
    pub sentry: SentryConfig,
    /// `PUBLIC_URL` (required). Where browsers reach the app, without a path.
    pub public_url: Url,
    pub oidc: OidcConfig,
    /// `SESSION_DAYS`. How long a sign-in lasts.
    pub session_days: u16,
    /// `LOAN_DAYS`
    pub loan_days: u16,
    /// `MAX_RENEWALS`
    pub max_renewals: u16,
    /// `PICKUP_DAYS`. How long a copy is set aside for someone who placed a hold.
    pub pickup_days: u16,
    /// `METADATA_CONTACT`. An email address or URL sent to metadata sources that ask for one.
    pub metadata_contact: Option<String>,
    /// There are no digital files without it.
    pub bucket: Option<BucketConfig>,
}

/// How people sign in.
#[derive(Clone)]
pub struct OidcConfig {
    /// `OIDC_ISSUER_URL` (required)
    pub issuer: String,
    /// `OIDC_CLIENT_ID` (required)
    pub client_id: String,
    /// `OIDC_CLIENT_SECRET` (required)
    pub client_secret: String,
    /// `OIDC_SCOPES`, separated by spaces
    pub scopes: String,
    /// `OIDC_LIBRARIAN_CLAIM`. Librarians are those for whom this claim is, or contains, the value
    /// below.
    pub librarian_claim: String,
    /// `OIDC_LIBRARIAN_VALUE`
    pub librarian_value: String,
}

impl OidcConfig {
    pub fn new(issuer: String, client_id: String, client_secret: String) -> Self {
        Self {
            issuer,
            client_id,
            client_secret,
            scopes: "openid profile email".to_owned(),
            librarian_claim: "groups".to_owned(),
            librarian_value: "librarian".to_owned(),
        }
    }
}

/// Where digital files are. Credentials and the endpoint come from the usual `AWS_` variables.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BucketConfig {
    /// `S3_BUCKET`
    pub name: String,
    /// `S3_PREFIX`. Only files under it are used.
    pub prefix: String,
}

/// Settings for [`crate::reporting`]. By default, nothing is sent.
#[derive(Debug, Clone, Default)]
pub struct SentryConfig {
    /// `SENTRY_DSN`. Reporting is off without it.
    pub dsn: Option<Dsn>,
    /// `SENTRY_TRACES_SAMPLE_RATE`, from 0 to 1
    pub traces_sample_rate: f32,
    /// `SENTRY_TRUST_INCOMING_TRACES`. Only safe if untrusted clients can't set headers.
    pub trust_incoming_traces: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogFormat {
    Text,
    Json,
}

/// Looks up a variable by name, like [`env::var`]. Tests use their own, because changing the
/// environment is unsafe while other threads run.
type Vars<'a> = &'a dyn Fn(&str) -> Result<String, env::VarError>;

impl Config {
    /// Default settings for everything except what every deployment has to choose.
    pub fn new(database_url: String, public_url: Url, oidc: OidcConfig) -> Self {
        let request_timeout = Duration::from_secs(30);
        Self {
            addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 3000),
            database_url,
            database_pool_size: const { NonZeroU32::new(10).unwrap() },
            request_timeout,
            pool_timeout: default_pool_timeout(request_timeout),
            statement_timeout: default_statement_timeout(request_timeout),
            // Much longer than one statement, because the other instance may have many to run.
            migration_wait_timeout: Duration::from_secs(3600),
            migration_lock_timeout: Duration::from_secs(10),
            migration_statement_timeout: Duration::from_secs(300),
            // Leaves time to send Sentry reports before Docker's default 10 second limit.
            shutdown_timeout: Duration::from_secs(7),
            log_format: LogFormat::Text,
            security_txt: None,
            sentry: SentryConfig::default(),
            public_url,
            oidc,
            session_days: 7,
            loan_days: 21,
            max_renewals: 2,
            pickup_days: 7,
            metadata_contact: None,
            bucket: None,
        }
    }

    pub fn from_env() -> anyhow::Result<Self> {
        Self::from_vars(&|name| env::var(name))
    }

    fn from_vars(vars: Vars) -> anyhow::Result<Self> {
        let database_url =
            sensitive_var(vars, "DATABASE_URL")?.context("DATABASE_URL is not set")?;
        let public_url: Url = required(vars, "PUBLIC_URL")?;
        ensure!(
            matches!(public_url.scheme(), "http" | "https")
                && public_url.path() == "/"
                && public_url.query().is_none()
                && public_url.fragment().is_none(),
            "invalid PUBLIC_URL `{public_url}`: expected a URL such as https://library.example.com"
        );
        let mut oidc = OidcConfig::new(
            required(vars, "OIDC_ISSUER_URL")?,
            required(vars, "OIDC_CLIENT_ID")?,
            sensitive_var(vars, "OIDC_CLIENT_SECRET")?.context("OIDC_CLIENT_SECRET is not set")?,
        );
        oidc.scopes = var_or(vars, "OIDC_SCOPES", oidc.scopes)?;
        oidc.librarian_claim = var_or(vars, "OIDC_LIBRARIAN_CLAIM", oidc.librarian_claim)?;
        oidc.librarian_value = var_or(vars, "OIDC_LIBRARIAN_VALUE", oidc.librarian_value)?;
        let mut config = Self::new(database_url, public_url, oidc);

        config.addr.set_ip(var_or(vars, "HOST", config.addr.ip())?);
        config
            .addr
            .set_port(var_or(vars, "PORT", config.addr.port())?);
        config.database_pool_size = var_or(vars, "DATABASE_POOL_SIZE", config.database_pool_size)?;
        config.request_timeout =
            positive_secs(vars, "REQUEST_TIMEOUT_SECS", config.request_timeout)?;
        config.pool_timeout = positive_secs(
            vars,
            "DATABASE_POOL_TIMEOUT_SECS",
            default_pool_timeout(config.request_timeout),
        )?;
        config.statement_timeout = positive_secs(
            vars,
            "DATABASE_STATEMENT_TIMEOUT_SECS",
            default_statement_timeout(config.request_timeout),
        )?;
        config.migration_wait_timeout = positive_secs(
            vars,
            "MIGRATION_WAIT_TIMEOUT_SECS",
            config.migration_wait_timeout,
        )?;
        config.migration_lock_timeout = positive_secs(
            vars,
            "MIGRATION_LOCK_TIMEOUT_SECS",
            config.migration_lock_timeout,
        )?;
        config.migration_statement_timeout = positive_secs(
            vars,
            "MIGRATION_STATEMENT_TIMEOUT_SECS",
            config.migration_statement_timeout,
        )?;
        config.shutdown_timeout = secs_or(vars, "SHUTDOWN_TIMEOUT_SECS", config.shutdown_timeout)?;
        config.log_format = var_or(vars, "LOG_FORMAT", config.log_format)?;
        config.security_txt = SecurityTxt::from_settings(
            var(vars, "SECURITY_CONTACT")?,
            var(vars, "SECURITY_CONTACT_EXPIRES")?,
        )?;
        config.sentry = SentryConfig::from_vars(vars)?;
        config.session_days = positive_days(vars, "SESSION_DAYS", config.session_days)?;
        config.loan_days = positive_days(vars, "LOAN_DAYS", config.loan_days)?;
        config.max_renewals = var_or(vars, "MAX_RENEWALS", config.max_renewals)?;
        config.pickup_days = positive_days(vars, "PICKUP_DAYS", config.pickup_days)?;
        config.metadata_contact = var(vars, "METADATA_CONTACT")?;
        // It is sent in a header.
        ensure!(
            config
                .metadata_contact
                .iter()
                .all(|contact| contact.bytes().all(|b| b.is_ascii_graphic())),
            "invalid METADATA_CONTACT: expected an email address or URL"
        );
        config.bucket = var(vars, "S3_BUCKET")?.map(|name| BucketConfig {
            name,
            prefix: String::new(),
        });
        if let (Some(bucket), Some(prefix)) = (&mut config.bucket, var(vars, "S3_PREFIX")?) {
            bucket.prefix = prefix;
        }
        Ok(config)
    }
}

/// Shorter than the request timeout, so that a database outage is reported as such, and
/// `/readyz` can answer, before the request times out.
fn default_pool_timeout(request_timeout: Duration) -> Duration {
    default_statement_timeout(request_timeout).min(Duration::from_secs(5))
}

/// Slightly shorter than the request timeout, so that a slow query is stopped, and reported as
/// such, before its request times out.
fn default_statement_timeout(request_timeout: Duration) -> Duration {
    request_timeout * 5 / 6
}

impl SentryConfig {
    fn from_vars(vars: Vars) -> anyhow::Result<Self> {
        let defaults = Self::default();
        let traces_sample_rate = var_or(
            vars,
            "SENTRY_TRACES_SAMPLE_RATE",
            defaults.traces_sample_rate,
        )?;
        ensure!(
            (0.0..=1.0).contains(&traces_sample_rate),
            "invalid SENTRY_TRACES_SAMPLE_RATE `{traces_sample_rate}`: expected 0 to 1"
        );

        Ok(Self {
            dsn: sensitive_var(vars, "SENTRY_DSN")?,
            traces_sample_rate,
            trust_incoming_traces: var_or(
                vars,
                "SENTRY_TRUST_INCOMING_TRACES",
                defaults.trust_incoming_traces,
            )?,
        })
    }
}

impl FromStr for LogFormat {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "text" => Ok(Self::Text),
            "json" => Ok(Self::Json),
            _ => bail!("expected `text` or `json`"),
        }
    }
}

fn required<T>(vars: Vars, name: &str) -> anyhow::Result<T>
where
    T: FromStr,
    T::Err: Display,
{
    var(vars, name)?.with_context(|| format!("{name} is not set"))
}

fn positive_days(vars: Vars, name: &str, default: u16) -> anyhow::Result<u16> {
    let days = var_or(vars, name, default)?;
    ensure!(days > 0, "invalid {name} `{days}`: expected at least 1 day");
    Ok(days)
}

/// Uses the default only if the variable is unset; an invalid value is an error.
fn var_or<T>(vars: Vars, name: &str, default: T) -> anyhow::Result<T>
where
    T: FromStr,
    T::Err: Display,
{
    Ok(var(vars, name)?.unwrap_or(default))
}

/// Like [`var_or`], for a whole number of seconds.
fn secs_or(vars: Vars, name: &str, default: Duration) -> anyhow::Result<Duration> {
    Ok(var(vars, name)?.map_or(default, Duration::from_secs))
}

fn positive_secs(vars: Vars, name: &str, default: Duration) -> anyhow::Result<Duration> {
    let value = secs_or(vars, name, default)?;
    ensure!(
        !value.is_zero() && value.as_millis() <= i32::MAX.unsigned_abs().into(),
        "invalid {name} `{}`: expected 1 to 2147483 seconds",
        value.as_secs()
    );
    Ok(value)
}

// Neither parse errors nor non-Unicode environment errors may expose the value.
fn sensitive_var<T: FromStr>(vars: Vars, name: &str) -> anyhow::Result<Option<T>> {
    match vars(name) {
        Ok(value) => value
            .parse()
            .map(Some)
            .map_err(|_parse_error| anyhow!("invalid {name}")),
        Err(env::VarError::NotPresent) => Ok(None),
        Err(env::VarError::NotUnicode(_)) => bail!("invalid {name}"),
    }
}

fn var<T>(vars: Vars, name: &str) -> anyhow::Result<Option<T>>
where
    T: FromStr,
    T::Err: Display,
{
    match vars(name) {
        Ok(value) => value
            .parse()
            .map(Some)
            .map_err(|e| anyhow!("invalid {name} `{value}`: {e}")),
        Err(env::VarError::NotPresent) => Ok(None),
        Err(e) => Err(e).with_context(|| format!("invalid {name}")),
    }
}

#[cfg(test)]
pub(crate) fn test_config(database_url: &str) -> Config {
    Config::new(
        database_url.to_owned(),
        "https://library.example.com".parse().unwrap(),
        OidcConfig::new(
            "https://id.example.com".to_owned(),
            "library".to_owned(),
            "secret".to_owned(),
        ),
    )
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    const DATABASE_URL: (&str, &str) = ("DATABASE_URL", "postgres://localhost/app");

    const REQUIRED: [(&str, &str); 4] = [
        ("PUBLIC_URL", "https://library.example.com"),
        ("OIDC_ISSUER_URL", "https://id.example.com"),
        ("OIDC_CLIENT_ID", "library"),
        ("OIDC_CLIENT_SECRET", "secret"),
    ];

    /// Adds the other required settings.
    fn parse(vars: &[(&str, &str)]) -> anyhow::Result<Config> {
        parse_only(&[vars, &REQUIRED].concat())
    }

    fn parse_only(vars: &[(&str, &str)]) -> anyhow::Result<Config> {
        Config::from_vars(&|name| {
            let var = vars.iter().find(|(key, _)| *key == name);
            var.map(|(_, value)| value.to_string())
                .ok_or(env::VarError::NotPresent)
        })
    }

    #[test]
    fn every_setting_is_read() {
        let config = parse(&[
            DATABASE_URL,
            ("HOST", "0.0.0.0"),
            ("PORT", "8080"),
            ("DATABASE_POOL_SIZE", "3"),
            ("REQUEST_TIMEOUT_SECS", "4"),
            ("DATABASE_POOL_TIMEOUT_SECS", "2"),
            ("DATABASE_STATEMENT_TIMEOUT_SECS", "3"),
            ("MIGRATION_WAIT_TIMEOUT_SECS", "600"),
            ("MIGRATION_LOCK_TIMEOUT_SECS", "7"),
            ("MIGRATION_STATEMENT_TIMEOUT_SECS", "123"),
            ("SHUTDOWN_TIMEOUT_SECS", "5"),
            ("LOG_FORMAT", "json"),
            ("SECURITY_CONTACT", "mailto:security@example.com"),
            ("SECURITY_CONTACT_EXPIRES", "2030-01-31"),
            ("SENTRY_DSN", "https://key@example.com/42"),
            ("SENTRY_TRACES_SAMPLE_RATE", "0.5"),
            ("SENTRY_TRUST_INCOMING_TRACES", "true"),
            ("OIDC_SCOPES", "openid groups"),
            ("OIDC_LIBRARIAN_CLAIM", "roles"),
            ("OIDC_LIBRARIAN_VALUE", "staff"),
            ("SESSION_DAYS", "1"),
            ("LOAN_DAYS", "14"),
            ("MAX_RENEWALS", "0"),
            ("PICKUP_DAYS", "3"),
            ("METADATA_CONTACT", "library@example.com"),
            ("S3_BUCKET", "books"),
            ("S3_PREFIX", "library/"),
        ])
        .unwrap();

        assert_eq!(config.database_url, "postgres://localhost/app");
        assert_eq!(config.addr.to_string(), "0.0.0.0:8080");
        assert_eq!(config.database_pool_size.get(), 3);
        assert_eq!(config.request_timeout, Duration::from_secs(4));
        assert_eq!(config.pool_timeout, Duration::from_secs(2));
        assert_eq!(config.statement_timeout, Duration::from_secs(3));
        assert_eq!(config.migration_wait_timeout, Duration::from_secs(600));
        assert_eq!(config.migration_lock_timeout, Duration::from_secs(7));
        assert_eq!(config.migration_statement_timeout, Duration::from_secs(123));
        assert_eq!(config.shutdown_timeout, Duration::from_secs(5));
        assert_eq!(config.log_format, LogFormat::Json);
        let security_txt = config.security_txt.unwrap();
        assert_eq!(security_txt.contact.as_str(), "mailto:security@example.com");
        assert_eq!(security_txt.expires, date!(2030 - 01 - 31));
        let dsn = "https://key@example.com/42".parse().unwrap();
        assert_eq!(config.sentry.dsn, Some(dsn));
        assert_eq!(config.sentry.traces_sample_rate, 0.5);
        assert!(config.sentry.trust_incoming_traces);
        assert_eq!(config.public_url.as_str(), "https://library.example.com/");
        assert_eq!(config.oidc.issuer, "https://id.example.com");
        assert_eq!(config.oidc.client_id, "library");
        assert_eq!(config.oidc.client_secret, "secret");
        assert_eq!(config.oidc.scopes, "openid groups");
        assert_eq!(config.oidc.librarian_claim, "roles");
        assert_eq!(config.oidc.librarian_value, "staff");
        assert_eq!(config.session_days, 1);
        assert_eq!(config.loan_days, 14);
        assert_eq!(config.max_renewals, 0);
        assert_eq!(config.pickup_days, 3);
        assert_eq!(
            config.metadata_contact.as_deref(),
            Some("library@example.com")
        );
        let bucket = config.bucket.unwrap();
        assert_eq!(bucket.name, "books");
        assert_eq!(bucket.prefix, "library/");
    }

    #[test]
    fn each_required_setting_is_named_when_missing() {
        let all = [&[DATABASE_URL][..], &REQUIRED].concat();
        for missing in &all {
            let others: Vec<_> = all.iter().copied().filter(|v| v != missing).collect();
            let error = parse_only(&others).err().unwrap();
            assert_eq!(error.to_string(), format!("{} is not set", missing.0));
        }
    }

    #[test]
    fn public_url_has_no_path() {
        for url in [
            "https://example.com/library",
            "https://example.com/?a",
            "https://example.com/#a",
            "ftp://example.com",
            "example.com",
        ] {
            assert!(
                parse(&[DATABASE_URL, ("PUBLIC_URL", url)]).is_err(),
                "{url}"
            );
        }
        assert!(parse(&[DATABASE_URL, ("METADATA_CONTACT", "a\nb")]).is_err());
    }

    #[test]
    fn defaults_apply_when_only_required_settings_are_set() {
        let config = parse(&[DATABASE_URL]).unwrap();
        assert_eq!(config.addr.to_string(), "127.0.0.1:3000");
        assert_eq!(config.request_timeout, Duration::from_secs(30));
        assert_eq!(config.statement_timeout, Duration::from_secs(25));
        assert_eq!(config.shutdown_timeout, Duration::from_secs(7));
        assert_eq!(config.log_format, LogFormat::Text);
        assert_eq!(config.security_txt, None);
        assert!(config.sentry.dsn.is_none());
        assert_eq!(config.bucket, None);
    }

    #[test]
    fn statement_timeout_follows_the_request_timeout_unless_set() {
        let request_timeout = ("REQUEST_TIMEOUT_SECS", "120");
        let config = parse(&[DATABASE_URL, request_timeout]).unwrap();
        assert_eq!(config.statement_timeout, Duration::from_secs(100));

        let statement_timeout = ("DATABASE_STATEMENT_TIMEOUT_SECS", "25");
        let config = parse(&[DATABASE_URL, request_timeout, statement_timeout]).unwrap();
        assert_eq!(config.statement_timeout, Duration::from_secs(25));
    }

    #[test]
    fn pool_timeout_is_shorter_than_the_request_timeout_unless_set() {
        let config = parse(&[DATABASE_URL]).unwrap();
        assert_eq!(config.pool_timeout, Duration::from_secs(5));

        let request_timeout = ("REQUEST_TIMEOUT_SECS", "3");
        let config = parse(&[DATABASE_URL, request_timeout]).unwrap();
        assert_eq!(config.pool_timeout, Duration::from_millis(2500));

        let pool_timeout = ("DATABASE_POOL_TIMEOUT_SECS", "4");
        let config = parse(&[DATABASE_URL, request_timeout, pool_timeout]).unwrap();
        assert_eq!(config.pool_timeout, Duration::from_secs(4));
    }

    #[test]
    fn log_format_can_be_text_or_json() {
        assert_eq!("text".parse::<LogFormat>().unwrap(), LogFormat::Text);
        assert_eq!("json".parse::<LogFormat>().unwrap(), LogFormat::Json);
        assert!("xml".parse::<LogFormat>().is_err());
    }

    #[test]
    fn invalid_dsn_is_redacted() {
        let error = parse(&[DATABASE_URL, ("SENTRY_DSN", "bad://secret")])
            .err()
            .unwrap();
        assert_eq!(format!("{error:#}"), "invalid SENTRY_DSN");
    }

    #[test]
    fn errors_name_the_invalid_setting() {
        for (name, value) in [
            ("PORT", "99999"),
            ("DATABASE_POOL_SIZE", "0"),
            ("DATABASE_POOL_TIMEOUT_SECS", "0"),
            ("DATABASE_STATEMENT_TIMEOUT_SECS", "0"),
            ("MIGRATION_WAIT_TIMEOUT_SECS", "0"),
            ("MIGRATION_LOCK_TIMEOUT_SECS", "0"),
            ("MIGRATION_STATEMENT_TIMEOUT_SECS", "0"),
            ("REQUEST_TIMEOUT_SECS", "0"),
            ("REQUEST_TIMEOUT_SECS", "soon"),
            ("LOG_FORMAT", ""),
            ("LOAN_DAYS", "0"),
            ("SESSION_DAYS", "0"),
            ("PICKUP_DAYS", "x"),
            ("SENTRY_TRACES_SAMPLE_RATE", "1.1"),
            ("SENTRY_TRACES_SAMPLE_RATE", "-0.1"),
            ("SENTRY_TRACES_SAMPLE_RATE", "NaN"),
        ] {
            let error = parse(&[DATABASE_URL, (name, value)]).err().unwrap();
            let expected = format!("invalid {name} `{value}`: ");
            assert!(error.to_string().starts_with(&expected), "{error}");
        }
    }
}

use std::{
    env,
    fmt::Display,
    net::{IpAddr, Ipv4Addr, SocketAddr},
    num::NonZeroU32,
    path::PathBuf,
    str::FromStr,
    time::Duration,
};

use anyhow::{Context, anyhow, bail, ensure};
use base64::{Engine, prelude::BASE64_STANDARD};
use sentry::types::Dsn;
use url::Url;

use crate::{security_txt::SecurityTxt, sources::Endpoints};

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
    /// `SECRET_KEY` (required), 32 bytes in Base64. Encrypts what the identity provider issued.
    pub secret_key: [u8; 32],
    /// `READER_PAIRING`. Whether reading apps that only know usernames and passwords can be paired.
    pub reader_pairing: bool,
    /// `DEVICE_UNUSED_DAYS`. A reading app that isn't used for this long has to be paired again.
    pub device_unused_days: u16,
    /// `LIBRARY_NAME`. Who holds the copies.
    pub library_name: String,
    /// `METADATA_CONTACT`. An email address or URL for the catalogues that are asked about books.
    pub metadata_contact: Option<String>,
    /// `TRUSTED_PROXIES`. Networks, such as `10.0.0.0/8`, whose `X-Forwarded-For` is believed.
    pub trusted_proxies: Vec<Network>,
    /// `HSTS_INCLUDE_SUBDOMAINS`
    pub hsts_subdomains: bool,
    /// Missing unless `S3_BUCKET` is set. Then there are no files.
    pub storage: Option<StorageConfig>,
    pub acquisition: AcquisitionConfig,
    pub processor: ProcessorConfig,
    /// Missing unless `BACKUP_BUCKET` is set.
    pub backup: Option<BackupConfig>,
    /// Where the catalogues are. Only tests change this.
    pub endpoints: Endpoints,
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
    /// `OIDC_GROUPS_POINTER`. Where the groups are in the claims, as a JSON pointer
    pub groups_pointer: String,
    /// `OIDC_GROUPS_FROM`. The only place that groups are read from after a browser sign-in
    pub groups_from: GroupSource,
    /// `OIDC_USERS_GROUP`. Everyone has to be in this group.
    pub users_group: String,
    /// `OIDC_LIBRARIANS_GROUP`
    pub librarians_group: String,
    /// `OIDC_API_AUDIENCE`. Reading apps can use access tokens for this audience.
    pub api_audience: Option<String>,
    /// `OIDC_NATIVE_CLIENTS`, separated by spaces. The reading apps that are registered with the
    /// provider
    pub native_clients: Vec<String>,
    /// `OIDC_GROUP_RECHECK_SECS`. How old the groups can be before the provider is asked again
    pub group_recheck: Duration,
    /// `OIDC_GROUP_MAX_SECS`. How old the groups can be while the provider doesn't answer
    pub group_max: Duration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupSource {
    IdToken,
    Userinfo,
}

impl OidcConfig {
    pub fn new(issuer: String, client_id: String, client_secret: String) -> Self {
        Self {
            issuer,
            client_id,
            client_secret,
            scopes: "openid profile email".to_owned(),
            groups_pointer: "/groups".to_owned(),
            groups_from: GroupSource::IdToken,
            users_group: "library_users".to_owned(),
            librarians_group: "library_librarians".to_owned(),
            api_audience: None,
            native_clients: Vec::new(),
            group_recheck: Duration::from_secs(3600),
            group_max: Duration::from_hours(24),
        }
    }
}

/// Where files are. Credentials come from the usual `AWS_` variables. The web process and the worker
/// should each have their own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageConfig {
    /// `S3_BUCKET`
    pub bucket: String,
    /// `AWS_ENDPOINT_URL`. Browsers and reading apps have to reach it too. By default, AWS's own.
    pub endpoint: Option<Url>,
    /// `AWS_REGION`
    pub region: String,
    /// `S3_PATH_STYLE`. Whether the bucket is in the path instead of the host name
    pub path_style: bool,
    /// `S3_ENCRYPTION`: `AES256`, `aws:kms`, or `none` if the service encrypts by itself
    pub encryption: Option<String>,
    /// `DOWNLOAD_LINK_SECS`, at most 300
    pub download_link: Duration,
    /// `UPLOAD_FORM_SECS`
    pub upload_form: Duration,
    /// `MAX_BOOK_BYTES`
    pub max_book: u64,
    /// `MAX_COVER_BYTES`
    pub max_cover: u64,
    /// `AWS_ACCESS_KEY_ID_FILE` and `AWS_SECRET_ACCESS_KEY_FILE`, instead of those variables themselves
    pub key_files: Option<(PathBuf, PathBuf)>,
}

/// How digital editions are found and fetched without anyone asking.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcquisitionConfig {
    /// `ACQUIRE_ON_PUBLISH`
    pub on_publish: bool,
    /// `ACQUIRE_DAILY_AT`, such as `03:00` in UTC
    pub daily_at: time::Time,
    /// `ACQUIRE_JITTER_MINUTES`. Each library starts up to this much later.
    pub jitter_minutes: u16,
    /// `ACQUIRE_FORMATS`, in order of preference
    pub formats: Vec<String>,
    /// `ACQUIRE_SOURCES`, in order of preference
    pub sources: Vec<String>,
    /// `GUTENBERG_MIRROR`. Files are only fetched from here, never from the main site.
    pub gutenberg_mirror: Option<Url>,
    /// `GUTENBERG_CATALOG`. The offline catalog, in RDF or CSV
    pub gutenberg_catalog: Url,
    /// `ACQUIRE_DAILY_BYTES`
    pub daily_bytes: u64,
}

/// How files are checked. Nothing in them is trusted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProcessorConfig {
    /// `PROCESSOR_URL`. A separate container without a network. By default, a child process.
    pub url: Option<Url>,
    /// `EPUBCHECK`. The command that checks an EPUB, such as `java -jar /opt/epubcheck.jar`
    pub epubcheck: Vec<String>,
    /// `CLAMD_ADDRESS`, such as `clamav:3310`. Files aren't scanned for malware without it.
    pub clamd: Option<String>,
    /// The program that reads untrusted files. By default, this one.
    pub program: Option<PathBuf>,
}

/// Where backups are. It should be another account than the files.
// No `Debug`, because it contains secrets.
#[derive(Clone)]
pub struct BackupConfig {
    /// `BACKUP_BUCKET`
    pub bucket: String,
    /// `BACKUP_ENDPOINT_URL`, `BACKUP_REGION` and `BACKUP_PATH_STYLE`
    pub endpoint: Option<Url>,
    pub region: String,
    pub path_style: bool,
    /// `BACKUP_ACCESS_KEY_ID` and `BACKUP_SECRET_ACCESS_KEY`
    pub access_key: String,
    pub secret_key: String,
    /// `BACKUP_KEY`, 32 bytes in Base64. Nobody can read a backup without it.
    pub key: [u8; 32],
    /// `BACKUP_KEEP_DAYS`
    pub keep_days: u16,
}

/// A range of addresses, such as `10.0.0.0/8`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Network {
    address: IpAddr,
    bits: u32,
}

impl Network {
    pub fn contains(self, address: IpAddr) -> bool {
        let number = |address: IpAddr| match address {
            IpAddr::V4(v4) => (u128::from(v4.to_bits()) << 96, 32),
            IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
                Some(v4) => (u128::from(v4.to_bits()) << 96, 32),
                None => (v6.to_bits(), 128),
            },
        };
        let ((network, size), (address, other)) = (number(self.address), number(address));
        size == other && (self.bits == 0 || (network ^ address) >> (128 - self.bits) == 0)
    }
}

impl FromStr for Network {
    type Err = anyhow::Error;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let (address, bits) = text
            .split_once('/')
            .map_or((text, None), |(a, b)| (a, Some(b)));
        let address: IpAddr = address.parse()?;
        let most = if address.is_ipv4() { 32 } else { 128 };
        let bits = bits.map_or(Ok(most), str::parse)?;
        ensure!(bits <= most, "the prefix is too long");
        Ok(Self { address, bits })
    }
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
    pub fn new(
        database_url: String,
        public_url: Url,
        oidc: OidcConfig,
        secret_key: [u8; 32],
    ) -> Self {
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
            session_days: 14,
            secret_key,
            reader_pairing: false,
            device_unused_days: 365,
            library_name: "Library".to_owned(),
            metadata_contact: None,
            trusted_proxies: Vec::new(),
            hsts_subdomains: false,
            storage: None,
            acquisition: AcquisitionConfig::default(),
            processor: ProcessorConfig::default(),
            backup: None,
            endpoints: Endpoints::default(),
        }
    }

    pub fn from_env() -> anyhow::Result<Self> {
        Self::from_vars(&|name| env::var(name))
    }

    #[expect(clippy::too_many_lines, reason = "one step after another")]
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
        ensure!(
            oidc.scopes.split(' ').any(|scope| scope == "openid"),
            "invalid OIDC_SCOPES: expected `openid` among them"
        );
        oidc.groups_pointer = var_or(vars, "OIDC_GROUPS_POINTER", oidc.groups_pointer)?;
        ensure!(
            oidc.groups_pointer.starts_with('/'),
            "invalid OIDC_GROUPS_POINTER: expected a JSON pointer such as /groups"
        );
        oidc.groups_from = var_or(vars, "OIDC_GROUPS_FROM", oidc.groups_from)?;
        oidc.users_group = var_or(vars, "OIDC_USERS_GROUP", oidc.users_group)?;
        oidc.librarians_group = var_or(vars, "OIDC_LIBRARIANS_GROUP", oidc.librarians_group)?;
        ensure!(
            oidc.users_group != oidc.librarians_group,
            "OIDC_USERS_GROUP and OIDC_LIBRARIANS_GROUP must be different"
        );
        oidc.api_audience = var(vars, "OIDC_API_AUDIENCE")?;
        oidc.native_clients = words(vars, "OIDC_NATIVE_CLIENTS")?.unwrap_or_default();
        oidc.group_recheck = positive_secs(vars, "OIDC_GROUP_RECHECK_SECS", oidc.group_recheck)?;
        oidc.group_max = positive_secs(vars, "OIDC_GROUP_MAX_SECS", oidc.group_max)?;
        let secret_key = key(vars, "SECRET_KEY")?.context("SECRET_KEY is not set")?;
        let mut config = Self::new(database_url, public_url, oidc, secret_key);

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
        config.reader_pairing = var_or(vars, "READER_PAIRING", config.reader_pairing)?;
        config.device_unused_days =
            positive_days(vars, "DEVICE_UNUSED_DAYS", config.device_unused_days)?;
        config.library_name = var_or(vars, "LIBRARY_NAME", config.library_name)?;
        config.hsts_subdomains = var_or(vars, "HSTS_INCLUDE_SUBDOMAINS", config.hsts_subdomains)?;
        for network in words(vars, "TRUSTED_PROXIES")?.unwrap_or_default() {
            let network = network.parse();
            config
                .trusted_proxies
                .push(network.context("invalid TRUSTED_PROXIES")?);
        }
        config.metadata_contact = var(vars, "METADATA_CONTACT")?;
        // It is sent in a header.
        ensure!(
            config
                .metadata_contact
                .iter()
                .all(|contact| contact.bytes().all(|b| b.is_ascii_graphic())),
            "invalid METADATA_CONTACT: expected an email address or URL"
        );
        config.storage = StorageConfig::from_vars(vars, &config.public_url)?;
        config.acquisition = AcquisitionConfig::from_vars(vars)?;
        config.processor = ProcessorConfig::from_vars(vars)?;
        config.backup = BackupConfig::from_vars(vars)?;
        Ok(config)
    }
}

impl ProcessorConfig {
    /// For the process that checks files, which gets none of the other settings.
    pub fn from_env() -> anyhow::Result<Self> {
        Self::from_vars(&|name| env::var(name))
    }

    fn from_vars(vars: Vars) -> anyhow::Result<Self> {
        Ok(Self {
            url: var(vars, "PROCESSOR_URL")?,
            epubcheck: words(vars, "EPUBCHECK")?.unwrap_or_default(),
            clamd: var(vars, "CLAMD_ADDRESS")?,
            program: None,
        })
    }
}

impl StorageConfig {
    fn from_vars(vars: Vars, public_url: &Url) -> anyhow::Result<Option<Self>> {
        let Some(bucket) = var(vars, "S3_BUCKET")? else {
            return Ok(None);
        };
        let endpoint: Option<Url> = var(vars, "AWS_ENDPOINT_URL")?;
        let encryption: String = var_or(vars, "S3_ENCRYPTION", "AES256".to_owned())?;
        let storage = Self {
            bucket,
            path_style: var_or(vars, "S3_PATH_STYLE", endpoint.is_some())?,
            region: var_or(vars, "AWS_REGION", "us-east-1".to_owned())?,
            encryption: (encryption != "none").then_some(encryption),
            download_link: positive_secs(vars, "DOWNLOAD_LINK_SECS", Duration::from_secs(300))?,
            upload_form: positive_secs(vars, "UPLOAD_FORM_SECS", Duration::from_secs(3600))?,
            max_book: var_or(vars, "MAX_BOOK_BYTES", 512 << 20)?,
            max_cover: var_or(vars, "MAX_COVER_BYTES", 15 << 20)?,
            key_files: var(vars, "AWS_ACCESS_KEY_ID_FILE")?
                .zip(var(vars, "AWS_SECRET_ACCESS_KEY_FILE")?),
            endpoint,
        };
        ensure!(
            storage.download_link <= Duration::from_secs(300),
            "invalid DOWNLOAD_LINK_SECS: expected at most 300"
        );
        // Files would otherwise be part of the app for browsers. Ports make no difference to cookies,
        // but development needs them.
        let same = storage.endpoint.as_ref().is_some_and(|endpoint| {
            endpoint.host_str() == public_url.host_str() && public_url.scheme() == "https"
        });
        ensure!(
            !same,
            "AWS_ENDPOINT_URL and PUBLIC_URL must have different host names"
        );
        Ok(Some(storage))
    }
}

impl Default for AcquisitionConfig {
    fn default() -> Self {
        let words = |words: &str| words.split(' ').map(str::to_owned).collect();
        #[expect(clippy::expect_used, reason = "the address is a constant")]
        let catalog = "https://www.gutenberg.org/cache/epub/feeds/rdf-files.tar.bz2"
            .parse()
            .expect("the address must be valid");
        Self {
            on_publish: true,
            daily_at: time::macros::time!(3:00),
            jitter_minutes: 30,
            formats: words("application/epub+zip application/pdf text/plain"),
            sources: words("gutenberg lc_open_access"),
            gutenberg_mirror: None,
            gutenberg_catalog: catalog,
            daily_bytes: 2 << 30,
        }
    }
}

impl AcquisitionConfig {
    fn from_vars(vars: Vars) -> anyhow::Result<Self> {
        let defaults = Self::default();
        let daily_at = var::<String>(vars, "ACQUIRE_DAILY_AT")?.map(|text| {
            time::Time::parse(&text, time::macros::format_description!("[hour]:[minute]"))
                .with_context(|| {
                    format!("invalid ACQUIRE_DAILY_AT `{text}`: expected a time such as 03:00")
                })
        });
        let formats = words(vars, "ACQUIRE_FORMATS")?.map(|formats| {
            let media_type = |format: String| match format.as_str() {
                "epub" => Ok("application/epub+zip".to_owned()),
                "pdf" => Ok("application/pdf".to_owned()),
                "txt" => Ok("text/plain".to_owned()),
                _ => Err(anyhow!(
                    "invalid ACQUIRE_FORMATS: expected epub, pdf or txt"
                )),
            };
            formats.into_iter().map(media_type).collect()
        });
        let sources = words(vars, "ACQUIRE_SOURCES")?.unwrap_or(defaults.sources);
        ensure!(
            sources
                .iter()
                .all(|source| ["gutenberg", "lc_open_access"].contains(&source.as_str())),
            "invalid ACQUIRE_SOURCES: expected gutenberg or lc_open_access"
        );
        let mut mirror: Option<Url> = var(vars, "GUTENBERG_MIRROR")?;
        if let Some(mirror) = &mut mirror {
            ensure!(
                mirror
                    .host_str()
                    .is_some_and(|host| !matches!(host, "www.gutenberg.org" | "gutenberg.org")),
                "invalid GUTENBERG_MIRROR: the main site doesn't allow automatic downloads"
            );
            if !mirror.path().ends_with('/') {
                mirror.set_path(&format!("{}/", mirror.path()));
            }
        }
        Ok(Self {
            on_publish: var_or(vars, "ACQUIRE_ON_PUBLISH", defaults.on_publish)?,
            daily_at: daily_at.transpose()?.unwrap_or(defaults.daily_at),
            jitter_minutes: var_or(vars, "ACQUIRE_JITTER_MINUTES", defaults.jitter_minutes)?,
            formats: formats.transpose()?.unwrap_or(defaults.formats),
            sources,
            gutenberg_mirror: mirror,
            gutenberg_catalog: var_or(vars, "GUTENBERG_CATALOG", defaults.gutenberg_catalog)?,
            daily_bytes: var_or(vars, "ACQUIRE_DAILY_BYTES", defaults.daily_bytes)?,
        })
    }
}

impl BackupConfig {
    fn from_vars(vars: Vars) -> anyhow::Result<Option<Self>> {
        let Some(bucket) = var(vars, "BACKUP_BUCKET")? else {
            return Ok(None);
        };
        let secret =
            |name: &str| sensitive_var(vars, name)?.with_context(|| format!("{name} is not set"));
        let endpoint: Option<Url> = var(vars, "BACKUP_ENDPOINT_URL")?;
        Ok(Some(Self {
            bucket,
            path_style: var_or(vars, "BACKUP_PATH_STYLE", endpoint.is_some())?,
            endpoint,
            region: var_or(vars, "BACKUP_REGION", "us-east-1".to_owned())?,
            access_key: secret("BACKUP_ACCESS_KEY_ID")?,
            secret_key: secret("BACKUP_SECRET_ACCESS_KEY")?,
            key: key(vars, "BACKUP_KEY")?.context("BACKUP_KEY is not set")?,
            keep_days: positive_days(vars, "BACKUP_KEEP_DAYS", 30)?,
        }))
    }
}

impl FromStr for GroupSource {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "id_token" => Ok(Self::IdToken),
            "userinfo" => Ok(Self::Userinfo),
            _ => bail!("expected `id_token` or `userinfo`"),
        }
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

/// Values with spaces or commas between them.
fn words(vars: Vars, name: &str) -> anyhow::Result<Option<Vec<String>>> {
    let text: Option<String> = var(vars, name)?;
    Ok(text.map(|text| {
        let words = text.split([' ', ',']).filter(|word| !word.is_empty());
        words.map(str::to_owned).collect()
    }))
}

/// 32 random bytes in Base64, as `openssl rand -base64 32` makes them.
fn key(vars: Vars, name: &str) -> anyhow::Result<Option<[u8; 32]>> {
    let Some(text) = sensitive_var::<String>(vars, name)? else {
        return Ok(None);
    };
    let key = BASE64_STANDARD
        .decode(text.trim())
        .ok()
        .and_then(|bytes| bytes.try_into().ok());
    let key = key.with_context(|| format!("invalid {name}: expected 32 bytes in Base64"))?;
    Ok(Some(key))
}

/// A variable whose value must never be shown, not even in an error. It can be in the file that
/// `NAME_FILE` names instead.
fn sensitive_var<T: FromStr>(vars: Vars, name: &str) -> anyhow::Result<Option<T>> {
    let value = match vars(name) {
        Ok(value) => value,
        Err(env::VarError::NotPresent) => {
            let Some(path) = var::<String>(vars, &format!("{name}_FILE"))? else {
                return Ok(None);
            };
            let text = std::fs::read_to_string(&path);
            let text = text.with_context(|| format!("failed to read {name}_FILE"))?;
            text.trim_end_matches(['\r', '\n']).to_owned()
        }
        Err(env::VarError::NotUnicode(_)) => bail!("invalid {name}"),
    };
    value
        .parse()
        .map(Some)
        .map_err(|_parse_error| anyhow!("invalid {name}"))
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
        [1; 32],
    )
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    const DATABASE_URL: (&str, &str) = ("DATABASE_URL", "postgres://localhost/app");

    const KEY: &str = "AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE=";

    const REQUIRED: [(&str, &str); 5] = [
        ("PUBLIC_URL", "https://library.example.com"),
        ("OIDC_ISSUER_URL", "https://id.example.com"),
        ("OIDC_CLIENT_ID", "library"),
        ("OIDC_CLIENT_SECRET", "secret"),
        ("SECRET_KEY", KEY),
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
    #[expect(clippy::too_many_lines, reason = "one list of cases")]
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
            ("OIDC_GROUPS_POINTER", "/realm/roles"),
            ("OIDC_GROUPS_FROM", "userinfo"),
            ("OIDC_USERS_GROUP", "u1"),
            ("OIDC_LIBRARIANS_GROUP", "l1"),
            ("OIDC_API_AUDIENCE", "https://library.example.com/opds/"),
            ("OIDC_NATIVE_CLIENTS", "reader other"),
            ("OIDC_GROUP_RECHECK_SECS", "60"),
            ("OIDC_GROUP_MAX_SECS", "600"),
            ("SESSION_DAYS", "1"),
            ("READER_PAIRING", "true"),
            ("DEVICE_UNUSED_DAYS", "30"),
            ("LIBRARY_NAME", "Example Library"),
            ("TRUSTED_PROXIES", "10.0.0.0/8, ::1"),
            ("HSTS_INCLUDE_SUBDOMAINS", "true"),
            ("METADATA_CONTACT", "library@example.com"),
            ("S3_BUCKET", "books"),
            ("AWS_ENDPOINT_URL", "https://s3.example.org"),
            ("AWS_REGION", "eu-west-1"),
            ("S3_PATH_STYLE", "false"),
            ("S3_ENCRYPTION", "none"),
            ("DOWNLOAD_LINK_SECS", "60"),
            ("UPLOAD_FORM_SECS", "600"),
            ("MAX_BOOK_BYTES", "10"),
            ("MAX_COVER_BYTES", "5"),
            ("AWS_ACCESS_KEY_ID_FILE", "/run/id"),
            ("AWS_SECRET_ACCESS_KEY_FILE", "/run/key"),
            ("ACQUIRE_ON_PUBLISH", "false"),
            ("ACQUIRE_DAILY_AT", "04:30"),
            ("ACQUIRE_JITTER_MINUTES", "0"),
            ("ACQUIRE_FORMATS", "pdf epub"),
            ("ACQUIRE_SOURCES", "gutenberg"),
            ("GUTENBERG_MIRROR", "https://mirror.example/gutenberg"),
            ("GUTENBERG_CATALOG", "https://mirror.example/catalog.csv.gz"),
            ("ACQUIRE_DAILY_BYTES", "1000"),
            ("PROCESSOR_URL", "http://processor:3001"),
            ("EPUBCHECK", "java -jar /epubcheck.jar"),
            ("CLAMD_ADDRESS", "clamav:3310"),
            ("BACKUP_BUCKET", "backups"),
            ("BACKUP_ENDPOINT_URL", "https://s3.example.net"),
            ("BACKUP_REGION", "r"),
            ("BACKUP_PATH_STYLE", "false"),
            ("BACKUP_ACCESS_KEY_ID", "id"),
            ("BACKUP_SECRET_ACCESS_KEY", "secret"),
            ("BACKUP_KEY", KEY),
            ("BACKUP_KEEP_DAYS", "3"),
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
        assert_eq!(config.oidc.groups_pointer, "/realm/roles");
        assert_eq!(config.oidc.groups_from, GroupSource::Userinfo);
        assert_eq!(config.oidc.users_group, "u1");
        assert_eq!(config.oidc.librarians_group, "l1");
        let audience = config.oidc.api_audience.as_deref();
        assert_eq!(audience, Some("https://library.example.com/opds/"));
        assert_eq!(config.oidc.native_clients, ["reader", "other"]);
        assert_eq!(config.oidc.group_recheck.as_secs(), 60);
        assert_eq!(config.oidc.group_max.as_secs(), 600);
        assert_eq!(config.secret_key, [1; 32]);
        assert_eq!(config.session_days, 1);
        assert!(config.reader_pairing && config.hsts_subdomains);
        assert_eq!(config.device_unused_days, 30);
        assert_eq!(config.library_name, "Example Library");
        let trusted = |address: &str| {
            let address = address.parse().unwrap();
            config
                .trusted_proxies
                .iter()
                .any(|network| network.contains(address))
        };
        assert!(trusted("10.1.2.3") && trusted("::ffff:10.1.2.3") && trusted("::1"));
        assert!(!trusted("11.1.2.3") && !trusted("::2"));
        let contact = config.metadata_contact.as_deref();
        assert_eq!(contact, Some("library@example.com"));
        let storage = StorageConfig {
            bucket: "books".to_owned(),
            endpoint: Some("https://s3.example.org".parse().unwrap()),
            region: "eu-west-1".to_owned(),
            path_style: false,
            encryption: None,
            download_link: Duration::from_secs(60),
            upload_form: Duration::from_secs(600),
            max_book: 10,
            max_cover: 5,
            key_files: Some(("/run/id".into(), "/run/key".into())),
        };
        assert_eq!(config.storage, Some(storage));
        let acquisition = AcquisitionConfig {
            on_publish: false,
            daily_at: time::macros::time!(4:30),
            jitter_minutes: 0,
            formats: vec![
                "application/pdf".to_owned(),
                "application/epub+zip".to_owned(),
            ],
            sources: vec!["gutenberg".to_owned()],
            gutenberg_mirror: Some("https://mirror.example/gutenberg/".parse().unwrap()),
            gutenberg_catalog: "https://mirror.example/catalog.csv.gz".parse().unwrap(),
            daily_bytes: 1000,
        };
        assert_eq!(config.acquisition, acquisition);
        assert_eq!(
            config.processor.url.unwrap().as_str(),
            "http://processor:3001/"
        );
        assert_eq!(
            config.processor.epubcheck,
            ["java", "-jar", "/epubcheck.jar"]
        );
        assert_eq!(config.processor.clamd.as_deref(), Some("clamav:3310"));
        let backup = config.backup.unwrap();
        assert_eq!(
            (backup.bucket.as_str(), backup.region.as_str()),
            ("backups", "r")
        );
        assert_eq!(
            (backup.access_key.as_str(), backup.secret_key.as_str()),
            ("id", "secret")
        );
        assert_eq!(
            (backup.key, backup.keep_days, backup.path_style),
            ([1; 32], 3, false)
        );
    }

    #[test]
    fn secrets_can_be_in_files() {
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), "from a file\n").unwrap();
        let path = file.path().to_str().unwrap();
        let mut vars = vec![DATABASE_URL, ("OIDC_CLIENT_SECRET_FILE", path)];
        vars.extend(
            REQUIRED
                .iter()
                .filter(|(name, _)| *name != "OIDC_CLIENT_SECRET"),
        );
        assert_eq!(parse_only(&vars).unwrap().oidc.client_secret, "from a file");
    }

    #[test]
    fn unsafe_settings_are_refused() {
        for vars in [
            &[("SECRET_KEY", "short")][..],
            &[("OIDC_GROUPS_POINTER", "groups")],
            &[("OIDC_LIBRARIANS_GROUP", "library_users")],
            &[("OIDC_SCOPES", "profile")],
            &[("GUTENBERG_MIRROR", "https://www.gutenberg.org/")],
            &[("S3_BUCKET", "a"), ("DOWNLOAD_LINK_SECS", "301")],
            &[
                ("S3_BUCKET", "a"),
                ("AWS_ENDPOINT_URL", "https://library.example.com:9000"),
            ],
            &[("BACKUP_BUCKET", "a")],
            &[("TRUSTED_PROXIES", "10.0.0.0/33")],
        ] {
            assert!(
                parse(&[&[DATABASE_URL], vars].concat()).is_err(),
                "{vars:?}"
            );
        }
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
        assert_eq!(config.storage, None);
        assert!(config.backup.is_none());
        assert!(!config.reader_pairing);
        assert_eq!(config.session_days, 14);
        assert_eq!(config.acquisition, AcquisitionConfig::default());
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
            ("SESSION_DAYS", "0"),
            ("DEVICE_UNUSED_DAYS", "x"),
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

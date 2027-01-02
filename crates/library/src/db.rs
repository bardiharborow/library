use std::{
    error::Error,
    ops::{Deref, DerefMut},
    sync::{Arc, LazyLock},
    time::Duration,
};

use ::bb8::{Builder, ErrorSink};
use anyhow::{Context, anyhow};
use diesel::{
    ConnectionError, ConnectionResult,
    connection::SimpleConnection,
    dsl::sql,
    migration::{Migration, MigrationSource},
    pg::Pg,
    select,
    sql_types::Bool,
};
use diesel_async::{
    AsyncPgConnection, RunQueryDsl, SimpleAsyncConnection,
    async_connection_wrapper::AsyncConnectionWrapper,
    pooled_connection::{
        AsyncDieselConnectionManager, ManagerConfig, PoolError, RecyclingMethod,
        bb8::{self, RunError},
    },
};
use diesel_migrations::{EmbeddedMigrations, MigrationHarness, embed_migrations};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio_postgres_rustls::MakeRustlsConnect;

use crate::Config;

/// Connections to share, first come first served. On its own, `bb8` lets someone who just arrived
/// have a connection before those who wait for one, so that some wait until they time out when many
/// people are busy.
#[derive(Clone)]
pub struct Pool {
    connections: bb8::Pool<AsyncPgConnection>,
    turns: Arc<Semaphore>,
    timeout: Duration,
}

impl Pool {
    pub fn new(connections: bb8::Pool<AsyncPgConnection>, config: &Config) -> Self {
        let size = usize::try_from(config.database_pool_size.get()).unwrap_or(1);
        Self {
            connections,
            turns: Arc::new(Semaphore::new(size)),
            timeout: config.pool_timeout,
        }
    }

    /// How many are open
    pub fn open(&self) -> u32 {
        self.connections.state().connections
    }

    pub async fn get(&self) -> Result<Connection, RunError> {
        let connection = async {
            let turn = Arc::clone(&self.turns).acquire_owned().await;
            let turn = turn.map_err(|_closed| RunError::TimedOut)?;
            let connection = self.connections.get_owned().await?;
            Ok(Connection {
                connection,
                _turn: turn,
            })
        };
        tokio::time::timeout(self.timeout, connection)
            .await
            .unwrap_or(Err(RunError::TimedOut))
    }
}

/// A connection from the pool.
pub struct Connection {
    // Goes back before the next in the queue has its turn, because fields are dropped in order.
    connection: bb8::PooledConnection<'static, AsyncPgConnection>,
    _turn: OwnedSemaphorePermit,
}

impl Deref for Connection {
    type Target = AsyncPgConnection;

    fn deref(&self) -> &AsyncPgConnection {
        &self.connection
    }
}

impl DerefMut for Connection {
    fn deref_mut(&mut self) -> &mut AsyncPgConnection {
        &mut self.connection
    }
}

pub type Manager = AsyncDieselConnectionManager<AsyncPgConnection>;

const MIGRATIONS: EmbeddedMigrations = embed_migrations!();

/// The tables of `bibframe_diesel`, and then the app's own, which refer to them.
struct AllMigrations;

impl MigrationSource<Pg> for AllMigrations {
    fn migrations(&self) -> diesel::migration::Result<Vec<Box<dyn Migration<Pg>>>> {
        let mut migrations = bibframe_diesel::MIGRATIONS.migrations()?;
        migrations.extend(MigrationSource::<Pg>::migrations(&MIGRATIONS)?);
        Ok(migrations)
    }
}

/// Trusts the system's certificate authorities, or those in `SSL_CERT_FILE`. Loaded once, because
/// it reads them from disk.
static TLS: LazyLock<Result<MakeRustlsConnect, String>> =
    LazyLock::new(|| match MakeRustlsConnect::with_native_certs() {
        Ok((tls, errors)) => {
            for error in errors {
                tracing::warn!("failed to load a certificate authority: {error}");
            }
            Ok(tls)
        }
        Err(errors) => Err(format!("no certificate authorities found: {errors:?}")),
    });

/// Connects with TLS if the server supports it, unless `sslmode` in the URL says otherwise.
async fn establish(url: &str) -> ConnectionResult<AsyncPgConnection> {
    let tls = TLS.clone().map_err(ConnectionError::BadConnection)?;
    let (client, connection) = tokio_postgres::connect(url, tls)
        .await
        // The error's own message leaves out the cause, such as an untrusted certificate.
        .map_err(|e| ConnectionError::BadConnection(format!("{:#}", anyhow!(e))))?;
    AsyncPgConnection::try_from_client_and_connection(client, connection).await
}

/// A connection for copying whole tables. It closes when the client is dropped.
pub(crate) async fn client(url: &str) -> anyhow::Result<tokio_postgres::Client> {
    let tls = TLS.clone().map_err(anyhow::Error::msg)?;
    let (client, connection) = tokio_postgres::connect(url, tls).await?;
    tokio::spawn(async move {
        if let Err(error) = connection.await {
            tracing::warn!("database connection failed: {error}");
        }
    });
    Ok(client)
}

/// Creates a pool that connects on first use.
pub fn pool(config: &Config) -> Pool {
    Pool::new(
        pool_builder(config).build_unchecked(manager(config)),
        config,
    )
}

/// The settings behind [`pool`], for tests to add to.
pub fn pool_builder(config: &Config) -> Builder<Manager> {
    bb8::Pool::builder()
        .max_size(config.database_pool_size.get())
        .connection_timeout(config.pool_timeout)
        .error_sink(Box::new(LogErrors))
}

/// Opens the pool's connections.
pub fn manager(config: &Config) -> Manager {
    // A request that times out leaves its query running on a connection that goes back to the
    // pool, so Postgres has to stop the query. It treats 0 as no limit, and the maximum is
    // `i32::MAX`.
    let timeout_ms = config
        .statement_timeout
        .as_millis()
        .clamp(1, i32::MAX.unsigned_abs().into());
    let set_timeout = format!("SET statement_timeout = {timeout_ms}");

    let mut manager_config = ManagerConfig::default();
    // Reset any request-specific deadline on checkout. SET also verifies connectivity.
    manager_config.recycling_method = RecyclingMethod::CustomQuery(set_timeout.clone().into());
    manager_config.custom_setup = Box::new(move |url| {
        let set_timeout = set_timeout.clone();
        Box::pin(async move {
            let mut conn = establish(url).await?;
            conn.batch_execute(&set_timeout)
                .await
                .map_err(ConnectionError::CouldntSetupConfiguration)?;
            Ok(conn)
        })
    });
    Manager::new_with_config(&config.database_url, manager_config)
}

/// When the request times out.
#[derive(Clone, Copy)]
pub(crate) struct Deadline(pub tokio::time::Instant);

impl Deadline {
    /// Checks out a connection whose queries stop when the request times out.
    ///
    /// The limit is set once, so a later query can run for as long as the first could. By then the
    /// client already has an answer, and an unfinished transaction is rolled back.
    pub(crate) async fn connection(
        self,
        state: &crate::AppState,
    ) -> Result<Connection, crate::AppError> {
        let mut conn = state.db.get().await?;
        self.apply(&mut conn, &state.config).await?;
        Ok(conn)
    }

    async fn apply(
        self,
        conn: &mut AsyncPgConnection,
        config: &Config,
    ) -> Result<(), crate::AppError> {
        let remaining = self
            .0
            .saturating_duration_since(tokio::time::Instant::now());
        if remaining.as_millis() == 0 {
            return Err(crate::AppError::Timeout);
        }
        if remaining < config.statement_timeout {
            conn.batch_execute(&format!(
                "SET statement_timeout = {}",
                remaining.as_millis()
            ))
            .await?;
        }
        Ok(())
    }
}

/// A connection for a handler, whose queries stop when the request times out.
pub struct Conn(pub Connection);

impl axum::extract::FromRequestParts<crate::AppState> for Conn {
    type Rejection = crate::AppError;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        state: &crate::AppState,
    ) -> Result<Self, Self::Rejection> {
        let deadline = parts.extensions.get::<Deadline>().copied();
        let deadline = deadline.context("the request has no deadline")?;
        Ok(Self(deadline.connection(state).await?))
    }
}

/// Logs why connections fail. Callers waiting on the pool only see a timeout.
#[derive(Debug, Clone, Copy)]
struct LogErrors;

impl ErrorSink<PoolError> for LogErrors {
    fn sink(&self, error: PoolError) {
        tracing::warn!("database connection failed: {error}");
    }

    fn boxed_clone(&self) -> Box<dyn ErrorSink<PoolError>> {
        Box::new(*self)
    }
}

/// Applies pending migrations. Must be called from a multi-threaded Tokio runtime.
pub async fn migrate(config: &Config) -> anyhow::Result<()> {
    migrate_from(config, AllMigrations).await
}

/// Like [`migrate`], for tests to use their own migrations.
pub async fn migrate_from(config: &Config, source: impl MigrationSource<Pg>) -> anyhow::Result<()> {
    let mut conn = tokio::time::timeout(config.pool_timeout, establish(&config.database_url))
        .await
        .context("timed out connecting for migrations")?
        .context("failed to connect to the database")?;

    // Stops several instances from migrating at once. The number is arbitrary, and the lock
    // is released when this connection closes. Polls, because a blocked `pg_advisory_lock`
    // would deadlock with `CREATE INDEX CONCURRENTLY`, which waits for older queries to end.
    tokio::time::timeout(config.migration_wait_timeout, async {
        let mut waiting = false;
        while !select(sql::<Bool>("pg_try_advisory_lock(7236401)"))
            .get_result::<bool>(&mut conn)
            .await
            .context("failed to lock the database for migrations")?
        {
            if !waiting {
                tracing::info!("waiting for another instance to finish migrating");
                waiting = true;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }

        Ok::<_, anyhow::Error>(())
    })
    .await
    .context("timed out waiting for the migration advisory lock")??;

    // Diesel's migrations aren't async.
    let mut conn = AsyncConnectionWrapper::<_>::from(conn);
    tokio::task::block_in_place(|| {
        for migration in conn.pending_migrations(source)? {
            let limits = migration_limits(config, migration.metadata().run_in_transaction());
            SimpleConnection::batch_execute(&mut conn, &limits)?;
            let version = conn.run_migration(&*migration)?;
            tracing::info!("applied migration {version}");
        }
        Ok(())
    })
    .map_err(|e: Box<dyn Error + Send + Sync>| anyhow!("failed to run migrations: {e}"))
}

/// SQL that limits how long the next migration's statements can run and wait for locks.
fn migration_limits(config: &Config, in_transaction: bool) -> String {
    // Stopping a migration that isn't in a transaction leaves it half done. For example,
    // `CREATE INDEX CONCURRENTLY` leaves an invalid index. 0 means no limit.
    let (lock, statement) = if in_transaction {
        (
            config.migration_lock_timeout.as_millis(),
            config.migration_statement_timeout.as_millis(),
        )
    } else {
        (0, 0)
    };
    format!("SET lock_timeout = {lock}; SET statement_timeout = {statement}")
}

#[cfg(test)]
mod tests {
    use tokio::time::Instant;

    use super::*;

    // The clock is paused, so it skips ahead instead of waiting.
    #[tokio::test(start_paused = true)]
    async fn waiting_for_a_connection_times_out() {
        // Nothing listens on this port.
        let config = crate::config::test_config("postgres://postgres@127.0.0.1:1/app");
        let start = Instant::now();
        assert!(pool(&config).get().await.is_err());
        assert_eq!(start.elapsed().as_secs(), 5);
    }
}

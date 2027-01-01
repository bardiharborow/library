//! A throwaway PostgreSQL server, shared by the tests that run at the same time.
//! Each test gets a database of its own.

use bibframe_diesel::MIGRATIONS;
use diesel::{Connection, PgConnection, RunQueryDsl};
use diesel_migrations::MigrationHarness;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use tempfile::TempDir;

struct Cluster {
    directory: TempDir,
}

fn run(command: &mut Command) {
    let status = command.stdout(Stdio::null()).status();
    let status = status.unwrap_or_else(|error| panic!("{command:?}: {error}"));
    assert!(status.success(), "{command:?} failed");
}

impl Cluster {
    /// Starts a server with a migrated database named `migrated`.
    fn start() -> Self {
        let cluster = Self {
            directory: TempDir::with_prefix("bf").unwrap(),
        };
        let directory = cluster.directory.path();
        run(Command::new("initdb")
            .args(["--no-sync", "--auth=trust", "--username=postgres"])
            .args(["--encoding=UTF8", "--locale=C", "--pgdata"])
            .arg(directory.join("data")));
        // Only a Unix socket, so nothing can clash with a server already running.
        run(Command::new("pg_ctl")
            .args(["start", "--wait", "--silent", "--pgdata"])
            .arg(directory.join("data"))
            .arg("--log")
            .arg(directory.join("log"))
            .arg("--options")
            .arg(format!(
                "-c listen_addresses='' -c fsync=off -c shared_buffers=64MB -k '{}'",
                directory.display()
            )));
        cluster.create_database("migrated", "");
        PgConnection::establish(&cluster.url("migrated"))
            .unwrap()
            .run_pending_migrations(MIGRATIONS)
            .unwrap();
        cluster
    }

    fn url(&self, database: &str) -> String {
        self.url_as("postgres", database)
    }

    fn url_as(&self, user: &str, database: &str) -> String {
        let host = self.directory.path().display();
        format!("host='{host}' user={user} dbname={database}")
    }

    fn create_database(&self, name: &str, options: &str) {
        let conn = &mut PgConnection::establish(&self.url("postgres")).unwrap();
        diesel::sql_query(format!("CREATE DATABASE {name} {options}"))
            .execute(conn)
            .unwrap();
    }
}

impl Drop for Cluster {
    fn drop(&mut self) {
        let _ = Command::new("pg_ctl")
            .args(["stop", "--mode=immediate", "--silent", "--pgdata"])
            .arg(self.directory.path().join("data"))
            .status();
    }
}

/// A database. The server stops when the last of these is dropped.
pub struct Database {
    cluster: Arc<Cluster>,
    name: String,
}

impl Database {
    pub fn create() -> Self {
        Self::with_options("TEMPLATE migrated")
    }

    /// A database made with these `CREATE DATABASE` options, migrated or not.
    pub fn with_options(options: &str) -> Self {
        static SHARED: Mutex<(Weak<Cluster>, u32)> = Mutex::new((Weak::new(), 0));
        // Held throughout, because a template can only be copied once at a time.
        let mut shared = SHARED.lock().unwrap_or_else(PoisonError::into_inner);
        let cluster = shared.0.upgrade().unwrap_or_else(|| {
            let cluster = Arc::new(Cluster::start());
            shared.0 = Arc::downgrade(&cluster);
            cluster
        });
        shared.1 += 1;
        let name = format!("test{}", shared.1);
        cluster.create_database(&name, options);
        Self { cluster, name }
    }

    pub fn url(&self) -> String {
        self.cluster.url(&self.name)
    }

    #[allow(dead_code)] // Not every test file needs it.
    pub fn url_as(&self, user: &str) -> String {
        self.cluster.url_as(user, &self.name)
    }

    pub fn connect(&self) -> PgConnection {
        PgConnection::establish(&self.url()).unwrap()
    }
}

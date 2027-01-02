#![cfg(test)]
#![allow(
    clippy::large_futures,
    clippy::string_slice,
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::as_conversions,
    clippy::format_push_string,
    clippy::format_collect,
    clippy::items_after_statements,
    reason = "these only matter outside tests"
)]

mod common;

use std::{num::NonZeroU32, time::Duration};

use diesel::sql_query;
use diesel_async::{
    AsyncPgConnection, RunQueryDsl, SimpleAsyncConnection,
    async_connection_wrapper::AsyncConnectionWrapper,
};
use diesel_migrations::{RustMigration, RustMigrationSource};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    time::timeout,
};

use app::db::pool;
use common::test_config;

#[tokio::test(flavor = "multi_thread")]
async fn slow_queries_are_stopped_by_the_database() {
    let mut config = test_config().await;
    config.statement_timeout = Duration::from_millis(200);
    let pool = pool(&config);
    let mut conn = pool.get().await.unwrap();
    let error = sql_query("SELECT pg_sleep(10)")
        .execute(&mut conn)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("statement timeout"), "{error}");
    assert!(matches!(
        app::AppError::from(error),
        app::AppError::QueryCanceled(_)
    ));
}

#[tokio::test(flavor = "multi_thread")]
async fn pool_opens_no_more_connections_than_configured() {
    let mut config = test_config().await;
    config.database_pool_size = const { NonZeroU32::new(2).unwrap() };
    let pool = pool(&config);
    let _first = pool.get().await.unwrap();
    let _second = pool.get().await.unwrap();

    // Long enough to open a third, if that were allowed.
    let third = timeout(Duration::from_millis(500), pool.get()).await;
    assert!(third.is_err());
    assert_eq!(pool.open(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn migration_lock_wait_is_bounded() {
    let mut config = test_config().await;
    config.migration_wait_timeout = Duration::from_millis(200);
    let pool = pool(&config);
    let mut conn = pool.get().await.unwrap();
    conn.batch_execute("BEGIN; SELECT pg_advisory_xact_lock(7236401)")
        .await
        .unwrap();
    let error = timeout(Duration::from_secs(3), app::db::migrate(&config))
        .await
        .unwrap()
        .unwrap_err();
    assert!(
        error.to_string().contains("migration advisory lock"),
        "{error}"
    );
}

/// Runs a migration that fails with the limits it ran under, so it leaves nothing behind.
async fn limits_during_migration(in_transaction: bool) -> String {
    use diesel::connection::SimpleConnection;

    let mut migration = RustMigration::new(|conn: &mut AsyncConnectionWrapper<_>| {
        SimpleConnection::batch_execute(
            conn,
            "DO $$ BEGIN RAISE EXCEPTION 'lock %, statement %',
             current_setting('lock_timeout'), current_setting('statement_timeout'); END $$",
        )
    });
    if !in_transaction {
        migration = migration.without_transaction();
    }
    let mut source = RustMigrationSource::<AsyncConnectionWrapper<AsyncPgConnection>>::new();
    source
        .add_migration("test-limits", "limits", migration)
        .unwrap();

    let mut config = test_config().await;
    config.migration_lock_timeout = Duration::from_secs(7);
    config.migration_statement_timeout = Duration::from_secs(8);
    let error = app::db::migrate_from(&config, source).await.unwrap_err();
    error.to_string()
}

#[tokio::test(flavor = "multi_thread")]
async fn only_migrations_in_a_transaction_are_limited() {
    let error = limits_during_migration(true).await;
    assert!(error.contains("lock 7s, statement 8s"), "{error}");

    // Stopping one of these could leave an invalid index.
    let error = limits_during_migration(false).await;
    assert!(error.contains("lock 0, statement 0"), "{error}");
}

/// Migrates against a stand-in server that gives this answer when asked for TLS. Returns the
/// error, and the first byte that the client sent next, if any.
async fn connect_to_server_answering(answer: u8, query: &str) -> (String, Option<u8>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = async {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut request = [0; 8];
        stream.read_exact(&mut request).await.unwrap();
        // The code for SSLRequest, after the length.
        assert_eq!(request[4..], 80_877_103_u32.to_be_bytes());
        stream.write_all(&[answer]).await.unwrap();
        stream.read_u8().await.ok()
    };

    let mut config = test_config().await;
    config.database_url = format!("postgres://postgres@127.0.0.1:{port}/app{query}");
    let (result, next) = timeout(Duration::from_secs(10), async {
        tokio::join!(app::db::migrate(&config), server)
    })
    .await
    .unwrap();
    (format!("{:#}", result.unwrap_err()), next)
}

#[tokio::test(flavor = "multi_thread")]
async fn tls_is_used_if_the_server_supports_it() {
    // The type of a TLS handshake record.
    let (error, next) = connect_to_server_answering(b'S', "").await;
    assert_eq!(next, Some(0x16), "{error}");
    // Includes the cause.
    assert!(error.contains("TLS handshake: "), "{error}");
}

#[tokio::test(flavor = "multi_thread")]
async fn tls_can_be_required() {
    let (error, next) = connect_to_server_answering(b'N', "?sslmode=require").await;
    assert_eq!(next, None);
    assert!(error.contains("server does not support TLS"), "{error}");

    // Otherwise, it goes on without TLS. This is the start of a message's length.
    let (_, next) = connect_to_server_answering(b'N', "").await;
    assert_eq!(next, Some(0));
}

/// Everyone has a turn, even if others ask again as soon as they are done.
#[tokio::test(flavor = "multi_thread")]
async fn connections_are_given_out_in_order() {
    let mut config = common::test_config().await;
    config.database_pool_size = 1.try_into().unwrap();
    config.pool_timeout = Duration::from_secs(10);
    let pool = pool(&config);
    let until = tokio::time::Instant::now() + Duration::from_secs(1);
    let people = (0..8).map(|_| {
        let pool = pool.clone();
        tokio::spawn(async move {
            let mut turns = 0;
            while tokio::time::Instant::now() < until {
                let _conn = pool.get().await.unwrap();
                turns += 1;
            }
            turns
        })
    });
    let mut turns = Vec::new();
    for person in people.collect::<Vec<_>>() {
        turns.push(person.await.unwrap());
    }
    let (least, most) = (turns.iter().min().unwrap(), turns.iter().max().unwrap());
    assert!(*most <= least + 2, "{turns:?}");
}

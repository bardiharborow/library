#![cfg(test)]

mod common;

use std::{num::NonZeroU32, time::Duration};

use diesel::{dsl::sql, select, sql_query, sql_types::BigInt};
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

use common::{test_config, test_pool};

#[tokio::test(flavor = "multi_thread")]
async fn changes_are_still_rolled_back_after_an_sql_error() {
    let pool = test_pool(&test_config());
    let mut conn = pool.get().await.unwrap();
    assert!(sql_query("SELECT 1/0").execute(&mut conn).await.is_err());
    drop(conn);

    // Outside a transaction, each query would get its own ID.
    let mut conn = pool.get().await.unwrap();
    let mut ids = Vec::new();
    for _ in 0..2 {
        let id = select(sql::<BigInt>("txid_current()"));
        ids.push(id.get_result::<i64>(&mut conn).await.unwrap());
    }
    assert_eq!(ids[0], ids[1]);
}

#[tokio::test(flavor = "multi_thread")]
async fn slow_queries_are_stopped_by_the_database() {
    let mut config = test_config();
    config.statement_timeout = Duration::from_millis(200);
    let pool = test_pool(&config);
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
    let mut config = test_config();
    config.database_pool_size = const { NonZeroU32::new(2).unwrap() };
    let pool = test_pool(&config);
    let _first = pool.get().await.unwrap();
    let _second = pool.get().await.unwrap();

    // Long enough to open a third, if that were allowed.
    let third = timeout(Duration::from_millis(500), pool.get()).await;
    assert!(third.is_err());
    assert_eq!(pool.state().connections, 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn dropping_the_test_pool_rolls_back_inserted_rows() {
    use app::schema::agents;
    use diesel::{ExpressionMethods, OptionalExtension, QueryDsl};
    let config = test_config();
    app::db::migrate(&config).await.unwrap();
    let pool = test_pool(&config);
    let mut conn = pool.get().await.unwrap();
    let tx = select(sql::<BigInt>("txid_current()"))
        .get_result::<i64>(&mut conn)
        .await
        .unwrap();
    let id = diesel::insert_into(agents::table)
        .values((
            agents::kind.eq("person"),
            agents::name.eq(format!("rollback test {tx}")),
        ))
        .returning(agents::id)
        .get_result::<uuid::Uuid>(&mut conn)
        .await
        .unwrap();
    drop(conn);
    drop(pool);
    let observer = app::db::pool(&config);
    let mut other = observer.get().await.unwrap();
    // An in-progress transaction would also hide its rows from the observer.
    timeout(Duration::from_secs(3), async {
        loop {
            let status = select(
                sql::<diesel::sql_types::Text>("txid_status(")
                    .bind::<BigInt, _>(tx)
                    .sql(")"),
            )
            .get_result::<String>(&mut other)
            .await
            .unwrap();
            if status != "in progress" {
                assert_eq!(status, "aborted");
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let row = agents::table
        .find(id)
        .select(agents::id)
        .first::<uuid::Uuid>(&mut other)
        .await
        .optional()
        .unwrap();
    assert_eq!(row, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn migration_lock_wait_is_bounded() {
    let mut config = test_config();
    config.migration_wait_timeout = Duration::from_millis(200);
    let pool = test_pool(&config);
    let mut conn = pool.get().await.unwrap();
    conn.batch_execute("SELECT pg_advisory_xact_lock(7236401)")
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

    let mut config = test_config();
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

/// Goes back to the tables from before BIBFRAME and forward again, with a book in them.
#[tokio::test(flavor = "multi_thread")]
async fn books_survive_the_move_to_bibframe() {
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Text)]
        found: String,
    }
    let config = test_config();
    app::db::migrate(&config).await.unwrap();
    let pool = test_pool(&config);
    let mut conn = pool.get().await.unwrap();
    let down = include_str!("../migrations/2027-01-02-000002_bibframe/down.sql");
    let up = include_str!("../migrations/2027-01-02-000002_bibframe/up.sql");
    conn.batch_execute(down).await.unwrap();
    conn.batch_execute(
        r#"INSERT INTO works (id, title, language, lcc, ddc, sources) VALUES
            ('00000000-0000-0000-0000-000000000001', 'Emma', 'eng', 'PR4034 .E5 2003', '823.7',
                '{"lcc": "loc", "ddc": "manual"}');
        INSERT INTO instances (work_id, publisher, published, carrier, series) VALUES
            ('00000000-0000-0000-0000-000000000001', 'Penguin', '2003', 'nc', 'Classics ; 12');
        INSERT INTO digital_files (object_key, version, size, media_type, candidate) VALUES
            ('bibframe.epub', '1', 1, 'application/epub+zip',
                '{"source": "file", "key": "", "format": "opf", "original": "", "record":
                    {"title": "A", "language": "eng", "carrier": "", "series": "B"}}');"#,
    )
    .await
    .unwrap();
    conn.batch_execute(up).await.unwrap();
    let query = "SELECT concat_ws('/', languages::text, works.sources::text, carriers::text,
            (SELECT string_agg(concat_ws('|', scheme, class, item), ';' ORDER BY position)
                FROM classifications WHERE work_id = works.id),
            (SELECT concat_ws('|', kind, place, agent, date) FROM provision_activities
                WHERE instance_id = instances.id),
            (SELECT concat_ws('|', series.title, number) FROM instance_series
                JOIN series ON series.id = series_id WHERE instance_id = instances.id)) AS found
        FROM works JOIN instances ON work_id = works.id
        WHERE works.id = '00000000-0000-0000-0000-000000000001'";
    let row: Row = sql_query(query).get_result(&mut conn).await.unwrap();
    assert_eq!(
        row.found,
        "{eng}/{\"classifications\": \"manual\"}/{nc}/lcc|PR4034|.E5 2003;ddc|823.7|/\
         publication||Penguin|2003/Classics|12"
    );
    let query = "SELECT candidate::text AS found FROM digital_files
        WHERE object_key = 'bibframe.epub'";
    let row: Row = sql_query(query).get_result(&mut conn).await.unwrap();
    let candidate: app::catalogue::Candidate = serde_json::from_str(&row.found).unwrap();
    assert_eq!(candidate.record.languages, ["eng"]);
    assert!(candidate.record.carriers.is_empty());
    assert_eq!(candidate.record.series[0].title, "B");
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

    let mut config = test_config();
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

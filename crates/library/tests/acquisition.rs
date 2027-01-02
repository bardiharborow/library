//! Finding, checking and adding digital editions without anyone asking.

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

use app::{
    AppState, acquire, catalogue::Field, files::assets, graph::Author, sql::sql, worker::schedule,
};
use common::{
    USUAL, add_user, add_work, samples,
    web::{Answer, Web},
    work, world,
};
use diesel_async::AsyncConnection;
use serde_json::Value;
use time::OffsetDateTime;

/// A catalogue entry in the form of Project Gutenberg's own
fn entry(number: u32, title: &str, person: &str, born: u32, size: usize) -> (String, String) {
    let value = |kind: &str, value: &str| {
        format!(
            "<dcterms:{kind}><rdf:Description><rdf:value>{value}</rdf:value></rdf:Description></dcterms:{kind}>"
        )
    };
    let text = format!(
        r#"<rdf:RDF xml:base="http://www.gutenberg.org/" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"
        xmlns:dcterms="http://purl.org/dc/terms/" xmlns:pgterms="http://www.gutenberg.org/2009/pgterms/">
        <pgterms:ebook rdf:about="ebooks/{number}"><dcterms:title>{title}</dcterms:title><dcterms:issued>1994-08-01</dcterms:issued>
        <dcterms:creator><pgterms:agent rdf:about="2009/agents/{number}"><pgterms:name>{person}</pgterms:name><pgterms:birthdate>{born}</pgterms:birthdate></pgterms:agent></dcterms:creator>
        {}{}<dcterms:hasFormat><pgterms:file rdf:about="https://www.gutenberg.org/ebooks/{number}.epub3.images">
        <dcterms:extent>{size}</dcterms:extent><dcterms:modified>2026-10-04T18:00:35</dcterms:modified>{}</pgterms:file></dcterms:hasFormat>
        </pgterms:ebook></rdf:RDF>"#,
        value("language", "en"),
        value("type", "Text"),
        value("format", "application/epub+zip"),
    );
    (format!("cache/epub/{number}/pg{number}.rdf"), text)
}

fn catalog(web: &Web, entries: &[(String, String)]) {
    let mut archive = tar::Builder::new(bzip2::write::BzEncoder::new(
        Vec::new(),
        bzip2::Compression::fast(),
    ));
    for (name, text) in entries {
        let mut header = tar::Header::new_gnu();
        header.set_size(text.len() as u64);
        archive
            .append_data(&mut header, name, text.as_bytes())
            .unwrap();
    }
    web.set(
        "/catalog.tar.bz2",
        200,
        "application/x-bzip2",
        archive.into_inner().unwrap().finish().unwrap(),
    );
}

async fn refresh(state: &AppState) {
    let mut conn = state.db.get().await.unwrap();
    app::jobs::enqueue(&mut conn, &app::jobs::New::of("refresh", Value::Null))
        .await
        .unwrap();
    work(state, &["refresh", "scan"]).await;
    work(state, USUAL).await;
}

async fn target(state: &AppState, work: &str) -> acquire::Target {
    let mut conn = state.db.get().await.unwrap();
    acquire::targets(&mut conn, work).await.unwrap().remove(0)
}

const EMMA: &[(Field, &str)] = &[
    (Field::Title, "Emma"),
    (Field::Contributors, "Austen, Jane | aut |  |  | 1775-1817"),
    (Field::Languages, "eng"),
];
const FILE: &str = "/mirror/cache/epub/158/pg158-images-3.epub";

async fn with_emma() -> (AppState, common::bucket::Bucket, Web, String) {
    let (mut state, bucket, web) = world().await;
    // These tests are about what happens around the checks. Nothing is installed to run EPUBCheck.
    let mut config = (*state.config).clone();
    config.processor.epubcheck = vec!["/usr/bin/true".to_owned()];
    state.config = config.into();
    let epub = samples::epub("Emma", "en", &[]);
    catalog(
        &web,
        &[entry(158, "Emma", "Austen, Jane", 1775, epub.len())],
    );
    web.set(FILE, 200, "application/epub+zip", epub);
    let author = Author::staff(add_user(&mut state.db.get().await.unwrap(), "librarian").await);
    let (emma, _) = add_work(&state, author, EMMA, false).await;
    (state, bucket, web, emma)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_clear_match_is_added_once_to_the_same_work() {
    let (state, bucket, web, emma) = with_emma().await;
    refresh(&state).await;
    let found = target(&state, &emma).await;
    assert_eq!(
        (found.state.as_str(), found.reason.as_str()),
        ("published", "Added EPUB from Project Gutenberg.")
    );
    let conn = &mut *state.db.get().await.unwrap();
    let files = assets::of_work(conn, &emma, false).await.unwrap();
    let [file] = files.as_slice() else {
        panic!("{files:?}")
    };
    assert_eq!(
        (file.origin.as_str(), file.source_edition.as_str()),
        ("gutenberg", "158")
    );
    // The file has an edition of its own, and the printed one stays as it was.
    let editions: Vec<(bool, String)> = sql(
        "SELECT jsonb_build_array(digital, id) FROM instances WHERE work_id = $1 ORDER BY digital",
    )
    .bind(&emma)
    .values(conn)
    .await
    .unwrap();
    assert_eq!(
        editions
            .iter()
            .map(|(digital, _)| *digital)
            .collect::<Vec<_>>(),
        [false, true]
    );
    assert_eq!(editions[1].1, file.instance_id);
    let works: Option<i64> = sql("SELECT count(*) FROM entities WHERE kind = 'work'")
        .value(conn)
        .await
        .unwrap();
    assert_eq!(works, Some(1));
    let used: Option<(i64, i64)> =
        sql("SELECT jsonb_build_array(reserved, used) FROM transfer_budget")
            .value(conn)
            .await
            .unwrap();
    assert!(matches!(used, Some((0, used)) if used > 0));

    // Every night, nothing more happens.
    web.clear_log();
    refresh(&state).await;
    assert!(
        !web.log().iter().any(|path| path == FILE),
        "{:?}",
        web.log()
    );
    assert_eq!(assets::of_work(conn, &emma, false).await.unwrap().len(), 1);
    assert_eq!(bucket.keys("books/objects/").len(), 1);
    let story = acquire::timeline(conn, &emma).await.unwrap();
    assert!(
        story.iter().any(|event| !event.checks().is_empty()),
        "{story:#?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn several_editions_wait_for_a_librarian() {
    let (state, _, web, emma) = with_emma().await;
    catalog(
        &web,
        &[
            entry(158, "Emma", "Austen, Jane", 1775, 1000),
            entry(159, "Emma\nA Novel", "Austen, Jane", 1775, 1000),
            entry(160, "Emma", "Kock, Paul de", 1793, 1000),
        ],
    );
    refresh(&state).await;
    assert_eq!(target(&state, &emma).await.state, "needs_review");
    assert!(
        !web.log().iter().any(|path| path.starts_with("/mirror")),
        "nothing is fetched on suspicion"
    );
    let conn = &mut *state.db.get().await.unwrap();
    let choices = acquire::candidates(conn, &emma).await.unwrap();
    assert_eq!(
        choices
            .iter()
            .map(|choice| choice.source_edition.as_str())
            .collect::<Vec<_>>(),
        ["158", "159"]
    );
    let user = add_user(conn, "other").await;
    conn.transaction(async |conn| acquire::decide(conn, choices[0].id, user, true).await)
        .await
        .unwrap();
    work(&state, USUAL).await;
    assert_eq!(target(&state, &emma).await.state, "published");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_rejected_candidate_stays_rejected_until_its_facts_change() {
    let (state, _, web, emma) = with_emma().await;
    catalog(
        &web,
        &[entry(158, "Emma: Volume 1", "Austen, Jane", 1775, 1000)],
    );
    refresh(&state).await;
    assert_eq!(target(&state, &emma).await.state, "needs_review");
    let conn = &mut *state.db.get().await.unwrap();
    let choice = acquire::candidates(conn, &emma).await.unwrap().remove(0);
    let user = add_user(conn, "other").await;
    conn.transaction(async |conn| acquire::decide(conn, choice.id, user, false).await)
        .await
        .unwrap();
    work(&state, USUAL).await;
    assert_eq!(target(&state, &emma).await.state, "no_match");
    catalog(&web, &[entry(158, "Emma", "Austen, Jane", 1775, 1000)]);
    refresh(&state).await;
    assert_eq!(target(&state, &emma).await.state, "published");
}

#[tokio::test(flavor = "multi_thread")]
async fn withdrawn_files_do_not_come_back() {
    let (state, _, _, emma) = with_emma().await;
    refresh(&state).await;
    let conn = &mut *state.db.get().await.unwrap();
    let file = assets::of_work(conn, &emma, false).await.unwrap().remove(0);
    let author = Author::staff(add_user(conn, "other").await);
    conn.transaction(async |conn| {
        assets::withdraw(conn, &state.config.public_url, author, &file.id, "Bad scan").await
    })
    .await
    .unwrap();
    assert!(
        assets::link(&state, conn, &file.id, &axum::http::Method::GET, true)
            .await
            .is_err()
    );
    refresh(&state).await;
    assert!(
        assets::of_work(conn, &emma, false)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(target(&state, &emma).await.state, "withdrawn");
    common::holdings_are_right(&mut state.db.get().await.unwrap()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_block_during_the_transfer_counts() {
    let (state, _, web, emma) = with_emma().await;
    let epub = samples::epub("Emma", "en", &[]);
    web.set_answer(
        FILE,
        Answer {
            status: 200,
            body: epub.into(),
            delay: std::time::Duration::from_millis(1500),
            ..Answer::default()
        },
    );
    let conn = &mut *state.db.get().await.unwrap();
    let user = add_user(conn, "other").await;
    let fetching = refresh(&state);
    let blocking = async {
        while !web.log().iter().any(|path| path == FILE) {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        conn.transaction(async |conn| acquire::suppress(conn, &emma, user, "Not wanted").await)
            .await
            .unwrap();
    };
    tokio::join!(fetching, blocking);
    assert!(assets::of_work(conn, &emma, true).await.unwrap().is_empty());
    sql("UPDATE jobs SET due_at = now() WHERE kind = 'acquire'")
        .run(conn)
        .await
        .unwrap();
    work(&state, USUAL).await;
    assert_eq!(target(&state, &emma).await.state, "suppressed");
    common::holdings_are_right(&mut state.db.get().await.unwrap()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn problems_are_kept_apart() {
    for (name, answer, expected) in [
        (
            "a page",
            Answer {
                status: 200,
                headers: vec![("content-type", "text/html".to_owned())],
                body: "<html>".into(),
                ..Answer::default()
            },
            ("blocked", "sent a page"),
        ),
        (
            "missing",
            Answer {
                status: 404,
                ..Answer::default()
            },
            ("blocked", "404"),
        ),
        (
            "busy",
            Answer {
                status: 503,
                headers: vec![("retry-after", "7200".to_owned())],
                ..Answer::default()
            },
            ("retry_wait", "503"),
        ),
        (
            "a redirect",
            Answer {
                status: 302,
                headers: vec![("location", "http://169.254.169.254/".to_owned())],
                ..Answer::default()
            },
            ("blocked", "302"),
        ),
        (
            "broken",
            Answer {
                status: 200,
                body: "not a book".into(),
                ..Answer::default()
            },
            ("blocked", ""),
        ),
        (
            "another book",
            Answer {
                status: 200,
                body: samples::epub("Persuasion", "en", &[]).into(),
                ..Answer::default()
            },
            ("needs_review", "Persuasion"),
        ),
        (
            "another language",
            Answer {
                status: 200,
                body: samples::epub("Emma", "de", &[]).into(),
                ..Answer::default()
            },
            ("needs_review", "language"),
        ),
    ] {
        let (state, _, web, emma) = with_emma().await;
        web.set_answer(FILE, answer);
        refresh(&state).await;
        let found = target(&state, &emma).await;
        assert!(
            found.state == expected.0 && found.reason.contains(expected.1),
            "{name}: {found:?}"
        );
        let conn = &mut *state.db.get().await.unwrap();
        assert!(assets::of_work(conn, &emma, true).await.unwrap().is_empty());
        if name == "busy" {
            let at: Option<bool> = sql(
                "SELECT due_at > now() + interval '119 minutes' FROM jobs WHERE kind = 'acquire'",
            )
            .value(conn)
            .await
            .unwrap();
            assert_eq!(at, Some(true));
        }
        if name == "another book" {
            // A librarian can accept it anyway.
            let doubt = acquire::doubts(conn, &emma).await.unwrap().remove(0);
            let user = add_user(conn, "other").await;
            conn.transaction(async |conn| acquire::settle_doubt(conn, doubt.id, user, true).await)
                .await
                .unwrap();
            work(&state, USUAL).await;
            assert_eq!(target(&state, &emma).await.state, "published");
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn limits_and_missing_tools_hold_files_back() {
    let (mut state, _, _, emma) = with_emma().await;
    let mut config = (*state.config).clone();
    config.acquisition.daily_bytes = 10;
    state.config = config.clone().into();
    refresh(&state).await;
    let found = target(&state, &emma).await;
    assert!(
        found.state == "retry_wait" && found.reason.contains("limit") && found.next_at.is_some(),
        "{found:?}"
    );

    config.acquisition.daily_bytes = 1 << 30;
    config.processor.epubcheck = Vec::new();
    state.config = config.clone().into();
    let conn = &mut *state.db.get().await.unwrap();
    sql("UPDATE jobs SET due_at = now()")
        .run(conn)
        .await
        .unwrap();
    work(&state, USUAL).await;
    let found = target(&state, &emma).await;
    assert!(
        found.state == "needs_review" && found.reason.contains("EPUBCheck"),
        "{found:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_match_without_a_mirror_is_kept_and_taken_up_later() {
    let (mut state, _, _, emma) = with_emma().await;
    let mut config = (*state.config).clone();
    let mirror = config.acquisition.gutenberg_mirror.take();
    state.config = config.clone().into();
    refresh(&state).await;
    let found = target(&state, &emma).await;
    assert!(
        found.state == "blocked" && found.reason.contains("mirror"),
        "{found:?}"
    );
    config.acquisition.gutenberg_mirror = mirror;
    state.config = config.into();
    refresh(&state).await;
    assert_eq!(target(&state, &emma).await.state, "published");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_broken_catalog_keeps_the_last_one() {
    let (state, _, web, _) = with_emma().await;
    refresh(&state).await;
    let conn = &mut *state.db.get().await.unwrap();
    let count = "SELECT count(*) FROM gutenberg_books JOIN gutenberg_snapshots s ON s.id = snapshot_id WHERE current";
    web.set(
        "/catalog.tar.bz2",
        200,
        "application/x-bzip2",
        "BZh9 broken",
    );
    refresh(&state).await;
    assert_eq!(sql(count).value::<i64>(conn).await.unwrap(), Some(1));
    let snapshots: Option<i64> = sql("SELECT count(*) FROM gutenberg_snapshots")
        .value(conn)
        .await
        .unwrap();
    assert_eq!(snapshots, Some(1));
}

#[tokio::test(flavor = "multi_thread")]
async fn schedules_catch_up_and_start_once() {
    let (state, ..) = world().await;
    let now = OffsetDateTime::now_utc();
    let (one, other) = tokio::join!(schedule::tick(&state, now), schedule::tick(&state, now));
    let mut started = [one.unwrap(), other.unwrap()].concat();
    started.sort_unstable();
    assert_eq!(
        started,
        ["backup", "reconcile", "refresh", "sweep", "verify"]
    );
    assert!(schedule::tick(&state, now).await.unwrap().is_empty());
    let later = schedule::tick(&state, now + time::Duration::days(3))
        .await
        .unwrap();
    assert!(later.contains(&"refresh") && later.contains(&"backup"));
}

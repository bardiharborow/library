//! Asking other catalogues, and what the library does with their answers.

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

use std::time::Duration;

use app::{
    catalogue::{Field, mapping::Description},
    graph::{Author, ChangeSet, State},
    jobs,
    sources::{self, Failure, Level, Provider, Query, lookup},
    sql::sql,
};
use common::{
    add_user, add_work,
    web::{Answer, Web},
    work, world,
};
use diesel_async::AsyncConnection;
use serde_json::json;

const ISBN: &str = "9780141439587";

fn emma(web: &Web) {
    let all: serde_json::Value =
        serde_json::from_str(include_str!("data/openlibrary.json")).unwrap();
    let json = "application/json";
    web.redirect(&format!("/isbn/{ISBN}.json"), "/books/OL40233751M.json");
    web.set(
        "/books/OL40233751M.json",
        200,
        json,
        all["edition"].to_string(),
    );
    web.set("/works/OL66513W.json", 200, json, all["work"].to_string());
    web.set(
        "/authors/OL21594A.json",
        200,
        json,
        all["authors"][0].to_string(),
    );
    web.redirect(
        &format!("/resources/instances/identifier/{ISBN}"),
        "/resources/instances/13183926",
    );
    let rdf = "application/rdf+xml";
    web.set(
        "/resources/instances/13183926.rdf",
        200,
        rdf,
        &include_bytes!("data/rdf/lc-instance.rdf")[..],
    );
    web.set(
        "/resources/works/13183926.rdf",
        200,
        rdf,
        &include_bytes!("data/rdf/lc-work.rdf")[..],
    );
    web.set(
        "/w/api.php",
        200,
        json,
        json!({ "query": { "search": [] } }).to_string(),
    );
}

fn isbn() -> Query {
    Query::new("isbn", ISBN).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn sources_answer_side_by_side() {
    let (state, _, web) = world().await;
    emma(&web);
    let conn = &mut *state.db.get().await.unwrap();
    let user = add_user(conn, "librarian").await;
    let id = conn
        .transaction(async |conn| lookup::start(conn, user, &isbn(), None).await)
        .await
        .unwrap();
    assert!(!lookup::load(conn, id).await.unwrap().is_done());
    work(&state, &["lookup"]).await;
    let found = lookup::load(conn, id).await.unwrap();
    let states: Vec<_> = found
        .sources
        .iter()
        .map(|source| (source.provider.as_str(), source.state.as_str()))
        .collect();
    assert_eq!(
        states,
        [
            ("openlibrary", "matched"),
            ("lc", "matched"),
            ("wikidata", "no_match")
        ]
    );
    assert_eq!(found.state, "done");
    for proposal in &found.proposals {
        assert_eq!(proposal.level, Level::Instance);
        assert!(
            proposal.record.record.title.starts_with("Emma"),
            "{proposal:?}"
        );
        assert!(
            proposal.basis.contains("has this ISBN"),
            "{}",
            proposal.basis
        );
    }
    // What the form doesn't show is there too.
    let lc = found
        .proposals
        .iter()
        .find(|proposal| proposal.provider == "lc")
        .unwrap();
    assert!(
        lookup::original(conn, lc)
            .await
            .unwrap()
            .unwrap()
            .statements()
            .len()
            > 50
    );
    assert!(
        lc.identities("w1", Some("i1"))
            .iter()
            .any(|identity| identity.external_id.ends_with("works/13183926"))
    );

    // The answers are remembered, and so is that there was none.
    web.clear_log();
    let id = conn
        .transaction(async |conn| lookup::start(conn, user, &isbn(), None).await)
        .await
        .unwrap();
    work(&state, &["lookup"]).await;
    assert_eq!(
        lookup::load(conn, id).await.unwrap().proposals.len(),
        found.proposals.len()
    );
    assert!(web.log().is_empty(), "{:?}", web.log());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failure_is_not_the_same_as_nothing() {
    let (state, _, web) = world().await;
    emma(&web);
    web.set_answer(
        &format!("/isbn/{ISBN}.json"),
        Answer {
            status: 429,
            headers: vec![("retry-after", "3600".to_owned())],
            ..Answer::default()
        },
    );
    web.set(
        &format!("/resources/instances/identifier/{ISBN}"),
        403,
        "text/html",
        "<html>Are you human?",
    );
    let conn = &mut *state.db.get().await.unwrap();
    let user = add_user(conn, "librarian").await;
    let id = conn
        .transaction(async |conn| lookup::start(conn, user, &isbn(), None).await)
        .await
        .unwrap();
    work(&state, &["lookup"]).await;
    let found = lookup::load(conn, id).await.unwrap();
    let states: Vec<_> = found
        .sources
        .iter()
        .map(|source| source.state.as_str())
        .collect();
    assert_eq!(states, ["retry_wait", "failed", "no_match"]);
    // Neither is asked again, or remembered as an answer.
    web.clear_log();
    assert_eq!(
        sources::ask(&state, Provider::OpenLibrary, &isbn()).await,
        Err(Failure::Throttled)
    );
    assert!(sources::ask(&state, Provider::Lc, &isbn()).await.is_err());
    assert!(web.log().is_empty());

    sql("UPDATE providers SET blocked_until = NULL, next_at = '-infinity', enabled = id <> 'lc'")
        .run(conn)
        .await
        .unwrap();
    emma(&web);
    assert_eq!(
        sources::ask(&state, Provider::OpenLibrary, &isbn())
            .await
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        sources::ask(&state, Provider::Lc, &isbn()).await,
        Err(Failure::Disabled)
    );
    web.set("/works/OL1W.json", 200, "application/json", "{broken");
    let changed = sources::ask(
        &state,
        Provider::OpenLibrary,
        &Query::new("openlibrary", "OL1W").unwrap(),
    )
    .await;
    assert!(matches!(changed, Err(Failure::Malformed(_))));
    web.redirect(
        "/works/OL2W.json",
        "http://169.254.169.254/latest/meta-data/",
    );
    assert!(
        sources::ask(
            &state,
            Provider::OpenLibrary,
            &Query::new("openlibrary", "OL2W").unwrap()
        )
        .await
        .is_err()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_slow_source_does_not_hold_up_the_others() {
    let (state, _, web) = world().await;
    emma(&web);
    web.set_answer(
        "/w/api.php",
        Answer {
            status: 200,
            delay: Duration::from_secs(4),
            body: json!({ "query": { "search": [] } }).to_string().into(),
            ..Answer::default()
        },
    );
    let conn = &mut *state.db.get().await.unwrap();
    let user = add_user(conn, "librarian").await;
    let id = conn
        .transaction(async |conn| lookup::start(conn, user, &isbn(), None).await)
        .await
        .unwrap();
    let wait = async {
        let found = lookup::wait(&state, id, Duration::from_secs(2))
            .await
            .unwrap();
        let states: Vec<_> = found
            .sources
            .iter()
            .map(|source| source.state.as_str())
            .collect();
        assert_eq!(states, ["matched", "matched", "pending"]);
    };
    tokio::join!(work(&state, &["lookup"]), wait);
}

#[tokio::test(flavor = "multi_thread")]
async fn requests_keep_their_distance() {
    let (mut state, _, web) = world().await;
    emma(&web);
    let mut config = (*state.config).clone();
    config.endpoints.interval = Some(Duration::from_millis(200));
    state.config = config.into();
    let started = std::time::Instant::now();
    sources::ask(&state, Provider::OpenLibrary, &isbn())
        .await
        .unwrap();
    // Four requests, whoever sends them
    assert!(
        started.elapsed() >= Duration::from_millis(600),
        "{:?}",
        started.elapsed()
    );
}

/// Publishes a work in a way that makes the library look for more.
async fn publish(state: &app::AppState, work: &str, instance: &str, user: uuid::Uuid) {
    let conn = &mut *state.db.get().await.unwrap();
    conn.transaction(async |conn| {
        let mut change = ChangeSet::new("publish");
        change.states.insert(work.to_owned(), State::Published);
        change.states.insert(instance.to_owned(), State::Published);
        app::graph::commit(conn, &state.config.public_url, Author::staff(user), &change).await
    })
    .await
    .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn gaps_are_filled_only_with_what_sources_agree_on() {
    let (state, _, web) = world().await;
    emma(&web);
    let conn = &mut *state.db.get().await.unwrap();
    let user = add_user(conn, "librarian").await;
    let fields = [
        (Field::Title, "Emma"),
        (Field::Identifiers, "isbn 9780141439587"),
        (Field::Place, "My own place"),
    ];
    let (emma, instance) = add_work(&state, Author::staff(user), &fields, false).await;
    jobs::enqueue(conn, &jobs::New::of("enrich", json!({ "work": emma })))
        .await
        .unwrap();
    work(&state, &["enrich"]).await;
    let record = Description::load(conn, &state.config.public_url, &emma, Some(&instance))
        .await
        .unwrap()
        .record();
    assert_eq!(record.published, "2003");
    assert_eq!(record.languages, ["eng"]);
    assert_eq!(record.place, "My own place", "what staff entered stays");
    // Open Library says Penguin Classics, and the Library of Congress Penguin Books.
    assert_eq!(record.publisher, "");
    assert!(
        !lookup::suggestions(conn, &emma).await.unwrap().is_empty(),
        "the rest waits for a librarian"
    );
    let origin: Option<String> = sql("SELECT origin FROM revisions ORDER BY id DESC LIMIT 1")
        .value(conn)
        .await
        .unwrap();
    assert_eq!(origin.as_deref(), Some("enrichment"));
    publish(&state, &emma, &instance, user).await;
}

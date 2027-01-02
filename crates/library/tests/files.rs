//! Files from the browser to members, and what happens when the bucket or the database is lost.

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

use std::collections::BTreeMap;

use app::{
    AppError, backup,
    catalogue::{Field, import},
    db,
    files::{
        assets, exports, reconcile,
        uploads::{self, NewUpload, Purpose},
    },
    graph::Author,
    sql::sql,
};
use axum::http::Method;
use common::{
    USUAL, add_user, add_work, bucket::Bucket, samples, state_for, test_config, work, world,
};
use diesel_async::{AsyncConnection, AsyncPgConnection};
use serde_json::json;
use uuid::Uuid;

const EMMA: &[(Field, &str)] = &[
    (Field::Title, "Emma"),
    (Field::Contributors, "Austen, Jane | aut"),
    (Field::Carriers, "cr"),
];

fn book(instance: &str, size: usize) -> NewUpload {
    NewUpload {
        purpose: Purpose::Book,
        media_type: "application/epub+zip".to_owned(),
        instance: Some(instance.to_owned()),
        file_name: "emma.epub".to_owned(),
        size: Some(size as u64),
    }
}

/// Sends a file like a browser, and lets the worker look at it.
async fn upload(
    state: &app::AppState,
    conn: &mut AsyncPgConnection,
    user: Uuid,
    new: &NewUpload,
    content: &[u8],
) -> uploads::Upload {
    let (upload, form) = uploads::request(state, conn, user, new, true)
        .await
        .unwrap();
    let (status, location) = Bucket::send(&form, content).await;
    assert_eq!(status, 303);
    assert!(
        location
            .unwrap()
            .starts_with(&format!("http://library.test/uploads/{}/sent", upload.id))
    );
    uploads::sent(conn, upload.id).await.unwrap();
    work(state, USUAL).await;
    uploads::get(conn, upload.id).await.unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_reaches_members_only_after_the_checks() {
    let (state, bucket, _) = world().await;
    let conn = &mut *state.db.get().await.unwrap();
    let user = add_user(conn, "librarian").await;
    let (emma, instance) = add_work(&state, Author::staff(user), EMMA, true).await;
    let epub = samples::epub("Emma", "en", &[]);
    let (waiting, form) = uploads::request(&state, conn, user, &book(&instance, epub.len()), true)
        .await
        .unwrap();

    // The form only allows what it was made for.
    let (status, _) = Bucket::send(&form, &epub[1..]).await;
    assert_eq!(status, 400);
    let mut fields: Vec<(String, String)> = form
        .fields
        .iter()
        .map(|(name, value)| ((*name).to_owned(), value.clone()))
        .collect();
    for field in &mut fields {
        if field.0 == "key" {
            field.1 = "objects/f1/v1".to_owned();
        }
    }
    assert_eq!(
        Bucket::send_fields(form.action.as_str(), &fields, &epub)
            .await
            .0,
        403
    );
    assert!(bucket.keys("").is_empty());

    // Sending twice makes two versions, and the first counts.
    assert_eq!(Bucket::send(&form, &epub).await.0, 303);
    assert_eq!(Bucket::send(&form, &vec![b'x'; epub.len()]).await.0, 303);
    assert!(assets::of_work(conn, &emma, true).await.unwrap().is_empty());
    let (one, other) = (
        uploads::sent(conn, waiting.id).await.unwrap(),
        uploads::sent(conn, waiting.id).await.unwrap(),
    );
    assert_eq!(one.id, other.id);
    work(&state, USUAL).await;
    let done = uploads::get(conn, waiting.id).await.unwrap();
    // EPUBCheck isn't installed here, which someone has to accept.
    if done.state == "needs_review" {
        conn.transaction(async |conn| uploads::accept(conn, waiting.id, user).await)
            .await
            .unwrap();
        work(&state, USUAL).await;
    }
    let done = uploads::get(conn, waiting.id).await.unwrap();
    assert_eq!(done.state, "accepted", "{done:?}");
    let files = assets::of_work(conn, &emma, false).await.unwrap();
    assert_eq!(files.len(), 1);
    let url = assets::link(&state, conn, &files[0].id, &Method::GET, false)
        .await
        .unwrap();
    let response = reqwest::get(url.clone()).await.unwrap();
    assert_eq!(response.headers()["content-type"], "application/epub+zip");
    assert!(
        response.headers()["content-disposition"]
            .to_str()
            .unwrap()
            .contains("Emma")
    );
    assert_eq!(response.bytes().await.unwrap(), epub);
    // A link is for one file and one version.
    let other = url.as_str().replace("versionId=v", "versionId=v9");
    assert_eq!(reqwest::get(other).await.unwrap().status(), 403);
    common::holdings_are_right(&mut state.db.get().await.unwrap()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn unsafe_files_never_become_available() {
    let (state, bucket, _) = world().await;
    let conn = &mut *state.db.get().await.unwrap();
    let user = add_user(conn, "librarian").await;
    let (emma, instance) = add_work(&state, Author::staff(user), EMMA, true).await;
    let (_, printed) = add_work(&state, Author::staff(user), EMMA, false).await;
    for content in [&b"not a book"[..], &samples::pdf("")] {
        let done = upload(&state, conn, user, &book(&instance, content.len()), content).await;
        assert_eq!(done.state, "rejected", "{done:?}");
        assert!(!done.reason.is_empty());
    }
    let refused = uploads::request(&state, conn, user, &book(&printed, 10), true)
        .await
        .err();
    assert!(matches!(refused, Some(AppError::Invalid { .. })));
    assert!(
        uploads::request(&state, conn, user, &book(&instance, 1 << 40), true)
            .await
            .is_err()
    );
    assert!(assets::of_work(conn, &emma, true).await.unwrap().is_empty());
    assert!(bucket.keys("books/objects/").is_empty());
}

/// Adds a file without going through a form.
async fn with_file() -> (app::AppState, Bucket, String, assets::Asset, Vec<u8>) {
    let (state, bucket, _) = world().await;
    let conn = &mut *state.db.get().await.unwrap();
    let user = add_user(conn, "librarian").await;
    let (emma, instance) = add_work(&state, Author::staff(user), EMMA, true).await;
    let pdf = samples::pdf("");
    let new = NewUpload {
        media_type: "application/pdf".to_owned(),
        ..book(&instance, pdf.len())
    };
    let done = upload(&state, conn, user, &new, &pdf).await;
    if done.state == "needs_review" {
        conn.transaction(async |conn| uploads::accept(conn, done.id, user).await)
            .await
            .unwrap();
        work(&state, USUAL).await;
    }
    let file = assets::of_work(conn, &emma, false).await.unwrap().remove(0);
    (state, bucket, emma, file, pdf)
}

async fn run(state: &app::AppState, kind: &'static str) {
    let conn = &mut *state.db.get().await.unwrap();
    app::jobs::enqueue(conn, &app::jobs::New::of(kind, json!({})))
        .await
        .unwrap();
    work(state, &[kind]).await;
    let job = app::jobs::list(conn, &[], kind, 1).await.unwrap().remove(0);
    assert!(matches!(job.state.as_str(), "done" | "partial"), "{job:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn lost_files_are_noticed_and_repaired_from_the_backup() {
    let (state, bucket, emma, file, pdf) = with_file().await;
    run(&state, "backup").await;
    bucket.change(|objects| objects.retain(|key, _| !key.starts_with("books/objects/")));
    run(&state, "reconcile").await;
    let conn = &mut *state.db.get().await.unwrap();
    let link = assets::link(&state, conn, &file.id, &Method::GET, false).await;
    assert!(link.is_err(), "a file that is gone isn't offered");
    work(&state, &["repair"]).await;
    let url = assets::link(&state, conn, &file.id, &Method::GET, false)
        .await
        .unwrap();
    assert_eq!(reqwest::get(url).await.unwrap().bytes().await.unwrap(), pdf);
    assert_eq!(assets::of_work(conn, &emma, false).await.unwrap().len(), 1);

    // Content that changed without anyone saying so is noticed too.
    bucket.change(|objects| {
        for (key, versions) in objects {
            if key.starts_with("books/objects/") {
                versions.last_mut().unwrap().content = "changed".into();
            }
        }
    });
    sql("UPDATE asset_versions SET verified_at = now() - interval '40 days'")
        .run(conn)
        .await
        .unwrap();
    assert_eq!(reconcile::verify(&state, 10).await.unwrap(), 1);
    work(&state, &["repair"]).await;
    let url = assets::link(&state, conn, &file.id, &Method::GET, false)
        .await
        .unwrap();
    assert_eq!(reqwest::get(url).await.unwrap().bytes().await.unwrap(), pdf);
    common::holdings_are_right(&mut state.db.get().await.unwrap()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn leftovers_are_deleted_after_a_day() {
    let (state, bucket, _, _, _) = with_file().await;
    let old = time::OffsetDateTime::now_utc() - time::Duration::days(2);
    bucket.change(|objects| {
        let mut extra = objects.values().next().unwrap()[0].clone();
        "stray".clone_into(&mut extra.id);
        extra.modified = old;
        objects.insert("books/quarantine/x/y".to_owned(), vec![extra.clone()]);
        objects.insert("books/objects/x/y".to_owned(), vec![extra.clone()]);
        extra.modified = time::OffsetDateTime::now_utc();
        objects.insert("books/quarantine/x/new".to_owned(), vec![extra]);
        for versions in objects
            .iter_mut()
            .filter(|(key, _)| key.starts_with("books/objects/f"))
            .map(|(_, versions)| versions)
        {
            versions[0].modified = old;
        }
    });
    run(&state, "reconcile").await;
    assert!(
        bucket.keys("books/objects/x").is_empty() && bucket.keys("books/quarantine/x/y").is_empty()
    );
    assert_eq!(bucket.keys("books/quarantine/x/new").len(), 1);
    assert_eq!(
        bucket.keys("books/objects/f").len(),
        1,
        "what is in use stays, however old it is"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_backup_restores_everything_to_an_empty_library() {
    let (state, bucket, emma, file, pdf) = with_file().await;
    run(&state, "backup").await;
    let backups = bucket.keys("backups/");
    assert!(!backups.is_empty());
    for key in &backups {
        let content = bucket.versions(key).remove(0).content;
        assert!(
            !content.windows(4).any(|part| part == b"Emma"),
            "{key} isn't encrypted"
        );
    }

    let mut config = test_config().await;
    config.storage = Some(bucket.storage());
    config.backup = Some(bucket.backup());
    let mut fresh = state_for(config).await;
    bucket.attach(&mut fresh);
    bucket.change(|objects| objects.retain(|key, _| key.starts_with("backups/")));
    let restored = backup::restore(&fresh, None).await.unwrap();
    assert!(
        restored.missing.is_empty() && restored.files > 0,
        "{restored:?}"
    );

    let (old, new) = (
        &mut *state.db.get().await.unwrap(),
        &mut *fresh.db.get().await.unwrap(),
    );
    for table in [
        "quads",
        "terms",
        "entities",
        "revisions",
        "entity_revisions",
        "assets",
        "asset_versions",
        "users",
        "suppressions",
        "targets",
    ] {
        let count = format!("SELECT count(*) FROM {table}");
        let (before, after): (Option<i64>, Option<i64>) = (
            sql(count.clone()).value(old).await.unwrap(),
            sql(count).value(new).await.unwrap(),
        );
        assert_eq!(before, after, "{table}");
    }
    assert!(
        backup::closed(new).await.unwrap().is_some(),
        "a librarian has to open it again"
    );
    assert!(
        assets::link(&fresh, new, &file.id, &Method::GET, false)
            .await
            .is_err()
            || backup::closed(new).await.unwrap().is_some()
    );
    backup::open(new).await.unwrap();
    let url = assets::link(&fresh, new, &file.id, &Method::GET, false)
        .await
        .unwrap();
    assert_eq!(reqwest::get(url).await.unwrap().bytes().await.unwrap(), pdf);
    // Changes work, so sequences and the index are right.
    let author = Author::staff(add_user(new, "other").await);
    add_work(&fresh, author, EMMA, false).await;
    let found: Option<i64> = sql("SELECT count(*) FROM search_documents")
        .value(new)
        .await
        .unwrap();
    assert_eq!(found, Some(2));
    assert_eq!(assets::of_work(new, &emma, false).await.unwrap().len(), 1);
    // Nothing is restored over a library that is in use.
    assert!(backup::restore(&fresh, None).await.is_err());
    db::migrate(&fresh.config).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn exports_can_be_read_again_and_belong_to_one_person() {
    let (state, _, emma, ..) = with_file().await;
    let conn = &mut *state.db.get().await.unwrap();
    let client = common::sign_in(&state, "exporter", true).await;
    let (user, other) = (client.id, add_user(conn, "other").await);
    for (kind, _, media_type, _) in exports::KINDS {
        let export = conn
            .transaction(async |conn| exports::request(&state, conn, user, kind).await)
            .await
            .unwrap();
        assert!(
            exports::link(&state, conn, export.id, user, &Method::GET)
                .await
                .is_err(),
            "it isn't ready"
        );
        work(&state, &["export"]).await;
        assert!(matches!(
            exports::get(conn, export.id, other).await,
            Err(AppError::NotFound)
        ));
        let url = exports::link(&state, conn, export.id, user, &Method::GET)
            .await
            .unwrap_or_else(|error| panic!("{kind}: {error:?}"));
        let response = reqwest::get(url).await.unwrap();
        assert_eq!(response.headers()["content-type"], media_type);
        let text = response.text().await.unwrap();
        match kind {
            "nquads" | "trig" => {
                let format = if kind == "trig" {
                    app::rdf::io::Format::TriG
                } else {
                    app::rdf::io::Format::NQuads
                };
                let quads = app::rdf::io::parse(text.as_bytes(), format, "").unwrap();
                assert!(
                    quads
                        .iter()
                        .any(|quad| quad.graph_name.to_string().contains("accepted"))
                );
                assert!(
                    quads
                        .iter()
                        .any(|quad| quad.subject.to_string().contains(&emma))
                );
            }
            "turtle" => assert!(
                app::rdf::io::parse(text.as_bytes(), app::rdf::io::Format::Turtle, "")
                    .unwrap()
                    .len()
                    > 5
            ),
            "marcxml" => assert_eq!(
                app::catalogue::marc::read(&text).unwrap()[0].0.title,
                "Emma"
            ),
            _ => assert!(text.starts_with("copy,instance,barcode")),
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn descriptions_are_imported_after_a_look_at_them() {
    let (state, ..) = world().await;
    let conn = &mut *state.db.get().await.unwrap();
    let user = add_user(conn, "librarian").await;
    let origin = &state.config.public_url;
    let file = include_bytes!("data/rdf/lc-work.rdf");
    let id = conn
        .transaction(async |conn| {
            import::stage(
                conn,
                origin,
                file,
                "application/rdf+xml",
                "http://id.loc.gov/",
                Some(user),
            )
            .await
        })
        .await
        .unwrap();
    let staged = import::staged(conn, id).await.unwrap();
    let preview: import::Preview = serde_json::from_value(staged.preview).unwrap();
    let work_iri = "http://id.loc.gov/resources/works/13183926";
    let found = preview
        .works
        .iter()
        .find(|work| work.iri == work_iri)
        .unwrap();
    assert!(
        found.title.starts_with("Emma") && found.existing.is_none(),
        "{found:?}"
    );
    let count = "SELECT count(*) FROM entities WHERE kind = 'work'";
    assert_eq!(sql(count).value::<i64>(conn).await.unwrap(), Some(0));

    let choices = BTreeMap::from([(work_iri.to_owned(), "new".to_owned())]);
    let wrong = conn
        .transaction(async |conn| import::confirm(conn, id, "00", user, &choices).await)
        .await;
    assert!(matches!(wrong, Err(AppError::Conflict(_))));
    conn.transaction(async |conn| import::confirm(conn, id, &staged.digest, user, &choices).await)
        .await
        .unwrap();
    work(&state, &["import"]).await;
    assert_eq!(sql(count).value::<i64>(conn).await.unwrap(), Some(1));
    let results = import::staged(conn, id).await.unwrap().results.unwrap();
    assert_eq!(results[0]["problem"], "");
    // Nothing is lost.
    let original =
        app::rdf::io::parse(file, app::rdf::io::Format::RdfXml, "http://id.loc.gov/").unwrap();
    let kept = import::original(conn, id).await.unwrap();
    assert_eq!(app::rdf::io::digest(&kept), app::rdf::io::digest(&original));
    // The same file again leads to the same work.
    let again = import::stage(
        conn,
        origin,
        file,
        "application/rdf+xml",
        "http://id.loc.gov/",
        Some(user),
    )
    .await
    .unwrap();
    let preview: import::Preview =
        serde_json::from_value(import::staged(conn, again).await.unwrap().preview).unwrap();
    assert!(
        preview
            .works
            .iter()
            .find(|work| work.iri == work_iri)
            .unwrap()
            .confirmed
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_whole_library_can_move_elsewhere() {
    let (state, bucket, emma, file, pdf) = with_file().await;
    let folder = tempfile::tempdir().unwrap();
    let left = exports::everything(&state, folder.path()).await.unwrap();
    assert_eq!((left.files, left.problems.len()), (1, 0));
    let read = |name: &str| std::fs::read(folder.path().join(name)).unwrap();
    let manifest: serde_json::Value = serde_json::from_slice(&read("manifest.json")).unwrap();
    let entry = &manifest["files"][0];
    assert_eq!(entry["work"], emma.as_str());
    assert_eq!(entry["item"], file.item_id.as_str());
    assert_eq!(entry["sha256"], file.sha256.as_str());
    assert_eq!(read(entry["path"].as_str().unwrap()), pdf);
    let sums = String::from_utf8(read("SHA256SUMS")).unwrap();
    assert_eq!(sums.lines().count(), 4, "{sums}");
    let quads = String::from_utf8(read("library.nq")).unwrap();
    assert!(
        quads.contains("Emma") && !quads.contains("example.com"),
        "no people"
    );
    // Never mixes two exports.
    assert!(exports::everything(&state, folder.path()).await.is_err());

    bucket.change(|objects| objects.retain(|key, _| !key.contains("objects/")));
    let folder = tempfile::tempdir().unwrap();
    let left = exports::everything(&state, folder.path()).await.unwrap();
    assert_eq!((left.files, left.problems.len()), (0, 1));
}

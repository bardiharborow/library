//! What members and librarians do in the browser, without any scripts.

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

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use app::{AppState, catalogue::Field, graph::Author, sql::sql};
use axum::http::StatusCode;
use common::{Client, Page, USUAL, add_work, bucket::Bucket, html, samples, sign_in, work, world};
use uuid::Uuid;

const EMMA: &[(Field, &str)] = &[
    (Field::Title, "Emma"),
    (Field::Subtitle, "a novel & more"),
    (Field::Contributors, "Austen, Jane, 1775-1817 | aut"),
    (Field::Subjects, "England"),
    (Field::Languages, "eng"),
    (Field::Published, "1815"),
];

/// Sends a page's form as a browser would, with some fields changed. `button` is part of its text.
async fn submit(
    client: &Client,
    page: &Page,
    action: &str,
    button: &str,
    changes: &[(&str, &str)],
) -> Page {
    let (action, fields) = html::fill(page, action, button, changes);
    let fields: Vec<(&str, &str)> = fields
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    client.post(&action, &fields).await
}

async fn follow(client: &Client, page: Page) -> Page {
    assert_eq!(page.status, StatusCode::SEE_OTHER, "{}", page.body);
    let to = page.location().split('#').next().unwrap().to_owned();
    let next = client.get(&to).await;
    if next.status.is_redirection() {
        Box::pin(follow(client, next)).await
    } else {
        next.expect(200)
    }
}

async fn author(state: &AppState) -> Author {
    common::librarian(&mut state.db.get().await.unwrap()).await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_librarian_catalogues_a_book_and_shelves_it() {
    let (state, ..) = world().await;
    let (staff, member) = (
        sign_in(&state, "ann", true).await,
        sign_in(&state, "ben", false).await,
    );

    let form = staff.get("/works/new").await.expect(200);
    // Enter only checks, and what was typed stays.
    let checked = submit(
        &staff,
        &form,
        "/works/new",
        "Check",
        &[("title", "Persuasion"), ("published", "x y")],
    )
    .await;
    checked.assert_contains("value=\"Persuasion\"");
    let none: Option<i64> = sql("SELECT count(*) FROM entities WHERE kind = 'work'")
        .value(&mut state.db.get().await.unwrap())
        .await
        .unwrap();
    assert_eq!(none, Some(0));
    let values = [
        ("title", "Persuasion"),
        ("contributors", "Austen, Jane, 1775-1817 | aut"),
        ("published", "1818"),
        ("languages", "eng"),
    ];
    let draft = follow(
        &staff,
        submit(&staff, &form, "/works/new", "draft", &values).await,
    )
    .await;
    draft.assert_contains("Draft.");
    let work_id = html::parse(&draft.body)
        .iter()
        .find_map(|tag| tag.get("href").strip_prefix("/graph/").map(str::to_owned))
        .unwrap();
    member.get(&format!("/id/{work_id}")).await.expect(404);
    member
        .get("/search?q=persuasion")
        .await
        .assert_lacks("Austen");

    let edit = draft
        .body
        .split("href=\"")
        .find(|link| link.starts_with("/works/") && link.contains("/edit?edition="))
        .unwrap();
    let edit = edit.split('"').next().unwrap().to_owned();
    let form = staff.get(&edit).await.expect(200);
    let published = follow(
        &staff,
        submit(
            &staff,
            &form,
            edit.split('?').next().unwrap(),
            "ublish",
            &[],
        )
        .await,
    )
    .await;
    published.assert_lacks("Draft.");
    work(&state, USUAL).await;
    member
        .get("/search?q=persuasion")
        .await
        .expect(200)
        .assert_contains("Persuasion");
    // The same form again was based on the old version.
    let stale = submit(
        &staff,
        &form,
        edit.split('?').next().unwrap(),
        "ublish",
        &[("title", "Persuasions"), ("key", "another tab")],
    )
    .await;
    assert_eq!(
        stale.status,
        StatusCode::PRECONDITION_FAILED,
        "{}",
        stale.body
    );
    stale.assert_contains("value=\"Persuasions\"");

    // A room, a shelf and a copy
    let room = staff.get("/locations/new").await.expect(200);
    let room = follow(
        &staff,
        submit(
            &staff,
            &room,
            "/locations/new",
            "Add",
            &[("name", "Study"), ("code", "S")],
        )
        .await,
    )
    .await;
    let room_id = room
        .body
        .split("/locations/new?in=")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap()
        .to_owned();
    let shelf = staff
        .get(&format!("/locations/new?in={room_id}"))
        .await
        .expect(200);
    let shelf = submit(
        &staff,
        &shelf,
        "/locations/new",
        "Add",
        &[("name", "Bay 1"), ("code", "B1")],
    )
    .await;
    let shelf_id = shelf.location().rsplit('/').next().unwrap().to_owned();
    follow(&staff, shelf).await.assert_contains("Study");
    let edition = edit.split("edition=").nth(1).unwrap();
    let new = format!("/instances/{edition}/copies/new");
    let form = staff.get(&new).await.expect(200);
    let isbn = submit(&staff, &form, &new, "Add", &[("barcode", "9780141439587")]).await;
    assert_eq!(isbn.status, StatusCode::UNPROCESSABLE_ENTITY);
    isbn.assert_contains("aria-invalid");
    let added = submit(
        &staff,
        &form,
        &new,
        "Add",
        &[("barcode", "00042"), ("location", &room_id)],
    )
    .await;
    let copy = added.location().to_owned();
    follow(&staff, added).await.assert_contains("00042");
    // The same form again doesn't add another.
    let again = submit(
        &staff,
        &form,
        &new,
        "Add",
        &[("barcode", "00042"), ("location", &room_id)],
    )
    .await;
    assert_eq!(again.location(), copy);

    // Scanning finds it. Then it moves.
    assert!(copy.starts_with(staff.get("/inventory/find?code=00042").await.location()));
    let list = staff
        .get(&format!("/inventory/move?to={shelf_id}"))
        .await
        .expect(200);
    let list = submit(
        &staff,
        &list,
        "/inventory/move",
        "Add",
        &[("scan", "00042")],
    )
    .await
    .expect(200);
    list.assert_contains("Persuasion");
    let twice = submit(
        &staff,
        &list,
        "/inventory/move",
        "Add",
        &[("scan", "00042")],
    )
    .await;
    twice.assert_contains("already");
    let moved = submit(&staff, &list, "/inventory/move", "Move them", &[])
        .await
        .expect(200);
    moved.assert_contains("1 of 1 were moved");
    member
        .get(&format!("/id/{work_id}"))
        .await
        .expect(200)
        .assert_contains("Study / Bay 1");

    // A stocktake that doesn't find it
    let form = staff.get("/stocktakes").await.expect(200);
    let open = follow(
        &staff,
        submit(
            &staff,
            &form,
            "/stocktakes",
            "Start",
            &[("location", &room_id)],
        )
        .await,
    )
    .await;
    open.assert_contains("Not found");
    let path = html::parse(&open.body)
        .iter()
        .find(|tag| tag.get("action").ends_with("/close"))
        .unwrap()
        .get("action")
        .to_owned();
    let scans = path.replace("/close", "/scans");
    submit(&staff, &open, &scans, "Record", &[("code", "nothing")])
        .await
        .expect(200)
        .assert_contains("No copy has this barcode");
    let (_, version) = (
        0,
        open.body
            .split("name=\"correct\" value=\"")
            .nth(1)
            .unwrap()
            .split('"')
            .next()
            .unwrap()
            .to_owned(),
    );
    let closed = follow(
        &staff,
        submit(&staff, &open, &path, "End", &[("correct", &version)]).await,
    )
    .await;
    closed.assert_contains("Ended");
    member
        .get(&format!("/id/{work_id}"))
        .await
        .assert_contains("Missing");
    staff
        .get(&path.replace("/close", "/report.csv"))
        .await
        .expect(200)
        .assert_contains("00042");
}

#[tokio::test(flavor = "multi_thread")]
async fn any_statement_can_be_edited_and_undone() {
    let (state, ..) = world().await;
    let (emma, edition) = add_work(&state, author(&state).await, EMMA, false).await;
    let staff = sign_in(&state, "ann", true).await;
    let path = format!("/graph/{emma}");
    let form = staff.get(&path).await.expect(200);
    let nested = submit(
        &staff,
        &form,
        &path,
        "Check",
        &[("action", &format!("nest http://library.test/id/{emma}"))],
    )
    .await
    .expect(200);
    nested.assert_contains("part with a section");
    // Nothing leads there yet, and a wrong property is explained beside its field.
    let wrong = submit(&staff, &nested, &path, "Check", &[]).await;
    assert_eq!(wrong.status, StatusCode::UNPROCESSABLE_ENTITY);
    wrong.assert_contains("isn’t a property");

    let add = submit(
        &staff,
        &form,
        &path,
        "Check",
        &[("action", &format!("add http://library.test/id/{emma}"))],
    )
    .await
    .expect(200);
    let (action, mut fields) = html::fill(
        &add,
        &path,
        "Save",
        &[("explanation", "An unusual property")],
    );
    let row = fields
        .iter()
        .filter(|field| field.0 == "property")
        .position(|field| field.1.is_empty())
        .unwrap();
    let last = |fields: &[(String, String)], name: &str| {
        fields
            .iter()
            .enumerate()
            .filter(|(_, field)| field.0 == name)
            .nth(row)
            .unwrap()
            .0
    };
    for (name, value) in [
        ("property", "http://example.com/mood"),
        ("value", "весёлое"),
        ("detail", "ru"),
    ] {
        let index = last(&fields, name);
        fields[index].1 = value.to_owned();
    }
    let send: Vec<(&str, &str)> = fields
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    follow(&staff, staff.post(&action, &send).await)
        .await
        .assert_contains("http://example.com/mood");
    staff
        .get(&format!("/id/{emma}?format=ttl"))
        .await
        .expect(200)
        .assert_contains("\"весёлое\"@ru");
    // Somebody who started before that keeps what they entered.
    let stale = submit(&staff, &form, &path, "Save", &[]).await;
    assert_eq!(stale.status, StatusCode::PRECONDITION_FAILED);
    stale.assert_contains("Only in theirs");

    let history = staff.get(&format!("{path}/history")).await.expect(200);
    history.assert_contains("An unusual property");
    let undo = html::parse(&history.body)
        .iter()
        .find(|tag| tag.get("action").ends_with("/undo"))
        .unwrap()
        .get("action")
        .to_owned();
    let undone = follow(
        &staff,
        submit(
            &staff,
            &history,
            &undo,
            "Undo",
            &[("explanation", "Never mind")],
        )
        .await,
    )
    .await;
    undone.assert_contains("Undoes revision");
    staff
        .get(&format!("/id/{emma}?format=ttl"))
        .await
        .assert_lacks("example.com/mood");

    // The edition gets a work of its own, and the two are merged again.
    let split = staff
        .get(&format!("/instances/{edition}/split"))
        .await
        .expect(200);
    let edit = submit(
        &staff,
        &split,
        &format!("/instances/{edition}/split"),
        "Move the edition",
        &[("title", "Emma again")],
    )
    .await;
    let other = edit.location().split('/').nth(2).unwrap().to_owned();
    assert_ne!(other, emma);
    let merge = staff
        .get(&format!(
            "/graph/{emma}/merge?from=http://library.test/id/{other}"
        ))
        .await
        .expect(200);
    merge.assert_contains(&edition);
    follow(
        &staff,
        submit(
            &staff,
            &merge,
            &format!("/graph/{emma}/merge"),
            "Merge them",
            &[],
        )
        .await,
    )
    .await
    .assert_contains(&edition);
    assert_eq!(
        staff.get(&format!("/id/{other}")).await.status,
        StatusCode::PERMANENT_REDIRECT
    );

    let retire = staff.get(&format!("{path}/retire")).await.expect(200);
    follow(
        &staff,
        submit(
            &staff,
            &retire,
            &format!("{path}/retire"),
            "Retire",
            &[("explanation", "Gone")],
        )
        .await,
    )
    .await
    .assert_contains("retired");
    sign_in(&state, "ben", false)
        .await
        .get(&format!("/id/{emma}"))
        .await
        .expect(404);

    let query = staff.get("/query").await.expect(200);
    submit(
        &staff,
        &query,
        "/query",
        "Ask",
        &[("query", "ASK { ?w a bf:Work }")],
    )
    .await
    .expect(200)
    .assert_contains("Yes");
    submit(&staff, &query, "/query", "Ask", &[("query", "DROP ALL")])
        .await
        .expect(422)
        .assert_contains("DROP ALL");
}

#[tokio::test(flavor = "multi_thread")]
async fn files_and_descriptions_arrive_by_form() {
    let (state, ..) = world().await;
    let (_, edition) = add_work(&state, author(&state).await, EMMA, true).await;
    let (staff, member) = (
        sign_in(&state, "ann", true).await,
        sign_in(&state, "ben", false).await,
    );

    let form = staff
        .get(&format!("/uploads/new?purpose=book&instance={edition}"))
        .await
        .expect(200);
    let send = submit(&staff, &form, "/uploads/new", "Next", &[])
        .await
        .expect(200);
    let policy = send.headers["content-security-policy"].to_str().unwrap();
    assert!(
        policy.contains("form-action 'self' http://127.0.0.1"),
        "{policy}"
    );
    let tags = html::parse(&send.body);
    let action = tags
        .iter()
        .find(|tag| tag.has("data-upload"))
        .unwrap()
        .get("action")
        .to_owned();
    let (_, fields) = html::fill(&send, &action, "Send", &[]);
    let fields: Vec<(String, String)> = fields
        .into_iter()
        .filter(|(name, _)| name != "file")
        .collect();
    let (status, back) =
        Bucket::send_fields(&action, &fields, &samples::epub("Emma", "en", &[])).await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    let back = back.unwrap();
    let back = back.strip_prefix(common::ORIGIN).unwrap();
    let waiting = follow(&staff, staff.get(back).await).await;
    waiting.assert_contains("data-live");
    work(&state, USUAL).await;
    let id = back.split('/').nth(2).unwrap();
    let doubt = staff.get(&format!("/uploads/{id}")).await.expect(200);
    if doubt.body.contains("Use it anyway") {
        follow(
            &staff,
            submit(
                &staff,
                &doubt,
                &format!("/uploads/{id}/accept"),
                "Use it",
                &[],
            )
            .await,
        )
        .await;
        work(&state, USUAL).await;
    }
    let book = follow(&member, member.get(&format!("/id/{edition}")).await).await;
    let file = html::parse(&book.body)
        .iter()
        .map(|tag| tag.get("href").to_owned())
        .find(|link| link.starts_with("/files/"))
        .unwrap();
    let link = member.get(&file).await.expect(302);
    assert_eq!(link.headers["cache-control"], "private, no-store");

    // Withdrawn files are gone at once.
    let asset = file.replace("/files/", "/assets/");
    let manage = staff.get(&asset).await.expect(200);
    follow(
        &staff,
        submit(
            &staff,
            &manage,
            &format!("{asset}/withdraw"),
            "Withdraw",
            &[("reason", "Wrong book")],
        )
        .await,
    )
    .await;
    member.get(&file).await.expect(404);

    // A description, looked at before it counts
    let rdf = r#"@prefix bf: <http://id.loc.gov/ontologies/bibframe/> .
<http://example.com/w> a bf:Work, bf:Text ; bf:title [ a bf:Title ; bf:mainTitle "Sanditon" ] .
<http://example.com/i> a bf:Instance ; bf:instanceOf <http://example.com/w> ; bf:title [ a bf:Title ; bf:mainTitle "Sanditon" ] ."#;
    let form = staff.get("/uploads/new?purpose=rdf").await.expect(200);
    let send = submit(
        &staff,
        &form,
        "/uploads/new",
        "Next",
        &[("mediaType", "text/turtle")],
    )
    .await
    .expect(200);
    let action = html::parse(&send.body)
        .iter()
        .find(|tag| tag.has("data-upload"))
        .unwrap()
        .get("action")
        .to_owned();
    let (_, fields) = html::fill(&send, &action, "Send", &[]);
    let fields: Vec<(String, String)> = fields
        .into_iter()
        .filter(|(name, _)| name != "file")
        .collect();
    let (_, back) = Bucket::send_fields(&action, &fields, rdf.as_bytes()).await;
    staff
        .get(back.unwrap().strip_prefix(common::ORIGIN).unwrap())
        .await;
    work(&state, USUAL).await;
    let id: Option<Uuid> = sql("SELECT id FROM staged_imports")
        .value(&mut state.db.get().await.unwrap())
        .await
        .unwrap();
    let path = format!("/imports/{}", id.unwrap());
    let staged = staff.get(&path).await.expect(200);
    staged.assert_contains("Nothing has changed yet");
    staff.get("/search?q=sanditon").await.assert_lacks("/id/w");
    let confirmed = submit(
        &staff,
        &staged,
        &format!("{path}/confirm"),
        "Import",
        &[("choice", "new")],
    )
    .await;
    work(&state, USUAL).await;
    follow(&staff, confirmed)
        .await
        .assert_contains("Taken over");
    member
        .get("/search?q=sanditon")
        .await
        .assert_contains("Sanditon");

    let form = staff.get("/exports").await.expect(200);
    submit(&staff, &form, "/exports", "Export", &[("kind", "nquads")])
        .await
        .expect(303);
    work(&state, USUAL).await;
    let ready = staff.get("/exports").await.expect(200);
    let file = html::parse(&ready.body)
        .iter()
        .map(|tag| tag.get("href").to_owned())
        .find(|link| link.ends_with("/file"))
        .unwrap();
    staff.get(&file).await.expect(302);
    // Not even another librarian gets it.
    sign_in(&state, "cat", true)
        .await
        .get(&file)
        .await
        .expect(404);
    common::holdings_are_right(&mut state.db.get().await.unwrap()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn librarians_run_the_library() {
    let (state, ..) = world().await;
    let (emma, _) = add_work(&state, author(&state).await, EMMA, false).await;
    let (staff, member) = (
        sign_in(&state, "ann", true).await,
        sign_in(&state, "ben", false).await,
    );

    // A report for support says how much there is, and nothing about what it is.
    let report = staff.get("/admin/diagnostics").await.expect(200);
    let found: serde_json::Value = report.json();
    assert_eq!(found["database"]["works"], 1);
    for private in ["Emma", "Austen", "ann", "library.test"] {
        assert!(!report.body.contains(private), "{private}: {}", report.body);
    }
    staff
        .get("/admin")
        .await
        .expect(200)
        .assert_contains("There is no backup yet.");

    // A hidden collection hides its works everywhere.
    let form = staff.get("/collections").await.expect(200);
    follow(
        &staff,
        submit(
            &staff,
            &form,
            "/collections",
            "Add",
            &[("name", "Back room"), ("librariansOnly", "1")],
        )
        .await,
    )
    .await
    .assert_contains("Back room");
    let page = staff.get(&format!("/id/{emma}")).await.expect(200);
    let id = page
        .body
        .split("name=\"collection\" value=\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap()
        .to_owned();
    submit(
        &staff,
        &page,
        &format!("/works/{emma}/collections"),
        "Save",
        &[("collection", &id)],
    )
    .await
    .expect(303);
    member.get(&format!("/id/{emma}")).await.expect(404);
    for path in ["/search?q=emma", "/browse/authors", "/browse/subjects", "/"] {
        member.get(path).await.expect(200).assert_lacks("Austen");
    }
    member
        .get(&format!("/search?collection={id}"))
        .await
        .assert_lacks("Back room");

    let form = staff.get("/admin/access").await.expect(200);
    for (groups, answer) in [
        ("library_librarians", 0),
        ("library_users", 3),
        ("library_users\nlibrary_librarians", 4),
    ] {
        let shown = submit(
            &staff,
            &form,
            "/admin/access",
            "Show",
            &[("groups", groups)],
        )
        .await
        .expect(200);
        assert_eq!(
            shown.body.matches("<dd>Yes</dd>").count(),
            answer,
            "{groups}"
        );
    }

    let form = staff.get("/admin").await.expect(200);
    submit(
        &staff,
        &form,
        "/admin/limits",
        "Save",
        &[("megabytes", "999999999"), ("at", "04:15")],
    )
    .await
    .expect(422)
    .assert_contains("operator allows");
    submit(
        &staff,
        &form,
        "/admin/limits",
        "Save",
        &[("megabytes", "5"), ("at", "04:15")],
    )
    .await
    .expect(303);
    submit(&staff, &form, "/admin/sources/wikidata", "Turn", &[])
        .await
        .expect(303);
    staff
        .get("/imports")
        .await
        .expect(200)
        .assert_contains("Turned off");
    let audit = staff.get("/admin/audit").await.expect(200);
    audit.assert_contains("import limits changed");
    audit.assert_contains("source turned off");

    let form = staff.get("/imports").await.expect(200);
    let job = submit(&staff, &form, "/imports/dry-run", "Try", &[]).await;
    work(&state, &["dry_run"]).await;
    let plan = follow(&staff, job).await;
    plan.assert_contains("Nothing was changed");
    plan.assert_contains(&emma);
    let targets: Option<i64> = sql("SELECT count(*) FROM candidates")
        .value(&mut state.db.get().await.unwrap())
        .await
        .unwrap();
    assert_eq!(targets, Some(0));

    let page = staff
        .get(&format!("/works/{emma}/acquisition"))
        .await
        .expect(200);
    let off = submit(
        &staff,
        &page,
        &format!("/works/{emma}/acquisition/suppress"),
        "Turn off",
        &[("reason", "We only want paper")],
    )
    .await;
    let off = follow(&staff, off).await;
    off.assert_contains("We only want paper");
    common::holdings_are_right(&mut state.db.get().await.unwrap()).await;
}

/// The paths of the routes in the source, with what they stand for
fn routes() -> Vec<(String, String)> {
    let mut routes = Vec::new();
    for file in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/src/routes")).unwrap() {
        let path = file.unwrap().path();
        let code = std::fs::read_to_string(&path).unwrap();
        let name = path.file_stem().unwrap().to_str().unwrap().to_owned();
        for route in code.split(".route(\"").skip(1) {
            routes.push((name.clone(), route.split('"').next().unwrap().to_owned()));
        }
    }
    assert!(routes.len() > 60, "{routes:?}");
    routes
}

fn filled(route: &str, entity: &str) -> String {
    let uuid = "00000000-0000-4000-8000-000000000000";
    let part = |part: &str| match part {
        "{id}"
            if [
                "graph",
                "works",
                "instances",
                "copies",
                "locations",
                "files",
                "assets",
                "collections",
                "id",
            ]
            .iter()
            .any(|kind| route.starts_with(&format!("/{kind}/"))) =>
        {
            entity.to_owned()
        }
        "{id}" if route.starts_with("/revisions") => "1".to_owned(),
        "{id}" if route.starts_with("/admin/sources") => "lc".to_owned(),
        "{id}" => uuid.to_owned(),
        "{job}" => "verify".to_owned(),
        "{by}" => "authors".to_owned(),
        "{kind}" => "copies.csv".to_owned(),
        _ if part.starts_with('{') => uuid.to_owned(),
        _ => part.to_owned(),
    };
    route.split('/').map(part).collect::<Vec<_>>().join("/")
}

#[tokio::test(flavor = "multi_thread")]
async fn every_route_asks_who_it_is() {
    let (state, ..) = world().await;
    let (emma, _) = add_work(&state, author(&state).await, EMMA, false).await;
    let member = sign_in(&state, "ben", false).await;
    let nobody = Client {
        cookie: String::new(),
        csrf: String::new(),
        ..member.clone()
    };
    for (file, route) in routes() {
        // These end the session.
        if matches!(file.as_str(), "session" | "mod" | "health" | "security_txt") {
            continue;
        }
        let path = filled(&route, &emma);
        let (get, post) = (member.get(&path).await, member.post(&path, &[]).await);
        let kind = file.as_str();
        match kind {
            "add" | "graph" | "inventory" | "imports" | "files" | "collections" | "admin" => {
                assert!(
                    matches!(get.status.as_u16(), 403 | 405),
                    "GET {path}: {}",
                    get.status
                );
                assert!(
                    matches!(post.status.as_u16(), 403 | 405),
                    "POST {path}: {}",
                    post.status
                );
                assert!(get.status == 403 || post.status == 403, "{path}");
            }
            "home" | "search" | "work" | "devices" => assert!(
                !get.status.is_server_error() && !post.status.is_server_error(),
                "{path}: {} {}",
                get.status,
                post.status
            ),
            _ => continue,
        }
        let (get, post) = (nobody.get(&path).await, nobody.post(&path, &[]).await);
        assert!(
            get.status == 405
                || path.starts_with("/covers") && get.status == 401
                || get.status == 303 && get.location().starts_with("/sign-in"),
            "GET {path}: {}",
            get.status
        );
        assert!(
            matches!(post.status.as_u16(), 401 | 405),
            "POST {path}: {}",
            post.status
        );
    }
}

/// Visits every page that links lead to, and checks what a program can check.
#[tokio::test(flavor = "multi_thread")]
async fn every_page_works_and_can_be_used_by_everyone() {
    let (state, ..) = world().await;
    let author = author(&state).await;
    add_work(&state, author, EMMA, false).await;
    let (_, digital) = add_work(
        &state,
        author,
        &[
            (Field::Title, "Война и мир"),
            (Field::Contributors, "Толстой, Лев | aut"),
            (Field::Languages, "rus"),
            (Field::Series, "Классика | 2"),
        ],
        true,
    )
    .await;
    let staff = sign_in(&state, "ann", true).await;
    let room = submit(
        &staff,
        &staff.get("/locations/new").await,
        "/locations/new",
        "Add",
        &[("name", "Study"), ("code", "S")],
    )
    .await;
    let room = room.location().rsplit('/').next().unwrap().to_owned();
    let paper: Option<String> = sql("SELECT id FROM instances WHERE NOT digital")
        .value(&mut state.db.get().await.unwrap())
        .await
        .unwrap();
    let new = format!("/instances/{}/copies/new", paper.unwrap());
    submit(
        &staff,
        &staff.get(&new).await,
        &new,
        "Add",
        &[("location", &room)],
    )
    .await
    .expect(303);
    submit(
        &staff,
        &staff.get("/stocktakes").await,
        "/stocktakes",
        "Start",
        &[("location", &room)],
    )
    .await
    .expect(303);
    submit(
        &staff,
        &staff.get("/collections").await,
        "/collections",
        "Add",
        &[("name", "Classics")],
    )
    .await
    .expect(303);
    submit(
        &staff,
        &staff.get("/imports").await,
        "/imports/dry-run",
        "Try",
        &[],
    )
    .await
    .expect(303);
    let form = staff
        .get(&format!("/uploads/new?purpose=book&instance={digital}"))
        .await;
    let send = submit(&staff, &form, "/uploads/new", "Next", &[]).await;
    assert_eq!(
        html::problems(&html::parse(&send.body)),
        Vec::<String>::new()
    );
    work(&state, USUAL).await;
    work(&state, &["dry_run"]).await;

    for (client, least, more) in [
        (&staff, 40, "/works/new"),
        (&sign_in(&state, "ben", false).await, 10, "/devices"),
    ] {
        let mut queue = VecDeque::from(["/".to_owned(), more.to_owned()]);
        let mut seen: BTreeSet<String> = BTreeSet::new();
        let mut shapes: BTreeMap<String, usize> = BTreeMap::new();
        let (mut problems, mut pages) = (Vec::new(), 0);
        while let Some(path) = queue.pop_front() {
            // Enough of each kind of page: IDs and values don't make another kind.
            let (place, query) = path.split_once('?').unwrap_or((&path, ""));
            let place = place.split('/').map(|part| {
                if part.chars().any(|c| c.is_ascii_digit()) {
                    "0"
                } else {
                    part
                }
            });
            let names = query.split('&').map(|pair| pair.split('=').next().unwrap());
            let shape = format!(
                "{}?{}",
                place.collect::<Vec<_>>().join("/"),
                names.collect::<Vec<_>>().join("&")
            );
            if !seen.insert(path.clone())
                || path.starts_with("/opds")
                || query.matches('&').count() > 3
            {
                continue;
            }
            let count = shapes.entry(shape).or_insert(0);
            *count += 1;
            if *count > 3 {
                continue;
            }
            let page = client.get(&path).await;
            if page.status.is_redirection() {
                if page.location().starts_with('/') {
                    queue.push_back(page.location().split('#').next().unwrap().to_owned());
                }
                continue;
            }
            if page.status != 200 {
                problems.push(format!("{path}: {}", page.status));
                continue;
            }
            if !page.headers["content-type"]
                .to_str()
                .unwrap()
                .starts_with("text/html")
            {
                continue;
            }
            pages += 1;
            let tags = html::parse(&page.body);
            problems.extend(
                html::problems(&tags)
                    .into_iter()
                    .map(|problem| format!("{path}: {problem}")),
            );
            for tag in &tags {
                let link = tag.get("href").split('#').next().unwrap();
                if tag.name == "a" && link.starts_with('/') {
                    queue.push_back(link.to_owned());
                }
            }
        }
        problems.sort();
        problems.dedup();
        assert!(
            problems.is_empty(),
            "{} problems:\n{}",
            problems.len(),
            problems
                .iter()
                .take(40)
                .cloned()
                .collect::<Vec<_>>()
                .join("\n")
        );
        assert!(pages >= least, "only {pages} pages: {shapes:?}");
    }
}

//! Tests of finding, editing, importing and looking up records.

mod common;

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use app::{
    AppState, jobs,
    schema::{jobs as jobs_table, source_records},
    sources::{Library, OpenLibrary},
};
use axum::{
    Router,
    extract::{OriginalUri, State},
    http::{Request, StatusCode, header},
    routing::get,
};
use diesel::prelude::*;
use diesel_async::RunQueryDsl;
use uuid::Uuid;

use common::{Client, ORIGIN, Page, last_id, last_instance, sign_in, test_config, test_state};

const LOC: &str = include_str!("data/loc-sru.xml");

fn book<'a>(title: &'a str, more: &[(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
    let mut form = vec![("title", title)];
    form.extend(more);
    form
}

/// Adds a work by hand. Returns the UUIDs of the work and its instance.
async fn add(client: &Client, form: &[(&str, &str)]) -> (Uuid, Uuid) {
    let page = client.post("/instances/new", form).await;
    let work = last_id(page.location());
    let page = client.get(&format!("/works/{work}")).await;
    (work, last_instance(&page))
}

#[tokio::test(flavor = "multi_thread")]
async fn records_are_added_found_edited_and_deleted() {
    let state = test_state(test_config()).await;
    let client = sign_in(&state, "ada", true).await;
    let form = book(
        "Cien años de soledad",
        &[
            (
                "contributors",
                "García Márquez, Gabriel | aut\nRabassa, Gregory | trl",
            ),
            ("subjects", "Macondo | lcsh"),
            ("language", "spa"),
            ("publisher", "Sudamericana"),
            ("published", "1967"),
            ("carrier", "nc"),
            ("identifiers", "isbn 0-14-143951-3"),
        ],
    );
    let (work, instance) = add(&client, &form).await;
    let page = client.get(&format!("/works/{work}")).await;
    page.assert_contains("<h1 lang=\"es\">Cien años de soledad</h1>");
    page.assert_contains("Rabassa, Gregory</a> (translator)");
    page.assert_contains("Sudamericana, 1967");
    page.assert_contains("<dd>volume</dd>");

    for query in [
        "cien+anos",
        "garcia+marquez",
        "macondo",
        "sudamericana",
        "9780141439518",
        "0-14-143951-3",
    ] {
        let page = client.get(&format!("/?q={query}")).await;
        page.assert_contains(&format!("/works/{work}\""));
    }
    let page = client.get("/?q=macondo+-soledad").await;
    page.assert_contains("Nothing matches");

    // People and subjects link to their other works.
    let page = client.get(&format!("/works/{work}")).await;
    for kind in ["agents", "subjects"] {
        let (_, rest) = page.body.split_once(&format!("href=\"/{kind}/")).unwrap();
        let id = rest.split('"').next().unwrap();
        let page = client.get(&format!("/{kind}/{id}")).await;
        page.assert_contains("Cien años de soledad");
    }

    let path = format!("/instances/{instance}/edit");
    let page = client.get(&path).await;
    page.assert_contains("García Márquez, Gabriel | aut");
    page.assert_contains("isbn 9780141439518");
    let page = client.post(&path, &book("One Hundred Years", &[])).await;
    assert_eq!(page.location(), format!("/works/{work}"));
    client
        .get("/?q=hundred")
        .await
        .assert_contains("One Hundred Years");
    client
        .get("/?q=macondo")
        .await
        .assert_contains("Nothing matches");

    let page = client
        .post(&format!("/instances/{instance}/delete"), &[])
        .await;
    assert_eq!(page.location(), "/");
    let page = client.get(&format!("/works/{work}")).await;
    assert_eq!(page.status, StatusCode::NOT_FOUND);
    page.assert_contains("Page not found");
}

#[tokio::test(flavor = "multi_thread")]
async fn mistakes_are_shown_without_losing_what_was_typed() {
    let state = test_state(test_config()).await;
    let client = sign_in(&state, "ada", true).await;
    let form = book(
        "Emma",
        &[("identifiers", "isbn 123"), ("publisher", "<b>Mur\0ray")],
    );
    let page = client.post("/instances/new", &form).await;
    assert_eq!(page.status, StatusCode::OK);
    page.assert_contains("“123” is not a valid ISBN.");
    page.assert_contains("value=\"Emma\"");
    page.assert_contains("isbn 123</textarea>");
    assert!(!page.body.contains("<b>"));

    let (_, instance) = add(&client, &book("Emma", &[])).await;
    let page = client
        .post(&format!("/instances/{instance}/edit"), &[])
        .await;
    page.assert_contains("Enter a title.");
}

#[tokio::test(flavor = "multi_thread")]
async fn editions_share_a_work() {
    let state = test_state(test_config()).await;
    let client = sign_in(&state, "ada", true).await;
    let (work, first) = add(&client, &book("Emma", &[("publisher", "Murray")])).await;
    let page = client
        .post(
            &format!("/instances/new?work={work}"),
            &[("publisher", "Penguin"), ("carrier", "cr")],
        )
        .await;
    assert_eq!(page.location(), format!("/works/{work}"));
    let page = client.get(&format!("/works/{work}")).await;
    page.assert_contains("Murray");
    page.assert_contains("Penguin");

    // The other edition keeps the work.
    client
        .post(&format!("/instances/{first}/delete"), &[])
        .await;
    let page = client.get(&format!("/works/{work}")).await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(!page.body.contains("Murray"));
    client
        .get("/?q=murray")
        .await
        .assert_contains("Nothing matches");

    let page = client
        .post(
            "/instances/new?work=00000000-0000-0000-0000-000000000000",
            &[],
        )
        .await;
    assert_eq!(page.status, StatusCode::NOT_FOUND);
}

#[tokio::test(flavor = "multi_thread")]
async fn long_lists_have_pages() {
    let state = test_state(test_config()).await;
    let client = sign_in(&state, "ada", true).await;
    for i in 0..26 {
        client
            .post("/instances/new", &book(&format!("Volume {i}"), &[]))
            .await;
    }
    let page = client.get("/?q=volume").await;
    page.assert_contains("26 works");
    page.assert_contains("href=\"?q=volume&#38;page=2\"");
    assert!(!page.body.contains("Previous page"));
    let page = client.get("/?q=volume&page=2").await;
    page.assert_contains("Volume 0<");
    page.assert_contains("Previous page");
    assert!(!page.body.contains("Next page"));
    let page = client.get(&format!("/?page={}", i64::MAX)).await;
    assert_eq!(page.status, StatusCode::OK);
}

async fn import(client: &Client, state: &AppState, xml: &str) -> Page {
    let request = Request::post("/import")
        .header(header::ORIGIN, ORIGIN)
        .header(header::CONTENT_TYPE, "multipart/form-data; boundary=x");
    let body = format!(
        "--x\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a.xml\"\r\n\r\n{xml}\r\n--x--\r\n"
    );
    let page = client.send(request, body).await;
    if page.status != StatusCode::SEE_OTHER {
        return page;
    }
    let job = client.get(page.location()).await;
    job.assert_contains("http-equiv=\"refresh\"");
    assert!(jobs::run_next(state).await.unwrap());
    client.get(page.location()).await
}

#[tokio::test(flavor = "multi_thread")]
async fn marcxml_is_imported_once_and_exported() {
    let state = test_state(test_config()).await;
    let client = sign_in(&state, "ada", true).await;
    let page = import(&client, &state, LOC).await;
    page.assert_contains("Added 1. Skipped 0");
    let page = import(&client, &state, LOC).await;
    page.assert_contains("Added 0. Skipped 1");
    page.assert_contains("<li>Pride and prejudice</li>");

    let page = client.get("/?q=austen").await;
    let (_, rest) = page.body.split_once("href=\"/works/").unwrap();
    let work = rest.split('"').next().unwrap();
    let page = client.get(&format!("/works/{work}")).await;
    let instance = last_instance(&page);

    let page = client.get(&format!("/instances/{instance}/marcxml")).await;
    assert_eq!(
        page.headers[header::CONTENT_TYPE],
        "application/marcxml+xml"
    );
    let exported = app::catalogue::marc::read(&page.body).unwrap();
    let imported = app::catalogue::marc::read(LOC).unwrap();
    assert_eq!(exported[0].0, imported[0].0);

    // The original is kept as it was.
    let mut conn = state.db.get().await.unwrap();
    let (key, body): (String, String) = source_records::table
        .select((source_records::source_key, source_records::body))
        .first(&mut conn)
        .await
        .unwrap();
    assert_eq!(key, "13113436");
    assert!(LOC.contains(&body));
}

#[tokio::test(flavor = "multi_thread")]
async fn bad_imports_change_nothing() {
    let state = test_state(test_config()).await;
    let client = sign_in(&state, "ada", true).await;
    let page = import(&client, &state, "hello").await;
    assert_eq!(page.status, StatusCode::UNPROCESSABLE_ENTITY);
    page.assert_contains("a MARCXML file");
    let page = import(&client, &state, "<collection><record>").await;
    page.assert_contains("This failed: ");
}

/// Stands in for both metadata sources, and remembers what it was asked.
#[derive(Clone, Default)]
struct Catalogues {
    requests: Arc<Mutex<Vec<String>>>,
    loc_is_down: bool,
}

async fn answer(
    State(stub): State<Catalogues>,
    OriginalUri(uri): OriginalUri,
) -> (StatusCode, String) {
    stub.requests.lock().unwrap().push(uri.to_string());
    let body = match uri.path() {
        "/sru" if stub.loc_is_down => return (StatusCode::BAD_GATEWAY, String::new()),
        "/sru" => LOC,
        "/api/books" => include_str!("data/openlibrary-books.json"),
        "/search.json" => include_str!("data/openlibrary-search.json"),
        _ => return (StatusCode::NOT_FOUND, String::new()),
    };
    (StatusCode::OK, body.to_owned())
}

async fn with_catalogues(stub: &Catalogues) -> AppState {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let app = Router::new()
        .route("/{*path}", get(answer))
        .with_state(stub.clone());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let mut state = test_state(test_config()).await;
    let interval = Duration::from_millis(100);
    state.sources = Arc::new([
        Box::new(Library {
            url: format!("{url}/sru").parse().unwrap(),
            interval,
        }),
        Box::new(OpenLibrary {
            url: url.parse().unwrap(),
            interval,
        }),
    ]);
    state
}

/// Starts a lookup and runs it. Returns the job's path.
async fn look_up(client: &Client, state: &AppState, path: &str, by: &str, value: &str) -> String {
    let page = client.post(path, &[("by", by), ("value", value)]).await;
    assert!(jobs::run_next(state).await.unwrap());
    page.location().to_owned()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_title_can_match_several_books() {
    let state = with_catalogues(&Catalogues::default()).await;
    let client = sign_in(&state, "ada", true).await;
    let job = look_up(&client, &state, "/lookup", "title", "pride").await;
    let page = client.get(&job).await;
    page.assert_contains("Which one is it?");
    page.assert_contains(&format!("href=\"{job}?match=0\""));
    page.assert_contains(&format!("href=\"{job}?match=1\""));

    // Here both sources describe the same book, so both are used.
    let page = client.get(&format!("{job}?match=1")).await;
    page.assert_contains("Library of Congress, Open Library");

    // A different book is left out. Its number still counts.
    {
        let mut conn = state.db.get().await.unwrap();
        diesel::sql_query(
            "UPDATE jobs SET result = jsonb_set(result, '{candidates,0,record,identifiers}', '[]')",
        )
        .execute(&mut conn)
        .await
        .unwrap();
    }
    let page = client.get(&format!("{job}?match=1")).await;
    assert!(!page.body.contains("Library of Congress, "));
    page.assert_contains("name=\"title\" value=\"1\" checked");
    let page = client
        .post(&format!("{job}/apply"), &[("title", "1")])
        .await;
    let page = client.get(page.location()).await;
    page.assert_contains("Pride and Prejudice</h1>");
}

#[tokio::test(flavor = "multi_thread")]
async fn values_are_picked_from_several_sources() {
    let stub = Catalogues::default();
    let state = with_catalogues(&stub).await;
    let client = sign_in(&state, "ada", true).await;
    let job = look_up(&client, &state, "/lookup", "isbn", "0-14-143951-3").await;
    let page = client.get(&job).await;
    page.assert_contains("Library of Congress");
    page.assert_contains("Pride and prejudice");
    page.assert_contains("Pride and Prejudice");
    // Both have the same value here.
    page.assert_contains("Library of Congress, Open Library");

    let picks = [
        ("title", "1"),
        ("contributors", "0"),
        ("identifiers", "0"),
        ("lcc", "none"),
    ];
    let page = client.post(&format!("{job}/apply"), &picks).await;
    let work = page.location().to_owned();
    let page = client.get(&work).await;
    page.assert_contains("Pride and Prejudice</h1>");
    page.assert_contains("Jones, Vivien, 1952-");
    assert!(!page.body.contains("PR4034"));
    let instance = last_instance(&page);
    let page = client.get(&format!("/instances/{instance}/edit")).await;
    page.assert_contains("From: Open Library");
    page.assert_contains("From: Library of Congress");

    let page = client.post(&format!("{job}/apply"), &picks).await;
    assert_eq!(page.status, StatusCode::CONFLICT);
    for picks in [&[("title", "9")][..], &[("title", "x")], &[]] {
        let page = client.post(&format!("{job}/apply"), picks).await;
        assert_eq!(page.status, StatusCode::UNPROCESSABLE_ENTITY, "{picks:?}");
    }

    // The same question isn't asked twice.
    let count = stub.requests.lock().unwrap().len();
    assert_eq!(count, 2);
    look_up(&client, &state, "/lookup", "isbn", "9780141439518").await;
    assert_eq!(stub.requests.lock().unwrap().len(), count);
}

#[tokio::test(flavor = "multi_thread")]
async fn lookups_keep_manual_edits_unless_told_otherwise() {
    let state = with_catalogues(&Catalogues::default()).await;
    let client = sign_in(&state, "ada", true).await;
    let form = book("My own title", &[("identifiers", "isbn 9780141439518")]);
    let (work, instance) = add(&client, &form).await;
    let path = format!("/lookup?instance={instance}");
    client
        .get(&path)
        .await
        .assert_contains("value=\"9780141439518\"");
    let job = look_up(&client, &state, &path, "isbn", "9780141439518").await;

    // What the form selects by itself.
    let page = client.get(&job).await;
    let mut picks: HashMap<&str, &str> = HashMap::new();
    for input in page.body.split("<input type=\"radio\" ").skip(1) {
        let tag = input.split('>').next().unwrap();
        if tag.ends_with("checked") {
            let mut parts = tag.split('"');
            picks.insert(parts.nth(1).unwrap(), parts.nth(1).unwrap());
        }
    }
    assert_eq!(picks["title"], "current");
    assert_eq!(picks["publisher"], "0");
    let picks: Vec<_> = picks.into_iter().collect();
    let page = client.post(&format!("{job}/apply"), &picks).await;
    assert_eq!(page.location(), format!("/works/{work}"));
    let page = client.get(page.location()).await;
    page.assert_contains("My own title</h1>");
    page.assert_contains("Penguin Books, 2003");
}

#[tokio::test(flavor = "multi_thread")]
async fn one_source_can_be_down() {
    let stub = Catalogues {
        loc_is_down: true,
        ..Catalogues::default()
    };
    let state = with_catalogues(&stub).await;
    let client = sign_in(&state, "ada", true).await;
    let job = look_up(&client, &state, "/lookup", "title", "moby \"dick\"").await;
    let page = client.get(&job).await;
    page.assert_contains("Library of Congress couldn’t be reached");
    page.assert_contains("Pride and Prejudice");
    let requests = stub.requests.lock().unwrap().clone();
    assert!(requests[0].contains("query=dc.title%3D%22moby+%5C%22dick%5C%22%22"));
    assert!(requests[1].starts_with("/search.json?title=moby+%22dick%22"));
    assert!(requests[2].contains("bibkeys=OLID%3AOL58723483M%2COLID%3AOL28062155M"));
    // Failures aren't remembered.
    look_up(&client, &state, "/lookup", "title", "moby \"dick\"").await;
    assert_eq!(stub.requests.lock().unwrap().len(), 4);
}

#[tokio::test(flavor = "multi_thread")]
async fn requests_to_a_source_are_spaced_out() {
    let state = with_catalogues(&Catalogues::default()).await;
    let client = sign_in(&state, "ada", true).await;
    // Several requests each, at least 100 ms apart.
    let start = std::time::Instant::now();
    look_up(&client, &state, "/lookup", "title", "a").await;
    look_up(&client, &state, "/lookup", "title", "b").await;
    assert!(start.elapsed() >= Duration::from_millis(300));
}

#[tokio::test(flavor = "multi_thread")]
async fn lookups_need_something_to_look_for() {
    let state = test_state(test_config()).await;
    let client = sign_in(&state, "ada", true).await;
    let page = client
        .post("/lookup", &[("by", "isbn"), ("value", "123")])
        .await;
    page.assert_contains("“123” is not a valid ISBN.");
    assert!(!jobs::run_next(&state).await.unwrap());
}

#[tokio::test(flavor = "multi_thread")]
async fn interrupted_jobs_are_retried_a_few_times() {
    let state = test_state(test_config()).await;
    let client = sign_in(&state, "ada", true).await;
    let id = {
        let mut conn = state.db.get().await.unwrap();
        let xml = LOC.to_owned();
        jobs::add(&mut conn, &jobs::Job::Import { xml })
            .await
            .unwrap()
    };
    let interrupted = async |attempts: i32| {
        let mut conn = state.db.get().await.unwrap();
        diesel::update(jobs_table::table.filter(jobs_table::uuid.eq(id)))
            .set((
                jobs_table::state.eq("running"),
                jobs_table::attempts.eq(attempts),
                jobs_table::run_at.eq(diesel::dsl::now),
            ))
            .execute(&mut conn)
            .await
            .unwrap();
    };
    interrupted(3).await;
    assert!(jobs::run_next(&state).await.unwrap());
    let page = client.get(&format!("/jobs/{id}")).await;
    page.assert_contains("the job was interrupted 3 times");
    interrupted(2).await;
    assert!(jobs::run_next(&state).await.unwrap());
    let page = client.get(&format!("/jobs/{id}")).await;
    page.assert_contains("Added 1");
    assert!(!jobs::run_next(&state).await.unwrap());
}

#[tokio::test(flavor = "multi_thread")]
async fn pages_run_no_scripts() {
    let state = test_state(test_config()).await;
    let client = sign_in(&state, "ada", true).await;
    let (work, _) = add(&client, &book("<script>alert(1)</script>", &[])).await;
    for path in ["/", "/nope", &format!("/works/{work}")] {
        let page = client.get(path).await;
        let policy = page.headers["content-security-policy"].to_str().unwrap();
        assert!(policy.starts_with("default-src 'none'; style-src 'self'; form-action 'self'"));
        assert!(policy.contains("img-src 'self'"));
        page.assert_contains("<link rel=\"icon\" href=\"/icon.svg\"");
        assert!(!page.body.contains("<script"), "{path}");
        assert_eq!(page.headers[header::CACHE_CONTROL], "no-store");
        assert!(page.headers.contains_key("x-request-id"));
    }
    let page = client.get("/icon.svg").await;
    assert_eq!(page.headers[header::CONTENT_TYPE], "image/svg+xml");
    page.assert_contains("<svg");
    let page = client.get("/style.css").await;
    assert_eq!(
        page.headers[header::CONTENT_TYPE],
        "text/css; charset=utf-8"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn links_have_no_database_ids() {
    let state = test_state(test_config()).await;
    let client = sign_in(&state, "ada", true).await;
    let form = book(
        "Emma",
        &[
            ("contributors", "Austen, Jane | aut"),
            ("subjects", "England | lcsh"),
        ],
    );
    let (work, instance) = add(&client, &form).await;
    let copy = [
        ("barcode", "42"),
        ("call_number", ""),
        ("location", ""),
        ("status", "available"),
    ];
    let items = format!("/instances/{instance}/items");
    client.post(&items, &copy).await;
    let hold = format!("/instances/{instance}/hold");
    client.post(&hold, &[]).await;

    let mut waiting = vec!["/".to_owned(), "/account".to_owned(), "/desk".to_owned()];
    let mut seen = std::collections::HashSet::new();
    while let Some(path) = waiting.pop() {
        if !seen.insert(path.clone()) {
            continue;
        }
        let numbers = path
            .split(['/', '='])
            .filter(|part| part.parse::<i64>().is_ok());
        assert_eq!(numbers.count(), 0, "{path}");
        let page = client.get(&path).await;
        // The rest are only for forms.
        assert!(
            page.status == StatusCode::OK || page.status == StatusCode::METHOD_NOT_ALLOWED,
            "{path} {}",
            page.status
        );
        for attribute in ["href=\"/", "action=\"/"] {
            for rest in page.body.split(attribute).skip(1) {
                waiting.push(format!("/{}", rest.split('"').next().unwrap()));
            }
        }
    }
    for kind in ["agents", "subjects", "items", "holds"] {
        let start = format!("/{kind}/");
        assert!(seen.iter().any(|path| path.starts_with(&start)), "{kind}");
    }

    client
        .get(&format!("/works/{work}"))
        .await
        .assert_contains("Emma");
    for path in ["/works/1", "/works/x", &format!("/works/{instance}")] {
        assert_eq!(client.get(path).await.status, StatusCode::NOT_FOUND);
    }
}

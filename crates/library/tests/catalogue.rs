//! Tests of finding, editing, importing and looking up records.

#![cfg(test)]

mod common;

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use app::{
    AppState, jobs,
    schema::{contributions, covers as covers_table, jobs as jobs_table, source_records},
    sources::{Library, OpenLibrary, Wikidata},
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

use common::{
    Client, ORIGIN, Page, covers, last_id, last_instance, picture, sign_in, test_config, test_state,
};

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
            ("languages", "spa"),
            ("publisher", "Sudamericana"),
            ("published", "1967"),
            ("carriers", "nc"),
            ("identifiers", "isbn 0-14-143951-3"),
        ],
    );
    let (work, instance) = add(&client, &form).await;
    let page = client.get(&format!("/works/{work}")).await;
    page.assert_contains("<h1 lang=\"es\">Cien años de soledad</h1>");
    page.assert_contains("Gregory Rabassa</a> (translator)");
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
    page.assert_contains(">Spanish</a>");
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
            &[("publisher", "Penguin"), ("carriers.cr", "on")],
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

    // Deleting the work deletes every edition that is left.
    let form = [("publisher", "Virago")];
    client
        .post(&format!("/instances/new?work={work}"), &form)
        .await;
    let (other, _) = add(&client, &book("Persuasion", &[])).await;
    let path = format!("/works/{work}/delete");
    let page = client.get(&format!("/works/{work}")).await;
    page.assert_contains(&format!("action=\"{path}\""));
    let member = sign_in(&state, "bob", false).await;
    let page = member.get(&format!("/works/{work}")).await;
    assert!(!page.body.contains("/delete"));
    assert_eq!(client.post(&path, &[]).await.location(), "/");
    let page = client.get(&format!("/works/{work}")).await;
    assert_eq!(page.status, StatusCode::NOT_FOUND);
    let page = client.post(&path, &[]).await;
    assert_eq!(page.status, StatusCode::NOT_FOUND);
    let page = client.get("/").await;
    page.assert_contains(&other.to_string());
    assert!(!page.body.contains("Emma"));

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

/// Stands in for all metadata sources, and remembers what it was asked.
#[derive(Clone, Default)]
struct Catalogues {
    requests: Arc<Mutex<Vec<String>>>,
    loc_is_down: bool,
    wikidata_is_busy: bool,
}

async fn answer(
    State(stub): State<Catalogues>,
    OriginalUri(uri): OriginalUri,
) -> (StatusCode, String) {
    stub.requests.lock().unwrap().push(uri.to_string());
    let body = match uri.path() {
        "/sru" if stub.loc_is_down => return (StatusCode::BAD_GATEWAY, String::new()),
        "/sru" => LOC,
        "/api/books" => {
            let books = include_str!("data/openlibrary-books.json");
            // The real edition has no cover.
            let mut books: serde_json::Value = serde_json::from_str(books).unwrap();
            for book in books.as_object_mut().unwrap().values_mut() {
                let large = "https://covers.openlibrary.org/b/id/12-L.jpg";
                book["cover"] = serde_json::json!({ "large": large });
            }
            return (StatusCode::OK, books.to_string());
        }
        "/search.json" => include_str!("data/openlibrary-search.json"),
        "/w/api.php" if stub.wikidata_is_busy => r#"{"error": {"code": "ratelimited"}}"#,
        "/w/api.php" if uri.query().unwrap().contains("list=search") => {
            r#"{"query": {"search": [{"ns": 0, "title": "Q63565749"}]}}"#
        }
        "/w/api.php" => return (StatusCode::OK, wikidata_items(&uri)),
        _ => return (StatusCode::NOT_FOUND, String::new()),
    };
    (StatusCode::OK, body.to_owned())
}

/// Only answers with what was asked for, like the real one.
fn wikidata_items(uri: &axum::http::Uri) -> String {
    let parameters: HashMap<String, String> =
        url::form_urlencoded::parse(uri.query().unwrap().as_bytes())
            .into_owned()
            .collect();
    let all: serde_json::Value =
        serde_json::from_str(include_str!("data/wikidata-entities.json")).unwrap();
    let mut items = serde_json::Map::new();
    for id in parameters["ids"].split('|') {
        let mut item = serde_json::json!({ "id": id });
        for part in parameters["props"].split('|') {
            item[part] = all["entities"][id][part].clone();
        }
        items.insert(id.to_owned(), item);
    }
    serde_json::json!({ "entities": items }).to_string()
}

async fn with_catalogues(stub: &Catalogues) -> AppState {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let app = Router::new()
        // Open Library redirects too.
        .route(
            "/b/id/12-L.jpg",
            get(async || axum::response::Redirect::to("/picture")),
        )
        .route("/picture", get(async || picture(80, 120)))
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
            covers: url.parse().unwrap(),
            interval,
        }),
        Box::new(Wikidata {
            url: format!("{url}/w/api.php").parse().unwrap(),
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

    // Here all sources describe the same book, so all are used.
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
    // They have the same value here.
    page.assert_contains("Library of Congress, Open Library");
    page.assert_contains("Penguin Classics");

    let picks = [
        ("title", "1"),
        ("contributors", "0"),
        ("identifiers", "0"),
        ("subjects", "2"),
        ("classifications", "none"),
    ];
    let page = client.post(&format!("{job}/apply"), &picks).await;
    let work = page.location().to_owned();
    let page = client.get(&work).await;
    page.assert_contains("Pride and Prejudice</h1>");
    page.assert_contains(">Vivien Jones</a> (contributor)");
    assert!(!page.body.contains("1952-"));
    assert!(!page.body.contains("PR4034"));
    let instance = last_instance(&page);
    let page = client.get(&format!("/instances/{instance}/edit")).await;
    page.assert_contains("From: Open Library");
    page.assert_contains("From: Library of Congress");
    page.assert_contains("From: Wikidata");
    page.assert_contains(
        "novel of manners | wikidata | http://www.wikidata.org/entity/Q538812 | genre",
    );

    let page = client.post(&format!("{job}/apply"), &picks).await;
    assert_eq!(page.status, StatusCode::CONFLICT);
    for picks in [&[("title", "9")][..], &[("title", "x")], &[]] {
        let page = client.post(&format!("{job}/apply"), picks).await;
        assert_eq!(page.status, StatusCode::UNPROCESSABLE_ENTITY, "{picks:?}");
    }

    // The same question isn't asked twice.
    let count = stub.requests.lock().unwrap().len();
    // One each, and for Wikidata the search, the edition, its work, names and details.
    assert_eq!(count, 7);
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
    // Two others found something, so this is after choosing one.
    let page = client.get(&format!("{job}?match=0")).await;
    page.assert_contains("Library of Congress couldn’t be reached");
    page.assert_contains("Pride and Prejudice");
    let requests = stub.requests.lock().unwrap().clone();
    assert!(requests[0].contains("query=dc.title%3D%22moby+%5C%22dick%5C%22%22"));
    assert!(requests[1].starts_with("/search.json?title=moby+%22dick%22"));
    assert!(requests[2].contains("bibkeys=OLID%3AOL58723483M%2COLID%3AOL28062155M"));
    // Failures aren't remembered.
    look_up(&client, &state, "/lookup", "title", "moby \"dick\"").await;
    assert_eq!(stub.requests.lock().unwrap().len(), requests.len() + 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn errors_in_an_answer_are_noticed() {
    let stub = Catalogues {
        wikidata_is_busy: true,
        ..Catalogues::default()
    };
    let state = with_catalogues(&stub).await;
    let client = sign_in(&state, "ada", true).await;
    let job = look_up(&client, &state, "/lookup", "isbn", "9780141439518").await;
    let page = client.get(&job).await;
    page.assert_contains("Wikidata couldn’t be reached");
    page.assert_contains("ratelimited");
    page.assert_contains("Pride and Prejudice");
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
        diesel::update(jobs_table::table.filter(jobs_table::id.eq(id)))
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
        assert!(policy.contains("font-src 'self'"));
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
    // Only the fonts that the style sheet names.
    let fonts: Vec<&str> = page.body.split("url(\"").skip(1).collect();
    assert_eq!(fonts.len(), 2);
    for font in fonts {
        let font = client.get(font.split('"').next().unwrap()).await;
        assert_eq!(font.headers[header::CONTENT_TYPE], "font/woff2");
        assert!(font.body.starts_with("wOF2"));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn dates_tell_people_with_the_same_name_apart() {
    let state = test_state(test_config()).await;
    let client = sign_in(&state, "ada", true).await;
    let older = [("contributors", "Smith, John | aut |  |  | 1900-1980")];
    let (first, instance) = add(&client, &book("First", &older)).await;
    let page = client.get(&format!("/works/{first}")).await;
    page.assert_contains(">John Smith</a>");
    let older = agent(&page.body);
    let page = client.get(&format!("/agents/{older}")).await;
    page.assert_contains("John Smith, 1900-1980</h1>");
    let page = client.get(&format!("/instances/{instance}/edit")).await;
    page.assert_contains("Smith, John | aut |  |  | 1900-1980");

    let younger = [("contributors", "Smith, John | aut |  |  | 1971-")];
    let (second, _) = add(&client, &book("Second", &younger)).await;
    let page = client.get(&format!("/works/{second}")).await;
    page.assert_contains(">John Smith, 1971-</a>");
    assert_ne!(agent(&page.body), older);
    let page = client.get(&format!("/works/{first}")).await;
    page.assert_contains(">John Smith, 1900-1980</a>");

    // Dates in the name are the same person.
    let typed = [("contributors", "Smith, John, 1900-1980")];
    let (third, _) = add(&client, &book("Third", &typed)).await;
    let page = client.get(&format!("/works/{third}")).await;
    assert_eq!(agent(&page.body), older);
}

/// The UUID of the first person on a page.
fn agent(page: &str) -> String {
    let (_, rest) = page.split_once("href=\"/agents/").unwrap();
    rest.split('"').next().unwrap().to_owned()
}

#[tokio::test(flavor = "multi_thread")]
async fn names_are_shown_in_reading_order() {
    use diesel::{dsl::sql, select, sql_types::Text};

    let state = test_state(test_config()).await;
    let mut conn = state.db.get().await.unwrap();
    for (name, dates, shown) in [
        ("Austen, Jane", "", "Jane Austen"),
        ("Möller, Tomas, 1971-", "1971-", "Tomas Möller"),
        ("Beethoven, Ludwig van", "", "Ludwig van Beethoven"),
        ("Ellington, Duke", "", "Duke Ellington"),
        ("Ōe, Émile", "", "Émile Ōe"),
        (
            "King, Martin Luther, Jr., 1929-1968",
            "1929-1968",
            "Martin Luther King Jr.",
        ),
        (
            "Lewis, C. S., (Clive Staples), 1898-1963",
            "1898-1963",
            "C. S. Lewis",
        ),
        ("Jane Austen", "", "Jane Austen"),
        ("Plato", "", "Plato"),
        ("John Paul II, Pope", "", "John Paul II, Pope"),
        ("Leonardo, da Vinci", "", "Leonardo, da Vinci"),
        ("Charles, Prince of Wales", "", "Charles, Prince of Wales"),
        (
            "Byron, George Gordon, Baron",
            "",
            "Byron, George Gordon, Baron",
        ),
    ] {
        let found: String = select(
            sql::<Text>("agent_display_name('person', ")
                .bind::<Text, _>(name)
                .sql(", ")
                .bind::<Text, _>(dates)
                .sql(", '')"),
        )
        .get_result(&mut conn)
        .await
        .unwrap();
        assert_eq!(found, shown);
    }
    let found: String = select(sql::<Text>(
        "agent_display_name('organization', 'Penguin, Inc', '', '')",
    ))
    .get_result(&mut conn)
    .await
    .unwrap();
    assert_eq!(found, "Penguin, Inc");
}

#[tokio::test(flavor = "multi_thread")]
async fn librarians_choose_the_name_to_show() {
    let state = test_state(test_config()).await;
    let client = sign_in(&state, "ada", true).await;
    let (work, _) = add(
        &client,
        &book("Graphics", &[("contributors", "Möller, Tomas")]),
    )
    .await;
    let id = agent(&client.get(&format!("/works/{work}")).await.body);
    let member = sign_in(&state, "bob", false).await;
    let page = member.get(&format!("/agents/{id}")).await;
    assert!(!page.body.contains("/edit"));
    let page = client.get(&format!("/agents/{id}")).await;
    page.assert_contains(&format!("/agents/{id}/edit"));

    let form = [("name", " Tomas  Akenine-Möller ")];
    let page = client.post(&format!("/agents/{id}/edit"), &form).await;
    assert_eq!(page.location(), format!("/agents/{id}"));
    let page = client.get("/?q=%22tomas+akenine-moller%22").await;
    page.assert_contains("<p>Tomas Akenine-Möller</p>");
    client
        .post(&format!("/agents/{id}/edit"), &[("name", "")])
        .await;
    client
        .get("/?q=akenine")
        .await
        .assert_contains("Nothing matches");
    let page = client.get("/?q=%22tomas+moller%22").await;
    page.assert_contains("<p>Tomas Möller</p>");
}

#[tokio::test(flavor = "multi_thread")]
async fn duplicates_are_merged_and_stay_merged() {
    let state = test_state(test_config()).await;
    let client = sign_in(&state, "ada", true).await;
    let uri = "http://id.loc.gov/authorities/names/n79032879";
    let full = format!("Austen, Jane | aut | {uri} | | 1775-1817");
    // One work has both, in the same role.
    let both = format!("Jane Austen\n{full}");
    let (emma, _) = add(&client, &book("Emma", &[("contributors", &both)])).await;
    let (persuasion, _) = add(
        &client,
        &book("Persuasion", &[("contributors", "Jane Austen")]),
    )
    .await;
    add(
        &client,
        &book(
            "Other",
            &[("contributors", "Austen, Jane |  |  |  | 1950-")],
        ),
    )
    .await;
    let duplicate = agent(&client.get(&format!("/works/{persuasion}")).await.body);
    let page = client.get(&format!("/works/{emma}")).await;
    let (_, rest) = page.body.split_once(&duplicate).unwrap();
    let id = agent(rest);

    let edit = format!("/agents/{id}/edit");
    let page = client.get(&edit).await;
    page.assert_contains(">Jane Austen</a>, 2 works");
    // Someone with other dates isn't the same.
    assert!(!page.body.contains("1950-"));
    let (_, rest) = client
        .get("/?q=other")
        .await
        .body
        .split_once("/works/")
        .map(|(a, b)| (a.to_owned(), b.to_owned()))
        .unwrap();
    let other = agent(
        &client
            .get(&format!("/works/{}", rest.split('"').next().unwrap()))
            .await
            .body,
    );
    let merge = format!("/agents/{id}/merge");
    for wrong in [&other, &id] {
        let page = client.post(&merge, &[("other", wrong)]).await;
        assert_eq!(page.status, StatusCode::CONFLICT);
    }

    let page = client.post(&merge, &[("other", &duplicate)]).await;
    assert_eq!(page.location(), edit);
    let page = client.get(&edit).await;
    assert!(!page.body.contains("Possible duplicates"));
    page.assert_contains("Merged names");
    let page = client.get(&format!("/agents/{duplicate}")).await;
    assert_eq!(page.location(), format!("/agents/{id}"));
    let page = client.get(&format!("/agents/{id}")).await;
    page.assert_contains("<p>2 works</p>");
    let page = client.get(&format!("/works/{emma}")).await;
    assert_eq!(page.body.matches("href=\"/agents/").count(), 1);

    // The name still leads to the same person, until it is separated.
    let (sanditon, _) = add(
        &client,
        &book("Sanditon", &[("contributors", "Jane Austen")]),
    )
    .await;
    assert_eq!(
        agent(&client.get(&format!("/works/{sanditon}")).await.body),
        id
    );
    let separate = format!("/agents/{id}/separate");
    let page = client.post(&separate, &[("other", &duplicate)]).await;
    assert_eq!(page.location(), edit);
    let page = client.post(&separate, &[("other", &duplicate)]).await;
    assert_eq!(page.status, StatusCode::NOT_FOUND);
    let (watsons, _) = add(
        &client,
        &book("Watsons", &[("contributors", "Jane Austen")]),
    )
    .await;
    assert_eq!(
        agent(&client.get(&format!("/works/{watsons}")).await.body),
        duplicate
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn authority_records_decide_who_is_the_same() {
    let state = test_state(test_config()).await;
    let client = sign_in(&state, "ada", true).await;
    let mut ids = Vec::new();
    for (title, person) in [
        ("One", "Clemens, Samuel | aut | http://id.loc.gov/a/1"),
        ("Two", "Twain, Mark | aut | https://id.loc.gov/a/1"),
        ("Three", "Mark Twain | aut | http://id.loc.gov/a/2"),
        ("Four", "Twain, Mark, (Author) | aut | http://viaf.org/3"),
    ] {
        let (work, _) = add(&client, &book(title, &[("contributors", person)])).await;
        ids.push(agent(&client.get(&format!("/works/{work}")).await.body));
    }
    let page = client.get(&format!("/agents/{}/edit", ids[1])).await;
    for (i, listed) in [(0, true), (2, false), (3, true)] {
        let link = format!("href=\"/agents/{}\"", ids[i]);
        assert_eq!(page.body.contains(&link), listed, "{i}");
    }
    // Searches still find the other name.
    let merge = format!("/agents/{}/merge", ids[1]);
    client.post(&merge, &[("other", &ids[0])]).await;
    client.get("/?q=clemens").await.assert_contains(">One</a>");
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
            ("series", "Novels | 1"),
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
    for kind in ["agents", "subjects", "series", "items", "holds"] {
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

#[tokio::test(flavor = "multi_thread")]
async fn covers_come_from_lookups() {
    let state = with_catalogues(&Catalogues::default()).await;
    let client = sign_in(&state, "ada", true).await;
    let job = look_up(&client, &state, "/lookup", "isbn", "9780141439518").await;
    client
        .get(&job)
        .await
        .assert_contains("name=\"cover\" value=\"1\" checked");
    let apply = format!("{job}/apply");
    for wrong in ["9", "x"] {
        let page = client
            .post(&apply, &[("title", "1"), ("cover", wrong)])
            .await;
        assert_eq!(page.status, StatusCode::UNPROCESSABLE_ENTITY);
    }
    let picks = [("title", "1"), ("identifiers", "1"), ("cover", "1")];
    let page = client.post(&apply, &picks).await;
    let work = page.location().to_owned();
    assert!(covers(&client.get(&work).await).is_empty());
    assert!(jobs::run_next(&state).await.unwrap());
    let page = client.get(&work).await;
    let cover = covers(&page).pop().unwrap();

    // Another lookup keeps it, unless told otherwise.
    let path = format!("/lookup?instance={}", last_instance(&page));
    let job = look_up(&client, &state, &path, "isbn", "9780141439518").await;
    let page = client.get(&job).await;
    page.assert_contains("name=\"cover\" value=\"current\" checked");
    page.assert_contains(&format!("href=\"{cover}\""));
    client.post(&format!("{job}/apply"), &[]).await;
    assert!(!jobs::run_next(&state).await.unwrap());
    assert_eq!(covers(&client.get(&work).await), [cover]);
    client
        .post(&format!("{job}/apply"), &[("cover", "none")])
        .await;
    assert!(covers(&client.get(&work).await).is_empty());
}

async fn upload_cover(client: &Client, instance: Uuid, file: &[u8]) -> Page {
    let request = Request::post(format!("/instances/{instance}/cover"))
        .header(header::ORIGIN, ORIGIN)
        .header(header::CONTENT_TYPE, "multipart/form-data; boundary=x");
    let mut body =
        b"--x\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a\"\r\n\r\n".to_vec();
    body.extend_from_slice(file);
    body.extend_from_slice(b"\r\n--x--\r\n");
    client.send(request, body).await
}

#[tokio::test(flavor = "multi_thread")]
async fn librarians_upload_and_remove_covers() {
    let state = test_state(test_config()).await;
    let client = sign_in(&state, "ada", true).await;
    let member = sign_in(&state, "bob", false).await;
    let (work, first) = add(&client, &book("Emma", &[])).await;
    client
        .post(&format!("/instances/new?work={work}"), &[])
        .await;
    let work = format!("/works/{work}");
    let second = last_instance(&client.get(&work).await);
    assert_ne!(first, second);

    let page = upload_cover(&client, second, b"%PDF").await;
    assert_eq!(page.status, StatusCode::UNPROCESSABLE_ENTITY);
    let page = upload_cover(&member, second, &picture(4, 6)).await;
    assert_eq!(page.status, StatusCode::FORBIDDEN);
    // Until there is one, a cover is made up from the title.
    for path in ["/", &work] {
        let page = member.get(path).await;
        page.assert_contains("<span>Emma</span>");
        assert!(covers(&page).is_empty());
    }
    let page = upload_cover(&client, second, &picture(4, 6)).await;
    assert_eq!(page.location(), work);
    assert!(!member.get("/").await.body.contains("<span>Emma</span>"));

    // Lists show the first cover that any edition has.
    let old = covers(&member.get("/").await);
    assert_eq!(old.len(), 1);
    assert_eq!(covers(&member.get(&work).await), old);
    let page = member.get(&old[0]).await;
    assert_eq!(page.headers[header::CONTENT_TYPE], "image/jpeg");
    assert_eq!(
        page.headers[header::CACHE_CONTROL],
        "private, max-age=31536000, immutable"
    );
    assert!(page.body.contains("JFIF"));

    // Loans and holds show the cover of their own edition.
    let copy = [
        ("barcode", "42"),
        ("call_number", ""),
        ("location", ""),
        ("status", "available"),
    ];
    client
        .post(&format!("/instances/{second}/items"), &copy)
        .await;
    client.post(&format!("/instances/{second}/hold"), &[]).await;
    assert_eq!(covers(&client.get("/account").await), old);
    let borrower = client.id.to_string();
    let loan = [("member", borrower.as_str()), ("barcode", "42")];
    client.post("/desk/lend", &loan).await;
    let page = client.get("/account").await;
    page.assert_contains("Due ");
    assert_eq!(covers(&page), old);

    // The largest that is allowed. The rest of the form doesn't count.
    let mut large = picture(4, 6);
    large.resize(app::covers::MAX_FILE, 0);
    let page = upload_cover(&client, first, &large).await;
    assert_eq!(page.location(), work);
    large.resize(app::covers::MAX_FILE + 5000, 0);
    let page = upload_cover(&client, first, &large).await;
    assert_eq!(page.status, StatusCode::PAYLOAD_TOO_LARGE);
    let both = covers(&client.get(&work).await);
    assert_eq!(both.len(), 2);
    assert_eq!(covers(&client.get("/").await), both[..1]);

    let path = format!("/instances/{second}/cover");
    assert_eq!(covers(&client.get(&path).await), old);
    let page = client.post(&format!("{path}/delete"), &[]).await;
    assert_eq!(page.location(), work);
    assert_eq!(covers(&client.get(&work).await), both[..1]);
    assert_eq!(member.get(&old[0]).await.status, StatusCode::NOT_FOUND);

    // Pictures that nothing uses are deleted, after a while.
    let count = async |age: i32| {
        let mut conn = state.db.get().await.unwrap();
        diesel::sql_query(format!(
            "UPDATE covers SET created_at = now() - make_interval(hours => {age})"
        ))
        .execute(&mut conn)
        .await
        .unwrap();
        drop(conn);
        jobs::clean_up(&state).await.unwrap();
        let mut conn = state.db.get().await.unwrap();
        covers_table::table
            .count()
            .get_result::<i64>(&mut conn)
            .await
            .unwrap()
    };
    assert_eq!(count(23).await, 2);
    assert_eq!(count(25).await, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn every_field_is_saved_and_shown() {
    let state = test_state(test_config()).await;
    let client = sign_in(&state, "ada", true).await;
    let form = [
        ("title", "Faust"),
        ("subtitle", "a tragedy"),
        ("part_number", "Part 1"),
        ("part_name", "Gretchen"),
        ("variant_titles", "Doctor Faust\nFaustus"),
        ("hub", "Faust, ein Fragment"),
        (
            "contributors",
            "Kyd, Thomas | edt\nGoethe, Johann | aut\nSmith Family | ctb |  | family",
        ),
        ("languages", "eng ger"),
        ("contents.txt", "on"),
        ("contents.sti", "on"),
        ("summary", "A bargain."),
        (
            "subjects",
            "Devil | lcsh\nDrama | lcgft |  | genre\nGermany | lcsh |  | place",
        ),
        (
            "classifications",
            "lcc | PT2026 | .F2\nddc | 832.6\nudc | 821",
        ),
        ("relations", "derivativeOf | Urfaust"),
        ("edition_title", "The Faust"),
        ("edition_subtitle", "retold"),
        ("edition_contributors", "Binder, Bo | bnd"),
        ("responsibility", "by Goethe"),
        ("edition", "2nd ed."),
        ("publisher", "Cotta"),
        ("place", "Tübingen"),
        ("published", "1808"),
        ("copyright", "1807"),
        (
            "provisions",
            "distribution | Berlin | Distributor | 1809\npublication |  | Second",
        ),
        ("extent", "309 pages"),
        ("carriers.nc", "on"),
        ("carriers.cd", "on"),
        ("series", "Classics | 7\nDramas"),
        (
            "identifiers",
            "isbn 9780141439518 | paperback\nisbn 1 | e-book | invalid",
        ),
    ];
    let (work, instance) = add(&client, &form).await;
    let page = client.get(&format!("/works/{work}")).await;
    for text in [
        "Faust. Part 1, Gretchen<span class=\"subtitle\">: a tragedy</span>",
        "<dd>Faust, ein Fragment</dd>",
        "<dd>Doctor Faust; Faustus</dd>",
        ">English</a>, <a",
        ">German</a>",
        "<dd>text, still image</dd>",
        "<dt>Library of Congress class</dt><dd>PT2026 .F2</dd>",
        "<dt>Dewey class</dt><dd>832.6</dd>",
        "<dt>UDC</dt><dd>821</dd>",
        "<dt>Based on</dt><dd>Urfaust</dd>",
        "<dt>Title</dt><dd>The Faust: retold</dd>",
        ">Bo Binder</a> (bnd)",
        "Cotta, 1808",
        "<dt>Copyright</dt><dd>1807</dd>",
        "<dt>Distributed</dt><dd>Berlin, Distributor, 1809</dd>",
        "<dt>Published</dt><dd>Second</dd>",
        "<dd>volume, computer disc</dd>",
        ">Classics</a>, 7</dd>",
        ">Dramas</a></dd>",
        "9780141439518 (paperback)",
        "1 (e-book) (invalid)",
    ] {
        page.assert_contains(text);
    }
    let genres = page.body.split_once("<dt>Genres</dt>").unwrap().1;
    let genres = genres.split("</dd>").next().unwrap();
    assert!(genres.contains(">Drama</a>") && !genres.contains("Devil"));

    // The form has what was saved, and saving it again changes nothing.
    let edit = format!("/instances/{instance}/edit");
    let before = client.get(&edit).await.body;
    for (key, value) in &form {
        if key.contains('.') {
            assert!(before.contains(&format!("name=\"{key}\" checked")), "{key}");
        } else {
            assert!(before.contains(value), "{key}");
        }
    }
    assert!(before.contains("name=\"carriers.cr\" >"));
    client.post(&edit, &form).await;
    assert_eq!(client.get(&edit).await.body, before);

    for query in [
        "faustus", "fragment", "gretchen", "retold", "dramas", "cotta",
    ] {
        let page = client.get(&format!("/?q={query}")).await;
        page.assert_contains(&work.to_string());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn translations_are_listed_together() {
    let state = test_state(test_config()).await;
    let client = sign_in(&state, "ada", true).await;
    let version = |title, language, people| {
        vec![
            ("title", title),
            ("hub", "Cien años de soledad"),
            ("languages", language),
            ("contributors", people),
        ]
    };
    let gabo = "García Márquez, Gabriel";
    let (spanish, _) = add(&client, &version("Cien años de soledad", "spa", gabo)).await;
    let (english, instance) = add(&client, &version("One Hundred Years", "eng", gabo)).await;
    // Another book with the same title
    let (other, _) = add(&client, &version("Hundert Jahre", "ger", "Someone, Else")).await;
    let page = client.get(&format!("/works/{spanish}")).await;
    page.assert_contains("<dt>Other versions</dt>");
    page.assert_contains(&format!(
        "<a href=\"/works/{english}\">One Hundred Years</a> (English)"
    ));
    assert!(!page.body.contains(&other.to_string()));

    // Without the original title, it is on its own.
    let form = book("One Hundred Years", &[("contributors", gabo)]);
    client
        .post(&format!("/instances/{instance}/edit"), &form)
        .await;
    let page = client.get(&format!("/works/{spanish}")).await;
    assert!(!page.body.contains("Other versions"));
}

#[tokio::test(flavor = "multi_thread")]
async fn versions_stay_together_when_people_are_merged() {
    let state = test_state(test_config()).await;
    let client = sign_in(&state, "ada", true).await;
    let add_version = async |title: &str, people: &str| {
        let form = [("title", title), ("hub", "Emma"), ("contributors", people)];
        add(&client, &form).await.0
    };
    let first = add_version("Emma (English)", "Austen, Jane |  |  |  | 1775-1817").await;
    let second = add_version("Emma (French)", "Jane Austen").await;
    // Listed under both, but the one that is merged is the main one.
    let both = "Jane Austen | aut |  |  |  | main\nAusten, Jane |  |  |  | 1775-1817";
    let third = add_version("Emma (German)", both).await;
    let kept = agent(&client.get(&format!("/works/{first}")).await.body);
    let other = agent(&client.get(&format!("/works/{second}")).await.body);
    let page = client
        .post(&format!("/agents/{kept}/merge"), &[("other", &other)])
        .await;
    assert_eq!(page.status, StatusCode::SEE_OTHER);
    let page = client.get(&format!("/works/{first}")).await;
    page.assert_contains(&second.to_string());
    page.assert_contains(&third.to_string());
    let mut conn = state.db.get().await.unwrap();
    let primary: i64 = contributions::table
        .filter(contributions::work_id.eq(third))
        .filter(contributions::is_primary)
        .count()
        .get_result(&mut conn)
        .await
        .unwrap();
    assert_eq!(primary, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn related_works_link_both_ways() {
    let state = test_state(test_config()).await;
    let client = sign_in(&state, "ada", true).await;
    let (first, instance) = add(&client, &book("Northern Lights", &[])).await;
    let relation = format!("precededBy |  | {first}");
    let (second, _) = add(
        &client,
        &book("The Subtle Knife", &[("relations", &relation)]),
    )
    .await;
    let second_path = format!("/works/{second}");
    client.get(&second_path).await.assert_contains(&format!(
        "<dt>Preceded by</dt><dd><a href=\"/works/{first}\">Northern Lights</a>"
    ));
    let first_path = format!("/works/{first}");
    client.get(&first_path).await.assert_contains(&format!(
        "<dt>Followed by</dt><dd><a href=\"/works/{second}\">The Subtle Knife</a>"
    ));

    // Links show the title that the work has now.
    let edit = format!("/instances/{instance}/edit");
    let back = format!("succeededBy |  | {second}");
    client
        .post(&edit, &book("The Golden Compass", &[("relations", &back)]))
        .await;
    client
        .get(&second_path)
        .await
        .assert_contains(">The Golden Compass</a>");
    // Both works name each other, but it is only listed once.
    let page = client.get(&first_path).await;
    assert_eq!(page.body.matches(&second.to_string()).count(), 1);

    let itself = format!("partOf |  | {first}");
    let missing = format!("partOf |  | {instance}");
    for wrong in [&itself, &missing] {
        let page = client
            .post(&edit, &book("Lights", &[("relations", wrong)]))
            .await;
        assert_eq!(page.status, StatusCode::UNPROCESSABLE_ENTITY);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn deleted_works_are_still_named() {
    let state = test_state(test_config()).await;
    let client = sign_in(&state, "ada", true).await;
    let (first, _) = add(&client, &book("Northern Lights", &[])).await;
    let relation = format!("precededBy |  | {first}");
    let (second, _) = add(&client, &book("Knife", &[("relations", &relation)])).await;
    client.post(&format!("/works/{first}/delete"), &[]).await;
    client
        .get(&format!("/works/{second}"))
        .await
        .assert_contains("<dt>Preceded by</dt><dd>Northern Lights</dd>");
}

#[tokio::test(flavor = "multi_thread")]
async fn series_and_people_lead_to_works() {
    let state = test_state(test_config()).await;
    let client = sign_in(&state, "ada", true).await;
    let (emma, _) = add(
        &client,
        &book(
            "Emma",
            &[
                ("series", "Classics | 1"),
                ("contributors", "Austen, Jane, 1775-1817"),
            ],
        ),
    )
    .await;
    let subject = "Austen, Jane, 1775-1817--Influence | lcsh |  | person\nAusten, Jane | lcsh";
    add(
        &client,
        &book(
            "Her life",
            &[("series", "Classics | 2"), ("subjects", subject)],
        ),
    )
    .await;
    let page = client.get(&format!("/works/{emma}")).await;
    let (_, rest) = page.body.split_once("href=\"/series/").unwrap();
    let series = format!("/series/{}", rest.split('"').next().unwrap());
    let list = client.get(&series).await;
    list.assert_contains("Classics</h1>");
    list.assert_contains("<p>2 works</p>");
    let missing = client.get(&format!("/series/{emma}")).await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);

    let id = agent(&page.body);
    let list = client.get(&format!("/agents/{id}")).await;
    list.assert_contains("<p>1 work</p>");
    list.assert_contains(&format!("/agents/{id}/about"));
    let list = client.get(&format!("/agents/{id}/about")).await;
    list.assert_contains("<p>1 work</p>");
    list.assert_contains("Her life");
}

#[tokio::test(flavor = "multi_thread")]
async fn editions_can_have_their_own_title() {
    let state = with_catalogues(&Catalogues::default()).await;
    let client = sign_in(&state, "ada", true).await;
    let (work, _) = add(&client, &book("First Impressions", &[])).await;
    let path = format!("/lookup?work={work}");
    let job = look_up(&client, &state, &path, "isbn", "9780141439518").await;
    let page = client.get(&job).await;
    page.assert_contains("name=\"edition_title\" value=\"0\" checked");
    let picks = [("edition_title", "0"), ("publisher", "0")];
    client.post(&format!("{job}/apply"), &picks).await;
    let page = client.get(&format!("/works/{work}")).await;
    page.assert_contains("First Impressions</h1>");
    page.assert_contains("<dt>Title</dt><dd>Pride and prejudice</dd>");
}

#[tokio::test(flavor = "multi_thread")]
async fn invalid_numbers_do_not_make_duplicates() {
    let state = test_state(test_config()).await;
    let client = sign_in(&state, "ada", true).await;
    let wrong = [("identifiers", "isbn 9780141439518 |  | invalid")];
    add(&client, &book("Another", &wrong)).await;
    let page = import(&client, &state, LOC).await;
    page.assert_contains("Added 1. Skipped 0");
}

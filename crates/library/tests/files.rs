//! Tests of digital files, and of the catalogue for e-reader apps.

#![cfg(test)]

mod common;

use std::{io::Write, sync::Arc};

use app::{AppState, files::Files, jobs, router, schema::digital_files};
use axum::http::{Request, StatusCode, header};
use base64::{Engine, prelude::BASE64_STANDARD};
use diesel::prelude::*;
use diesel_async::RunQueryDsl;
use object_store::{ObjectStoreExt, aws::AmazonS3Builder, memory::InMemory, path::Path};
use serde_json::Value;
use uuid::Uuid;
use zip::write::SimpleFileOptions;

use common::{Client, Page, covers, picture, send, sign_in, test_config, test_state};

fn epub(title: &str, isbn: &str) -> Vec<u8> {
    epub_with(title, isbn, None)
}

fn epub_with(title: &str, isbn: &str, cover: Option<&[u8]>) -> Vec<u8> {
    let mut archive = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default();
    for (name, content) in [
        (
            "META-INF/container.xml",
            r#"<container><rootfiles><rootfile full-path="a/b.opf"/></rootfiles></container>"#
                .to_owned(),
        ),
        ("chapter.html", "words ".repeat(100_000)),
        (
            "a/b.opf",
            format!(
                "<package><metadata><title>{title}</title><creator>Austen, Jane</creator>\
                 <identifier>urn:isbn:{isbn}</identifier><language>en</language>\
                 </metadata><manifest><item href=\"../i%20s/c.png\" \
                 properties=\"cover-image\"/></manifest></package>"
            ),
        ),
    ] {
        archive.start_file(name, options).unwrap();
        archive.write_all(content.as_bytes()).unwrap();
    }
    if let Some(cover) = cover {
        archive.start_file("i s/c.png", options).unwrap();
        archive.write_all(cover).unwrap();
    }
    archive.finish().unwrap().into_inner()
}

/// An app with a bucket in memory. Links are signed for S3, which needs no network.
async fn with_bucket() -> (AppState, Arc<InMemory>) {
    let mut state = test_state(test_config()).await;
    let store = Arc::new(InMemory::new());
    let signer = AmazonS3Builder::new()
        .with_bucket_name("books")
        .with_region("eu-west-1")
        .with_access_key_id("id")
        .with_secret_access_key("key")
        .build()
        .unwrap();
    state.files = Some(Files {
        store: Arc::<InMemory>::clone(&store),
        signer: Arc::new(signer),
        bucket: "books".to_owned(),
        prefix: Path::from("library"),
    });
    (state, store)
}

async fn put(store: &InMemory, key: &str, content: Vec<u8>) {
    // Unlike `Path::from`, this keeps the key as it is, like a real bucket does.
    let path = Path::parse(key).unwrap();
    store.put(&path, content.into()).await.unwrap();
}

async fn scan(client: &Client, state: &AppState) -> Page {
    let page = client.post("/files/scan", &[]).await;
    assert!(jobs::run_next(state).await.unwrap());
    client.get(page.location()).await
}

async fn file_id(state: &AppState, key: &str) -> Uuid {
    let mut conn = state.db.get().await.unwrap();
    digital_files::table
        .filter(digital_files::object_key.eq(key))
        .select(digital_files::id)
        .first(&mut conn)
        .await
        .unwrap()
}

async fn add_book(client: &Client, title: &str, isbn: &str) -> String {
    let identifiers = format!("isbn {isbn}");
    let form = [
        ("title", title),
        ("identifiers", identifiers.as_str()),
        ("contributors", "Austen, Jane"),
        ("languages", "eng"),
        ("published", "2003"),
    ];
    client
        .post("/instances/new", &form)
        .await
        .location()
        .to_owned()
}

#[tokio::test(flavor = "multi_thread")]
async fn scans_follow_the_bucket() {
    let (state, store) = with_bucket().await;
    let client = sign_in(&state, "ada", true).await;
    let work = add_book(&client, "Emma", "9780141439518").await;
    put(&store, "library/emma.epub", epub("Emma!", "9780141439518")).await;
    put(
        &store,
        "library/deep/other.EPUB",
        epub("Persuasion", "9780804429573"),
    )
    .await;
    put(&store, "library/scan.pdf", b"%PDF".to_vec()).await;
    put(&store, "library/broken.epub", b"not a zip".to_vec()).await;
    put(&store, "library/cover.jpg", vec![1]).await;
    put(&store, "private/diary.pdf", vec![1]).await;

    let page = scan(&client, &state).await;
    page.assert_contains("Found 4 new, 0 changed and 0 missing files.");
    page.assert_contains("<li>library/broken.epub</li>");
    client.get(&work).await.assert_contains("EPUB, ");
    let page = client.get("/files").await;
    page.assert_contains("library/scan.pdf");
    page.assert_contains("Inside: Persuasion, by Austen, Jane");
    assert!(!page.body.contains("emma.epub"));
    assert!(!page.body.contains("diary"));

    let page = scan(&client, &state).await;
    page.assert_contains("Found 0 new, 0 changed and 0 missing files.");

    put(
        &store,
        "library/emma.epub",
        epub("Emma, second", "9780141439518"),
    )
    .await;
    store.delete(&Path::from("library/scan.pdf")).await.unwrap();
    let page = scan(&client, &state).await;
    page.assert_contains("Found 0 new, 1 changed and 1 missing files.");
    client.get(&work).await.assert_contains("EPUB, ");
    assert!(!client.get("/files").await.body.contains("scan.pdf"));

    // A file that comes back is found again.
    put(&store, "library/scan.pdf", b"%PDF".to_vec()).await;
    let page = scan(&client, &state).await;
    page.assert_contains("Found 0 new, 1 changed and 0 missing files.");
}

#[tokio::test(flavor = "multi_thread")]
async fn librarians_sort_out_unmatched_files() {
    let (state, store) = with_bucket().await;
    let client = sign_in(&state, "ada", true).await;
    put(
        &store,
        "library/a.epub",
        epub("Persuasion", "9780804429573"),
    )
    .await;
    put(&store, "library/b.pdf", vec![1]).await;
    put(&store, "library/c.pdf", vec![1]).await;
    scan(&client, &state).await;
    let (a, b, c) = (
        file_id(&state, "library/a.epub").await,
        file_id(&state, "library/b.pdf").await,
        file_id(&state, "library/c.pdf").await,
    );

    let page = client.post(&format!("/files/{b}/create"), &[]).await;
    assert_eq!(page.status, StatusCode::CONFLICT);
    let work = client.post(&format!("/files/{a}/create"), &[]).await;
    let work = work.location().to_owned();
    let page = client.get(&work).await;
    page.assert_contains("Persuasion</h1>");
    page.assert_contains("online resource");
    let again = client.post(&format!("/files/{a}/create"), &[]).await;
    assert_eq!(again.status, StatusCode::NOT_FOUND);

    let (_, rest) = page.body.split_once("<dt>ID</dt><dd>").unwrap();
    let edition = rest.split('<').next().unwrap();
    for wrong in ["00000000-0000-0000-0000-000000000000", "x"] {
        let page = client
            .post(&format!("/files/{b}/attach"), &[("instance", wrong)])
            .await;
        assert_eq!(page.status, StatusCode::UNPROCESSABLE_ENTITY);
    }
    client
        .post(&format!("/files/{b}/attach"), &[("instance", edition)])
        .await;
    client.get(&work).await.assert_contains("PDF, 1 kB");
    client.post(&format!("/files/{c}/ignore"), &[]).await;
    let page = client.get("/files").await;
    page.assert_contains("in the catalogue or ignored");
}

#[tokio::test(flavor = "multi_thread")]
async fn files_are_deleted_from_the_bucket_too() {
    let (state, store) = with_bucket().await;
    let client = sign_in(&state, "ada", true).await;
    let member = sign_in(&state, "bob", false).await;
    let work = add_book(&client, "Emma", "9780141439518").await;
    put(&store, "library/emma.epub", epub("Emma", "9780141439518")).await;
    put(&store, "library/b.pdf", vec![1]).await;
    put(&store, "library/c.pdf", vec![1]).await;
    scan(&client, &state).await;
    let emma = format!("/files/{}", file_id(&state, "library/emma.epub").await);
    let b = format!("/files/{}", file_id(&state, "library/b.pdf").await);

    let link = format!("{emma}/delete");
    client.get(&work).await.assert_contains(&link);
    assert!(!member.get(&work).await.body.contains(&link));
    let page = client.get(&link).await;
    page.assert_contains("<code>library/emma.epub</code>");
    page.assert_contains("from Emma");
    page.assert_contains(&format!("href=\"{work}\">Keep it"));
    assert_eq!(client.post(&link, &[]).await.location(), work);
    let page = client.get(&work).await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(!page.body.contains("EPUB, "));
    assert_eq!(client.get(&emma).await.status, StatusCode::NOT_FOUND);

    // It's fine if someone else deleted it from the bucket.
    let link = format!("{b}/delete");
    client.get("/files").await.assert_contains(&link);
    store.delete(&Path::from("library/b.pdf")).await.unwrap();
    assert_eq!(client.post(&link, &[]).await.location(), "/files");
    assert_eq!(client.get(&link).await.status, StatusCode::NOT_FOUND);

    let page = scan(&client, &state).await;
    page.assert_contains("Found 0 new, 0 changed and 0 missing files.");
    assert!(store.head(&Path::from("library/c.pdf")).await.is_ok());
}

#[tokio::test(flavor = "multi_thread")]
async fn files_stay_if_the_bucket_refuses_to_delete_them() {
    let (mut state, store) = with_bucket().await;
    let client = sign_in(&state, "ada", true).await;
    put(&store, "library/a.pdf", vec![1]).await;
    scan(&client, &state).await;
    let link = format!("/files/{}/delete", file_id(&state, "library/a.pdf").await);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let refuse = axum::Router::new().fallback(async || StatusCode::FORBIDDEN);
    tokio::spawn(async move { axum::serve(listener, refuse).await });
    let refusing = AmazonS3Builder::new()
        .with_bucket_name("books")
        .with_endpoint(endpoint)
        .with_allow_http(true)
        .with_access_key_id("id")
        .with_secret_access_key("key")
        .build()
        .unwrap();
    state.files.as_mut().unwrap().store = Arc::new(refusing);
    let client = Client {
        app: router(state.clone()),
        ..client
    };
    let page = client.post(&link, &[]).await;
    assert_eq!(page.status, StatusCode::CONFLICT);
    page.assert_contains("let the library delete files");
    client.get("/files").await.assert_contains("library/a.pdf");
}

/// Deleting a record doesn't delete its files.
#[tokio::test(flavor = "multi_thread")]
async fn files_of_deleted_works_wait_for_review() {
    let (state, store) = with_bucket().await;
    let client = sign_in(&state, "ada", true).await;
    let work = add_book(&client, "Emma", "9780141439518").await;
    put(&store, "library/emma.epub", epub("Emma", "9780141439518")).await;
    scan(&client, &state).await;
    assert!(!client.get("/files").await.body.contains("emma.epub"));
    client.post(&format!("{work}/delete"), &[]).await;
    let page = client.get("/files").await;
    page.assert_contains("library/emma.epub");
    assert!(store.head(&Path::from("library/emma.epub")).await.is_ok());
}

#[tokio::test(flavor = "multi_thread")]
async fn downloads_use_links_that_expire() {
    let (state, store) = with_bucket().await;
    let librarian = sign_in(&state, "ada", true).await;
    let member = sign_in(&state, "bob", false).await;
    add_book(&librarian, "Emma", "9780141439518").await;
    put(&store, "library/Emma é.epub", epub("Emma", "9780141439518")).await;
    put(&store, "library/secret.pdf", vec![1]).await;
    scan(&librarian, &state).await;
    let emma = file_id(&state, "library/Emma é.epub").await;
    let secret = file_id(&state, "library/secret.pdf").await;

    let page = member.get(&format!("/files/{emma}")).await;
    let link: url::Url = page.location().parse().unwrap();
    assert!(link.host_str().unwrap().contains("amazonaws.com"), "{link}");
    let query: std::collections::HashMap<_, _> = link.query_pairs().into_owned().collect();
    assert_eq!(query["X-Amz-Expires"], "300");
    assert_eq!(
        query["response-content-disposition"],
        "attachment; filename*=UTF-8''Emma%20%C3%A9.epub"
    );
    assert!(query.contains_key("X-Amz-Signature"));

    // Only librarians can open files that haven't been reviewed.
    let page = member.get(&format!("/files/{secret}")).await;
    assert_eq!(page.status, StatusCode::NOT_FOUND);
    let page = librarian.get(&format!("/files/{secret}")).await;
    assert_eq!(page.status, StatusCode::TEMPORARY_REDIRECT);
}

#[tokio::test(flavor = "multi_thread")]
async fn browsers_upload_straight_to_the_bucket() {
    let (state, store) = with_bucket().await;
    let client = sign_in(&state, "ada", true).await;
    let field = |page: &Page, name: &str| {
        let start = format!("name=\"{name}\" value=\"");
        let (_, rest) = page.body.split_once(&start).unwrap();
        rest.split('"').next().unwrap().to_owned()
    };

    let page = client.get("/files/upload").await;
    let bucket = "https://s3.eu-west-1.amazonaws.com";
    page.assert_contains(&format!("action=\"{bucket}/books\""));
    page.assert_contains("accept=\".epub,.pdf,");
    let policy = page.headers[header::CONTENT_SECURITY_POLICY]
        .to_str()
        .unwrap();
    assert!(
        policy.contains(&format!("form-action 'self' {bucket}")),
        "{policy}"
    );
    assert_eq!(
        field(&page, "success_action_redirect"),
        "http://library.test/files/uploaded"
    );
    let key = field(&page, "key");
    assert!(key.starts_with("library/uploads/"), "{key}");
    let again = client.get("/files/upload").await;
    assert_ne!(field(&again, "key"), key, "uploads could replace others");

    // What the bucket does next.
    let key = key.replace("${filename}", "emma.epub");
    put(&store, &key, epub("Emma", "9780141439518")).await;
    let page = client
        .get(&format!("/files/uploaded?bucket=books&key={key}&etag=x"))
        .await;
    assert!(jobs::run_next(&state).await.unwrap());
    let page = client.get(page.location()).await;
    page.assert_contains("Found 1 new, 0 changed and 0 missing files.");
    client.get("/files").await.assert_contains("Inside: Emma");

    let page = client.get("/files/uploaded?key=library/a.docx").await;
    assert_eq!(page.status, StatusCode::UNPROCESSABLE_ENTITY);
    page.assert_contains(".epub, .pdf");
}

#[tokio::test(flavor = "multi_thread")]
async fn files_are_uploaded_for_an_edition() {
    let (state, store) = with_bucket().await;
    let client = sign_in(&state, "ada", true).await;
    let work = add_book(&client, "Emma", "9780141439518").await;
    let other = add_book(&client, "Persuasion", "9780804429573").await;
    let page = client.get(&work).await;
    let (_, rest) = page.body.split_once("/files/upload?instance=").unwrap();
    let id = rest.split('"').next().unwrap().to_owned();
    let member = sign_in(&state, "bob", false).await;
    assert!(!member.get(&work).await.body.contains("/files/upload"));

    let page = client.get(&format!("/files/upload?instance={id}")).await;
    page.assert_contains(&format!("For Emma, edition {id}."));
    let folder = format!("library/uploads/edition-{id}/");
    page.assert_contains(&format!("name=\"key\" value=\"{folder}"));
    let page = client
        .get("/files/upload?instance=00000000-0000-0000-0000-000000000000")
        .await;
    assert_eq!(page.status, StatusCode::NOT_FOUND);

    // The choice counts, not the ISBN inside.
    put(
        &store,
        &format!("{folder}a/x.epub"),
        epub("Persuasion", "9780804429573"),
    )
    .await;
    let page = client
        .get(&format!("/files/uploaded?key={folder}a/x.epub"))
        .await;
    assert_eq!(page.location(), work);
    client.get(&work).await.assert_contains("EPUB, ");
    assert!(!client.get(&other).await.body.contains("EPUB, "));

    // A scan does the same if the browser never comes back, and doesn't find the first one again.
    put(&store, &format!("{folder}b/y.pdf"), b"%PDF".to_vec()).await;
    let page = scan(&client, &state).await;
    page.assert_contains("Found 1 new, 0 changed and 0 missing files.");
    client.get(&work).await.assert_contains("PDF, ");

    // Links from elsewhere can't add other files to an edition.
    for key in [
        "library/secret.pdf".to_owned(),
        format!("private/uploads/edition-{id}/a/secret.pdf"),
        format!("library/uploads/edition-{id}.pdf"),
        format!("library/other/edition-{id}/a/secret.pdf"),
        format!("{folder}a/missing.pdf"),
    ] {
        if !key.contains("missing") {
            put(&store, &key, vec![1]).await;
        }
        let page = client.get(&format!("/files/uploaded?key={key}")).await;
        assert!(page.location().starts_with("/jobs/"), "{key}");
        assert!(jobs::run_next(&state).await.unwrap());
    }
    let page = client.get(&work).await;
    assert_eq!(page.body.matches("PDF, ").count(), 1);

    // Files for an edition that is gone wait for review.
    let gone = "library/uploads/edition-00000000-0000-0000-0000-000000000000/a/z.pdf";
    put(&store, gone, vec![1]).await;
    let page = client.get(&format!("/files/uploaded?key={gone}")).await;
    assert_eq!(page.location(), "/files");
    client.get("/files").await.assert_contains(gone);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bucket_is_optional() {
    let state = test_state(test_config()).await;
    let client = sign_in(&state, "ada", true).await;
    client
        .get("/files")
        .await
        .assert_contains("No bucket is set up");
    let page = client.post("/files/scan", &[]).await;
    assert_eq!(page.status, StatusCode::CONFLICT);
    let page = client.get("/files/upload").await;
    assert_eq!(page.status, StatusCode::CONFLICT);
    let path = "/files/00000000-0000-0000-0000-000000000000/delete";
    assert_eq!(client.get(path).await.status, StatusCode::CONFLICT);
    assert_eq!(client.post(path, &[]).await.status, StatusCode::CONFLICT);
    let work = add_book(&client, "Emma", "9780141439518").await;
    assert!(!client.get(&work).await.body.contains("/files/upload"));
}

async fn opds(state: &AppState, path: &str, password: &str) -> Page {
    let credentials = BASE64_STANDARD.encode(format!("anyone:{password}"));
    let request = Request::get(path)
        .header(header::AUTHORIZATION, format!("Basic {credentials}"))
        // Some apps are browsers underneath.
        .header(header::ACCEPT, "text/html,*/*")
        .body(axum::body::Body::empty())
        .unwrap();
    Page::read(send(&router(state.clone()), request).await).await
}

#[tokio::test(flavor = "multi_thread")]
async fn apps_can_browse_and_download() {
    let (state, store) = with_bucket().await;
    let client = sign_in(&state, "ada", true).await;
    add_book(&client, "Emma", "9780141439518").await;
    add_book(&client, "Only on paper", "9780804429573").await;
    let emma = epub_with("Emma", "9780141439518", Some(&picture(4, 6)));
    put(&store, "library/emma.epub", emma).await;
    scan(&client, &state).await;

    let page = opds(&state, "/opds", "wrong").await;
    assert_eq!(page.status, StatusCode::UNAUTHORIZED);
    assert_eq!(
        page.headers[header::CONTENT_TYPE],
        "application/opds-authentication+json"
    );
    assert!(page.headers.contains_key(header::WWW_AUTHENTICATE));
    let document: Value = serde_json::from_str(&page.body).unwrap();
    assert_eq!(
        document["authentication"][0]["type"],
        "http://opds-spec.org/auth/basic"
    );

    let page = client
        .post("/account/app-passwords", &[("label", "Phone")])
        .await;
    let (_, rest) = page.body.split_once("shown again.</p><p><code>").unwrap();
    let password = rest.split('<').next().unwrap().to_owned();
    let page = client.get("/account").await;
    page.assert_contains("Phone");
    assert!(!page.body.contains(&password));

    let page = opds(&state, "/opds", &password).await;
    assert_eq!(page.headers[header::CONTENT_TYPE], "application/opds+json");
    let root: Value = serde_json::from_str(&page.body).unwrap();
    assert_eq!(root["links"][0]["rel"], "self");
    assert_eq!(
        root["navigation"][0]["href"],
        "http://library.test/opds/publications"
    );

    let page = opds(&state, "/opds/publications?query=austen", &password).await;
    let feed: Value = serde_json::from_str(&page.body).unwrap();
    assert_eq!(feed["metadata"]["numberOfItems"], 1);
    let publication = &feed["publications"][0];
    assert_eq!(
        publication["metadata"],
        serde_json::json!({
            "@type": "http://schema.org/Book",
            "title": "Emma",
            "author": [{"name": "Jane Austen", "sortAs": "Austen, Jane"}],
            "identifier": "urn:isbn:9780141439518",
            "language": "en",
        })
    );
    let link = &publication["links"][0];
    assert_eq!(link["rel"], "http://opds-spec.org/acquisition");
    assert_eq!(link["type"], "application/epub+zip");
    let path = link["href"].as_str().unwrap();
    let path = path.strip_prefix("http://library.test").unwrap();
    let page = opds(&state, path, &password).await;
    assert_eq!(page.status, StatusCode::TEMPORARY_REDIRECT);
    let image = &publication["images"][0];
    assert_eq!(image["type"], "image/jpeg");
    let path = image["href"].as_str().unwrap();
    let path = path.strip_prefix("http://library.test").unwrap();
    let page = opds(&state, path, &password).await;
    assert_eq!(page.headers[header::CONTENT_TYPE], "image/jpeg");

    let page = opds(&state, "/opds/publications?query=nothing", &password).await;
    let feed: Value = serde_json::from_str(&page.body).unwrap();
    assert_eq!(feed["metadata"]["numberOfItems"], 0);
    // An empty list isn't allowed.
    assert_eq!(feed.get("publications"), None);
    assert_eq!(feed["navigation"][0]["href"], "http://library.test/opds");

    // Nobody else can delete it. Its owner can, and then it stops working.
    let page = client.get("/account").await;
    let (_, rest) = page.body.split_once("/account/app-passwords/").unwrap();
    let id = rest.split('/').next().unwrap();
    let path = format!("/account/app-passwords/{id}/delete");
    let other = sign_in(&state, "bob", false).await;
    assert_eq!(other.post(&path, &[]).await.status, StatusCode::NOT_FOUND);
    assert_eq!(client.post(&path, &[]).await.location(), "/account");
    let page = opds(&state, "/opds", &password).await;
    assert_eq!(page.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test(flavor = "multi_thread")]
async fn covers_are_read_from_files() {
    let (state, store) = with_bucket().await;
    let client = sign_in(&state, "ada", true).await;
    let emma = add_book(&client, "Emma", "9780141439518").await;
    let other = add_book(&client, "Other", "9780306406157").await;
    let with_cover = |title, isbn, width| epub_with(title, isbn, Some(&picture(width, 6)));
    let key = "library/emma.epub";
    put(&store, key, with_cover("Emma", "9780141439518", 4)).await;
    let persuasion = with_cover("Persuasion", "9780804429573", 4);
    put(&store, "library/a.epub", persuasion.clone()).await;
    put(&store, "library/b.epub", persuasion).await;
    // A bad cover doesn't hide the rest.
    let broken = epub_with("Sanditon", "9780140620436", Some(b"x"));
    put(&store, "library/c.epub", broken).await;
    let page = scan(&client, &state).await;
    page.assert_contains("Found 4 new, 0 changed and 0 missing files.");
    assert!(!page.body.contains("couldn’t be read"));
    client.get("/files").await.assert_contains("Sanditon");
    let first = covers(&client.get(&emma).await);
    assert_eq!(first.len(), 1);

    // Files that wait for review bring their cover along later.
    let a = file_id(&state, "library/a.epub").await;
    let b = file_id(&state, "library/b.epub").await;
    let page = client.post(&format!("/files/{a}/create"), &[]).await;
    assert_eq!(covers(&client.get(page.location()).await).len(), 1);
    let page = client.get(&other).await;
    assert!(covers(&page).is_empty());
    let (_, rest) = page.body.split_once("<dt>ID</dt><dd>").unwrap();
    let edition = rest.split('<').next().unwrap();
    client
        .post(&format!("/files/{b}/attach"), &[("instance", edition)])
        .await;
    let others = covers(&client.get(&other).await);
    assert_eq!(others.len(), 1);

    // A new version of the file replaces its own cover.
    put(&store, key, with_cover("Emma", "9780141439518", 5)).await;
    scan(&client, &state).await;
    let second = covers(&client.get(&emma).await);
    assert_eq!(second.len(), 1);
    assert_ne!(second, first);

    // But it doesn't replace one from elsewhere.
    {
        let mut conn = state.db.get().await.unwrap();
        diesel::sql_query(
            "UPDATE instances SET cover_id = (SELECT cover_id FROM digital_files
                WHERE object_key = 'library/b.epub')
            WHERE id = (SELECT instance_id FROM digital_files WHERE object_key = 'library/emma.epub')",
        )
        .execute(&mut conn)
        .await
        .unwrap();
    }
    put(&store, key, with_cover("Emma", "9780141439518", 6)).await;
    scan(&client, &state).await;
    assert_eq!(covers(&client.get(&emma).await), others);
}

#[tokio::test(flavor = "multi_thread")]
async fn feeds_describe_books_and_put_the_best_match_first() {
    let (state, store) = with_bucket().await;
    let client = sign_in(&state, "ada", true).await;
    let people = "Pen, Pat | aut\nPen, Pat | cre\nMaker, Mo | cre\nWord, Wil | trl\nRed, Ed | edt\n\
                  Ink, Ian | ill\nVoice, Vi | nrt\nHelp, Hal | ctb\nTune, Tom | cmp";
    let books = [
        // Added first, so only its rank puts it first.
        [
            ("title", "Emma emma"),
            ("contributors", people),
            ("published", "2003-05-06"),
        ],
        [
            ("title", "Other"),
            ("subjects", "Emma | local"),
            ("published", "2003"),
        ],
        [
            ("title", "Another"),
            ("subjects", "Emma | local"),
            ("published", "c1967"),
        ],
    ];
    for (i, form) in books.iter().enumerate() {
        let page = client.post("/instances/new", form).await;
        let page = client.get(page.location()).await;
        let (_, rest) = page.body.split_once("/files/upload?instance=").unwrap();
        let instance = rest.split('"').next().unwrap();
        let key = format!("library/uploads/edition-{instance}/{i}/a.pdf");
        put(&store, &key, b"%PDF".to_vec()).await;
    }
    scan(&client, &state).await;
    let page = client
        .post("/account/app-passwords", &[("label", "Phone")])
        .await;
    let (_, rest) = page.body.split_once("shown again.</p><p><code>").unwrap();
    let password = rest.split('<').next().unwrap();

    let feed = async |path: &str| -> Value {
        let page = opds(&state, path, password).await;
        serde_json::from_str(&page.body).unwrap()
    };
    let titles = |feed: &Value| -> Vec<String> {
        let books = feed["publications"].as_array().unwrap().iter();
        books
            .map(|book| book["metadata"]["title"].as_str().unwrap().to_owned())
            .collect()
    };
    let newest = feed("/opds/publications").await;
    assert_eq!(titles(&newest), ["Another", "Other", "Emma emma"]);
    let found = feed("/opds/publications?query=emma").await;
    assert_eq!(titles(&found), ["Emma emma", "Another", "Other"]);

    let mut emma = found["publications"][0]["metadata"].clone();
    let identifier = emma.as_object_mut().unwrap().remove("identifier").unwrap();
    let uuid = identifier.as_str().unwrap().strip_prefix("urn:uuid:");
    assert!(uuid.unwrap().parse::<Uuid>().is_ok());
    assert_eq!(
        emma,
        serde_json::json!({
            "@type": "http://schema.org/Book",
            "title": "Emma emma",
            "published": "2003-05-06",
            "author": [{"name": "Pat Pen", "sortAs": "Pen, Pat"}, {"name": "Mo Maker", "sortAs": "Maker, Mo"}],
            "translator": [{"name": "Wil Word", "sortAs": "Word, Wil"}],
            "editor": [{"name": "Ed Red", "sortAs": "Red, Ed"}],
            "illustrator": [{"name": "Ian Ink", "sortAs": "Ink, Ian"}],
            "narrator": [{"name": "Vi Voice", "sortAs": "Voice, Vi"}],
            "contributor": [{"name": "Hal Help", "sortAs": "Help, Hal"}, {"name": "Tom Tune", "sortAs": "Tune, Tom", "role": "composer"}],
        })
    );
    // Only full dates are allowed.
    for i in [1, 2] {
        let metadata = &found["publications"][i]["metadata"];
        assert_eq!(metadata.get("published"), None);
    }
}

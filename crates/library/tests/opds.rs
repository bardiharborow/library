//! What reading apps get.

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
#[path = "common/provider.rs"]
mod provider;

use app::{
    AppState,
    catalogue::{Field, collections},
    files::assets::{self, Source, Stored, StoredCover},
    graph::Author,
    sql::sql,
};
use axum::{
    body::Body,
    http::{Request, header},
};
use base64::{Engine, prelude::BASE64_STANDARD};
use common::{Client, ORIGIN, Page, add_work, schema::Schemas, send, sign_in, state_for, world};
use diesel_async::AsyncConnection;
use provider::{Provider, visit};
use serde_json::{Value, json};
use uuid::Uuid;

const FEED: &str = "https://specs.opds.io/schema/feed.schema.json";
const PUBLICATION: &str = "https://specs.opds.io/schema/publication.schema.json";

async fn librarian(state: &AppState) -> Author {
    common::librarian(&mut state.db.get().await.unwrap()).await
}

/// A digital edition with files that passed every check.
async fn add_book(
    state: &AppState,
    author: Author,
    fields: &[(Field, &str)],
    formats: &[&str],
    cover: bool,
) -> (String, String) {
    let (work, instance) = add_work(state, author, fields, true).await;
    let conn = &mut *state.db.get().await.unwrap();
    for media_type in formats {
        let (version, asset) = (Uuid::new_v4(), format!("f{}", app::graph::random_id(11)));
        let picture = StoredCover {
            key: format!("covers/{version}"),
            s3_version: "1".to_owned(),
            size: 9,
            sha256: vec![1; 32],
            width: 600,
            height: 900,
        };
        let stored = Stored {
            key: format!("objects/{asset}/{version}"),
            s3_version: "1".to_owned(),
            size: 1000,
            sha256: version.as_bytes().repeat(2),
            media_type: (*media_type).to_owned(),
            checks: json!({}),
            scan: "off".to_owned(),
            cover: cover.then_some(picture),
            version,
            asset,
        };
        conn.transaction(async |conn| {
            let source = Source {
                origin: "upload",
                edition: "",
                revision: "",
                evidence: None,
            };
            assets::publish(
                conn,
                &state.config.public_url,
                author,
                "Library",
                &instance,
                &stored,
                source,
            )
            .await
        })
        .await
        .unwrap();
    }
    (work, instance)
}

/// A feed that keeps to the specification
async fn feed(client: &Client, path: &str) -> Value {
    let page = client.get(path).await.expect(200);
    assert_eq!(
        page.headers["content-type"], "application/opds+json",
        "{path}"
    );
    assert_eq!(page.headers["cache-control"], "private, no-cache");
    assert_eq!(page.headers["vary"], "Authorization, Cookie, Accept");
    let feed = page.json();
    assert_eq!(
        Schemas::opds().check(FEED, &feed),
        Vec::<String>::new(),
        "{path}: {feed:#}"
    );
    for link in links(&feed) {
        assert!(link.starts_with(&format!("{ORIGIN}/")), "{link}");
    }
    feed
}

fn links(value: &Value) -> Vec<String> {
    match value {
        Value::Object(fields) => {
            let own = fields
                .get("href")
                .and_then(Value::as_str)
                .map(str::to_owned);
            own.into_iter()
                .chain(fields.values().flat_map(links))
                .collect()
        }
        Value::Array(values) => values.iter().flat_map(links).collect(),
        _ => Vec::new(),
    }
}

fn titles(feed: &Value) -> Vec<&str> {
    let publications = feed["publications"]
        .as_array()
        .map_or_default(Vec::as_slice);
    publications
        .iter()
        .map(|one| one["metadata"]["title"].as_str().unwrap())
        .collect()
}

fn rel<'a>(feed: &'a Value, rel: &str) -> Option<&'a str> {
    let link = feed["links"]
        .as_array()
        .unwrap()
        .iter()
        .find(|link| link["rel"] == rel)?;
    Some(link["href"].as_str().unwrap().strip_prefix(ORIGIN).unwrap())
}

#[tokio::test(flavor = "multi_thread")]
async fn feeds_describe_digital_editions() {
    let (state, ..) = world().await;
    let author = librarian(&state).await;
    let atlas = [
        (Field::Title, "Harbor Atlas"),
        (
            Field::Contributors,
            "Finch, Avery | aut\nIvanova, Anna | trl",
        ),
        (Field::Languages, "eng fre"),
        (Field::Subjects, "Harbors"),
        (Field::Series, "Maps | 2"),
        (Field::Published, "2003-02-04"),
        (Field::Publisher, "North & Co"),
        (Field::Summary, "All the <b>harbors</b>."),
    ];
    let (work, instance) = add_book(
        &state,
        author,
        &atlas,
        &["application/epub+zip", "application/pdf"],
        true,
    )
    .await;
    // Neither of these can be read on a device.
    add_work(&state, author, &[(Field::Title, "On paper")], false).await;
    add_work(&state, author, &[(Field::Title, "Only described")], true).await;
    let client = sign_in(&state, "ben", false).await;

    let root = feed(&client, "/opds/").await;
    assert!(
        root["navigation"]
            .as_array()
            .unwrap()
            .iter()
            .all(|link| link["title"].is_string())
    );
    let recent = feed(&client, "/opds/recent").await;
    assert_eq!(titles(&recent), ["Harbor Atlas"]);
    assert_eq!(
        recent["metadata"],
        json!({"title": "Recently added", "numberOfItems": 1, "itemsPerPage": 30, "currentPage": 1})
    );
    let one = &recent["publications"][0];
    let about = &one["metadata"];
    assert_eq!(about["identifier"], format!("{ORIGIN}/id/{instance}"));
    assert_eq!(about["author"][0]["name"], "Avery Finch");
    assert_eq!(about["translator"][0]["name"], "Anna Ivanova");
    assert_eq!(about["language"], json!(["en", "fr"]));
    assert_eq!(
        (&about["published"], &about["publisher"]),
        (&json!("2003-02-04"), &json!("North & Co"))
    );
    assert_eq!(about["belongsTo"]["series"][0]["position"], 2);
    assert_eq!(about["subject"][0]["name"], "Harbors");
    assert!(about["modified"].as_str().unwrap().ends_with('Z'));
    let files: Vec<&Value> = one["links"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|link| link["rel"] == "acquisition")
        .collect();
    assert_eq!(files.len(), 2);
    assert_eq!(one["images"][0]["width"], 600);

    // By itself, it is the same.
    let alone = client
        .get(&format!("/opds/publications/{instance}"))
        .await
        .expect(200);
    assert_eq!(
        alone.headers["content-type"],
        "application/opds-publication+json"
    );
    assert_eq!(&alone.json(), one);
    assert_eq!(
        Schemas::opds().check(PUBLICATION, one),
        Vec::<String>::new()
    );
    let again = client.send(
        Request::get(format!("/opds/publications/{instance}"))
            .header(header::IF_NONE_MATCH, alone.headers["etag"].clone()),
        String::new(),
    );
    assert_eq!(again.await.expect(304).body, "");

    // Every link works, and files only lead to the bucket.
    for link in links(one) {
        let path = link.strip_prefix(ORIGIN).unwrap();
        let page = client.get(path).await;
        if path.contains("/files/") || path.contains("/covers/") {
            page.expect(302);
        } else {
            page.expect(200);
        }
    }
    let cover = client.get(&format!("/opds/covers/{instance}")).await;
    assert_eq!(
        (
            cover.headers["cache-control"].as_bytes(),
            cover.headers["vary"].as_bytes()
        ),
        (
            &b"private, max-age=86400"[..],
            &b"Authorization, Cookie"[..]
        )
    );

    // Searches, and what they find nothing for
    for (query, count) in [
        ("query=harbor", 1),
        ("title=atlas&author=finch", 1),
        ("author=atlas", 0),
        ("query=paper", 0),
        ("query=zzz", 0),
    ] {
        let found = feed(&client, &format!("/opds/search?{query}")).await;
        assert_eq!(found["metadata"]["numberOfItems"], count, "{query}");
        if count == 0 {
            assert!(found.get("publications").is_none());
            assert_eq!(found["navigation"][0]["href"], format!("{ORIGIN}/opds/"));
        }
        assert!(rel(&found, "search").is_some());
    }

    // A hidden collection hides it everywhere.
    let conn = &mut *state.db.get().await.unwrap();
    let user = author.user.unwrap();
    let list = conn.transaction(async |conn| {
        let list = collections::save(conn, user, None, "Secret shelf", "", true).await?;
        collections::assign(conn, user, &work, std::slice::from_ref(&list)).await?;
        Ok::<_, app::AppError>(list)
    });
    let list = list.await.unwrap();
    for path in [
        "/opds/recent",
        "/opds/all",
        "/opds/authors",
        "/opds/subjects",
        "/opds/collections",
        "/opds/languages",
        "/opds/search?query=harbor",
    ] {
        let text = feed(&client, path).await.to_string();
        assert!(
            !text.contains("Finch")
                && !text.contains("Atlas")
                && !text.contains("Secret")
                && !text.contains("Harbors"),
            "{path}: {text}"
        );
    }
    let hidden = [
        format!("/opds/publications/{instance}"),
        format!("/opds/covers/{instance}"),
        format!("/opds/collections/{list}"),
    ];
    for path in hidden.iter().cloned().chain(
        links(about)
            .iter()
            .filter_map(|link| link.strip_prefix(ORIGIN).map(str::to_owned)),
    ) {
        client.get(&path).await.expect(404).assert_lacks("Atlas");
    }
    for file in files {
        client
            .get(file["href"].as_str().unwrap().strip_prefix(ORIGIN).unwrap())
            .await
            .expect(404);
    }
    assert_eq!(
        titles(&feed(&sign_in(&state, "ann", true).await, "/opds/all").await),
        ["Harbor Atlas"]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn every_book_is_on_exactly_one_page() {
    let (state, ..) = world().await;
    let author = librarian(&state).await;
    for number in 0..11 {
        let title = format!("Book {}", number / 2);
        let (language, format) = if number % 3 == 0 {
            ("ger", "application/pdf")
        } else {
            ("eng", "application/epub+zip")
        };
        add_book(
            &state,
            author,
            &[(Field::Title, &title), (Field::Languages, language)],
            &[format],
            false,
        )
        .await;
    }
    let client = sign_in(&state, "ben", false).await;
    for path in [
        "/opds/all?limit=3",
        "/opds/recent?limit=3",
        "/opds/search?query=book&limit=3",
        "/opds/all?limit=3&sort=acquired",
    ] {
        let first = feed(&client, path).await;
        assert!(rel(&first, "previous").is_none());
        let (mut seen, mut next, mut pages) = (Vec::new(), Some(path.to_owned()), Vec::new());
        while let Some(path) = next {
            let page = feed(&client, &path).await;
            assert_eq!(page["metadata"]["numberOfItems"], 11);
            seen.extend(
                page["publications"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|one| one["metadata"]["identifier"].to_string()),
            );
            next = rel(&page, "next").map(str::to_owned);
            pages.push(page);
        }
        assert_eq!((seen.len(), pages.len()), (11, 4), "{path}");
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), 11, "{path}");
        // Backwards, and straight to the end
        for index in 1..pages.len() {
            assert_eq!(
                feed(&client, rel(&pages[index], "previous").unwrap()).await["publications"],
                pages[index - 1]["publications"],
                "{path} {index}"
            );
        }
        assert_eq!(
            feed(&client, rel(&first, "last").unwrap()).await["publications"],
            pages[3]["publications"]
        );
    }

    let all = feed(&client, "/opds/all").await;
    let facet = |title: &str| {
        all["facets"]
            .as_array()
            .unwrap()
            .iter()
            .find(|facet| facet["metadata"]["title"] == title)
            .unwrap()
            .clone()
    };
    let pdf = facet("Format")["links"]
        .as_array()
        .unwrap()
        .iter()
        .find(|link| link["title"] == "PDF")
        .unwrap()
        .clone();
    assert_eq!(pdf["properties"]["numberOfItems"], 4);
    let narrowed = feed(
        &client,
        pdf["href"].as_str().unwrap().strip_prefix(ORIGIN).unwrap(),
    )
    .await;
    assert_eq!(narrowed["metadata"]["numberOfItems"], 4);
    assert_eq!(facet("Language")["links"].as_array().unwrap().len(), 2);
    // A cursor only belongs to its own list.
    let cursor = rel(&feed(&client, "/opds/all?limit=3").await, "next")
        .unwrap()
        .split("cursor=")
        .nth(1)
        .unwrap()
        .split('&')
        .next()
        .unwrap()
        .to_owned();
    client
        .get(&format!("/opds/all?limit=3&language=ger&cursor={cursor}"))
        .await
        .expect(400);
}

async fn read(state: &AppState, path: &str, authorization: &str) -> Page {
    let request = Request::get(path)
        .header(header::AUTHORIZATION, authorization)
        .header(header::ACCEPT, "*/*");
    Page::read(
        send(
            &app::router(state.clone()),
            request.body(Body::empty()).unwrap(),
        )
        .await,
    )
    .await
}

#[tokio::test(flavor = "multi_thread")]
async fn reading_apps_sign_in_with_their_own_credentials() {
    let provider = Provider::start().await;
    let (_, bucket, _) = world().await;
    let mut config = provider.config().await;
    config.storage = Some(bucket.storage());
    let mut state = state_for(config).await;
    bucket.attach(&mut state);
    let (_, instance) = add_book(
        &state,
        librarian(&state).await,
        &[(Field::Title, "Emma")],
        &["application/epub+zip"],
        false,
    )
    .await;

    // Nobody is sent to a page for signing in.
    let refused = read(&state, "/opds/", "").await.expect(401);
    let challenges: Vec<_> = refused
        .headers
        .get_all("www-authenticate")
        .iter()
        .map(|value| value.to_str().unwrap())
        .collect();
    assert!(
        challenges[0].starts_with("Bearer ")
            && challenges[1].starts_with("Basic realm=\"Library reader\""),
        "{challenges:?}"
    );
    assert!(
        refused.headers["link"]
            .to_str()
            .unwrap()
            .contains("/opds/auth>; rel=\"http://opds-spec.org/auth/document\"")
    );
    assert_eq!(
        refused.headers["content-type"],
        "application/opds-authentication+json"
    );
    let document = refused.json();
    assert_eq!(
        Schemas::opds().check(
            "https://drafts.opds.io/schema/authentication.schema.json",
            &document
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        read(&state, "/opds/auth", "").await.expect(200).json(),
        document
    );

    // An app that is registered with the provider
    let bearer = format!("Bearer {}", provider.access_token(json!({})));
    read(&state, "/opds/all", &bearer)
        .await
        .expect(200)
        .assert_contains("Emma");
    for (changes, status) in [
        (json!({"scope": "openid"}), 403),
        (json!({"groups": ["library_librarians"]}), 403),
        (json!({"groups": null}), 403),
        (json!({"aud": "another"}), 401),
        (json!({"exp": 1}), 401),
    ] {
        let token = format!("Bearer {}", provider.access_token(changes.clone()));
        read(&state, "/opds/all", &token)
            .await
            .expect(status)
            .assert_lacks("Emma");
    }

    // Two paired devices of the same member
    let cookie = provider.session(&state).await;
    let csrf = common::csrf(&state, &cookie).await;
    let member = Client {
        app: app::router(state.clone()),
        cookie: cookie.clone(),
        csrf,
        id: Uuid::nil(),
    };
    let mut devices = Vec::new();
    for name in ["Tablet", "Phone"] {
        let (proof, place) = pair(&provider, &state, &member).await;
        assert_eq!(place, "/devices/new");
        let paired = Client {
            cookie: format!("{}; {proof}", member.cookie),
            ..member.clone()
        };
        paired.get("/devices/new").await.expect(200);
        let secret = paired
            .post("/devices/new", &[("name", name)])
            .await
            .expect(200);
        assert_eq!(secret.headers["cache-control"], "no-store");
        // One sign-in is for one device.
        paired
            .post("/devices/new", &[("name", "Third")])
            .await
            .expect(409);
        let codes: Vec<String> = common::html::parse(&secret.body)
            .iter()
            .filter(|tag| tag.name == "code")
            .map(|tag| tag.text.clone())
            .collect();
        let username = codes
            .iter()
            .find(|code| code.starts_with("reader-"))
            .unwrap();
        let password = codes
            .iter()
            .find(|code| code.len() > 30 && !code.contains("://"))
            .unwrap();
        devices.push(format!(
            "Basic {}",
            BASE64_STANDARD.encode(format!("{username}:{password}"))
        ));
    }
    let member_page = member.get("/devices").await.expect(200);
    for device in &devices {
        read(&state, "/opds/recent", device)
            .await
            .expect(200)
            .assert_contains("Emma");
        read(&state, &format!("/opds/publications/{instance}"), device)
            .await
            .expect(200);
        // Nothing else takes them.
        for path in [
            "/",
            "/devices",
            "/api/v1/devices",
            "/id/w1",
            "/covers/00000000-0000-4000-8000-000000000000",
        ] {
            let status = read(&state, path, device).await.status.as_u16();
            assert!(matches!(status, 401 | 404), "{path}: {status}");
        }
        let post = Request::post("/opds/recent")
            .header(header::AUTHORIZATION, device)
            .body(Body::empty())
            .unwrap();
        assert!(
            Page::read(send(&app::router(state.clone()), post).await)
                .await
                .status
                .is_client_error()
        );
    }
    let revoke = common::html::parse(&member_page.body)
        .iter()
        .find(|tag| tag.get("action").ends_with("/revoke"))
        .unwrap()
        .get("action")
        .to_owned();
    member.post(&revoke, &[]).await.expect(303);
    let mut statuses = [
        read(&state, "/opds/", &devices[0]).await.status.as_u16(),
        read(&state, "/opds/", &devices[1]).await.status.as_u16(),
    ];
    statuses.sort_unstable();
    assert_eq!(statuses, [200, 401]);

    // Guessing ends soon, and doesn't say which part was wrong.
    let guess = format!(
        "Basic {}",
        BASE64_STANDARD.encode("reader-aaaaaaaaaa:guess")
    );
    let mut last = 401;
    for _ in 0..12 {
        last = read(&state, "/opds/", &guess).await.status.as_u16();
    }
    assert_eq!(last, 429);

    // Without the feature, there is no trace of it.
    let mut config = (*state.config).clone();
    config.reader_pairing = false;
    let state = state_for(config).await;
    let refused = read(&state, "/opds/", "").await.expect(401);
    assert_eq!(
        refused.headers.get_all("www-authenticate").iter().count(),
        1
    );
    assert!(refused.headers.get("link").is_none());
    read(&state, "/opds/auth", "").await.expect(404);
    read(&state, "/opds/", &devices[1]).await.expect(401);
    let pairings: Option<i64> = sql("SELECT count(*) FROM devices WHERE revoked_at IS NULL")
        .value(&mut state.db.get().await.unwrap())
        .await
        .unwrap();
    assert_eq!(pairings, Some(1));
}

/// Signs in again to pair a device. Returns the browser's proof, and where it ends up.
async fn pair(provider: &Provider, state: &AppState, member: &Client) -> (String, String) {
    let (token, cookies) = provider
        .start_sign_in(state, "/devices/pair", &member.cookie)
        .await;
    let done = visit(
        state,
        &format!("/oidc/callback?code=good-code&state={token}"),
        &cookies,
    )
    .await;
    let proof = done
        .cookies()
        .into_iter()
        .find(|cookie| cookie.starts_with("pairing="))
        .unwrap_or_else(|| panic!("{done:?}"));
    (proof, done.location().to_owned())
}

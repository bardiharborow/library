//! Tests of what AI assistants can do.

#![cfg(test)]

mod common;

use app::{
    AppState,
    catalogue::{Contributor, Identifier, Record, Subject, store},
    circulation::{self, ItemDetails},
    router,
    schema::{digital_files, instances},
};
use axum::{
    body::Body,
    http::{Request, StatusCode, header},
};
use diesel::prelude::*;
use diesel_async::RunQueryDsl;
use serde_json::{Value, json};
use time::macros::date;
use uuid::Uuid;

use common::{Client, ORIGIN, Page, send, sign_in, test_config, test_state};

async fn app_password(client: &Client) -> String {
    let page = client
        .post("/account/app-passwords", &[("label", "Assistant")])
        .await;
    page.assert_contains("http://library.test/mcp");
    let (_, rest) = page.body.split_once("shown again.</p><p><code>").unwrap();
    rest.split('<').next().unwrap().to_owned()
}

fn post(authorization: &str) -> axum::http::request::Builder {
    Request::post("/mcp")
        .header(header::HOST, "library.test")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::ACCEPT, "application/json, text/event-stream")
        .header(header::AUTHORIZATION, authorization)
}

async fn ask(state: &AppState, password: &str, method: &str, params: Value) -> Value {
    let body = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
    let request = post(&format!("Bearer {password}"))
        .body(Body::from(body.to_string()))
        .unwrap();
    let page = Page::read(send(&router(state.clone()), request).await).await;
    assert_eq!(page.status, StatusCode::OK, "{}", page.body);
    serde_json::from_str(&page.body).unwrap()
}

/// Returns a tool's answer.
async fn call(state: &AppState, password: &str, tool: &str, arguments: Value) -> Value {
    let params = json!({"name": tool, "arguments": arguments});
    let answer = ask(state, password, "tools/call", params).await;
    assert_ne!(answer["result"]["isError"], true, "{answer}");
    answer["result"]["structuredContent"].clone()
}

/// Adds a work, and returns the IDs of its instance and itself.
async fn add(state: &AppState, title: &str) -> (Uuid, Uuid) {
    let record = Record {
        title: title.to_owned(),
        contributors: vec![Contributor {
            kind: "person".to_owned(),
            name: "Austen, Jane".to_owned(),
            dates: "1775-1817".to_owned(),
            role: "aut".to_owned(),
            ..Contributor::default()
        }],
        subjects: vec![Subject {
            kind: "topic".to_owned(),
            scheme: "lcsh".to_owned(),
            term: "Matchmaking".to_owned(),
            uri: String::new(),
        }],
        publisher: "Penguin".to_owned(),
        carriers: vec!["nc".to_owned()],
        identifiers: vec![Identifier {
            scheme: "isbn".to_owned(),
            value: "9780141439518".to_owned(),
            ..Identifier::default()
        }],
        ..Record::default()
    };
    let conn = &mut *state.db.get().await.unwrap();
    let id = store::create(conn, &record, &store::Sources::new(), None)
        .await
        .unwrap();
    let work = instances::table
        .find(id)
        .select(instances::work_id)
        .first(conn)
        .await
        .unwrap();
    (id, work)
}

async fn add_copy(state: &AppState, instance: Uuid, barcode: &str, status: &str) {
    let details = ItemDetails {
        barcode: barcode.to_owned(),
        call_number: "PR4034".to_owned(),
        location: String::new(),
        status: status.to_owned(),
    };
    let conn = &mut *state.db.get().await.unwrap();
    circulation::add_item(
        conn,
        &state.config,
        instance,
        &details,
        circulation::today(),
    )
    .await
    .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn only_app_passwords_work() {
    let state = test_state(test_config()).await;
    let password = app_password(&sign_in(&state, "ada", false).await).await;
    let app = router(state);
    let ping = || Body::from(r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#);

    let request = post("Bearer wrong").body(ping()).unwrap();
    let response = send(&app, request).await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        response.headers()[header::WWW_AUTHENTICATE],
        "Bearer realm=\"Library\""
    );

    let authorization = format!("Bearer {password}");
    let response = send(&app, post(&authorization).body(ping()).unwrap()).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert!(!response.headers().contains_key(header::WWW_AUTHENTICATE));

    // Not even pages of the library itself need this.
    for origin in ["https://evil.example", ORIGIN] {
        let request = post(&authorization).header(header::ORIGIN, origin);
        let response = send(&app, request.body(ping()).unwrap()).await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{origin}");
    }

    // Tells clients that there is no stream to listen to.
    let request = Request::get("/mcp").header(header::AUTHORIZATION, &authorization);
    let response = send(&app, request.body(Body::empty()).unwrap()).await;
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
}

#[tokio::test(flavor = "multi_thread")]
async fn tools_are_described() {
    let state = test_state(test_config()).await;
    let password = app_password(&sign_in(&state, "ada", false).await).await;
    let params = json!({
        "protocolVersion": "2025-06-18",
        "capabilities": {},
        "clientInfo": {"name": "test", "version": "1"},
    });
    let answer = ask(&state, &password, "initialize", params).await;
    assert_eq!(answer["result"]["serverInfo"]["name"], "library");
    assert!(answer["result"]["capabilities"]["tools"].is_object());
    let instructions = answer["result"]["instructions"].as_str().unwrap();
    assert!(instructions.contains("can't change anything"));

    let answer = ask(&state, &password, "tools/list", json!({})).await;
    let tools = answer["result"]["tools"].as_array().unwrap();
    let names: Vec<_> = tools.iter().map(|tool| &tool["name"]).collect();
    assert_eq!(
        names,
        ["get_work", "list_my_loans_and_holds", "search_catalogue"]
    );
    for tool in tools {
        assert_eq!(tool["annotations"]["readOnlyHint"], true, "{tool}");
        assert!(tool["description"].is_string(), "{tool}");
        assert!(tool["outputSchema"].is_object(), "{tool}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn assistants_can_search() {
    let state = test_state(test_config()).await;
    let password = app_password(&sign_in(&state, "ada", false).await).await;
    let (_, emma) = add(&state, "Emma").await;
    for number in 0..24 {
        add(&state, &format!("Volume {number}")).await;
    }

    let found = call(
        &state,
        &password,
        "search_catalogue",
        json!({"query": " emma "}),
    )
    .await;
    assert_eq!(
        found,
        json!({
            "total": 1,
            "page": 1,
            "works": [{
                "id": emma,
                "title": "Emma",
                "contributors": [{"name": "Jane Austen", "role": "author"}],
                "url": format!("http://library.test/works/{emma}"),
            }],
        })
    );

    // Exactly one full page, so there is no next one.
    let arguments = json!({"query": "volume"});
    let found = call(&state, &password, "search_catalogue", arguments).await;
    assert_eq!(found["total"], 24);
    assert_eq!(found.get("next_page"), None);

    let arguments = json!({"query": "austen"});
    let found = call(&state, &password, "search_catalogue", arguments).await;
    assert_eq!(found["total"], 25);
    assert_eq!(found["next_page"], 2);
    let arguments = json!({"query": "austen", "page": 2});
    let found = call(&state, &password, "search_catalogue", arguments).await;
    assert_eq!(found["page"], 2);
    assert_eq!(found["works"].as_array().unwrap().len(), 1);

    let newest = call(&state, &password, "search_catalogue", json!({})).await;
    assert_eq!(newest["works"][0]["title"], "Volume 23");
}

#[tokio::test(flavor = "multi_thread")]
async fn assistants_see_what_their_user_can() {
    let state = test_state(test_config()).await;
    let member = app_password(&sign_in(&state, "ada", false).await).await;
    let librarian = app_password(&sign_in(&state, "lib", true).await).await;
    let (instance, work) = add(&state, "Emma").await;
    add_copy(&state, instance, "mcp-1", "available").await;
    add_copy(&state, instance, "mcp-2", "withdrawn").await;
    let file: Uuid = {
        let conn = &mut *state.db.get().await.unwrap();
        diesel::insert_into(digital_files::table)
            .values((
                digital_files::instance_id.eq(instance),
                digital_files::object_key.eq("mcp/emma.epub"),
                digital_files::version.eq("1"),
                digital_files::size.eq(1_250_000),
                digital_files::media_type.eq("application/epub+zip"),
            ))
            .returning(digital_files::id)
            .get_result(conn)
            .await
            .unwrap()
    };

    let found = call(&state, &member, "get_work", json!({"id": work})).await;
    assert_eq!(
        found,
        json!({
            "id": work,
            "title": "Emma",
            "contributors": [{"name": "Jane Austen", "role": "author"}],
            "subjects": ["Matchmaking"],
            "url": format!("http://library.test/works/{work}"),
            "editions": [{
                "publisher": "Penguin",
                "carriers": ["volume"],
                "identifiers": [{"scheme": "isbn", "value": "9780141439518"}],
                "copies": [{"call_number": "PR4034", "availability": "available"}],
                "files": [{
                    "format": "EPUB",
                    "size": "1.2 MB",
                    "url": format!("http://library.test/files/{file}"),
                }],
            }],
        })
    );

    let found = call(&state, &librarian, "get_work", json!({"id": work})).await;
    let copies = &found["editions"][0]["copies"];
    assert_eq!(copies[0]["barcode"], "mcp-1");
    assert_eq!(copies[1]["availability"], "withdrawn");

    let params = json!({"name": "get_work", "arguments": {"id": Uuid::nil()}});
    let answer = ask(&state, &member, "tools/call", params).await;
    assert_eq!(answer["result"]["isError"], true);
    assert_eq!(
        answer["result"]["content"][0]["text"],
        "There is no work with this ID."
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn assistants_see_only_their_users_loans() {
    let state = test_state(test_config()).await;
    let ada = sign_in(&state, "ada", false).await;
    let bob = sign_in(&state, "bob", false).await;
    let (ada_password, bob_password) = (app_password(&ada).await, app_password(&bob).await);
    let (instance, work) = add(&state, "Emma").await;
    add_copy(&state, instance, "mcp-1", "available").await;
    {
        let conn = &mut *state.db.get().await.unwrap();
        let config = &state.config;
        let lent = date!(2020 - 01 - 01);
        circulation::lend(conn, config, "mcp-1", ada.id, lent)
            .await
            .unwrap();
        circulation::place_hold(conn, config, instance, bob.id, lent)
            .await
            .unwrap();
    }
    let tool = "list_my_loans_and_holds";
    assert_eq!(
        call(&state, &ada_password, tool, json!({})).await,
        json!({
            "loans": [{"work_id": work, "title": "Emma", "due": "2020-01-22", "late": true}],
            "holds": [],
        })
    );
    assert_eq!(
        call(&state, &bob_password, tool, json!({})).await,
        json!({"loans": [], "holds": [{"work_id": work, "title": "Emma"}]})
    );

    {
        let conn = &mut *state.db.get().await.unwrap();
        let today = date!(2020 - 01 - 02);
        circulation::give_back(conn, &state.config, "mcp-1", today)
            .await
            .unwrap();
    }
    let answer = call(&state, &bob_password, tool, json!({})).await;
    assert!(answer["holds"][0]["pickup_by"].is_string(), "{answer}");
}

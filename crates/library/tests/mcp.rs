//! Tests of what AI assistants can do.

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

use app::{AppState, catalogue::Field, router};
use axum::{
    body::Body,
    http::{Request, StatusCode, header},
};
use common::{ORIGIN, Page, add_work, send, sign_in, state_for};
use provider::Provider;
use serde_json::{Value, json};

fn post(authorization: &str) -> axum::http::request::Builder {
    Request::post("/mcp")
        .header(header::HOST, "library.test")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::ACCEPT, "application/json, text/event-stream")
        .header(header::AUTHORIZATION, authorization)
}

async fn ask(state: &AppState, token: &str, method: &str, params: Value) -> Value {
    let body = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
    let request = post(&format!("Bearer {token}"))
        .body(Body::from(body.to_string()))
        .unwrap();
    Page::read(send(&router(state.clone()), request).await)
        .await
        .expect(200)
        .json()
}

/// Returns a tool's answer.
async fn call(state: &AppState, token: &str, tool: &str, arguments: Value) -> Value {
    let answer = ask(
        state,
        token,
        "tools/call",
        json!({"name": tool, "arguments": arguments}),
    )
    .await;
    assert_ne!(answer["result"]["isError"], true, "{answer}");
    answer["result"]["structuredContent"].clone()
}

async fn start() -> (Provider, AppState, String) {
    let provider = Provider::start().await;
    let state = state_for(provider.config().await).await;
    let token = provider.access_token(json!({"scope": "mcp.read"}));
    (provider, state, token)
}

#[tokio::test(flavor = "multi_thread")]
async fn only_tokens_for_assistants_work() {
    let (provider, state, token) = start().await;
    let app = router(state);
    let ping = || Body::from(r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#);

    let response = send(&app, post("Bearer wrong").body(ping()).unwrap()).await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        response.headers()[header::WWW_AUTHENTICATE],
        "Bearer realm=\"Library\", scope=\"mcp.read\""
    );

    let authorization = format!("Bearer {token}");
    let response = send(&app, post(&authorization).body(ping()).unwrap()).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert!(!response.headers().contains_key(header::WWW_AUTHENTICATE));
    // Tokens of reading apps are for something else.
    let reader = format!("Bearer {}", provider.access_token(json!({})));
    let response = send(&app, post(&reader).body(ping()).unwrap()).await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);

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
async fn assistants_see_what_members_can() {
    let (_provider, state, token) = start().await;
    let params = json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "1"}});
    let answer = ask(&state, &token, "initialize", params).await;
    assert_eq!(answer["result"]["serverInfo"]["name"], "library");
    assert!(
        answer["result"]["instructions"]
            .as_str()
            .unwrap()
            .contains("can't change anything")
    );
    let answer = ask(&state, &token, "tools/list", json!({})).await;
    let tools = answer["result"]["tools"].as_array().unwrap();
    assert_eq!(
        tools.iter().map(|tool| &tool["name"]).collect::<Vec<_>>(),
        ["get_work", "search_catalogue"]
    );
    for tool in tools {
        assert_eq!(tool["annotations"]["readOnlyHint"], true, "{tool}");
        assert!(
            tool["description"].is_string() && tool["outputSchema"].is_object(),
            "{tool}"
        );
    }

    let ann = sign_in(&state, "ann", true).await;
    let author = app::graph::Author::staff(ann.id);
    let fields = [
        (Field::Title, "Emma"),
        (Field::Contributors, "Austen, Jane | aut"),
        (Field::Subjects, "Matchmaking"),
        (Field::Publisher, "Penguin"),
        (Field::Carriers, "nc"),
        (Field::Identifiers, "isbn 9780141439518"),
    ];
    let (emma, instance) = add_work(&state, author, &fields, false).await;
    for number in 0..25 {
        add_work(
            &state,
            author,
            &[(Field::Title, &format!("Volume {number}"))],
            false,
        )
        .await;
    }
    ann.api(
        "POST",
        "/api/v1/locations",
        &[],
        json!({"name": "Shelf A", "code": "A"}),
    )
    .await
    .expect(201);
    let copy = json!({"instance": instance, "location": "LOC-A", "barcode": "B1", "note": "Gift of a neighbour"});
    ann.api("POST", "/api/v1/copies", &[], copy)
        .await
        .expect(201);

    let found = call(
        &state,
        &token,
        "search_catalogue",
        json!({"query": " emma "}),
    )
    .await;
    let expected = json!({"total": 1, "works": [{
        "id": emma, "title": "Emma", "creators": "Jane Austen", "summary": "1 on the shelf", "url": format!("{ORIGIN}/id/{emma}"),
    }]});
    assert_eq!(found, expected);
    let first = call(
        &state,
        &token,
        "search_catalogue",
        json!({"query": "volume"}),
    )
    .await;
    assert_eq!(
        (&first["total"], first["works"].as_array().unwrap().len()),
        (&json!(25), 24)
    );
    let rest = call(
        &state,
        &token,
        "search_catalogue",
        json!({"query": "volume", "cursor": first["next"]}),
    )
    .await;
    assert_eq!(
        (rest.get("next"), rest["works"].as_array().unwrap().len()),
        (None, 1)
    );
    let newest = call(&state, &token, "search_catalogue", json!({})).await;
    assert_eq!(newest["works"][0]["title"], "Volume 24");

    let work = call(&state, &token, "get_work", json!({"id": emma})).await;
    assert_eq!(
        work["contributors"],
        json!([{"name": "Jane Austen", "role": "author"}])
    );
    let edition = &work["editions"][0];
    assert_eq!(
        edition["copies"],
        json!([{"location": "Shelf A", "state": "On the shelf"}])
    );
    assert_eq!(
        (&edition["publisher"], &edition["carriers"]),
        (&json!("Penguin"), &json!(["volume"]))
    );
    assert!(!work.to_string().contains("neighbour"));

    // Neither drafts nor hidden works, and no way to tell them apart from nothing
    let draft = ann
        .api(
            "POST",
            "/api/v1/works",
            &[],
            json!({"description": {"title": "Secret"}}),
        )
        .await
        .expect(201)
        .json();
    for id in [draft["id"].clone(), json!("w00000000000")] {
        let answer = ask(
            &state,
            &token,
            "tools/call",
            json!({"name": "get_work", "arguments": {"id": id}}),
        )
        .await;
        assert_eq!(answer["result"]["isError"], true);
        assert_eq!(
            answer["result"]["content"][0]["text"],
            "There is no work with this ID."
        );
    }
}

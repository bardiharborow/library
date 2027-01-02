//! The JSON API. Every request and answer here is checked against the published description.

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

use app::{AppState, catalogue::Field, graph::Author};
use axum::http::header;
use common::{
    Client, ORIGIN, Page, USUAL, add_work, bucket::Bucket, samples, schema::Schemas, sign_in, work,
    world,
};
use serde_json::{Value, json};
use uuid::Uuid;

const CONTRACT: &str = include_str!("../src/routes/openapi.json");

fn contract() -> Value {
    serde_json::from_str(CONTRACT).unwrap()
}

/// Sends a request that keeps to the description, unless it is meant to fail, and checks the answer.
async fn call(
    client: &Client,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: Value,
) -> Page {
    let document = contract();
    let plain = path.split('?').next().unwrap();
    let fits = |template: &str| {
        let (one, other): (Vec<&str>, Vec<&str>) =
            (template.split('/').collect(), plain.split('/').collect());
        one.len() == other.len()
            && one
                .iter()
                .zip(other)
                .all(|(one, other)| *one == "{id}" || *one == other)
    };
    let paths = document["paths"].as_object().unwrap();
    let template = paths
        .keys()
        .find(|template| fits(template))
        .unwrap_or_else(|| panic!("{path} isn't described"));
    let operation = format!(
        "/paths/{}/{}",
        template.replace('/', "~1"),
        method.to_lowercase()
    );
    let described = document
        .pointer(&operation)
        .unwrap_or_else(|| panic!("{method} {path} isn't described"));
    let schemas = Schemas::document(document.clone());
    let page = client.api(method, path, headers, body.clone()).await;
    let status = page.status.as_u16();
    if status < 400 && !body.is_null() {
        let problems = schemas.check(
            &format!("#{operation}/requestBody/content/application~1json/schema"),
            &body,
        );
        assert!(problems.is_empty(), "request {method} {path}: {problems:?}");
    }
    let mut answer = described["responses"]
        .get(status.to_string())
        .unwrap_or_else(|| panic!("{method} {path} gave {status}: {}", page.body));
    let mut place = format!("{operation}/responses/{status}");
    if let Some(reference) = answer["$ref"].as_str() {
        reference.trim_start_matches('#').clone_into(&mut place);
        answer = document.pointer(&place).unwrap();
    }
    for name in answer["headers"]
        .as_object()
        .into_iter()
        .flat_map(serde_json::Map::keys)
    {
        assert!(
            page.headers.contains_key(name.to_lowercase().as_str()),
            "{method} {path} has no {name}"
        );
    }
    let media_type = page
        .headers
        .get(header::CONTENT_TYPE)
        .map(|value| value.to_str().unwrap().to_owned());
    if let Some(media_type) = media_type.filter(|media_type| media_type.contains("json")) {
        let schema = format!("#{place}/content/{}/schema", media_type.replace('/', "~1"));
        let problems = schemas.check(&schema, &page.json());
        assert!(
            problems.is_empty(),
            "{method} {path}: {problems:?}\n{}",
            page.body
        );
    }
    page
}

async fn get(client: &Client, path: &str) -> Value {
    call(client, "GET", path, &[], Value::Null)
        .await
        .expect(200)
        .json()
}

async fn post(client: &Client, path: &str, body: Value) -> Page {
    call(client, "POST", path, &[], body).await
}

async fn people() -> (AppState, Bucket, common::web::Web, Client, Client) {
    let (state, bucket, web) = world().await;
    let (ann, ben) = (
        sign_in(&state, "ann", true).await,
        sign_in(&state, "ben", false).await,
    );
    (state, bucket, web, ann, ben)
}

#[test]
fn every_route_is_described() {
    let source = include_str!("../src/routes/api.rs");
    let (mut routes, mut described) = (Vec::new(), Vec::new());
    // However the source is broken into lines
    let source = source
        .split_whitespace()
        .collect::<String>()
        .replace(",)", ")");
    for route in source.split(".route(\"").skip(1) {
        let (path, methods) = route.split_once("\",").unwrap();
        let (methods, _) = methods.split_once("))").unwrap();
        for method in ["get", "post", "patch", "delete"] {
            if methods.contains(&format!("{method}(")) {
                routes.push(format!("{method} {path}"));
            }
        }
    }
    let document = contract();
    let schemas = Schemas::document(document.clone());
    for (path, operations) in document["paths"].as_object().unwrap() {
        for (method, operation) in operations.as_object().unwrap() {
            described.push(format!("{method} {path}"));
            // The examples fit their own descriptions.
            let place = format!("/paths/{}/{method}", path.replace('/', "~1"));
            let responses = operation["responses"]
                .as_object()
                .unwrap()
                .keys()
                .map(|status| format!("{place}/responses/{status}"));
            for place in responses.chain([format!("{place}/requestBody")]) {
                let content = format!("{place}/content/application~1json");
                if let Some(example) = document.pointer(&format!("{content}/example")) {
                    assert_eq!(
                        schemas.check(&format!("#{content}/schema"), example),
                        Vec::<String>::new(),
                        "{place}"
                    );
                }
            }
        }
    }
    routes.sort();
    described.sort();
    assert_eq!(routes, described);
}

#[tokio::test(flavor = "multi_thread")]
async fn only_people_with_the_right_role_get_in() {
    let (state, _bucket, _web, ann, ben) = people().await;
    let nobody = Client {
        cookie: String::new(),
        ..ben.clone()
    };
    let id = Uuid::new_v4();
    for (path, operations) in contract()["paths"].as_object().unwrap() {
        for (method, operation) in operations.as_object().unwrap() {
            let path = path.replace("{id}", &id.to_string());
            let method = method.to_uppercase();
            let body = if operation.get("requestBody").is_some() {
                json!({})
            } else {
                Value::Null
            };
            call(&nobody, &method, &path, &[], body.clone())
                .await
                .expect(401);
            let for_members = operation["description"] == "For members.";
            let status = call(&ben, &method, &path, &[], body.clone()).await.status;
            assert_eq!(status == 403, !for_members, "{method} {path}: {status}");
            if method != "GET" {
                // Other sites can send neither the header nor the token.
                let stranger = Client {
                    csrf: "x".to_owned(),
                    ..ann.clone()
                };
                call(&stranger, &method, &path, &[], body).await.expect(403);
            }
        }
    }
    let session = get(&ben, "/api/v1/session").await;
    assert_eq!(
        (&session["librarian"], &session["csrfToken"]),
        (&json!(false), &json!(ben.csrf))
    );

    // Mistakes in requests are told apart.
    let text = ann
        .api(
            "POST",
            "/api/v1/locations",
            &[("content-type", "text/plain")],
            Value::Null,
        )
        .await;
    assert_eq!(text.expect(415).json()["code"], "unsupported_type");
    let broken = axum::http::Request::post("/api/v1/locations")
        .header("origin", ORIGIN)
        .header("x-csrf-token", &ann.csrf)
        .header("content-type", "application/json");
    assert_eq!(
        ann.send(broken, "{").await.expect(400).json()["code"],
        "invalid_syntax"
    );
    let wrong = post(&ann, "/api/v1/locations", json!({"name": 1}))
        .await
        .expect(422)
        .json();
    assert_eq!(wrong["errors"][0]["path"], "name");
    let unknown = post(
        &ann,
        "/api/v1/stocktakes",
        json!({"location": "LOC-A", "extra": 1}),
    )
    .await
    .expect(422)
    .json();
    assert!(
        unknown["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains("extra"),
        "{unknown}"
    );
    ann.api(
        "GET",
        "/api/v1/session",
        &[("accept", "text/csv")],
        Value::Null,
    )
    .await
    .expect(406);
    let large = json!({"query": "x".repeat(3 << 20)});
    ann.api("POST", "/api/v1/graph-query", &[], large)
        .await
        .expect(413);
    drop(state);
}

#[tokio::test(flavor = "multi_thread")]
async fn shelves_and_copies() {
    let (state, _bucket, _web, ann, _) = people().await;
    let author = Author::staff(ann.id);
    let (_, instance) = add_work(&state, author, &[(Field::Title, "Emma")], false).await;

    let key = [("idempotency-key", "one")];
    let shelf = json!({"name": "Shelf A", "code": "A"});
    let made = call(&ann, "POST", "/api/v1/locations", &key, shelf.clone())
        .await
        .expect(201);
    let again = call(&ann, "POST", "/api/v1/locations", &key, shelf)
        .await
        .expect(201);
    assert_eq!(
        (made.json(), made.location(), &made.headers["etag"]),
        (again.json(), again.location(), &again.headers["etag"])
    );
    call(
        &ann,
        "POST",
        "/api/v1/locations",
        &key,
        json!({"name": "Shelf B", "code": "B"}),
    )
    .await
    .expect(409);
    let other = post(
        &ann,
        "/api/v1/locations",
        json!({"name": "Shelf B", "code": "B"}),
    )
    .await
    .expect(201)
    .json();

    let place = made.location().to_owned();
    call(&ann, "PATCH", &place, &[], json!({"name": "Shelf C"}))
        .await
        .expect(428);
    call(
        &ann,
        "PATCH",
        &place,
        &[("if-match", "\"99\"")],
        json!({"name": "Shelf C"}),
    )
    .await
    .expect(412);
    call(
        &ann,
        "PATCH",
        &place,
        &[("if-match", "nonsense")],
        json!({"name": "Shelf C"}),
    )
    .await
    .expect(412);
    let tag = made.headers["etag"].to_str().unwrap();
    let changed = call(
        &ann,
        "PATCH",
        &place,
        &[("if-match", tag)],
        json!({"name": "Shelf C"}),
    )
    .await
    .expect(200);
    assert_eq!(
        (&changed.json()["name"], &changed.json()["code"]),
        (&json!("Shelf C"), &json!("A"))
    );
    assert_ne!(changed.headers["etag"], made.headers["etag"]);
    // Nothing can be inside itself.
    let tag = changed.headers["etag"].to_str().unwrap();
    let id = made.json()["id"].clone();
    call(
        &ann,
        "PATCH",
        &place,
        &[("if-match", tag)],
        json!({"parentId": id}),
    )
    .await
    .expect(422);
    assert_eq!(
        get(&ann, "/api/v1/locations").await["locations"]
            .as_array()
            .unwrap()
            .len(),
        2
    );

    let copy = post(
        &ann,
        "/api/v1/copies",
        json!({"instance": instance, "location": "LOC-A", "barcode": "B1"}),
    )
    .await
    .expect(201);
    let copy_id = copy.json()["id"].as_str().unwrap().to_owned();
    assert_eq!(get(&ann, copy.location()).await, copy.json());
    post(
        &ann,
        "/api/v1/copies",
        json!({"instance": instance, "barcode": "B1"}),
    )
    .await
    .expect(422);
    let second = post(
        &ann,
        "/api/v1/copies",
        json!({"instance": instance, "location": "LOC-A", "barcode": "B2"}),
    )
    .await
    .expect(201)
    .json();

    // One is outdated, which doesn't stop the other.
    let version = copy.json()["version"].as_i64().unwrap();
    let rows = json!([{"id": copy_id, "version": version}, {"id": second["id"], "version": 99}]);
    let moved = post(
        &ann,
        "/api/v1/moves",
        json!({"destination": "LOC-B", "copies": rows}),
    )
    .await
    .expect(200)
    .json();
    assert_eq!(moved["results"][0]["problem"], "");
    assert_ne!(moved["results"][1]["problem"], "");
    assert_eq!(
        get(&ann, &format!("/api/v1/copies/{copy_id}")).await["locationId"],
        other["id"]
    );

    // The second copy can't be found, and the first is on the wrong shelf.
    let opened = post(&ann, "/api/v1/stocktakes", json!({"location": "LOC-A"}))
        .await
        .expect(201);
    let (place, id) = (
        opened.location().to_owned(),
        opened.json()["id"].as_str().unwrap().to_owned(),
    );
    let scans = format!("/api/v1/stocktakes/{id}/scans");
    let shelf = post(&ann, &scans, json!({"barcode": made.json()["scanCode"]}))
        .await
        .expect(200)
        .json()["shelf"]
        .clone();
    post(&ann, &scans, json!({"barcode": "B1", "shelf": shelf}))
        .await
        .expect(200);
    let report = get(&ann, &place).await;
    let rows = report["rows"].as_array().unwrap();
    let absent = rows.iter().find(|row| row["finding"] == "absent").unwrap();
    assert_eq!(
        (&absent["copyId"], &absent["correction"]),
        (&second["id"], &json!("missing"))
    );
    assert!(
        rows.iter()
            .any(|row| row["finding"] == "unexpected" && row["barcode"] == "B1")
    );
    let corrections =
        json!({"corrections": [{"id": absent["copyId"], "version": absent["version"]}]});
    let closed = post(
        &ann,
        &format!("/api/v1/stocktakes/{id}/close"),
        corrections.clone(),
    )
    .await
    .expect(200)
    .json();
    assert_eq!(closed["stocktake"]["state"], "closed");
    post(&ann, &format!("/api/v1/stocktakes/{id}/close"), corrections)
        .await
        .expect(409);
    assert_eq!(
        get(
            &ann,
            &format!("/api/v1/copies/{}", second["id"].as_str().unwrap())
        )
        .await["state"],
        "missing"
    );
    assert_eq!(
        get(&ann, &format!("/api/v1/copies/{copy_id}")).await["locationId"],
        other["id"]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn cataloguing_and_searching() {
    let (_state, _bucket, _web, ann, ben) = people().await;
    post(
        &ann,
        "/api/v1/locations",
        json!({"name": "Shelf A", "code": "A"}),
    )
    .await
    .expect(201);
    let emma = json!({
        "publish": true,
        "description": {"title": "Emma", "contributors": [{"name": "Austen, Jane", "role": "aut"}], "languages": ["eng"], "published": "1815"},
        "copies": [{"location": "LOC-A", "barcode": "E1"}, {"location": "LOC-A", "barcode": "E2"}],
    });
    let key = [("idempotency-key", "emma")];
    let made = call(&ann, "POST", "/api/v1/works", &key, emma.clone())
        .await
        .expect(201);
    assert_eq!(
        call(&ann, "POST", "/api/v1/works", &key, emma)
            .await
            .expect(201)
            .json(),
        made.json()
    );
    let (emma, id) = (made.json(), made.json()["id"].as_str().unwrap().to_owned());
    assert_eq!(emma["copies"].as_array().unwrap().len(), 2);
    assert!(emma["job"].is_string(), "{emma}");
    assert_eq!(
        made.headers["etag"].to_str().unwrap(),
        format!("\"{}\"", emma["revision"])
    );

    // Nothing stays of a request that fails in part.
    let bad = json!({"description": {"title": "Persuasion"}, "copies": [{"barcode": "E1"}]});
    post(&ann, "/api/v1/works", bad).await.expect(422);
    post(
        &ann,
        "/api/v1/works",
        json!({"publish": true, "description": {"title": ""}}),
    )
    .await
    .expect(422);
    let wrong = post(
        &ann,
        "/api/v1/works",
        json!({"description": {"title": "X", "languages": ["nonsense"]}}),
    )
    .await
    .expect(422)
    .json();
    assert_eq!(wrong["errors"][0]["path"], "description.languages");
    assert_eq!(get(&ann, "/api/v1/search?q=persuasion").await["total"], 0);

    // The same as statements, with a draft
    let graph = json!({"graph": {
        "create": {"work": {"kind": "work"}, "print": {"kind": "instance", "parent": "urn:new:work"}},
        "add": "<urn:new:work> <http://id.loc.gov/ontologies/bibframe/title> _:t .\n\
            _:t <http://www.w3.org/1999/02/22-rdf-syntax-ns#type> <http://id.loc.gov/ontologies/bibframe/Title> .\n\
            _:t <http://id.loc.gov/ontologies/bibframe/mainTitle> \"Lady Susan\" .",
    }, "copies": [{"instance": "print", "barcode": "L1"}]});
    let susan = post(&ann, "/api/v1/works", graph).await.expect(201).json();
    assert!(susan["instances"]["print"].is_string(), "{susan}");
    let found = get(&ann, "/api/v1/search?q=susan").await;
    assert_eq!(
        (&found["works"][0]["state"], &found["works"][0]["workId"]),
        (&json!("draft"), &susan["id"])
    );
    assert_eq!(get(&ben, "/api/v1/search?q=susan").await["total"], 0);

    let found = get(&ben, "/api/v1/search?q=emma&limit=1").await;
    assert_eq!(
        found["works"][0]["instances"],
        json!([emma["instances"]["edition"]])
    );
    assert_eq!(found["works"][0]["copies"], 2);
    call(&ben, "GET", "/api/v1/search?limit=1000", &[], Value::Null)
        .await
        .expect(422);
    call(
        &ben,
        "GET",
        "/api/v1/search?cursor=nonsense",
        &[],
        Value::Null,
    )
    .await
    .expect(400);

    // Statements, first only checked
    let revision = emma["revision"].as_i64().unwrap();
    let change = |revision: i64, check: bool| {
        let add = format!(
            "<{ORIGIN}/id/{id}> <http://id.loc.gov/ontologies/bibframe/originDate> \"1815\" ."
        );
        json!({"resources": {&id: revision}, "add": add, "explanation": "From the title page", "validateOnly": check,
            "evidence": {"provider": "staff", "sourceIri": "https://example.com/1"}})
    };
    let checked = post(&ann, "/api/v1/changesets", change(revision, true))
        .await
        .expect(200)
        .json();
    assert_eq!(checked["revision"], Value::Null);
    let changed = post(&ann, "/api/v1/changesets", change(revision, false))
        .await
        .expect(200)
        .json();
    assert!(changed["revision"].as_i64() > Some(revision));
    post(&ann, "/api/v1/changesets", change(revision, false))
        .await
        .expect(412);

    let query = json!({"query": "SELECT ?date { ?work bf:originDate ?date }"});
    let table = post(&ann, "/api/v1/graph-query", query.clone())
        .await
        .expect(200);
    assert_eq!(
        table.json()["results"]["bindings"][0]["date"]["value"],
        "1815"
    );
    assert_eq!(table.headers["result-truncated"], "false");
    let csv = call(
        &ann,
        "POST",
        "/api/v1/graph-query",
        &[("accept", "text/csv")],
        query.clone(),
    )
    .await
    .expect(200);
    assert_eq!(csv.body.trim_end(), "date\r\n1815");
    call(
        &ann,
        "POST",
        "/api/v1/graph-query",
        &[("accept", "image/png")],
        query,
    )
    .await
    .expect(406);
    let graph = json!({"query": "CONSTRUCT { ?w bf:originDate ?d } WHERE { ?w bf:originDate ?d }"});
    call(
        &ann,
        "POST",
        "/api/v1/graph-query",
        &[("accept", "text/turtle")],
        graph,
    )
    .await
    .expect(200)
    .assert_contains("bf:originDate \"1815\"");
    post(&ann, "/api/v1/graph-query", json!({"query": "DROP ALL"}))
        .await
        .expect(422);

    let off = json!({"scope": "work", "work": id, "reason": "We only want the printed book."});
    assert_eq!(
        post(&ann, "/api/v1/suppressions", off)
            .await
            .expect(201)
            .json()["version"],
        1
    );
    let never = json!({"scope": "edition", "provider": "gutenberg", "sourceEdition": "158", "reason": "Bad scan"});
    let never = post(&ann, "/api/v1/suppressions", never)
        .await
        .expect(201)
        .json();
    assert_eq!(
        (&never["sourceEdition"], &never["workId"]),
        (&json!("158"), &Value::Null)
    );
    post(
        &ann,
        "/api/v1/suppressions",
        json!({"scope": "edition", "provider": "x", "sourceEdition": "1", "reason": "x"}),
    )
    .await
    .expect(422);
}

#[tokio::test(flavor = "multi_thread")]
async fn lookups_say_what_each_source_did() {
    let (state, _bucket, web, ann, _) = people().await;
    web.set(
        "/w/api.php",
        200,
        "application/json",
        json!({ "query": { "search": [] } }).to_string(),
    );
    web.set("/search.json", 503, "text/plain", "");
    let body = json!({"title": "Emma", "creator": "Austen", "language": "en", "providers": ["openlibrary", "wikidata"]});
    let started = post(&ann, "/api/v1/lookups", body).await.expect(202);
    assert_eq!(started.json()["state"], "queued");
    work(&state, &["lookup"]).await;
    let job = get(&ann, started.location()).await;
    assert_eq!(
        (&job["kind"], &job["state"], &job["canSaveManually"]),
        (&json!("metadata_lookup"), &json!("partial"), &json!(true))
    );
    let sources: Vec<_> = job["sources"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| {
            (
                one["provider"].as_str().unwrap(),
                one["state"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        sources,
        [("openlibrary", "retry_wait"), ("wikidata", "no_match")]
    );
    assert!(!job["nextAttemptAt"].is_null());
    post(&ann, &format!("{}/retry", started.location()), Value::Null)
        .await
        .expect(202);
    for body in [
        json!({"identifier": {"scheme": "isbn", "value": "9780140328722"}}),
        json!({}),
        json!({"title": "Emma", "providers": ["gutenberg"]}),
    ] {
        post(&ann, "/api/v1/lookups", body).await.expect(422);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn files_go_past_the_api() {
    let (state, _bucket, _web, ann, ben) = people().await;
    let send = async |body: Value, content: &[u8]| {
        let made = post(&ann, "/api/v1/uploads", body).await.expect(201);
        let form = made.json()["form"].clone();
        let fields: Vec<(String, String)> =
            serde_json::from_value::<std::collections::BTreeMap<_, _>>(form["fields"].clone())
                .unwrap()
                .into_iter()
                .collect();
        let (status, _) =
            Bucket::send_fields(form["action"].as_str().unwrap(), &fields, content).await;
        assert!((200..300).contains(&status.as_u16()), "{status}");
        made.location().to_owned()
    };
    let csv = b"instance,barcode,location\r\n,X1,A\r\n";
    let body = json!({"purpose": "copies", "mediaType": "text/csv", "size": csv.len(), "fileName": "copies.csv"});
    let key = [("idempotency-key", "one")];
    // The form is a secret, so it is only there once.
    call(&ann, "POST", "/api/v1/uploads", &key, body.clone())
        .await
        .expect(201);
    call(&ann, "POST", "/api/v1/uploads", &key, body.clone())
        .await
        .expect(409)
        .assert_lacks("fields");
    post(
        &ann,
        "/api/v1/uploads",
        json!({"purpose": "copies", "mediaType": "text/csv", "size": 1_u64 << 40}),
    )
    .await
    .expect(422);
    post(
        &ann,
        "/api/v1/uploads",
        json!({"purpose": "copies", "mediaType": "text/csv"}),
    )
    .await
    .expect(422);

    let place = send(body, csv).await;
    let id = place.rsplit('/').next().unwrap().to_owned();
    post(&ann, "/api/v1/imports", json!({"upload": id}))
        .await
        .expect(409);
    let first = post(&ann, &format!("{place}/complete"), Value::Null)
        .await
        .expect(202)
        .json();
    assert_eq!(
        post(&ann, &format!("{place}/complete"), Value::Null)
            .await
            .expect(202)
            .json()["id"],
        first["id"]
    );
    work(&state, USUAL).await;
    assert_eq!(
        post(&ann, &format!("{place}/complete"), Value::Null)
            .await
            .expect(202)
            .json()["id"],
        first["id"]
    );
    get(&ann, &place).await;
    let staged = post(&ann, "/api/v1/imports", json!({"upload": id}))
        .await
        .expect(201);
    assert_eq!(get(&ann, staged.location()).await, staged.json());

    // A description, which has to be confirmed with its digest
    let turtle = samples_turtle();
    let place = send(
        json!({"purpose": "rdf", "mediaType": "text/turtle", "size": turtle.len()}),
        turtle.as_bytes(),
    )
    .await;
    post(&ann, &format!("{place}/complete"), Value::Null)
        .await
        .expect(202);
    work(&state, USUAL).await;
    let staged = post(
        &ann,
        "/api/v1/imports",
        json!({"upload": place.rsplit('/').next().unwrap()}),
    )
    .await
    .expect(201);
    let iri = staged.json()["preview"]["works"][0]["iri"]
        .as_str()
        .unwrap()
        .to_owned();
    let confirm = format!("{}/confirm", staged.location());
    post(
        &ann,
        &confirm,
        json!({"digest": "00", "choices": {&iri: "new"}}),
    )
    .await
    .expect(409);
    assert_eq!(get(&ann, "/api/v1/search?q=persuasion").await["total"], 0);
    let job = post(
        &ann,
        &confirm,
        json!({"digest": staged.json()["digest"], "choices": {&iri: "new"}}),
    )
    .await
    .expect(202);
    work(&state, USUAL).await;
    assert_eq!(get(&ann, job.location()).await["state"], "done");
    let found = get(&ann, "/api/v1/search?q=persuasion").await;
    assert_eq!(found["total"], 1, "{found}");

    // An export is only for the person who asked for it.
    let export = post(&ann, "/api/v1/exports", json!({"kind": "turtle"}))
        .await
        .expect(202);
    let content = format!("{}/content", export.location());
    call(&ann, "GET", &content, &[], Value::Null)
        .await
        .expect(409);
    work(&state, USUAL).await;
    get(&ann, export.location()).await;
    let link = call(&ann, "GET", &content, &[], Value::Null)
        .await
        .expect(302);
    assert_eq!(link.headers["cache-control"], "private, no-store");
    let text = reqwest::get(link.location())
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(text.contains("Persuasion"), "{text}");
    let cyd = sign_in(&state, "cyd", true).await;
    call(&cyd, "GET", &content, &[], Value::Null)
        .await
        .expect(404);

    // A book
    let (_, instance) = add_work(
        &state,
        Author::staff(ann.id),
        &[(Field::Title, "Emma"), (Field::Carriers, "cr")],
        true,
    )
    .await;
    let epub = samples::epub("Emma", "en", &[]);
    let place = send(json!({"purpose": "book", "mediaType": "application/epub+zip", "size": epub.len(), "instance": instance}), &epub).await;
    post(&ann, &format!("{place}/complete"), Value::Null)
        .await
        .expect(202);
    work(&state, USUAL).await;
    let upload = get(&ann, &place).await;
    if upload["state"] == "needs_review" {
        // EPUBCheck isn't installed here, which someone has to accept.
        ann.post(
            &format!("/uploads/{}", upload["id"].as_str().unwrap()),
            &[("action", "accept")],
        )
        .await
        .expect(303);
        work(&state, USUAL).await;
    }
    let file = get(&ann, &place).await["result"]
        .as_str()
        .unwrap()
        .to_owned();
    call(
        &ben,
        "GET",
        &format!("/api/v1/assets/{file}/content"),
        &[],
        Value::Null,
    )
    .await
    .expect(302);
    call(
        &ben,
        "GET",
        "/api/v1/assets/f00000000000/content",
        &[],
        Value::Null,
    )
    .await
    .expect(404);
}

fn samples_turtle() -> String {
    "@prefix bf: <http://id.loc.gov/ontologies/bibframe/> .
    <https://example.com/w> a bf:Work, bf:Text ; bf:title [ a bf:Title ; bf:mainTitle \"Persuasion\" ] ; bf:hasInstance <https://example.com/i> .
    <https://example.com/i> a bf:Instance, bf:Print ; bf:instanceOf <https://example.com/w> ; bf:title [ a bf:Title ; bf:mainTitle \"Persuasion\" ] ."
        .to_owned()
}

//! The same journey as in `files.rs`, but with a real S3 service instead of a stand-in.
//!
//! Not part of the usual tests, because it needs the service from `compose.yaml`:
//! `docker compose up -d --wait && cargo test --test s3 -- --ignored`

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

use std::{sync::Arc, time::Duration};

use app::{
    backup,
    catalogue::Field,
    config::{BackupConfig, StorageConfig},
    files::{
        assets,
        uploads::{self, NewUpload, Purpose},
    },
    graph::Author,
    s3::S3,
};
use axum::http::Method;
use common::{USUAL, add_user, add_work, bucket::Bucket, samples, state_for, test_config, work};
use diesel_async::AsyncConnection;
use object_store::{StaticCredentialProvider, aws::AwsCredential};
use url::Url;

fn setting(name: &str, default: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| default.to_owned())
}

/// A library that uses the buckets `books` and `backups` of the service.
async fn library() -> app::AppState {
    let endpoint: Url = setting("TEST_S3_URL", "http://localhost:8333")
        .parse()
        .unwrap();
    let (id, secret) = (
        setting("TEST_S3_KEY_ID", "library"),
        setting("TEST_S3_SECRET", "library-secret"),
    );
    let storage = StorageConfig {
        bucket: "books".to_owned(),
        endpoint: Some(endpoint.clone()),
        region: "us-east-1".to_owned(),
        path_style: true,
        encryption: None,
        download_link: Duration::from_secs(300),
        upload_form: Duration::from_mins(15),
        max_book: 10_000_000,
        max_cover: 1_000_000,
        key_files: None,
    };
    let mut config = test_config().await;
    config.storage = Some(storage.clone());
    config.processor.program = Some(env!("CARGO_BIN_EXE_server").into());
    config.backup = Some(BackupConfig {
        bucket: "backups".to_owned(),
        endpoint: Some(endpoint),
        region: "us-east-1".to_owned(),
        path_style: true,
        access_key: id.clone(),
        secret_key: secret.clone(),
        key: [9; 32],
        keep_days: 30,
    });
    let mut state = state_for(config).await;
    let credentials = Arc::new(StaticCredentialProvider::new(AwsCredential {
        key_id: id,
        secret_key: secret,
        token: None,
    }));
    state.s3 = Some(S3::with_credentials(&storage, credentials, state.http.clone()).unwrap());
    state
}

#[ignore = "needs the S3 service from compose.yaml"]
#[tokio::test(flavor = "multi_thread")]
async fn files_survive_a_round_trip_through_a_real_service() {
    let state = library().await;
    let conn = &mut *state.db.get().await.unwrap();
    let user = add_user(conn, "librarian").await;
    let fields: &[(Field, &str)] = &[(Field::Title, "Emma"), (Field::Carriers, "cr")];
    let (emma, instance) = add_work(&state, Author::staff(user), fields, true).await;
    let pdf = samples::pdf("");
    let new = NewUpload {
        purpose: Purpose::Book,
        media_type: "application/pdf".to_owned(),
        instance: Some(instance),
        file_name: "emma.pdf".to_owned(),
        size: Some(pdf.len() as u64),
    };
    let (upload, form) = uploads::request(&state, conn, user, &new, true)
        .await
        .unwrap();

    // The form only allows what it was made for.
    let (status, _) = Bucket::send(&form, &pdf[1..]).await;
    assert!(status.is_client_error(), "a file of another size: {status}");
    let mut fields: Vec<(String, String)> = form
        .fields
        .iter()
        .map(|(name, value)| ((*name).to_owned(), value.clone()))
        .collect();
    for (name, value) in &mut fields {
        if name == "key" {
            "objects/elsewhere".clone_into(value);
        }
    }
    let (status, _) = Bucket::send_fields(form.action.as_str(), &fields, &pdf).await;
    assert!(status.is_client_error(), "another key: {status}");

    let (status, location) = Bucket::send(&form, &pdf).await;
    assert_eq!(status, 303);
    assert!(location.unwrap().contains(&upload.id.to_string()));
    uploads::sent(conn, upload.id).await.unwrap();
    work(&state, USUAL).await;
    let done = uploads::get(conn, upload.id).await.unwrap();
    if done.state == "needs_review" {
        conn.transaction(async |conn| uploads::accept(conn, upload.id, user).await)
            .await
            .unwrap();
        work(&state, USUAL).await;
    }
    let done = uploads::get(conn, upload.id).await.unwrap();
    assert_eq!(done.state, "accepted", "{done:?}");

    let file = assets::of_work(conn, &emma, false).await.unwrap().remove(0);
    let url = assets::link(&state, conn, &file.id, &Method::GET, false)
        .await
        .unwrap();
    let response = reqwest::get(url.clone()).await.unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers()["content-type"], "application/pdf");
    let name = response.headers()["content-disposition"].to_str().unwrap();
    assert!(name.contains("Emma"), "{name}");
    assert_eq!(response.bytes().await.unwrap(), pdf);
    let part = reqwest::Client::new()
        .get(url.clone())
        .header("range", "bytes=0-3")
        .send()
        .await
        .unwrap();
    assert_eq!(part.status(), 206);
    assert_eq!(part.bytes().await.unwrap(), &pdf[..4]);
    let forged = url.as_str().replace("X-Amz-Expires=", "X-Amz-Expires=1");
    assert_eq!(reqwest::get(forged).await.unwrap().status(), 403);

    // The backup is in the other bucket, and leads to the same file in an empty library.
    backup::now(&state).await.unwrap();
    let fresh = library().await;
    let restored = backup::restore(&fresh, None).await.unwrap();
    assert!(
        restored.missing.is_empty() && restored.files > 0,
        "{restored:?}"
    );
    let conn = &mut *fresh.db.get().await.unwrap();
    backup::open(conn).await.unwrap();
    let url = assets::link(&fresh, conn, &file.id, &Method::GET, false)
        .await
        .unwrap();
    assert_eq!(reqwest::get(url).await.unwrap().bytes().await.unwrap(), pdf);
}

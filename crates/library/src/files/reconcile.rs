//! Compares the bucket with the database every day: deletes what nothing refers to, and notices what
//! has gone missing.

use std::collections::HashSet;

use anyhow::Context;
use serde_json::json;
use time::OffsetDateTime;
use uuid::Uuid;

use super::intake::fetch;
use crate::{AppState, backup, jobs::Lease, s3::hex, sql::sql};

const KEEP_LEFTOVERS: time::Duration = time::Duration::hours(24);

#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Result {
    pub deleted: usize,
    pub missing: usize,
    pub repaired: usize,
    pub unfinished: usize,
}

/// Every object that something refers to, as its key and version.
const REFERENCED: &str = "SELECT jsonb_build_array(object_key, s3_version) FROM asset_versions WHERE purged_at IS NULL
    UNION ALL SELECT jsonb_build_array(object_key, s3_version) FROM covers
    UNION ALL SELECT jsonb_build_array(object_key, s3_version) FROM exports WHERE expires_at > now() AND object_key IS NOT NULL
    UNION ALL SELECT jsonb_build_array(object_key, s3_version) FROM uploads
        WHERE state IN ('checking', 'needs_review') AND s3_version IS NOT NULL
    UNION ALL SELECT jsonb_build_array(object_key, s3_version) FROM acquisitions
        WHERE state IN ('quarantined', 'verified') AND s3_version IS NOT NULL";

pub async fn run(state: &AppState, lease: &Lease) -> anyhow::Result<Result> {
    let bucket = state.bucket()?;
    let mut conn = state.db.get().await?;
    let mut result = Result::default();
    let old = OffsetDateTime::now_utc() - KEEP_LEFTOVERS;
    let mut present = HashSet::new();
    for prefix in ["quarantine/", "objects/", "derivatives/", "exports/"] {
        let objects = bucket.versions(prefix).await?;
        // Read after the list, so that nothing that was added in between looks unused.
        let referenced: HashSet<(String, String)> = sql(REFERENCED)
            .values(&mut conn)
            .await?
            .into_iter()
            .collect();
        for object in objects {
            let name = (object.key, object.version);
            if referenced.contains(&name) {
                present.insert(name);
            } else if object.modified < old {
                lease.renew(&mut conn).await?;
                bucket.delete(&name.0, &name.1).await?;
                // Leftovers that never belonged to a file aren't worth a record.
                if prefix == "objects/" {
                    sql("INSERT INTO deletions (object_key, s3_version, reason) VALUES ($1, $2, 'unreferenced')")
                        .bind(&name.0)
                        .bind(&name.1)
                        .run(&mut conn)
                        .await?;
                }
                result.deleted += 1;
            }
        }
    }
    result.unfinished = bucket.abort_old_uploads(old).await?;
    let needed: Vec<(Uuid, String, String)> = sql(
        "SELECT jsonb_build_array(id, object_key, s3_version) FROM asset_versions WHERE purged_at IS NULL AND intact",
    )
    .values(&mut conn)
    .await?;
    for (id, key, version) in needed {
        if !present.contains(&(key, version)) {
            result.missing += 1;
            mark_damaged(state, id).await?;
        }
    }
    Ok(result)
}

/// Stops handing out a file whose object is gone or has changed, and asks for the same one from the
/// backup.
pub async fn mark_damaged(state: &AppState, version: Uuid) -> anyhow::Result<()> {
    let mut conn = state.db.get().await?;
    sql("UPDATE asset_versions SET intact = false WHERE id = $1")
        .bind(version)
        .run(&mut conn)
        .await?;
    tracing::error!(%version, "a file is missing from the bucket or damaged");
    let job = crate::jobs::New::of("repair", json!({ "version": version }))
        .once(format!("repair:{version}"));
    crate::jobs::enqueue(&mut conn, &job).await?;
    Ok(())
}

/// Reads a few files again, those that weren't read for the longest time.
pub async fn verify(state: &AppState, limit: i64) -> anyhow::Result<usize> {
    let mut conn = state.db.get().await?;
    let files: Vec<(Uuid, String, String, u64, String)> = sql(
        "SELECT jsonb_build_array(id, object_key, s3_version, size, encode(sha256, 'hex')) FROM asset_versions
        WHERE intact AND purged_at IS NULL AND verified_at < now() - interval '30 days'
        ORDER BY verified_at LIMIT $1",
    )
    .bind(limit)
    .values(&mut conn)
    .await?;
    let mut bad = 0;
    for (id, key, version, size, sha256) in files {
        match fetch(state.bucket()?, &key, &version, size).await {
            Ok(fetched) if hex(&fetched.sha256) == sha256 => {
                sql("UPDATE asset_versions SET verified_at = now() WHERE id = $1")
                    .bind(id)
                    .run(&mut conn)
                    .await?;
            }
            Ok(_) => {
                bad += 1;
                mark_damaged(state, id).await?;
            }
            Err(error) if error.is::<crate::s3::Missing>() => {
                bad += 1;
                mark_damaged(state, id).await?;
            }
            // An outage says nothing about the file.
            Err(error) => return Err(error),
        }
    }
    Ok(bad)
}

/// Puts back exactly the bytes that a file had, if a backup has them.
pub async fn repair(state: &AppState, version: Uuid) -> anyhow::Result<bool> {
    let mut conn = state.db.get().await?;
    let row: Option<(String, String, u64, String)> = sql(
        "SELECT jsonb_build_array(object_key, encode(sha256, 'hex'), size, media_type) FROM asset_versions
        JOIN assets ON assets.id = asset_id WHERE asset_versions.id = $1 AND NOT intact AND purged_at IS NULL",
    )
    .bind(version)
    .value(&mut conn)
    .await?;
    let Some((key, sha256, size, media_type)) = row else {
        return Ok(true);
    };
    let Some(content) = backup::read_object(state, &sha256, size).await? else {
        return Ok(false);
    };
    let s3_version = state
        .bucket()?
        .put(
            &key,
            content.into(),
            size,
            &media_type,
            &crate::auth::hex(&sha256),
        )
        .await?;
    sql("UPDATE asset_versions SET intact = true, s3_version = $2, verified_at = now() WHERE id = $1")
        .bind(version)
        .bind(s3_version)
        .run(&mut conn)
        .await?;
    Ok(true)
}

/// Deletes a withdrawn file for good, with everything made from it.
pub async fn purge(state: &AppState, lease: &Lease) -> anyhow::Result<usize> {
    let text = |name: &str| {
        lease
            .payload
            .get(name)
            .and_then(|value| value.as_str())
            .map(str::to_owned)
    };
    let asset = text("asset").context("no asset")?;
    let reason = text("reason").unwrap_or_default();
    let bucket = state.bucket()?;
    let mut conn = state.db.get().await?;
    let withdrawn: Option<bool> = sql("SELECT state = 'withdrawn' FROM assets WHERE id = $1")
        .bind(&asset)
        .value(&mut conn)
        .await?;
    anyhow::ensure!(withdrawn == Some(true), "the file isn’t withdrawn any more");
    // So that nobody can give it back while this runs.
    sql("UPDATE asset_versions SET purged_at = now() WHERE asset_id = $1")
        .bind(&asset)
        .run(&mut conn)
        .await?;
    sql("UPDATE covers SET active = false WHERE asset_id = $1")
        .bind(&asset)
        .run(&mut conn)
        .await?;
    let mut deleted = 0;
    for prefix in [format!("objects/{asset}/"), format!("derivatives/{asset}/")] {
        for object in bucket.versions(&prefix).await? {
            bucket.delete(&object.key, &object.version).await?;
            sql(
                "INSERT INTO deletions (object_key, s3_version, sha256, reason, actor)
                VALUES ($1, $2, (SELECT sha256 FROM asset_versions WHERE object_key = $1), $3, $4)",
            )
            .bind(&object.key)
            .bind(&object.version)
            .bind(&reason)
            .bind(lease.created_by)
            .run(&mut conn)
            .await?;
            deleted += 1;
        }
    }
    Ok(deleted)
}

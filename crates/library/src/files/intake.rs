//! What the worker does with files that arrive.

use std::path::Path;

use anyhow::{Context, bail, ensure};
use base64::{Engine, prelude::BASE64_STANDARD};
use diesel_async::AsyncConnection;
use futures_util::StreamExt;
use serde_json::json;
use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;
use time::OffsetDateTime;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::{Duration, timeout},
};
use uuid::Uuid;

use super::{
    assets::{self, Source, Stored, StoredCover},
    uploads::{self, Purpose, Upload},
};
use crate::{
    AppError, AppState,
    catalogue::import,
    graph::{Author, random_id},
    inventory::batch::{self, Batch},
    jobs::{Lease, Outcome},
    processor::{self, Kind, Picture, Report},
    s3::{S3, hex},
    sql::sql,
};

/// A copy of an object to look at, which is deleted when this is dropped.
pub struct Fetched {
    pub file: NamedTempFile,
    pub size: u64,
    pub sha256: Vec<u8>,
}

/// Reads one version of an object, and stops if it is larger than it should be.
pub async fn fetch(bucket: &S3, key: &str, version: &str, limit: u64) -> anyhow::Result<Fetched> {
    let file = NamedTempFile::new()?;
    let mut writer = tokio::fs::File::create(file.path()).await?;
    let (mut size, mut hasher) = (0, Sha256::new());
    let mut content = Box::pin(bucket.get(key, version).await?);
    while let Some(chunk) = content.next().await {
        let chunk = chunk?;
        size += u64::try_from(chunk.len())?;
        ensure!(size <= limit, "the object is larger than {limit} bytes");
        hasher.update(&chunk);
        writer.write_all(&chunk).await?;
    }
    writer.flush().await?;
    Ok(Fetched {
        file,
        size,
        sha256: hasher.finalize().to_vec(),
    })
}

/// What a scanner for malware says: `clean`, `infected`, `off` or, if it doesn't answer, `skipped`.
pub async fn scan(clamd: Option<&str>, file: &Path) -> &'static str {
    let Some(address) = clamd else { return "off" };
    match timeout(Duration::from_secs(300), ask_scanner(address, file)).await {
        Ok(Ok(true)) => "clean",
        Ok(Ok(false)) => "infected",
        Ok(Err(error)) => {
            tracing::warn!(error = ?error, "the malware scanner failed, so a scan was put off");
            "skipped"
        }
        Err(_) => {
            tracing::warn!("the malware scanner was too slow, so a scan was put off");
            "skipped"
        }
    }
}

async fn ask_scanner(address: &str, file: &Path) -> anyhow::Result<bool> {
    let mut scanner = timeout(Duration::from_secs(10), TcpStream::connect(address)).await??;
    scanner.write_all(b"zINSTREAM\0").await?;
    let mut file = tokio::fs::File::open(file).await?;
    let mut buffer = vec![0; 64 << 10];
    loop {
        let length = file.read(&mut buffer).await?;
        scanner
            .write_all(&u32::try_from(length)?.to_be_bytes())
            .await?;
        // A chunk without any bytes is the end.
        let Some(chunk) = buffer.get(..length).filter(|chunk| !chunk.is_empty()) else {
            break;
        };
        scanner.write_all(chunk).await?;
    }
    let mut answer = String::new();
    scanner.take(4096).read_to_string(&mut answer).await?;
    let answer = answer.trim_end_matches('\0').trim();
    if answer.ends_with("OK") {
        Ok(true)
    } else if answer.ends_with("FOUND") {
        Ok(false)
    } else {
        bail!("unexpected answer: {answer}")
    }
}

/// Copies a file that passed every check to its final place, and makes sure that the copy is right.
pub async fn keep(
    bucket: &S3,
    from: (&str, &str),
    fetched: (u64, &[u8]),
    asset: &str,
    media_type: &str,
    report: &Report,
    scan: &str,
) -> anyhow::Result<Stored> {
    let version = Uuid::new_v4();
    let key = format!("objects/{asset}/{version}");
    let s3_version = bucket.copy(from.0, from.1, &key, media_type).await?;
    let copy = fetch(bucket, &key, &s3_version, fetched.0).await?;
    ensure!(
        (copy.size, copy.sha256.as_slice()) == fetched,
        "the copy differs from the original"
    );
    let cover = match &report.picture {
        Some(picture) => Some(keep_picture(bucket, asset, picture).await?),
        None => None,
    };
    Ok(Stored {
        asset: asset.to_owned(),
        version,
        key,
        s3_version,
        size: copy.size,
        sha256: copy.sha256,
        media_type: media_type.to_owned(),
        checks: serde_json::to_value(report.without_picture())?,
        scan: scan.to_owned(),
        cover,
    })
}

pub async fn keep_picture(
    bucket: &S3,
    folder: &str,
    picture: &Picture,
) -> anyhow::Result<StoredCover> {
    let jpeg = BASE64_STANDARD.decode(&picture.jpeg)?;
    let (size, sha256) = (u64::try_from(jpeg.len())?, Sha256::digest(&jpeg).to_vec());
    let key = format!("derivatives/{folder}/{}/cover", Uuid::new_v4());
    let s3_version = bucket
        .put(&key, jpeg.into(), size, "image/jpeg", &sha256)
        .await?;
    Ok(StoredCover {
        key,
        s3_version,
        size,
        sha256,
        width: picture.width,
        height: picture.height,
    })
}

/// Looks at a file that staff sent.
pub async fn run(state: &AppState, lease: &Lease) -> anyhow::Result<Outcome> {
    let id: Uuid =
        serde_json::from_value(lease.payload.get("upload").cloned().unwrap_or_default())?;
    let bucket = state.bucket()?;
    let mut conn = state.db.get().await?;
    let mut upload = uploads::get(&mut conn, id).await?;
    if !matches!(upload.state.as_str(), "pending" | "checking") {
        return Ok(Outcome::Done(json!({ "state": upload.state })));
    }
    drop(conn);

    if upload.s3_version.is_none() {
        // The first one counts, whatever was sent with the same form later.
        let versions = bucket.versions(&upload.object_key).await?;
        let first = versions
            .into_iter()
            .filter(|object| object.key == upload.object_key && !object.delete_marker)
            .min_by_key(|object| object.modified);
        let Some(first) = first else {
            if OffsetDateTime::now_utc() > upload.expires_at + time::Duration::minutes(10) {
                return end(
                    state,
                    lease,
                    &upload,
                    "expired",
                    "The form wasn’t used in time.",
                    None,
                )
                .await;
            }
            // The regular check looks again.
            return Ok(Outcome::Done(json!({ "state": "pending" })));
        };
        let mut conn = state.db.get().await?;
        sql("UPDATE uploads SET s3_version = $2, state = 'checking', size = $3 WHERE id = $1 AND s3_version IS NULL")
            .bind(id)
            .bind(&first.version)
            .bind(i64::try_from(first.size)?)
            .run(&mut conn)
            .await?;
        upload = uploads::get(&mut conn, id).await?;
        if first.size > upload.max_size
            || upload.declared_size.is_some_and(|size| size != first.size)
        {
            let reason = format!(
                "The file has {} bytes, which isn’t what was announced.",
                first.size
            );
            return end(state, lease, &upload, "rejected", &reason, None).await;
        }
    }
    let version = upload
        .s3_version
        .clone()
        .context("the upload has no version")?;
    let fetched = fetch(bucket, &upload.object_key, &version, upload.max_size).await?;
    match upload.purpose {
        Purpose::Book | Purpose::Cover => {
            check_file(state, lease, &upload, &version, &fetched).await
        }
        Purpose::Rdf | Purpose::Copies | Purpose::Moves => {
            stage(state, lease, &upload, &fetched).await
        }
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "the rules read best in the order in which they apply"
)]
async fn check_file(
    state: &AppState,
    lease: &Lease,
    upload: &Upload,
    version: &str,
    fetched: &Fetched,
) -> anyhow::Result<Outcome> {
    let bucket = state.bucket()?;
    let path = fetched.file.path();
    let accepted = upload.warnings_accepted_by.is_some();
    // Warnings that someone accepted were about these very bytes.
    ensure!(
        !accepted || upload.sha256_hex.as_deref() == Some(&hex(&fetched.sha256)),
        "the file changed after it was checked"
    );
    let scan = scan(state.config.processor.clamd.as_deref(), path).await;
    if scan == "infected" {
        return end(
            state,
            lease,
            upload,
            "rejected",
            "The scanner found malware in the file.",
            None,
        )
        .await;
    }
    let report = match &upload.report {
        Some(report) if accepted => serde_json::from_value(report.clone())?,
        _ => {
            let kind = Kind::of(&upload.media_type).context("unknown type")?;
            processor::check(&state.config.processor, &state.http, kind, path).await?
        }
    };
    if !report.problem.is_empty() {
        return end(
            state,
            lease,
            upload,
            "rejected",
            &report.problem,
            Some(&report),
        )
        .await;
    }
    let mut conn = state.db.get().await?;
    let mut shown = report.clone();
    if upload.purpose == Purpose::Book {
        let duplicates: Vec<String> = sql(
            "SELECT DISTINCT coalesce(title, work_id) FROM asset_versions JOIN assets ON assets.id = asset_id
            JOIN items ON items.id = item_id JOIN instances ON instances.id = instance_id
            LEFT JOIN search_documents USING (work_id) WHERE sha256 = $1 AND assets.state = 'active'",
        )
        .bind(fetched.sha256.clone())
        .values(&mut conn)
        .await?;
        shown.warnings.extend(
            duplicates
                .iter()
                .map(|title| format!("The library already has the same file, for “{title}”.")),
        );
    }
    if !accepted && !shown.warnings.is_empty() {
        sql("UPDATE uploads SET state = 'needs_review', report = $2, sha256 = $3, scan = $4 WHERE id = $1 AND state = 'checking'")
            .bind(upload.id)
            .bind(serde_json::to_value(&shown)?)
            .bind(fetched.sha256.clone())
            .bind(scan)
            .run(&mut conn)
            .await?;
        return Ok(Outcome::Done(json!({ "state": "needs_review" })));
    }

    let instance = upload
        .instance_id
        .clone()
        .context("the upload is for no edition")?;
    let author = upload.actor.map_or(Author::system("system"), Author::staff);
    let origin = &state.config.public_url;
    if upload.purpose == Purpose::Cover {
        let cover = keep_picture(
            bucket,
            &random_id(12),
            report.picture.as_ref().context("no picture")?,
        )
        .await?;
        conn.transaction(async |conn| {
            lease.check(conn).await?;
            let id = assets::set_cover(conn, &instance, None, &cover).await?;
            finish(conn, upload, &id.to_string(), scan, &fetched.sha256).await
        })
        .await?;
        return Ok(Outcome::Done(json!({ "state": "accepted" })));
    }
    let asset = assets::place(&mut conn, &instance, &upload.media_type).await?;
    let from = (upload.object_key.as_str(), version);
    let stored = keep(
        bucket,
        from,
        (fetched.size, &fetched.sha256),
        &asset,
        &upload.media_type,
        &report,
        scan,
    )
    .await?;
    conn.transaction(async |conn| {
        lease.check(conn).await?;
        let source = Source {
            origin: "upload",
            edition: "",
            revision: "",
            evidence: None,
        };
        assets::publish(
            conn,
            origin,
            author,
            &state.config.library_name,
            &instance,
            &stored,
            source,
        )
        .await?;
        finish(conn, upload, &asset, scan, &fetched.sha256).await
    })
    .await?;
    Ok(Outcome::Done(
        json!({ "state": "accepted", "asset": asset }),
    ))
}

async fn finish(
    conn: &mut diesel_async::AsyncPgConnection,
    upload: &Upload,
    result: &str,
    scan: &str,
    sha256: &[u8],
) -> Result<(), AppError> {
    let changed = sql("UPDATE uploads SET state = 'accepted', reason = '', result = $2, report = report - 'picture', scan = $3, sha256 = $4
        WHERE id = $1 AND state = 'checking'")
    .bind(upload.id)
    .bind(result)
    .bind(scan)
    .bind(sha256.to_vec())
    .run(conn)
    .await?;
    if changed == 1 {
        Ok(())
    } else {
        Err(AppError::Conflict(
            "The upload was already decided.".to_owned(),
        ))
    }
}

async fn end(
    state: &AppState,
    lease: &Lease,
    upload: &Upload,
    to: &str,
    reason: &str,
    report: Option<&Report>,
) -> anyhow::Result<Outcome> {
    let report = report
        .map(|report| serde_json::to_value(report.without_picture()))
        .transpose()?;
    let mut conn = state.db.get().await?;
    conn.transaction(async |conn| {
        lease.check(conn).await?;
        sql("UPDATE uploads SET state = $2, reason = $3, report = nullif($4, 'null'::jsonb) WHERE id = $1 AND state IN ('pending', 'checking')")
            .bind(upload.id)
            .bind(to)
            .bind(reason)
            .bind(report.unwrap_or_default())
            .run(conn)
            .await
    })
    .await?;
    Ok(Outcome::Done(json!({ "state": to })))
}

/// Reads a list or a description, for someone to look at before anything happens.
async fn stage(
    state: &AppState,
    lease: &Lease,
    upload: &Upload,
    fetched: &Fetched,
) -> anyhow::Result<Outcome> {
    let content = tokio::fs::read(fetched.file.path()).await?;
    let mut conn = state.db.get().await?;
    let staged = conn
        .transaction(async |conn| {
            lease.check(conn).await?;
            let id = match upload.purpose {
                Purpose::Copies => {
                    batch::stage(conn, Batch::Copies, &content, upload.actor).await?
                }
                Purpose::Moves => batch::stage(conn, Batch::Moves, &content, upload.actor).await?,
                _ => {
                    import::stage(
                        conn,
                        &state.config.public_url,
                        &content,
                        &upload.media_type,
                        "",
                        upload.actor,
                    )
                    .await?
                }
            };
            finish(conn, upload, &id.to_string(), "off", &fetched.sha256).await?;
            Ok::<_, AppError>(id)
        })
        .await;
    match staged {
        Ok(id) => Ok(Outcome::Done(json!({ "state": "accepted", "import": id }))),
        Err(AppError::Invalid { message, fields }) => {
            let reasons: Vec<&str> = fields.iter().map(|field| field.message.as_str()).collect();
            let reason = if reasons.is_empty() {
                message
            } else {
                reasons.join(" ")
            };
            end(state, lease, upload, "rejected", &reason, None).await
        }
        Err(error) => Err(error.into()),
    }
}

/// Scans files that couldn't be scanned before. One with a threat is withheld at once.
pub async fn rescan(state: &AppState, limit: i64) -> anyhow::Result<usize> {
    let Some(clamd) = state.config.processor.clamd.as_deref() else {
        return Ok(0);
    };
    let mut conn = state.db.get().await?;
    let waiting: Vec<(Uuid, String, String, u64)> = sql(
        "SELECT jsonb_build_array(id, object_key, s3_version, size) FROM asset_versions
        WHERE scan = 'skipped' AND purged_at IS NULL AND intact ORDER BY created_at LIMIT $1",
    )
    .bind(limit)
    .values(&mut conn)
    .await?;
    let mut done = 0;
    for (id, key, version, size) in waiting {
        let fetched = fetch(state.bucket()?, &key, &version, size).await?;
        let result = scan(Some(clamd), fetched.file.path()).await;
        if result == "skipped" {
            break;
        }
        sql("UPDATE asset_versions SET scan = $2 WHERE id = $1")
            .bind(id)
            .bind(result)
            .run(&mut conn)
            .await?;
        if result == "infected" {
            sql("UPDATE assets SET state = 'withheld', reason = 'The scanner found malware.' WHERE active_version = $1")
                .bind(id)
                .run(&mut conn)
                .await?;
            tracing::error!(version = %id, "malware was found in a file that members could download");
        }
        done += 1;
    }
    Ok(done)
}

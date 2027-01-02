//! Backups of the database and of every file, in another bucket and encrypted with a key that only the
//! operator has. A restored library doesn't serve anyone until a librarian has looked at it.

use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    io::{Read, Write},
    path::Path,
};

use aes_gcm::{
    Aes256Gcm, Key,
    aead::{Aead, KeyInit, Nonce, Payload},
};
use anyhow::{Context, anyhow, bail, ensure};
use diesel_async::AsyncPgConnection;
use futures_util::{StreamExt, TryStreamExt, pin_mut};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tempfile::{NamedTempFile, TempDir};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use tokio::io::AsyncWriteExt;
use tokio_postgres::{Client, SimpleQueryMessage};
use tokio_util::io::ReaderStream;
use uuid::Uuid;

use crate::{
    AppError, AppState, Config,
    catalogue::search,
    db,
    files::intake::{Fetched, fetch},
    jobs::{self, Lease, Outcome},
    s3::{S3, hex},
    sql::sql,
};

/// Sign-ins and devices, so that nobody can use an old one after restoring, and what is worthless later.
const LEFT_OUT: [&str; 8] = [
    "sessions",
    "devices",
    "grants",
    "failed_attempts",
    "idempotency_keys",
    "provider_cache",
    "search_documents",
    "search_names",
];
/// The setting that keeps a restored library closed
pub const CLOSED: &str = "closed";
const CHUNK: usize = 1 << 20;

/// What a backup contains, and when it was made.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub id: Uuid,
    /// The state that restoring leads to
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
    pub migrations: Vec<String>,
    /// Table, columns and number of rows
    pub tables: Vec<(String, Vec<String>, u64)>,
    pub sequences: BTreeMap<String, i64>,
    pub objects: Vec<Object>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Object {
    pub key: String,
    pub version: String,
    pub size: u64,
    pub sha256: String,
    pub media_type: String,
}

fn bucket(state: &AppState) -> anyhow::Result<Option<(S3, [u8; 32], u16)>> {
    let Some(config) = &state.config.backup else {
        return Ok(None);
    };
    Ok(Some((
        S3::for_backups(config, state.http.clone())?,
        config.key,
        config.keep_days,
    )))
}

/// Encrypts in parts, each of which knows its place, so that none can be moved, repeated or dropped.
fn encrypt(key: &[u8; 32], mut from: impl Read, mut to: impl Write) -> anyhow::Result<()> {
    let prefix: [u8; 7] = rand::random();
    to.write_all(&prefix)?;
    let cipher = Aes256Gcm::new(&Key::<Aes256Gcm>::from(*key));
    let mut buffer = vec![0; CHUNK];
    let mut filled = fill(&mut from, &mut buffer)?;
    for number in 0_u32.. {
        let mut next = vec![0; CHUNK];
        let following = if filled < CHUNK {
            0
        } else {
            fill(&mut from, &mut next)?
        };
        let last = following == 0;
        let plain = buffer.get(..filled).context("no data")?;
        let sealed = cipher
            .encrypt(&nonce(prefix, number, last), plain)
            .map_err(|_error| anyhow!("failed to encrypt"))?;
        to.write_all(&sealed)?;
        if last {
            return Ok(to.flush()?);
        }
        (buffer, filled) = (next, following);
    }
    bail!("the file is too large")
}

fn nonce(prefix: [u8; 7], number: u32, last: bool) -> Nonce<Aes256Gcm> {
    let mut nonce = [0; 12];
    let (start, rest) = nonce.split_at_mut(7);
    start.copy_from_slice(&prefix);
    let (count, end) = rest.split_at_mut(4);
    count.copy_from_slice(&number.to_be_bytes());
    end.fill(u8::from(last));
    nonce.into()
}

fn decrypt(key: &[u8; 32], mut from: impl Read, mut to: impl Write) -> anyhow::Result<()> {
    let mut prefix = [0; 7];
    from.read_exact(&mut prefix)?;
    let cipher = Aes256Gcm::new(&Key::<Aes256Gcm>::from(*key));
    // Each part is longer by its tag.
    let mut buffer = vec![0; CHUNK + 16];
    let mut filled = fill(&mut from, &mut buffer)?;
    for number in 0_u32.. {
        let mut next = vec![0; CHUNK + 16];
        let following = if filled < CHUNK + 16 {
            0
        } else {
            fill(&mut from, &mut next)?
        };
        let last = following == 0;
        let payload = Payload::from(buffer.get(..filled).context("no data")?);
        let plain = cipher
            .decrypt(&nonce(prefix, number, last), payload)
            .map_err(|_error| anyhow!("the backup is damaged, or BACKUP_KEY is another one"))?;
        to.write_all(&plain)?;
        if last {
            return Ok(to.flush()?);
        }
        (buffer, filled) = (next, following);
    }
    bail!("the file is too large")
}

fn fill(from: &mut impl Read, buffer: &mut [u8]) -> std::io::Result<usize> {
    let mut filled = 0;
    while let Some(rest) = buffer.get_mut(filled..).filter(|rest| !rest.is_empty()) {
        match from.read(rest)? {
            0 => break,
            length => filled += length,
        }
    }
    Ok(filled)
}

async fn sealed(key: [u8; 32], from: &Path) -> anyhow::Result<(NamedTempFile, u64, Vec<u8>)> {
    let from = from.to_owned();
    tokio::task::spawn_blocking(move || {
        let to = NamedTempFile::new()?;
        encrypt(
            &key,
            std::fs::File::open(from)?,
            std::io::BufWriter::new(to.as_file()),
        )?;
        let sha256 = digest(to.path())?;
        let size = std::fs::metadata(to.path())?.len();
        anyhow::Ok((to, size, sha256))
    })
    .await?
}

async fn store(
    bucket: &S3,
    key: [u8; 32],
    name: &str,
    file: &Path,
) -> anyhow::Result<(String, u64, Vec<u8>)> {
    let (file, size, sha256) = sealed(key, file).await?;
    let body = ReaderStream::new(tokio::fs::File::open(file.path()).await?);
    let version = bucket
        .put(
            name,
            reqwest::Body::wrap_stream(body),
            size,
            "application/octet-stream",
            &sha256,
        )
        .await?;
    Ok((version, size, sha256))
}

async fn load(bucket: &S3, key: [u8; 32], name: &str) -> anyhow::Result<Option<NamedTempFile>> {
    let Some(object) = bucket.head(name, None).await? else {
        return Ok(None);
    };
    let fetched: Fetched = fetch(bucket, name, &object.version, object.size).await?;
    let plain = tokio::task::spawn_blocking(move || {
        let plain = NamedTempFile::new()?;
        let from = std::io::BufReader::new(std::fs::File::open(fetched.file.path())?);
        decrypt(&key, from, std::io::BufWriter::new(plain.as_file()))?;
        anyhow::Ok(plain)
    })
    .await??;
    Ok(Some(plain))
}

/// Makes a backup, makes sure that it can be read, and deletes those that are too old.
pub async fn run(state: &AppState, lease: &Lease) -> anyhow::Result<Outcome> {
    let Some((bucket, key, keep_days)) = bucket(state)? else {
        return Ok(Outcome::Failed(
            "No bucket for backups is set up.".to_owned(),
        ));
    };
    let mut conn = state.db.get().await?;
    let id: Uuid = sql("INSERT INTO backups DEFAULT VALUES RETURNING id")
        .value(&mut conn)
        .await?
        .context("no backup")?;
    drop(conn);
    let made = make(state, &bucket, key, id, lease).await;
    let mut conn = state.db.get().await?;
    match made {
        Ok((manifest, size, sha256)) => {
            sql("UPDATE backups SET state = 'verified', finished_at = now(), object_key = $2, size = $3, sha256 = $4, objects = $5 WHERE id = $1")
                .bind(id)
                .bind(format!("database/{}", name(&manifest)))
                .bind(i64::try_from(size)?)
                .bind(sha256)
                .bind(i32::try_from(manifest.objects.len())?)
                .run(&mut conn)
                .await?;
            drop(conn);
            prune(&bucket, key, keep_days).await?;
            Ok(Outcome::Done(
                json!({ "backup": id, "objects": manifest.objects.len() }),
            ))
        }
        Err(error) => {
            let text: String = format!("{error:#}").chars().take(500).collect();
            sql("UPDATE backups SET state = 'failed', finished_at = now(), error = $2 WHERE id = $1").bind(id).bind(&text).run(&mut conn).await?;
            tracing::error!(error = ?error, "the backup failed");
            Ok(Outcome::Retry {
                reason: "The backup failed. See its entry in the administration.".to_owned(),
                after: None,
            })
        }
    }
}

/// Makes a backup while someone waits for it. Returns where it is.
pub async fn now(state: &AppState) -> anyhow::Result<String> {
    bucket(state)?.context("set BACKUP_BUCKET and the variables that belong to it")?;
    let job = {
        let mut conn = state.db.get().await?;
        jobs::enqueue(
            &mut conn,
            &jobs::New::of("backup", json!({})).once("backup"),
        )
        .await?
    };
    loop {
        // A running worker may be faster.
        Box::pin(crate::worker::step(state, &["backup"])).await?;
        let mut conn = state.db.get().await?;
        let status = jobs::status(&mut conn, job).await?;
        match status.state.as_str() {
            "done" => {
                let name: Option<String> =
                    sql("SELECT object_key FROM backups WHERE id = ($1::text)::uuid")
                        .bind(
                            status
                                .result
                                .as_ref()
                                .and_then(|result| result.get("backup"))
                                .and_then(Value::as_str)
                                .unwrap_or_default(),
                        )
                        .value(&mut conn)
                        .await?;
                return name.context("the backup isn't listed");
            }
            "failed" | "retry_wait" => {
                let error: Option<String> =
                    sql("SELECT error FROM backups ORDER BY started_at DESC LIMIT 1")
                        .value(&mut conn)
                        .await?;
                anyhow::bail!(
                    "the backup failed: {}",
                    error
                        .filter(|error| !error.is_empty())
                        .unwrap_or(status.reason)
                );
            }
            _ => {}
        }
        drop(conn);
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    }
}

fn name(manifest: &Manifest) -> String {
    let at = manifest.at.format(time::macros::format_description!(
        "[year][month][day]T[hour][minute][second]Z"
    ));
    format!("{}-{}", at.unwrap_or_default(), manifest.id)
}

async fn make(
    state: &AppState,
    bucket: &S3,
    key: [u8; 32],
    id: Uuid,
    lease: &Lease,
) -> anyhow::Result<(Manifest, u64, Vec<u8>)> {
    let folder = tempfile::tempdir()?;
    let manifest = dump(&state.config, id, folder.path()).await?;
    let known: HashSet<String> = bucket
        .versions("objects/")
        .await?
        .into_iter()
        .filter(|object| !object.delete_marker)
        .map(|object| object.key)
        .collect();
    let mut conn = state.db.get().await?;
    let mut done = HashSet::new();
    for object in &manifest.objects {
        lease.renew(&mut conn).await?;
        let name = format!("objects/{}", object.sha256);
        if known.contains(&name) || !done.insert(name.clone()) {
            continue;
        }
        let fetched = match fetch(state.bucket()?, &object.key, &object.version, object.size).await
        {
            Ok(fetched) => fetched,
            Err(error) => return Err(error.context(format!("failed to read {}", object.key))),
        };
        ensure!(
            hex(&fetched.sha256) == object.sha256,
            "{} is damaged",
            object.key
        );
        store(bucket, key, &name, fetched.file.path()).await?;
    }
    drop(conn);
    std::fs::write(
        folder.path().join("manifest.json"),
        serde_json::to_vec(&manifest)?,
    )?;
    let archive = pack(folder).await?;
    let plain = digest(archive.path())?;
    let target = format!("database/{}", name(&manifest));
    let (_, size, sha256) = store(bucket, key, &target, archive.path()).await?;
    let small = NamedTempFile::new()?;
    std::fs::write(small.path(), serde_json::to_vec(&manifest)?)?;
    store(
        bucket,
        key,
        &format!("manifests/{}", name(&manifest)),
        small.path(),
    )
    .await?;
    // A backup that nobody has read isn't one.
    let again = load(bucket, key, &target)
        .await?
        .context("the backup isn't there")?;
    ensure!(
        digest(again.path())? == plain,
        "the backup differs from the database"
    );
    Ok((manifest, size, sha256))
}

fn digest(file: &Path) -> anyhow::Result<Vec<u8>> {
    let (mut file, mut hasher) = (std::fs::File::open(file)?, Sha256::new());
    let mut buffer = vec![0; 1 << 16];
    loop {
        let length = file.read(&mut buffer)?;
        match buffer.get(..length) {
            Some(chunk) if length > 0 => hasher.update(chunk),
            _ => return Ok(hasher.finalize().to_vec()),
        }
    }
}

async fn pack(folder: TempDir) -> anyhow::Result<NamedTempFile> {
    tokio::task::spawn_blocking(move || {
        let file = NamedTempFile::new()?;
        let encoder = flate2::write::GzEncoder::new(
            std::io::BufWriter::new(file.as_file()),
            flate2::Compression::fast(),
        );
        let mut archive = tar::Builder::new(encoder);
        archive.append_dir_all(".", folder.path())?;
        archive.into_inner()?.finish()?.flush()?;
        anyhow::Ok(file)
    })
    .await?
}

async fn rows(client: &Client, query: &str) -> anyhow::Result<Vec<Vec<String>>> {
    let messages = client.simple_query(query).await?;
    Ok(messages
        .into_iter()
        .filter_map(|message| match message {
            SimpleQueryMessage::Row(row) => Some(
                (0..row.len())
                    .map(|i| row.get(i).unwrap_or("").to_owned())
                    .collect(),
            ),
            _ => None,
        })
        .collect())
}

fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// Writes every table to a file, all as they were at the same moment.
async fn dump(config: &Config, id: Uuid, folder: &Path) -> anyhow::Result<Manifest> {
    let client = db::client(&config.database_url).await?;
    client
        .batch_execute("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .await?;
    let migrations = rows(
        &client,
        "SELECT version FROM __diesel_schema_migrations ORDER BY version",
    )
    .await?;
    let columns = rows(
        &client,
        "SELECT relname, attname FROM pg_class JOIN pg_attribute ON attrelid = pg_class.oid
        WHERE relkind = 'r' AND relnamespace = 'public'::regnamespace AND attnum > 0 AND NOT attisdropped
            AND attgenerated = '' AND relname <> '__diesel_schema_migrations' ORDER BY relname, attnum",
    )
    .await?;
    let mut tables: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for row in columns {
        if let [table, column] = row.as_slice()
            && !LEFT_OUT.contains(&table.as_str())
        {
            tables
                .entry(table.clone())
                .or_default()
                .push(column.clone());
        }
    }
    let mut dumped = Vec::new();
    for (table, columns) in tables {
        let list: Vec<String> = columns.iter().map(|column| quoted(column)).collect();
        let copy = format!(
            "COPY (SELECT {} FROM {}) TO STDOUT",
            list.join(", "),
            quoted(&table)
        );
        let stream = client.copy_out(&copy).await?;
        pin_mut!(stream);
        let mut file = tokio::io::BufWriter::new(
            tokio::fs::File::create(folder.join(format!("{table}.copy"))).await?,
        );
        let mut count = 0;
        while let Some(line) = stream.try_next().await? {
            count += 1;
            file.write_all(&line).await?;
        }
        file.flush().await?;
        dumped.push((table, columns, count));
    }
    let sequences = rows(
        &client,
        "SELECT sequencename, coalesce(last_value, 0) FROM pg_sequences WHERE schemaname = 'public'",
    )
    .await?;
    let objects = rows(
        &client,
        "SELECT object_key, s3_version, size, encode(sha256, 'hex'), media_type FROM asset_versions
            JOIN assets ON assets.id = asset_id WHERE purged_at IS NULL AND intact
        UNION ALL SELECT object_key, s3_version, size, encode(sha256, 'hex'), 'image/jpeg' FROM covers WHERE active",
    )
    .await?;
    client.batch_execute("COMMIT").await?;
    let objects = objects
        .into_iter()
        .map(|row| match <[String; 5]>::try_from(row) {
            Ok([key, version, size, sha256, media_type]) => Ok(Object {
                key,
                version,
                size: size.parse()?,
                sha256,
                media_type,
            }),
            Err(_) => bail!("unexpected columns"),
        })
        .collect::<anyhow::Result<_>>()?;
    Ok(Manifest {
        id,
        at: OffsetDateTime::now_utc(),
        migrations: migrations.into_iter().flatten().collect(),
        tables: dumped,
        sequences: sequences
            .into_iter()
            .filter_map(|row| Some((row.first()?.clone(), row.get(1)?.parse().ok()?)))
            .collect(),
        objects,
    })
}

/// Deletes old backups, and files that no remaining backup needs.
async fn prune(bucket: &S3, key: [u8; 32], keep_days: u16) -> anyhow::Result<()> {
    let old = OffsetDateTime::now_utc() - time::Duration::days(keep_days.into());
    let manifests = bucket.versions("manifests/").await?;
    let newest = manifests.iter().map(|object| object.key.clone()).max();
    let (expired, kept): (Vec<_>, Vec<_>) = manifests
        .into_iter()
        .partition(|object| object.modified < old && Some(&object.key) != newest.as_ref());
    if expired.is_empty() {
        return Ok(());
    }
    let mut needed = BTreeSet::new();
    for object in &kept {
        let manifest = load(bucket, key, &object.key)
            .await?
            .context("a manifest disappeared")?;
        let manifest: Manifest = serde_json::from_slice(&std::fs::read(manifest.path())?)?;
        needed.extend(
            manifest
                .objects
                .into_iter()
                .map(|object| format!("objects/{}", object.sha256)),
        );
    }
    for object in &expired {
        let database = object.key.replacen("manifests/", "database/", 1);
        for version in bucket.versions(&database).await? {
            bucket.delete(&version.key, &version.version).await?;
        }
        bucket.delete(&object.key, &object.version).await?;
    }
    for object in bucket.versions("objects/").await? {
        if !needed.contains(&object.key) && object.modified < old {
            bucket.delete(&object.key, &object.version).await?;
        }
    }
    Ok(())
}

/// Reads one file from the backups, if they have it.
pub async fn read_object(
    state: &AppState,
    sha256: &str,
    size: u64,
) -> anyhow::Result<Option<Vec<u8>>> {
    let Some((bucket, key, _)) = bucket(state)? else {
        return Ok(None);
    };
    let Some(file) = load(&bucket, key, &format!("objects/{sha256}")).await? else {
        return Ok(None);
    };
    let content = tokio::fs::read(file.path()).await?;
    ensure!(
        u64::try_from(content.len())? == size && hex(&Sha256::digest(&content)) == sha256,
        "the backup of a file is damaged"
    );
    Ok(Some(content))
}

/// What restoring did.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Restored {
    pub recovery_point: String,
    pub tables: usize,
    pub rows: u64,
    pub files: usize,
    pub missing: Vec<String>,
}

/// Fills an empty database and the bucket from a backup. Without a name, takes the newest one.
pub async fn restore(state: &AppState, name: Option<&str>) -> anyhow::Result<Restored> {
    let (bucket, key, _) =
        bucket(state)?.context("set BACKUP_BUCKET and the variables that belong to it")?;
    let names: BTreeSet<String> = bucket
        .versions("database/")
        .await?
        .into_iter()
        .filter(|object| !object.delete_marker)
        .map(|object| object.key)
        .collect();
    let chosen = match name {
        Some(name) => names
            .iter()
            .find(|known| known.ends_with(name))
            .context("there is no such backup")?,
        None => names.last().context("there are no backups")?,
    };
    tracing::info!(backup = chosen, "restoring");
    let archive = load(&bucket, key, chosen)
        .await?
        .context("the backup is gone")?;
    let folder = tokio::task::spawn_blocking(move || {
        let folder = tempfile::tempdir()?;
        let decoder = flate2::read::GzDecoder::new(std::io::BufReader::new(std::fs::File::open(
            archive.path(),
        )?));
        tar::Archive::new(decoder).unpack(folder.path())?;
        anyhow::Ok(folder)
    })
    .await??;
    let manifest: Manifest =
        serde_json::from_slice(&std::fs::read(folder.path().join("manifest.json"))?)?;
    fill_database(&state.config, &manifest, folder.path()).await?;

    let mut conn = state.db.get().await?;
    let mut missing = Vec::new();
    let mut files = 0;
    for object in &manifest.objects {
        if put_back(state, &mut conn, object)
            .await
            .with_context(|| format!("failed to restore {}", object.key))?
        {
            files += 1;
        } else {
            missing.push(object.key.clone());
        }
    }
    reindex(&mut conn).await?;
    let recovery_point = manifest.at.format(&Rfc3339)?;
    sql("INSERT INTO audit (category, action, detail) VALUES ('change', 'restore', $1)")
        .bind(json!({ "recoveryPoint": recovery_point }))
        .run(&mut conn)
        .await?;
    Ok(Restored {
        recovery_point,
        tables: manifest.tables.len(),
        rows: manifest.tables.iter().map(|(.., rows)| rows).sum(),
        files,
        missing,
    })
}

#[expect(
    clippy::too_many_lines,
    reason = "one step after another, in one transaction"
)]
async fn fill_database(config: &Config, manifest: &Manifest, folder: &Path) -> anyhow::Result<()> {
    let client = db::client(&config.database_url).await?;
    client
        .batch_execute("SET statement_timeout = 0; BEGIN")
        .await?;
    let migrations: Vec<String> = rows(
        &client,
        "SELECT version FROM __diesel_schema_migrations ORDER BY version",
    )
    .await?
    .into_iter()
    .flatten()
    .collect();
    ensure!(
        migrations == manifest.migrations,
        "the backup was made by another release. Restore it with that release, and upgrade afterwards"
    );
    let used = rows(
        &client,
        "SELECT EXISTS (SELECT FROM entities) OR EXISTS (SELECT FROM users)",
    )
    .await?;
    ensure!(
        used.first()
            .and_then(|row| row.first())
            .is_some_and(|used| used == "f"),
        "the database isn't empty"
    );
    // Tables refer to each other in circles, so the rules come back at the end.
    let constraints = rows(
        &client,
        "SELECT conrelid::regclass, quote_ident(conname), pg_get_constraintdef(oid) FROM pg_constraint
        WHERE contype = 'f' AND connamespace = 'public'::regnamespace AND conparentid = 0 ORDER BY conname",
    )
    .await?;
    for constraint in &constraints {
        let [table, name, _] = constraint.as_slice() else {
            bail!("unexpected columns")
        };
        client
            .batch_execute(&format!("ALTER TABLE {table} DROP CONSTRAINT {name}"))
            .await?;
    }
    for (table, columns, count) in &manifest.tables {
        let (name, list) = (
            quoted(table),
            columns
                .iter()
                .map(|column| quoted(column))
                .collect::<Vec<_>>()
                .join(", "),
        );
        // Migrations may have added rows.
        client
            .batch_execute(&format!(
                "ALTER TABLE {name} DISABLE TRIGGER USER; DELETE FROM {name}"
            ))
            .await?;
        let sink = client
            .copy_in(&format!("COPY {name} ({list}) FROM STDIN"))
            .await?;
        let file = tokio::fs::File::open(folder.join(format!("{table}.copy"))).await?;
        pin_mut!(sink);
        let mut content = ReaderStream::with_capacity(file, 1 << 18);
        while let Some(chunk) = content.next().await {
            futures_util::SinkExt::send(&mut sink, chunk?).await?;
        }
        let written = sink.finish().await?;
        ensure!(
            written == *count,
            "{table} has {written} rows instead of {count}"
        );
        client
            .batch_execute(&format!("ALTER TABLE {name} ENABLE TRIGGER USER"))
            .await?;
    }
    // Nobody is signed in any more, so nothing may refer to what was left out.
    for constraint in &constraints {
        let [table, name, definition] = constraint.as_slice() else {
            bail!("unexpected columns")
        };
        client
            .batch_execute(&format!(
                "ALTER TABLE {table} ADD CONSTRAINT {name} {definition}"
            ))
            .await?;
    }
    for (sequence, last) in &manifest.sequences {
        if *last > 0 {
            client
                .batch_execute(&format!(
                    "SELECT setval('{}', {last})",
                    quoted(sequence).replace('\'', "''")
                ))
                .await?;
        }
    }
    let closed = json!({ "recoveryPoint": manifest.at.format(&Rfc3339)?, "since": OffsetDateTime::now_utc().format(&Rfc3339)? });
    client
        .batch_execute(&format!(
            "INSERT INTO settings (key, value) VALUES ('{CLOSED}', '{closed}') ON CONFLICT (key) DO UPDATE SET value = excluded.value;
            UPDATE users SET revoked_before = now();
            UPDATE jobs SET state = 'queued', lease_until = NULL WHERE state IN ('running', 'retry_wait');
            UPDATE uploads SET state = 'expired', reason = 'The library was restored from a backup.'
                WHERE state IN ('pending', 'checking', 'needs_review');
            UPDATE acquisitions SET state = 'failed', reason = 'The library was restored from a backup.'
                WHERE state IN ('fetching', 'quarantined', 'verified');
            DELETE FROM exports;
            COMMIT; ANALYZE;"
        ))
        .await?;
    Ok(())
}

/// Makes sure that the bucket has a file, and that the database knows which version it is.
async fn put_back(
    state: &AppState,
    conn: &mut AsyncPgConnection,
    object: &Object,
) -> anyhow::Result<bool> {
    let main = state.bucket()?;
    let intact = match fetch(main, &object.key, &object.version, object.size).await {
        Ok(fetched) => hex(&fetched.sha256) == object.sha256,
        Err(error) if error.is::<crate::s3::Missing>() => false,
        Err(error) => return Err(error),
    };
    if intact {
        return Ok(true);
    }
    let Some(content) = read_object(state, &object.sha256, object.size).await? else {
        sql("UPDATE asset_versions SET intact = false WHERE object_key = $1")
            .bind(&object.key)
            .run(conn)
            .await?;
        return Ok(false);
    };
    let version = main
        .put(
            &object.key,
            content.into(),
            object.size,
            &object.media_type,
            &crate::auth::hex(&object.sha256),
        )
        .await?;
    for table in ["asset_versions", "covers"] {
        sql(format!(
            "UPDATE {table} SET s3_version = $2 WHERE object_key = $1"
        ))
        .bind(&object.key)
        .bind(&version)
        .run(conn)
        .await?;
    }
    Ok(true)
}

/// Builds the search index again from the descriptions.
pub async fn reindex(conn: &mut AsyncPgConnection) -> Result<usize, AppError> {
    let mut after = String::new();
    let mut count = 0;
    loop {
        let works: Vec<String> =
            sql("SELECT id FROM entities WHERE kind = 'work' AND id > $1 ORDER BY id LIMIT 500")
                .bind(&after)
                .values(conn)
                .await?;
        let Some(last) = works.last() else {
            return Ok(count);
        };
        after.clone_from(last);
        count += works.len();
        sql("SELECT count_holdings($1)")
            .bind(works.clone())
            .run(conn)
            .await?;
        search::reindex(conn, &works).await?;
    }
}

/// Since when the library is closed after restoring, and the moment it was restored to.
pub async fn closed(conn: &mut AsyncPgConnection) -> Result<Option<Value>, AppError> {
    sql("SELECT value FROM settings WHERE key = $1")
        .bind(CLOSED)
        .value(conn)
        .await
}

pub async fn open(conn: &mut AsyncPgConnection) -> Result<(), AppError> {
    sql("DELETE FROM settings WHERE key = $1")
        .bind(CLOSED)
        .run(conn)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encrypted_files_cannot_be_changed() {
        let key = [3; 32];
        for length in [0, 1, CHUNK - 1, CHUNK, CHUNK + 1, 2 * CHUNK] {
            let plain: Vec<u8> = (0..length)
                .map(|i| u8::try_from(i % 251).unwrap())
                .collect();
            let mut sealed = Vec::new();
            encrypt(&key, plain.as_slice(), &mut sealed).unwrap();
            let mut opened = Vec::new();
            decrypt(&key, sealed.as_slice(), &mut opened).unwrap();
            assert_eq!(opened, plain, "{length}");
            assert!(decrypt(&[4; 32], sealed.as_slice(), std::io::sink()).is_err());
            let middle = sealed.len() / 2;
            sealed[middle] ^= 1;
            assert!(decrypt(&key, sealed.as_slice(), std::io::sink()).is_err());
        }
        // Without its last part
        let mut sealed = Vec::new();
        encrypt(&key, vec![7; 2 * CHUNK].as_slice(), &mut sealed).unwrap();
        sealed.truncate(7 + CHUNK + 16);
        assert!(decrypt(&key, sealed.as_slice(), std::io::sink()).is_err());
    }
}

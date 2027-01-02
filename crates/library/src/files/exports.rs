//! Large files that librarians ask for. The worker writes them to the bucket, and only the person who
//! asked can download them, for a day.

use std::{fmt::Write as _, io::Write, path::Path};

use anyhow::{Context, ensure};
use axum::http::Method;
use diesel_async::{AsyncPgConnection, SimpleAsyncConnection};
use oxrdf::{GraphName, NamedNode};
use oxrdfio::{RdfFormat, RdfSerializer};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use url::Url;
use uuid::Uuid;

use crate::{
    AppError, AppState,
    catalogue::{export, mapping::Description, marc},
    files::intake,
    graph::{self, ACCEPTED},
    inventory::batch,
    jobs::{self, Lease, Outcome},
    s3::{Delivery, hex},
    sql::sql,
};

/// What can be exported, with the media type and the name of the file
pub const KINDS: [(&str, &str, &str, &str); 5] = [
    (
        "nquads",
        "The whole dataset as N-Quads, with sources, for other RDF tools",
        "application/n-quads",
        "library.nq",
    ),
    (
        "trig",
        "The whole dataset as TriG, which is easier to read",
        "application/trig",
        "library.trig",
    ),
    (
        "turtle",
        "The accepted descriptions as Turtle, without the sources",
        "text/turtle",
        "library.ttl",
    ),
    (
        "marcxml",
        "Every edition as MARCXML, for other library systems. Some details are lost.",
        "application/marcxml+xml",
        "library.xml",
    ),
    (
        "copies",
        "All copies as CSV, for spreadsheets",
        "text/csv",
        "copies.csv",
    ),
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct Export {
    pub id: Uuid,
    pub job_id: Option<Uuid>,
    #[serde(skip_serializing)]
    pub actor: Uuid,
    pub kind: String,
    pub media_type: String,
    pub file_name: String,
    #[serde(skip_serializing)]
    pub object_key: Option<String>,
    #[serde(skip_serializing)]
    pub s3_version: Option<String>,
    pub size: Option<u64>,
    pub created_at: String,
    pub expires_at: String,
    pub state: String,
}

impl Export {
    pub fn is_ready(&self) -> bool {
        self.object_key.is_some()
    }

    pub fn label(&self) -> &str {
        KINDS
            .iter()
            .find(|(kind, ..)| *kind == self.kind)
            .map_or(&self.kind, |(_, label, ..)| label)
    }

    pub fn state_label(&self) -> &'static str {
        match self.state.as_str() {
            "done" => "Ready",
            "failed" => "Failed",
            "retry_wait" => "Will try again",
            _ => "Being written",
        }
    }
}

/// Asks the worker to write a file. Must run in a transaction.
pub async fn request(
    state: &AppState,
    conn: &mut AsyncPgConnection,
    user: Uuid,
    kind: &str,
) -> Result<Export, AppError> {
    state.bucket()?;
    let (kind, _, media_type, file_name) = KINDS
        .into_iter()
        .find(|(known, ..)| *known == kind)
        .ok_or_else(|| AppError::field("kind", "Choose what to export."))?;
    let id = Uuid::new_v4();
    let job = jobs::enqueue(
        conn,
        &jobs::New::of("export", json!({ "export": id })).by(user),
    )
    .await?;
    sql("INSERT INTO exports (id, job_id, actor, kind, parameters, media_type, file_name) VALUES ($1, $2, $3, $4, '{}', $5, $6)")
        .bind(id)
        .bind(job)
        .bind(user)
        .bind(kind)
        .bind(media_type)
        .bind(file_name)
        .run(conn)
        .await?;
    get(conn, id, user).await
}

const COLUMNS: &str = "SELECT exports.*, coalesce(jobs.state, 'done') AS state FROM exports LEFT JOIN jobs ON jobs.id = job_id";

/// An export of one's own. Those of others don't exist as far as anyone can tell.
pub async fn get(conn: &mut AsyncPgConnection, id: Uuid, user: Uuid) -> Result<Export, AppError> {
    let found = sql(format!(
        "{COLUMNS} WHERE exports.id = $1 AND actor = $2 AND expires_at > now()"
    ))
    .bind(id)
    .bind(user)
    .optional(conn)
    .await?;
    found.ok_or(AppError::NotFound)
}

pub async fn list(conn: &mut AsyncPgConnection, user: Uuid) -> Result<Vec<Export>, AppError> {
    sql(format!("{COLUMNS} WHERE actor = $1 AND expires_at > now() ORDER BY exports.created_at DESC LIMIT 50")).bind(user).all(conn).await
}

pub async fn link(
    state: &AppState,
    conn: &mut AsyncPgConnection,
    id: Uuid,
    user: Uuid,
    method: &Method,
) -> Result<Url, AppError> {
    let export = get(conn, id, user).await?;
    let (Some(key), Some(version)) = (&export.object_key, &export.s3_version) else {
        return Err(AppError::Conflict("The file isn’t ready yet.".to_owned()));
    };
    let delivery = Delivery {
        media_type: &export.media_type,
        file_name: Some(&export.file_name),
        cache_control: "private, no-store",
    };
    let lifetime = state
        .config
        .storage
        .as_ref()
        .context("no bucket")?
        .download_link;
    Ok(state
        .bucket()?
        .link(method, key, version, &delivery, lifetime)
        .await?)
}

pub async fn run(state: &AppState, lease: &Lease) -> anyhow::Result<Outcome> {
    let id: Uuid =
        serde_json::from_value(lease.payload.get("export").cloned().unwrap_or_default())?;
    let bucket = state.bucket()?;
    let mut conn = state.db.get().await?;
    let row: Option<(String, String, Uuid)> = sql("SELECT jsonb_build_array(kind, media_type, actor) FROM exports WHERE id = $1 AND expires_at > now()")
        .bind(id)
        .value(&mut conn)
        .await?;
    let Some((kind, media_type, actor)) = row else {
        return Ok(Outcome::Done(Value::Null));
    };
    // They may have lost the right since.
    let librarian: Option<bool> =
        sql("SELECT EXISTS (SELECT FROM grants WHERE user_id = $1 AND groups @> $2)")
            .bind(actor)
            .bind(vec![
                state.config.oidc.users_group.clone(),
                state.config.oidc.librarians_group.clone(),
            ])
            .value(&mut conn)
            .await?;
    if librarian != Some(true) {
        return Ok(Outcome::Failed("Only librarians can export.".to_owned()));
    }
    let file = tempfile::NamedTempFile::new()?;
    write(state, &mut conn, &kind, file.reopen()?).await?;
    let content = file.reopen()?;
    let (size, sha256) = tokio::task::spawn_blocking(move || digest(content)).await??;
    let key = format!("exports/{}/{}", lease.id, Uuid::new_v4());
    let body = reqwest::Body::from(tokio::fs::File::open(file.path()).await?);
    let version = bucket.put(&key, body, size, &media_type, &sha256).await?;
    lease.check(&mut conn).await?;
    sql("UPDATE exports SET object_key = $2, s3_version = $3, size = $4, expires_at = now() + interval '24 hours' WHERE id = $1")
        .bind(id)
        .bind(&key)
        .bind(&version)
        .bind(i64::try_from(size)?)
        .run(&mut conn)
        .await?;
    Ok(Outcome::Done(json!({ "export": id, "size": size })))
}

fn digest(mut content: std::fs::File) -> anyhow::Result<(u64, Vec<u8>)> {
    use std::io::Read;
    let (mut hasher, mut size, mut buffer) = (Sha256::new(), 0, vec![0; 1 << 16]);
    loop {
        let length = content.read(&mut buffer)?;
        match buffer.get(..length) {
            Some(chunk) if length > 0 => {
                hasher.update(chunk);
                size += u64::try_from(length)?;
            }
            _ => return Ok((size, hasher.finalize().to_vec())),
        }
    }
}

/// Writes part after part, so that a large catalogue fits.
async fn write(
    state: &AppState,
    conn: &mut AsyncPgConnection,
    kind: &str,
    file: std::fs::File,
) -> anyhow::Result<()> {
    let mut file = std::io::BufWriter::new(file);
    let origin = &state.config.public_url;
    match kind {
        "copies" => file.write_all(&batch::export(conn).await?)?,
        "marcxml" => {
            let editions: Vec<(String, String)> = sql(
                "SELECT jsonb_build_array(i.work_id, i.id) FROM instances i JOIN entities e USING (id) JOIN entities w ON w.id = i.work_id
                WHERE e.state = 'published' AND w.state = 'published' ORDER BY i.work_id, i.id",
            )
            .values(conn)
            .await?;
            let mut first = true;
            for part in editions.chunks(200) {
                let mut records = Vec::new();
                for (work, instance) in part {
                    let record = Description::load(conn, origin, work, Some(instance))
                        .await?
                        .record();
                    records.push((instance.as_str(), record));
                }
                let xml = marc::write(records.iter().map(|(id, record)| (*id, record)));
                let (start, rest) = xml.split_once("<record").unwrap_or((&xml, ""));
                let body = rest.strip_suffix("</collection>\n").unwrap_or(rest);
                if first {
                    file.write_all(start.trim_end_matches("</collection>\n").as_bytes())?;
                    first = false;
                }
                if !body.is_empty() {
                    write!(file, "<record{body}")?;
                }
            }
            if first {
                file.write_all(marc::write([]).as_bytes())?;
            } else {
                file.write_all(b"</collection>\n")?;
            }
        }
        _ => {
            let format = match kind {
                "trig" => RdfFormat::TriG,
                "turtle" => RdfFormat::Turtle,
                _ => RdfFormat::NQuads,
            };
            let mut serializer = RdfSerializer::from_format(format);
            for (prefix, address) in crate::rdf::PREFIXES {
                serializer = serializer.with_prefix(*prefix, *address)?;
            }
            let mut writer = serializer.for_writer(&mut file);
            let accepted = NamedNode::new(ACCEPTED)?;
            let mut after = 0;
            loop {
                let page = graph::page(conn, after, None, 10_000).await?;
                let Some(last) = page.last() else { break };
                after = last.id;
                for stored in page {
                    let mut quad = stored.quad;
                    let is_accepted = matches!(&quad.graph_name, GraphName::DefaultGraph)
                        || quad.graph_name == accepted.clone().into();
                    if kind == "turtle" {
                        if !is_accepted {
                            continue;
                        }
                        quad.graph_name = GraphName::DefaultGraph;
                    } else if is_accepted {
                        // Named, so that nobody takes the sources for descriptions of this library.
                        quad.graph_name = accepted.clone().into();
                    }
                    writer.serialize_quad(&quad)?;
                }
            }
            if kind != "turtle" {
                for quad in export::provenance(conn).await? {
                    writer.serialize_quad(&quad)?;
                }
            }
            writer.finish()?;
        }
    }
    file.flush()?;
    Ok(())
}

/// What `everything` wrote
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Left {
    pub files: usize,
    /// Objects that are missing from the bucket or damaged
    pub problems: Vec<String>,
}

/// Every version of a file, where it is, and why it is there
const MANIFEST: &str = "SELECT jsonb_build_object('path', 'files/' || a.id || '-' || v.id || CASE a.media_type
            WHEN 'application/epub+zip' THEN '.epub' WHEN 'application/pdf' THEN '.pdf' ELSE '.txt' END,
        'work', i.work_id, 'instance', i.id, 'item', a.item_id, 'asset', a.id, 'title', d.title,
        'mediaType', a.media_type, 'current', v.id = a.active_version, 'state', a.state, 'reason', a.reason,
        'origin', a.origin, 'sourceEdition', a.source_edition, 'sourceRevision', v.source_revision,
        'size', v.size, 'sha256', encode(v.sha256, 'hex'), 'checks', v.checks, 'scan', v.scan, 'addedAt', v.created_at,
        'object', jsonb_build_object('key', v.object_key, 'version', v.s3_version),
        'evidence', (SELECT coalesce(jsonb_agg(jsonb_build_object('provider', c.provider, 'edition', c.source_edition,
                'title', c.title, 'creators', c.creators, 'language', c.language, 'checks', c.evidence,
                'decision', c.decision, 'decidedAt', c.decided_at)), '[]')
            FROM candidates AS c JOIN targets AS t ON t.id = c.target_id
            WHERE t.work_id = i.work_id AND c.provider = a.origin AND c.source_edition = a.source_edition))
    FROM asset_versions AS v JOIN assets AS a ON a.id = v.asset_id JOIN items ON items.id = a.item_id
    JOIN instances AS i ON i.id = items.instance_id LEFT JOIN search_documents AS d USING (work_id)
    WHERE v.purged_at IS NULL AND v.scan <> 'infected' ORDER BY a.id, v.created_at";

/// Writes the whole library to an empty folder, for a move to other software. Nothing in it needs this app.
/// It has no people, passwords or sessions.
pub async fn everything(state: &AppState, folder: &Path) -> anyhow::Result<Left> {
    tokio::fs::create_dir_all(folder.join("files")).await?;
    let mut present = tokio::fs::read_dir(folder).await?;
    while let Some(entry) = present.next_entry().await? {
        ensure!(entry.file_name() == "files", "the folder isn't empty");
    }
    let mut conn = state.db.get().await?;
    conn.batch_execute("SET statement_timeout = 0").await?;
    let mut sums = String::new();
    for kind in ["nquads", "marcxml", "copies"] {
        let known = KINDS.iter().find(|(known, ..)| *known == kind);
        let (.., name) = known.context("unknown kind")?;
        let path = folder.join(name);
        write(state, &mut conn, kind, std::fs::File::create_new(&path)?).await?;
        let content = std::fs::File::open(&path)?;
        let (_, sha256) = tokio::task::spawn_blocking(move || digest(content)).await??;
        writeln!(sums, "{}  {name}", hex(&sha256))?;
    }
    let files: Vec<Value> = sql(MANIFEST).values(&mut conn).await?;
    let blocks: Vec<Value> = sql(
        "SELECT jsonb_build_object('work', work_id, 'provider', provider, 'edition', source_edition,
            'reason', reason, 'from', starts_at, 'until', ends_at) FROM current_suppressions ORDER BY starts_at",
    )
    .values(&mut conn)
    .await?;
    drop(conn);
    let mut problems = Vec::new();
    for file in &files {
        let text = |pointer| file.pointer(pointer).and_then(Value::as_str).unwrap_or("");
        let (path, sha256) = (text("/path"), text("/sha256"));
        let size = file.get("size").and_then(Value::as_u64).unwrap_or(0);
        let fetched = intake::fetch(
            state.bucket()?,
            text("/object/key"),
            text("/object/version"),
            size,
        );
        match fetched.await {
            Ok(fetched) if hex(&fetched.sha256) == sha256 => {
                tokio::fs::copy(fetched.file.path(), folder.join(path)).await?;
                writeln!(sums, "{sha256}  {path}")?;
            }
            Ok(_) => problems.push(format!("{path} is damaged")),
            Err(error) => problems.push(format!("{path}: {error:#}")),
        }
    }
    let manifest = json!({
        "origin": state.config.public_url,
        "madeAt": time::OffsetDateTime::now_utc().unix_timestamp(),
        "files": files, "suppressions": blocks, "problems": problems,
    });
    tokio::fs::write(folder.join("manifest.json"), format!("{manifest:#}\n")).await?;
    // For `sha256sum --check SHA256SUMS`
    tokio::fs::write(folder.join("SHA256SUMS"), sums).await?;
    Ok(Left {
        files: files.len() - problems.len(),
        problems,
    })
}

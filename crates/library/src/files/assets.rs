//! Files that belong to digital items, and links to them.

use std::time::Duration;

use anyhow::Context;
use diesel_async::AsyncPgConnection;
use oxrdf::{BlankNode, NamedNode, Triple};
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::json;
use url::Url;
use uuid::Uuid;

use crate::{
    AppError, AppState,
    graph::{self, Author, ChangeSet, Evidence, Kind, State, entity_iri, load, random_id},
    jobs,
    processor::BOOKS,
    rdf::{bf, label, rdf_type, text, triple},
    s3::Delivery,
    sql::sql,
};

/// Longer than browsers keep the redirect, so that they never follow it to an expired link.
const COVER_LINK: Duration = Duration::from_hours(25);
const COVER_CACHE: u32 = 86400;
/// With credentials that expire, nobody knows for how long a link works.
const SHORT: Duration = Duration::from_secs(300);

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct Asset {
    pub id: String,
    #[serde(skip_serializing)]
    pub item_id: String,
    pub instance_id: String,
    pub work_id: String,
    pub media_type: String,
    pub state: String,
    #[serde(skip_serializing)]
    pub reason: String,
    pub origin: String,
    pub source_edition: String,
    pub size: u64,
    pub sha256: String,
    #[serde(skip_serializing)]
    pub scan: String,
    #[serde(skip_serializing)]
    pub intact: bool,
    pub created_at: String,
}

impl Asset {
    /// Where the file comes from, for people.
    pub fn source(&self) -> &'static str {
        match self.origin.as_str() {
            "gutenberg" => "Project Gutenberg",
            "lc_open_access" => "Library of Congress",
            _ => "Added by the library",
        }
    }
}

/// Every file of a work's editions. Members only see those that they can download.
pub async fn of_work(
    conn: &mut AsyncPgConnection,
    work: &str,
    librarian: bool,
) -> Result<Vec<Asset>, AppError> {
    sql("SELECT assets.id, item_id, instance_id, work_id, media_type, assets.state, assets.reason, origin,
            source_edition, size, encode(sha256, 'hex') AS sha256, scan, intact, assets.created_at
        FROM assets JOIN asset_versions ON asset_versions.id = active_version
        JOIN items ON items.id = item_id JOIN instances ON instances.id = instance_id
        WHERE work_id = $1 AND ($2 OR EXISTS (SELECT FROM deliverable_assets WHERE deliverable_assets.id = assets.id))
        ORDER BY assets.state <> 'active', array_position(ARRAY['application/epub+zip', 'application/pdf'], media_type), assets.created_at")
    .bind(work)
    .bind(librarian)
    .all(conn)
    .await
}

/// Signs a link to a file, for anyone who may know about the work. Asks again every time.
pub async fn link(
    state: &AppState,
    conn: &mut AsyncPgConnection,
    id: &str,
    method: &Method,
    librarian: bool,
) -> Result<Url, AppError> {
    #[derive(Deserialize)]
    struct Row {
        work_id: String,
        media_type: String,
        object_key: String,
        s3_version: String,
        title: String,
    }
    let row: Option<Row> = sql(
        "SELECT deliverable_assets.work_id, media_type, object_key, s3_version, coalesce(title, '') AS title
        FROM deliverable_assets LEFT JOIN search_documents USING (work_id)
        WHERE id = $1 AND ($2 OR work_id IN (SELECT work_id FROM member_works))",
    )
    .bind(id)
    .bind(librarian)
    .optional(conn)
    .await?;
    let row = row.ok_or(AppError::NotFound)?;
    let name = file_name(&row.title, &row.work_id, &row.media_type);
    let delivery = Delivery {
        media_type: &row.media_type,
        file_name: Some(&name),
        cache_control: "private, no-store",
    };
    let lifetime = state
        .config
        .storage
        .as_ref()
        .map_or(SHORT, |storage| storage.download_link)
        .min(SHORT);
    Ok(state
        .bucket()?
        .link(
            method,
            &row.object_key,
            &row.s3_version,
            &delivery,
            lifetime,
        )
        .await?)
}

/// Signs a link to a cover. Also returns for how many seconds browsers may keep the redirect.
pub async fn cover_link(
    state: &AppState,
    conn: &mut AsyncPgConnection,
    id: Uuid,
    method: &Method,
    librarian: bool,
) -> Result<(Url, u32), AppError> {
    let object: Option<(String, String)> = sql(
        "SELECT jsonb_build_array(object_key, s3_version) FROM visible_covers
        JOIN instances ON instances.id = instance_id JOIN entities ON entities.id = instance_id
        WHERE visible_covers.id = $1 AND ($2
            OR entities.state = 'published' AND work_id IN (SELECT work_id FROM member_works))",
    )
    .bind(id)
    .bind(librarian)
    .value(conn)
    .await?;
    let (key, version) = object.ok_or(AppError::NotFound)?;
    let bucket = state.bucket()?;
    let (lifetime, seconds) = if bucket.is_temporary().await? {
        (SHORT, 60)
    } else {
        (COVER_LINK, COVER_CACHE)
    };
    let cache_control = format!("private, max-age={seconds}");
    let delivery = Delivery {
        media_type: "image/jpeg",
        file_name: None,
        cache_control: &cache_control,
    };
    Ok((
        bucket
            .link(method, &key, &version, &delivery, lifetime)
            .await?,
        seconds,
    ))
}

pub fn extension(media_type: &str) -> &'static str {
    BOOKS
        .iter()
        .find(|(_, known, _)| *known == media_type)
        .map_or("bin", |(.., extension)| extension)
}

/// A name that every system can save.
fn file_name(title: &str, work: &str, media_type: &str) -> String {
    let name: String = title
        .chars()
        .filter(|c| c.is_alphanumeric() || " -_.,()".contains(*c))
        .take(100)
        .collect();
    let name = name.trim_matches(|c: char| c == '.' || c.is_whitespace());
    format!(
        "{}.{}",
        if name.is_empty() { work } else { name },
        extension(media_type)
    )
}

/// A file that was checked and is in its final place.
pub struct Stored {
    pub asset: String,
    pub version: Uuid,
    pub key: String,
    pub s3_version: String,
    pub size: u64,
    pub sha256: Vec<u8>,
    pub media_type: String,
    pub checks: serde_json::Value,
    pub scan: String,
    pub cover: Option<StoredCover>,
}

pub struct StoredCover {
    pub key: String,
    pub s3_version: String,
    pub size: u64,
    pub sha256: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// Where a file comes from.
pub struct Source<'a> {
    /// `upload`, or a provider
    pub origin: &'a str,
    pub edition: &'a str,
    pub revision: &'a str,
    pub evidence: Option<Evidence>,
}

/// The file that a new one of this type would replace, or the ID for another.
pub async fn place(
    conn: &mut AsyncPgConnection,
    instance: &str,
    media_type: &str,
) -> Result<String, AppError> {
    let known: Option<String> = sql(
        "SELECT assets.id FROM assets JOIN items ON items.id = item_id
        WHERE instance_id = $1 AND media_type = $2 AND assets.state = 'active' ORDER BY assets.created_at LIMIT 1",
    )
    .bind(instance)
    .bind(media_type)
    .value(conn)
    .await?;
    Ok(known.unwrap_or_else(|| format!("f{}", random_id(11))))
}

/// Gives a file to members. Creates the item if this is the edition's first one. Must run in a
/// transaction, after checking that nothing has changed.
#[expect(
    clippy::too_many_lines,
    reason = "one step after another, in one transaction"
)]
pub async fn publish(
    conn: &mut AsyncPgConnection,
    origin: &Url,
    author: Author,
    library: &str,
    instance: &str,
    stored: &Stored,
    source: Source<'_>,
) -> Result<(), AppError> {
    crate::inventory::take_turns(conn).await?;
    let edition = graph::get_active(conn, instance, Kind::Instance).await?;
    let holder = crate::inventory::organization(conn, origin, author, library).await?;
    let known: Option<String> = sql(
        "SELECT items.id FROM items JOIN entities USING (id)
        WHERE instance_id = $1 AND digital AND state <> 'merged' ORDER BY state = 'retired', created_at LIMIT 1",
    )
    .bind(instance)
    .value(conn)
    .await?;
    let mut change = ChangeSet::new("add a file");
    change.evidence = source.evidence;
    change.local_only = true;
    let item = if let Some(id) = known {
        id
    } else {
        let id = change.entity(Kind::Item, State::Published, Some(instance));
        if let Some(new) = change.create.last_mut() {
            new.digital = true;
        }
        let node = NamedNode::new_unchecked(entity_iri(origin, &id));
        change.state(
            &id,
            [
                triple(node.clone(), rdf_type(), bf("Item")),
                triple(node.clone(), bf("itemOf"), edition.node()),
                triple(node, bf("heldBy"), holder),
            ],
        );
        id
    };
    let node = NamedNode::new_unchecked(entity_iri(origin, &item));
    let locator = file_node(origin, &stored.asset);
    let described = load(conn, std::slice::from_ref(&item)).await?;
    if !described
        .iter()
        .any(|known| known.quad.object == locator.clone().into())
    {
        change.state(
            &item,
            [triple(node.clone(), bf("electronicLocator"), locator)],
        );
        change.state(&item, encoding(&node, &stored.media_type));
    }
    // A reader has to get the edition and the work along with the file.
    let work: Option<String> = sql("SELECT work_id FROM instances WHERE id = $1")
        .bind(instance)
        .value(conn)
        .await?;
    for id in [
        item.clone(),
        instance.to_owned(),
        work.context("the edition has no work")?,
    ] {
        if let Some(entity) = graph::find(conn, &id).await?
            && matches!(entity.state, State::Draft | State::Retired)
            && (entity.kind != Kind::Work)
        {
            change.states.insert(id, State::Published);
        }
    }
    if !change.is_empty() {
        graph::commit(conn, origin, author, &change).await?;
    }

    sql("INSERT INTO assets (id, item_id, media_type, origin, source_edition, active_version) VALUES ($1, $2, $3, $4, $5, $6)
        ON CONFLICT (id) DO UPDATE SET active_version = excluded.active_version, origin = excluded.origin,
            source_edition = excluded.source_edition, updated_at = now()")
    .bind(&stored.asset)
    .bind(&item)
    .bind(&stored.media_type)
    .bind(source.origin)
    .bind(source.edition)
    .bind(stored.version)
    .run(conn)
    .await?;
    sql("INSERT INTO asset_versions (id, asset_id, object_key, s3_version, size, sha256, checks, scan, source_revision)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)")
    .bind(stored.version)
    .bind(&stored.asset)
    .bind(&stored.key)
    .bind(&stored.s3_version)
    .bind(i64::try_from(stored.size).map_err(anyhow::Error::new)?)
    .bind(stored.sha256.clone())
    .bind(stored.checks.clone())
    .bind(&stored.scan)
    .bind(source.revision)
    .run(conn)
    .await?;
    if let Some(cover) = &stored.cover {
        // One that a librarian chose stays.
        let chosen: Option<Uuid> = sql("SELECT id FROM covers WHERE instance_id = $1 AND active AND asset_id IS DISTINCT FROM $2")
            .bind(instance)
            .bind(&stored.asset)
            .value(conn)
            .await?;
        if chosen.is_none() {
            set_cover(conn, instance, Some(&stored.asset), cover).await?;
        }
    }
    event(
        conn,
        "asset.published",
        &stored.asset,
        &stored.version.to_string(),
    )
    .await
}

/// Replaces the cover of an edition.
pub async fn set_cover(
    conn: &mut AsyncPgConnection,
    instance: &str,
    asset: Option<&str>,
    cover: &StoredCover,
) -> Result<Uuid, AppError> {
    sql("UPDATE covers SET active = false WHERE instance_id = $1 AND active")
        .bind(instance)
        .run(conn)
        .await?;
    let id: Option<Uuid> = sql(
        "INSERT INTO covers (instance_id, asset_id, object_key, s3_version, size, sha256, width, height)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING id",
    )
    .bind(instance)
    .bind(asset)
    .bind(&cover.key)
    .bind(&cover.s3_version)
    .bind(i64::try_from(cover.size).map_err(anyhow::Error::new)?)
    .bind(cover.sha256.clone())
    .bind(i32::try_from(cover.width).map_err(anyhow::Error::new)?)
    .bind(i32::try_from(cover.height).map_err(anyhow::Error::new)?)
    .value(conn)
    .await?;
    Ok(id.context("no cover")?)
}

pub async fn remove_cover(conn: &mut AsyncPgConnection, instance: &str) -> Result<(), AppError> {
    sql("UPDATE covers SET active = false WHERE instance_id = $1 AND active")
        .bind(instance)
        .run(conn)
        .await?;
    Ok(())
}

fn file_node(origin: &Url, asset: &str) -> NamedNode {
    NamedNode::new_unchecked(format!(
        "{}/files/{asset}",
        origin.as_str().trim_end_matches('/')
    ))
}

fn encoding(item: &NamedNode, media_type: &str) -> Vec<Triple> {
    let name = match media_type {
        "application/epub+zip" => "EPUB",
        "application/pdf" => "PDF",
        _ => "Text",
    };
    let node = BlankNode::default();
    vec![
        triple(item.clone(), bf("digitalCharacteristic"), node.clone()),
        triple(node.clone(), rdf_type(), bf("EncodingFormat")),
        triple(node, label(), text(name, "")),
    ]
}

async fn event(
    conn: &mut AsyncPgConnection,
    kind: &str,
    asset: &str,
    key: &str,
) -> Result<(), AppError> {
    sql("INSERT INTO events (key, kind, subject) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING")
        .bind(format!("{kind}:{asset}:{key}"))
        .bind(kind)
        .bind(asset)
        .run(conn)
        .await?;
    Ok(())
}

/// Takes a file away from members, and keeps the app from fetching it again. Must run in a
/// transaction.
pub async fn withdraw(
    conn: &mut AsyncPgConnection,
    origin: &Url,
    author: Author,
    id: &str,
    reason: &str,
) -> Result<(), AppError> {
    #[derive(Deserialize)]
    struct Row {
        item_id: String,
        work_id: String,
        origin: String,
        source_edition: String,
    }
    let reason = crate::catalogue::record::clean(reason, false);
    if reason.is_empty() {
        return Err(AppError::field("reason", "Say why."));
    }
    let row: Option<Row> = sql(
        "UPDATE assets SET state = 'withdrawn', reason = $2, updated_at = now() FROM items
        JOIN instances ON instances.id = instance_id
        WHERE assets.id = $1 AND items.id = item_id AND assets.state <> 'withdrawn'
        RETURNING item_id, work_id, assets.origin, source_edition",
    )
    .bind(id)
    .bind(&reason)
    .optional(conn)
    .await?;
    let row =
        row.ok_or_else(|| AppError::Conflict("This file is already withdrawn.".to_owned()))?;
    // The same edition must not come back for this work, nor another one in its place.
    sql("INSERT INTO suppressions (scope, work_id, reason, created_by)
        SELECT 'work', $1, $2, $3 WHERE NOT EXISTS (SELECT FROM current_suppressions WHERE work_id = $1)")
    .bind(&row.work_id)
    .bind(&reason)
    .bind(author.user)
    .run(conn)
    .await?;
    if row.origin != "upload" {
        sql("INSERT INTO suppressions (scope, provider, source_edition, reason, created_by) VALUES ('edition', $1, $2, $3, $4)")
            .bind(&row.origin)
            .bind(&row.source_edition)
            .bind(&reason)
            .bind(author.user)
            .run(conn)
            .await?;
    }
    sql("UPDATE targets SET state = 'withdrawn', reason = $2 WHERE work_id = $1")
        .bind(&row.work_id)
        .bind(&reason)
        .run(conn)
        .await?;
    set_locator(conn, origin, author, &row.item_id, id, false, &reason).await?;
    event(conn, "asset.withdrawn", id, &Uuid::new_v4().to_string()).await
}

/// Gives a withdrawn file back to members. Must run in a transaction.
pub async fn restore(
    conn: &mut AsyncPgConnection,
    origin: &Url,
    author: Author,
    id: &str,
    reason: &str,
) -> Result<(), AppError> {
    let reason = crate::catalogue::record::clean(reason, false);
    if reason.is_empty() {
        return Err(AppError::field("reason", "Say why."));
    }
    let item: Option<String> = sql(
        "UPDATE assets SET state = 'active', reason = $2, updated_at = now() WHERE id = $1 AND state <> 'active'
            AND EXISTS (SELECT FROM asset_versions WHERE id = active_version AND intact AND purged_at IS NULL AND scan <> 'infected')
            AND NOT EXISTS (SELECT FROM assets AS other WHERE other.item_id = assets.item_id
                AND other.media_type = assets.media_type AND other.state = 'active')
        RETURNING item_id",
    )
    .bind(id)
    .bind(&reason)
    .value(conn)
    .await?;
    let item = item.ok_or_else(|| {
        AppError::Conflict("This file can’t be given back. It was deleted or damaged, or another has taken its place.".to_owned())
    })?;
    set_locator(conn, origin, author, &item, id, true, &reason).await?;
    event(conn, "asset.restored", id, &Uuid::new_v4().to_string()).await
}

/// Keeps the description of an item in step with its files.
async fn set_locator(
    conn: &mut AsyncPgConnection,
    origin: &Url,
    author: Author,
    item: &str,
    asset: &str,
    available: bool,
    reason: &str,
) -> Result<(), AppError> {
    let node = NamedNode::new_unchecked(entity_iri(origin, item));
    let locator = file_node(origin, asset);
    let mut change = ChangeSet::new(if available {
        "give a file back"
    } else {
        "withdraw a file"
    });
    reason.clone_into(&mut change.explanation);
    change.local_only = true;
    let described = load(conn, &[item.to_owned()]).await?;
    let known = described
        .iter()
        .find(|known| known.quad.object == locator.clone().into());
    match known {
        Some(known) if !available => {
            change.remove.insert(known.id);
        }
        None if available => change.state(item, [triple(node, bf("electronicLocator"), locator)]),
        _ => {}
    }
    let active: Option<i64> =
        sql("SELECT count(*) FROM assets WHERE item_id = $1 AND state = 'active'")
            .bind(item)
            .value(conn)
            .await?;
    let state = if active.unwrap_or(0) > 0 {
        State::Published
    } else {
        State::Retired
    };
    if graph::get(conn, item).await?.state != state {
        change.states.insert(item.to_owned(), state);
    }
    if !change.is_empty() {
        graph::commit(conn, origin, author, &change).await?;
    }
    Ok(())
}

/// Asks the worker to delete a withdrawn file for good.
pub async fn purge(
    conn: &mut AsyncPgConnection,
    user: Uuid,
    id: &str,
    reason: &str,
) -> Result<Uuid, AppError> {
    let reason = crate::catalogue::record::clean(reason, false);
    if reason.is_empty() {
        return Err(AppError::field("reason", "Say why."));
    }
    let state: Option<String> = sql("SELECT state FROM assets WHERE id = $1")
        .bind(id)
        .value(conn)
        .await?;
    match state.as_deref() {
        None => Err(AppError::NotFound),
        Some("withdrawn") => {
            let job = jobs::New::of("purge", json!({ "asset": id, "reason": reason }));
            jobs::enqueue(conn, &job.once(format!("purge:{id}")).by(user)).await
        }
        Some(_) => Err(AppError::Conflict(
            "Withdraw the file before deleting it for good.".to_owned(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_are_safe() {
        for (title, expected) in [
            ("Emma", "Emma.epub"),
            ("../etc/passwd\r\n\"", "etcpasswd.epub"),
            ("…", "w1.epub"),
            ("Война и мир.", "Война и мир.epub"),
        ] {
            assert_eq!(file_name(title, "w1", "application/epub+zip"), expected);
        }
    }
}

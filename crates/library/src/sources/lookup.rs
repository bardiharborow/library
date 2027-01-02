//! Looking a book up for a librarian. Every source answers on its own, so that a slow one only delays
//! itself.

use diesel_async::{AsyncConnection, AsyncPgConnection};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use super::{Failure, Found, Level, Link, Provider, Query, ask};
use crate::{
    AppError, AppState,
    catalogue::{Record, mapping},
    graph::Identity,
    jobs::{self, Lease, Outcome},
    sql::sql,
};

/// The sources that can answer a query, and why the others can't.
fn plan(query: &Query) -> [(Provider, Option<&'static str>); 3] {
    Provider::METADATA.map(|provider| {
        let reason = match (provider, query) {
            (Provider::OpenLibrary, Query::Lc(_) | Query::Wikidata(_))
            | (Provider::Lc, Query::OpenLibrary(_) | Query::Wikidata(_)) => {
                Some("The number belongs to another source.")
            }
            (Provider::OpenLibrary | Provider::Lc, Query::Gutenberg(_)) => {
                Some("The source doesn’t know these numbers.")
            }
            (Provider::OpenLibrary | Provider::Lc, Query::Doi(_)) => {
                Some("The source doesn’t know DOIs.")
            }
            (Provider::Wikidata, Query::Lc(_)) => Some("Wikidata doesn’t know these addresses."),
            _ => None,
        };
        (provider, reason)
    })
}

/// Starts a lookup, and returns the job's ID. Without `only`, every source is asked that can answer.
/// Must run in a transaction.
pub async fn start(
    conn: &mut AsyncPgConnection,
    user: Uuid,
    query: &Query,
    only: Option<&[Provider]>,
) -> Result<Uuid, AppError> {
    let id = jobs::enqueue(
        conn,
        &jobs::New::of("lookup", json!({ "query": query })).by(user),
    )
    .await?;
    add_sources(conn, id, query).await?;
    if let Some(only) = only {
        let only: Vec<&str> = only.iter().map(|provider| provider.key()).collect();
        sql("DELETE FROM lookup_sources WHERE job_id = $1 AND provider <> ALL ($2)")
            .bind(id)
            .bind(&only[..])
            .run(conn)
            .await?;
    }
    Ok(id)
}

pub(super) async fn add_sources(
    conn: &mut AsyncPgConnection,
    job: Uuid,
    query: &Query,
) -> Result<(), AppError> {
    for (provider, skipped) in plan(query) {
        sql("INSERT INTO lookup_sources (job_id, provider, state, reason)
            SELECT $1, id, CASE WHEN $3 <> '' OR NOT enabled THEN 'skipped' ELSE 'pending' END,
                CASE WHEN enabled THEN $3 ELSE 'An administrator has turned this source off.' END
            FROM providers WHERE id = $2
            ON CONFLICT (job_id, provider) DO UPDATE SET state = excluded.state, reason = excluded.reason, updated_at = now()")
            .bind(job)
            .bind(provider.key())
            .bind(skipped.unwrap_or(""))
            .run(conn)
            .await?;
    }
    Ok(())
}

#[derive(Deserialize)]
struct Payload {
    query: Query,
}

/// Asks the sources that haven't answered yet.
pub async fn run(state: &AppState, lease: &Lease) -> Result<Outcome, AppError> {
    let payload: Payload =
        serde_json::from_value(lease.payload.clone()).map_err(anyhow::Error::new)?;
    ask_all(state, lease, &payload.query, None).await
}

/// Saves what each source knows, as soon as it answers.
pub(super) async fn ask_all(
    state: &AppState,
    lease: &Lease,
    query: &Query,
    work: Option<&str>,
) -> Result<Outcome, AppError> {
    let pending: Vec<String> = {
        let mut conn = state.db.get().await?;
        sql("SELECT provider FROM lookup_sources WHERE job_id = $1 AND state IN ('pending', 'retry_wait')")
            .bind(lease.id)
            .values(&mut conn)
            .await?
    };
    let asked = pending
        .iter()
        .filter_map(|provider| Provider::parse(provider));
    let results = futures_util::future::join_all(asked.map(async |provider| {
        let answer = tokio::time::timeout(
            std::time::Duration::from_secs(90),
            ask(state, provider, query),
        )
        .await;
        let answer = answer
            .unwrap_or_else(|_| Err(Failure::Unavailable("The source took too long.".to_owned())));
        save(state, lease, provider, work, &answer).await?;
        Ok::<_, AppError>(answer.err())
    }))
    .await;
    let mut temporary = None;
    for failure in results {
        if let Some(failure) = failure?.filter(Failure::is_temporary) {
            temporary = Some(failure);
        }
    }
    let mut conn = state.db.get().await?;
    let failed: Option<i64> = sql("SELECT count(*) FROM lookup_sources WHERE job_id = $1 AND state IN ('failed', 'retry_wait')")
        .bind(lease.id)
        .value(&mut conn)
        .await?;
    match temporary {
        // People are waiting, so this gives up sooner than other jobs.
        Some(failure) if lease.attempts < 3 => Ok(Outcome::Retry {
            reason: failure.to_string(),
            after: None,
        }),
        _ if failed.unwrap_or(0) > 0 => {
            sql("UPDATE lookup_sources SET state = 'failed' WHERE job_id = $1 AND state = 'retry_wait'")
                .bind(lease.id)
                .run(&mut conn)
                .await?;
            Ok(Outcome::Partial(json!({})))
        }
        _ => Ok(Outcome::Done(json!({}))),
    }
}

async fn save(
    state: &AppState,
    lease: &Lease,
    provider: Provider,
    work: Option<&str>,
    answer: &Result<Vec<Found>, Failure>,
) -> Result<(), AppError> {
    let mut conn = state.db.get().await?;
    conn.transaction(async |conn| {
        lease.check(conn).await?;
        let (status, reason) = match answer {
            Ok(found) if found.is_empty() => ("no_match", String::new()),
            Ok(_) => ("matched", String::new()),
            Err(failure) if failure.is_temporary() => ("retry_wait", failure.to_string()),
            Err(Failure::Disabled) => ("skipped", Failure::Disabled.to_string()),
            Err(failure) => ("failed", failure.to_string()),
        };
        sql("UPDATE lookup_sources SET state = $3, reason = $4, updated_at = now() WHERE job_id = $1 AND provider = $2")
            .bind(lease.id)
            .bind(provider.key())
            .bind(status)
            .bind(reason)
            .run(conn)
            .await?;
        sql("DELETE FROM lookup_proposals WHERE job_id = $1 AND provider = $2")
            .bind(lease.id)
            .bind(provider.key())
            .run(conn)
            .await?;
        for (position, found) in answer.iter().flatten().enumerate() {
            let candidate = &found.candidate;
            let kind = if found.level == Level::Work { "work" } else { "instance" };
            let source = mapping::keep_source(
                conn,
                &candidate.source,
                kind,
                &candidate.key,
                &address(found),
                media_type(&candidate.format),
                &candidate.original,
            )
            .await?;
            sql("INSERT INTO lookup_proposals (job_id, provider, position, source_record_id, level, basis, record, work_id)
                VALUES ($1, $2, $3, $4, $5, $6, $7, $8)")
                .bind(lease.id)
                .bind(provider.key())
                .bind(i32::try_from(position).unwrap_or(i32::MAX))
                .bind(source)
                .bind(kind)
                .bind(&found.basis)
                .bind(json!({ "record": candidate.record, "links": found.links }))
                .bind(work.map(str::to_owned))
                .run(conn)
                .await?;
        }
        Ok(())
    })
    .await
}

fn media_type(format: &str) -> &'static str {
    match format {
        "nquads" => "application/n-quads",
        "marcxml" => "application/marcxml+xml",
        _ => "application/json",
    }
}

/// Where people can read a source's record.
fn address(found: &Found) -> String {
    let key = &found.candidate.key;
    match found.candidate.source.as_str() {
        "openlibrary" if key.ends_with('W') => format!("https://openlibrary.org/works/{key}"),
        "openlibrary" => format!("https://openlibrary.org/books/{key}"),
        "lc" => format!("http://id.loc.gov/{key}"),
        "lc_catalog" => format!(
            "https://lccn.loc.gov/{}",
            found
                .candidate
                .record
                .identifier("lccn")
                .unwrap_or_default()
        ),
        "wikidata" => format!("http://www.wikidata.org/entity/{key}"),
        _ => String::new(),
    }
}

/// How one source is doing.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct Source {
    pub provider: String,
    pub state: String,
    pub reason: String,
}

impl Source {
    pub fn label(&self) -> &str {
        super::label(&self.provider)
    }

    pub fn state_label(&self) -> &str {
        match self.state.as_str() {
            "pending" => "Asking",
            "matched" => "Found something",
            "no_match" => "Found nothing",
            "retry_wait" => "Will try again",
            "failed" => "Failed",
            _ => "Not asked",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Details {
    pub record: Record,
    pub links: Vec<Link>,
}

/// A description that could be the book.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct Proposal {
    pub id: Uuid,
    pub provider: String,
    pub level: Level,
    pub basis: String,
    pub record: Details,
    /// Where the source's own record is
    pub address: String,
    pub source_record: Option<Uuid>,
    pub retrieved_at: Option<String>,
}

impl Proposal {
    pub fn label(&self) -> &str {
        super::label(&self.provider)
    }

    /// The address as a link, if it is one
    pub fn link(&self) -> Option<&str> {
        Some(self.address.as_str()).filter(|address| address.starts_with("http"))
    }

    /// Says that an entity is what the source described.
    pub fn identities(&self, work: &str, instance: Option<&str>) -> Vec<Identity> {
        let identity =
            |entity: &str, kind: &'static str, provider: &str, external_id: String| Identity {
                entity: entity.to_owned(),
                provider: provider.to_owned(),
                kind,
                external_id,
                source_record: self.source_record,
            };
        let mut identities = Vec::new();
        let external = mapping::normalize_authority(&self.address);
        let provider = mapping::provider_of(&external).to_owned();
        match (self.level, instance) {
            _ if external.is_empty() || provider == "other" => {}
            (Level::Work, _) => identities.push(identity(work, "work", &provider, external)),
            (Level::Instance, Some(instance)) => {
                identities.push(identity(instance, "instance", &provider, external));
            }
            (Level::Instance, None) => {}
        }
        // The source's own statement about which work it belongs to
        for link in self
            .record
            .links
            .iter()
            .filter(|link| link.provider == "lc" && link.kind == "work")
        {
            identities.push(identity(
                work,
                "work",
                "lc",
                mapping::normalize_authority(&link.id),
            ));
        }
        identities.dedup();
        identities
    }
}

const PROPOSALS: &str = "SELECT p.id, p.provider, p.level, p.basis, p.record,
        coalesce(s.source_iri, '') AS address, p.source_record_id AS source_record, s.retrieved_at
    FROM lookup_proposals p LEFT JOIN source_records s ON s.id = p.source_record_id";

/// A lookup as far as it has got.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Lookup {
    pub id: Uuid,
    pub state: String,
    pub query: Query,
    pub sources: Vec<Source>,
    pub proposals: Vec<Proposal>,
}

impl Lookup {
    pub fn is_done(&self) -> bool {
        self.sources.iter().all(|source| source.state != "pending")
    }
}

pub async fn load(conn: &mut AsyncPgConnection, job: Uuid) -> Result<Lookup, AppError> {
    let status = jobs::status(conn, job).await?;
    if status.kind != "lookup" {
        return Err(AppError::NotFound);
    }
    let payload: Payload = serde_json::from_value(status.payload).map_err(anyhow::Error::new)?;
    let sources = sql("SELECT provider, state, reason FROM lookup_sources WHERE job_id = $1 ORDER BY array_position($2, provider)")
        .bind(job)
        .bind(&Provider::METADATA.map(Provider::key)[..])
        .all(conn)
        .await?;
    let proposals = sql(format!("{PROPOSALS} WHERE p.job_id = $1 ORDER BY p.level = 'work', array_position($2, p.provider), p.position"))
        .bind(job)
        .bind(&Provider::METADATA.map(Provider::key)[..])
        .all(conn)
        .await?;
    Ok(Lookup {
        id: job,
        state: status.state,
        query: payload.query,
        sources,
        proposals,
    })
}

/// Waits a moment for answers, so that most people see them without loading the page again.
pub async fn wait(
    state: &AppState,
    job: Uuid,
    longest: std::time::Duration,
) -> Result<Lookup, AppError> {
    let deadline = tokio::time::Instant::now() + longest;
    loop {
        let lookup = load(&mut *state.db.get().await?, job).await?;
        if lookup.is_done() || tokio::time::Instant::now() >= deadline {
            return Ok(lookup);
        }
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    }
}

pub async fn proposal(conn: &mut AsyncPgConnection, id: Uuid) -> Result<Proposal, AppError> {
    sql(format!("{PROPOSALS} WHERE p.id = $1"))
        .bind(id)
        .optional(conn)
        .await?
        .ok_or(AppError::NotFound)
}

/// What sources say about a work that is there already, and nobody has looked at yet.
pub async fn suggestions(
    conn: &mut AsyncPgConnection,
    work: &str,
) -> Result<Vec<Proposal>, AppError> {
    sql(format!("{PROPOSALS} WHERE p.work_id = $1 AND p.resolved_at IS NULL ORDER BY array_position($2, p.provider), p.position"))
        .bind(work)
        .bind(&Provider::METADATA.map(Provider::key)[..])
        .all(conn)
        .await
}

pub async fn resolve(conn: &mut AsyncPgConnection, work: &str) -> Result<(), AppError> {
    sql("UPDATE lookup_proposals SET resolved_at = now() WHERE work_id = $1 AND resolved_at IS NULL").bind(work).run(conn).await?;
    Ok(())
}

/// The source's own text, to take over what the form doesn't show.
pub async fn original(
    conn: &mut AsyncPgConnection,
    proposal: &Proposal,
) -> Result<Option<mapping::Description>, AppError> {
    let Some(source) = proposal.source_record else {
        return Ok(None);
    };
    let found: Option<(String, String, String)> = sql(
        "SELECT jsonb_build_array(media_type, external_id, body) FROM source_records WHERE id = $1",
    )
    .bind(source)
    .value(conn)
    .await?;
    Ok(found
        .filter(|(media_type, ..)| media_type == "application/n-quads")
        .and_then(|(_, key, body)| super::lc::description(&key, &body)))
}

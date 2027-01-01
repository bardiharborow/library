//! Work that takes too long for a request. Jobs wait in the database, and every instance of the
//! app takes from the same queue.

use std::time::Duration;

use anyhow::{Context, anyhow};
use diesel::{prelude::*, sql_query, sql_types};
use diesel_async::{AsyncConnection, AsyncPgConnection, RunQueryDsl};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use time::OffsetDateTime;
use url::Url;
use uuid::Uuid;

use crate::{
    AppError, AppState, auth,
    catalogue::{Candidate, marc, store},
    circulation, covers, files,
    schema::{jobs, lookup_cache},
    sources::{self, Query},
};

/// A job is assumed to be abandoned if its worker hasn't said otherwise for this long.
const LEASE: Duration = Duration::from_secs(60);
const POLL_INTERVAL: Duration = Duration::from_secs(5);
const MAX_ATTEMPTS: i32 = 3;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", tag = "kind")]
pub enum Job {
    /// Asks every metadata source about a publication.
    Lookup {
        query: Query,
        /// The instance to improve, or none to add one
        instance_id: Option<i64>,
        /// The work to add the instance to
        work_id: Option<i64>,
    },
    /// Adds records from another catalogue.
    Import { xml: String },
    /// Finds new and changed files in the bucket.
    Scan,
    /// Downloads a cover for an instance.
    Cover { instance_id: i64, url: Url },
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct LookupResult {
    pub candidates: Vec<Candidate>,
    /// Pairs of a source and what went wrong
    pub errors: Vec<(String, String)>,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportResult {
    pub added: Vec<i64>,
    /// Titles of records that were already here
    pub duplicates: Vec<String>,
    pub untitled: usize,
}

/// A job and how far it has got.
#[derive(Debug, Queryable, Selectable)]
#[diesel(table_name = jobs, check_for_backend(diesel::pg::Pg))]
pub struct Status {
    pub uuid: Uuid,
    pub payload: Value,
    pub state: String,
    pub result: Option<Value>,
    pub error: String,
}

/// Adds a job to the queue, and returns the UUID for its page. Call [`AppState::new_job`]'s `notify_one` once it is committed.
pub async fn add(conn: &mut AsyncPgConnection, job: &Job) -> Result<Uuid, AppError> {
    let payload = serde_json::to_value(job).context("failed to store a job")?;
    Ok(diesel::insert_into(jobs::table)
        .values(jobs::payload.eq(payload))
        .returning(jobs::uuid)
        .get_result(conn)
        .await?)
}

pub async fn status(conn: &mut AsyncPgConnection, uuid: Uuid) -> Result<Status, AppError> {
    jobs::table
        .filter(jobs::uuid.eq(uuid))
        .select(Status::as_select())
        .first(conn)
        .await
        .optional()?
        .ok_or(AppError::NotFound)
}

/// Runs jobs forever.
pub async fn work(state: AppState) {
    loop {
        match run_next(&state).await {
            Ok(true) => {}
            Ok(false) => {
                // The timeout finds jobs from other instances, and abandoned ones.
                let _ = tokio::time::timeout(POLL_INTERVAL, state.new_job.notified()).await;
            }
            Err(error) => {
                report("job queue failed", &error);
                tokio::time::sleep(POLL_INTERVAL).await;
            }
        }
    }
}

fn report(what: &str, error: &anyhow::Error) {
    // Passed as an error, not text, so that Sentry gets each cause separately.
    let error: &(dyn std::error::Error + 'static) = error.as_ref();
    tracing::error!(error, "{what}");
}

/// Runs the next job, if there is one.
pub async fn run_next(state: &AppState) -> anyhow::Result<bool> {
    #[derive(QueryableByName)]
    struct Claimed {
        #[diesel(sql_type = sql_types::BigInt)]
        id: i64,
        #[diesel(sql_type = sql_types::Jsonb)]
        payload: Value,
        #[diesel(sql_type = sql_types::Integer)]
        attempts: i32,
    }
    let claimed: Option<Claimed> = {
        let mut conn = state.db.get().await?;
        sql_query(
            "UPDATE jobs SET state = 'running', attempts = attempts + 1,
                run_at = now() + make_interval(secs => $1)
            WHERE id = (SELECT id FROM jobs
                WHERE state IN ('queued', 'running') AND run_at <= now()
                ORDER BY run_at, id LIMIT 1 FOR UPDATE SKIP LOCKED)
            RETURNING id, payload, attempts",
        )
        .bind::<sql_types::Double, _>(LEASE.as_secs_f64())
        .get_result(&mut conn)
        .await
        .optional()?
    };
    let Some(Claimed {
        id,
        payload,
        attempts,
    }) = claimed
    else {
        return Ok(false);
    };

    let result = if attempts > MAX_ATTEMPTS {
        Err(anyhow!("the job was interrupted {MAX_ATTEMPTS} times"))
    } else {
        tokio::select! {
            result = run(state, id, payload) => result,
            error = keep_lease(state, id) => return Err(error),
        }
    };
    if let Err(error) = result {
        let text = format!("{error:#}").replace('\0', "");
        report("job failed", &error);
        let mut conn = state.db.get().await?;
        diesel::update(jobs::table.find(id))
            .set((jobs::state.eq("failed"), jobs::error.eq(text)))
            .execute(&mut conn)
            .await?;
    }
    Ok(true)
}

/// Only returns if it fails.
async fn keep_lease(state: &AppState, id: i64) -> anyhow::Error {
    loop {
        tokio::time::sleep(LEASE / 3).await;
        let renew = async {
            let mut conn = state.db.get().await?;
            sql_query("UPDATE jobs SET run_at = now() + make_interval(secs => $1) WHERE id = $2")
                .bind::<sql_types::Double, _>(LEASE.as_secs_f64())
                .bind::<sql_types::BigInt, _>(id)
                .execute(&mut conn)
                .await?;
            anyhow::Ok(())
        };
        if let Err(error) = renew.await {
            return error.context("failed to keep a job");
        }
    }
}

async fn run(state: &AppState, id: i64, payload: Value) -> anyhow::Result<()> {
    match serde_json::from_value(payload).context("unknown job")? {
        Job::Lookup { query, .. } => {
            let result = lookup(state, &query).await?;
            let mut conn = state.db.get().await?;
            finish(&mut conn, id, &result).await?;
        }
        Job::Import { xml } => {
            let mut conn = state.db.get().await?;
            // Also marks the job as done, so that an interrupted import can't be repeated.
            conn.transaction(async |conn| {
                let result = import(conn, &xml).await?;
                finish(conn, id, &result).await
            })
            .await?;
        }
        Job::Scan => {
            let result = files::scan(state).await?;
            let mut conn = state.db.get().await?;
            finish(&mut conn, id, &result).await?;
        }
        Job::Cover { instance_id, url } => {
            let file = sources::download(state, url).await?;
            let jpeg = covers::convert(file).await?;
            let mut conn = state.db.get().await?;
            conn.transaction(async |conn| {
                let cover = covers::add(conn, &jpeg).await?;
                covers::set(conn, instance_id, Some(cover)).await?;
                finish(conn, id, &()).await
            })
            .await?;
        }
    }
    Ok(())
}

async fn finish(
    conn: &mut AsyncPgConnection,
    id: i64,
    result: &impl Serialize,
) -> Result<(), AppError> {
    let result = serde_json::to_value(result).context("failed to store a job's result")?;
    diesel::update(jobs::table.find(id))
        .set((jobs::state.eq("done"), jobs::result.eq(result)))
        .execute(conn)
        .await?;
    Ok(())
}

async fn lookup(state: &AppState, query: &Query) -> anyhow::Result<LookupResult> {
    let mut result = LookupResult::default();
    for source in state.sources.iter() {
        let cached: Option<Value> = {
            let mut conn = state.db.get().await?;
            sql_query(
                "DELETE FROM lookup_cache WHERE fetched_at < now() - make_interval(days => 7)",
            )
            .execute(&mut conn)
            .await?;
            lookup_cache::table
                .find((source.id(), query.key()))
                .select(lookup_cache::candidates)
                .first(&mut conn)
                .await
                .optional()?
        };
        if let Some(cached) = cached {
            let cached: Vec<Candidate> = serde_json::from_value(cached)?;
            result.candidates.extend(cached);
            continue;
        }
        match source.search(state, query).await {
            Ok(mut candidates) => {
                for candidate in &mut candidates {
                    // Postgres can't store this character, not even in JSON.
                    candidate.original =
                        candidate.original.replace("\\u0000", "").replace('\0', "");
                    candidate.key = candidate.key.replace('\0', "");
                }
                let mut conn = state.db.get().await?;
                diesel::insert_into(lookup_cache::table)
                    .values((
                        lookup_cache::source.eq(source.id()),
                        lookup_cache::query.eq(query.key()),
                        lookup_cache::candidates.eq(serde_json::to_value(&candidates)?),
                    ))
                    .on_conflict_do_nothing()
                    .execute(&mut conn)
                    .await?;
                result.candidates.extend(candidates);
            }
            // One that is down shouldn't hide what the others know.
            Err(error) => {
                tracing::warn!("{} lookup failed: {error:#}", source.id());
                result
                    .errors
                    .push((source.id().to_owned(), error.to_string()));
            }
        }
    }
    Ok(result)
}

async fn import(conn: &mut AsyncPgConnection, xml: &str) -> Result<ImportResult, AppError> {
    let mut result = ImportResult::default();
    for (record, original) in marc::read(xml)? {
        if record.title.is_empty() {
            result.untitled += 1;
        } else if !store::matching(conn, &record).await?.is_empty() {
            result.duplicates.push(record.title);
        } else {
            let source = "marcxml";
            let instance_id =
                store::create(conn, &record, &store::all_from(&record, source), None).await?;
            let candidate = Candidate {
                source: source.to_owned(),
                key: marc::control_number(&original),
                format: source.to_owned(),
                original,
                record,
            };
            store::keep_original(conn, instance_id, &candidate).await?;
            result.added.push(instance_id);
        }
    }
    Ok(result)
}

/// Removes what is no longer needed, every hour.
pub async fn keep_house(state: AppState) {
    let mut interval = tokio::time::interval(Duration::from_secs(3600));
    loop {
        interval.tick().await;
        if let Err(error) = clean_up(&state).await {
            report("clean-up failed", &error);
        }
    }
}

pub async fn clean_up(state: &AppState) -> anyhow::Result<()> {
    let mut conn = state.db.get().await?;
    auth::delete_expired_sessions(&mut conn).await?;
    covers::delete_unused(&mut conn).await?;
    diesel::delete(
        jobs::table
            .filter(jobs::state.eq_any(["done", "failed"]))
            .filter(jobs::created_at.lt(OffsetDateTime::now_utc() - time::Duration::days(30))),
    )
    .execute(&mut conn)
    .await?;
    circulation::expire_holds(&mut conn, &state.config, circulation::today()).await?;
    Ok(())
}

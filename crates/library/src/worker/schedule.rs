//! What happens every hour and every night. Each schedule remembers when it last started, so that it
//! catches up after the library was off.

use std::{path::PathBuf, time::Duration};

use anyhow::Context;
use diesel_async::AsyncPgConnection;
use serde_json::{Value, json};
use time::{OffsetDateTime, Time};

use crate::{
    AppError, AppState,
    acquire::{self, gutenberg},
    auth, backup,
    files::uploads,
    jobs::{self, Lease, Outcome},
    monitor,
    sql::sql,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Every {
    Hour,
    Night,
}

/// Jobs, and how often they run
const SCHEDULES: [(&str, Every); 6] = [
    ("sweep", Every::Hour),
    ("rescan", Every::Hour),
    ("refresh", Every::Night),
    ("reconcile", Every::Night),
    ("verify", Every::Night),
    ("backup", Every::Night),
];

/// When a schedule should have started last. Every installation is a little later than the set time, so
/// that not all of them ask the same servers at once.
fn due(every: Every, now: OffsetDateTime, at: Time, jitter: Duration) -> OffsetDateTime {
    match every {
        Every::Hour => now - time::Duration::HOUR,
        Every::Night => {
            let today = now.replace_time(at) + jitter;
            if today <= now {
                today
            } else {
                today - time::Duration::DAY
            }
        }
    }
}

/// A delay that stays the same for an installation
async fn jitter(state: &AppState) -> Result<Duration, AppError> {
    let mut conn = state.db.get().await?;
    sql("INSERT INTO settings (key, value) VALUES ('jitter', to_jsonb($1::float8)) ON CONFLICT DO NOTHING")
        .bind(rand::random::<f64>())
        .run(&mut conn)
        .await?;
    let part: Option<f64> = sql("SELECT value FROM settings WHERE key = 'jitter'")
        .value(&mut conn)
        .await?;
    let most = f64::from(state.config.acquisition.jitter_minutes) * 60.0;
    Ok(Duration::try_from_secs_f64(part.unwrap_or(0.0) * most).unwrap_or_default())
}

/// Changes whenever the worker has reached the database, for health checks in its container.
fn alive_file() -> PathBuf {
    std::env::temp_dir().join("library-worker-alive")
}

/// Whether a worker on this system has reached the database in the last two minutes
pub fn alive() -> bool {
    std::fs::metadata(alive_file())
        .and_then(|file| file.modified())
        .is_ok_and(|at| at.elapsed().is_ok_and(|age| age < Duration::from_mins(2)))
}

/// Adds the jobs that are due. Only one worker does so for each time.
pub async fn tick(state: &AppState, now: OffsetDateTime) -> Result<Vec<&'static str>, AppError> {
    let jitter = jitter(state).await?;
    let mut conn = state.db.get().await?;
    if backup::closed(&mut conn).await?.is_some() {
        return Ok(Vec::new());
    }
    let at = acquire::plan::limits(&mut conn, &state.config.acquisition)
        .await?
        .daily_at;
    let mut started = Vec::new();
    for (name, every) in SCHEDULES {
        let useful = match name {
            "rescan" => state.s3.is_some() && state.config.processor.clamd.is_some(),
            "reconcile" | "verify" => state.s3.is_some(),
            "backup" => state.config.backup.is_some(),
            _ => true,
        };
        if !useful {
            continue;
        }
        let due = due(every, now, at, jitter);
        let ours = sql(
            "INSERT INTO schedules AS s (name, last_started) VALUES ($1, $2) ON CONFLICT (name)
            DO UPDATE SET last_started = $2 WHERE s.last_started IS NULL OR s.last_started < $3",
        )
        .bind(name)
        .bind(now)
        .bind(due)
        .run(&mut conn)
        .await?;
        if ours == 1 {
            jobs::enqueue(&mut conn, &jobs::New::of(name, json!({})).once(name)).await?;
            started.push(name);
        }
    }
    Ok(started)
}

/// When the nightly jobs start next.
pub async fn next_night(
    state: &AppState,
    conn: &mut AsyncPgConnection,
) -> Result<OffsetDateTime, AppError> {
    let jitter = jitter(state).await?;
    let at = acquire::plan::limits(conn, &state.config.acquisition)
        .await?
        .daily_at;
    Ok(due(Every::Night, OffsetDateTime::now_utc(), at, jitter) + time::Duration::DAY)
}

pub(super) async fn run(state: AppState, mut stopped: tokio::sync::watch::Receiver<bool>) {
    while !*stopped.borrow() {
        if let Err(error) = tick(&state, OffsetDateTime::now_utc()).await {
            tracing::error!(error = ?error, "the schedules can't be read");
        } else if let Err(error) = tokio::fs::write(alive_file(), "").await {
            tracing::error!(%error, "the worker can't say that it is alive");
        }
        tokio::select! {
            () = tokio::time::sleep(Duration::from_secs(30)) => {}
            _ = stopped.changed() => {}
        }
    }
}

/// Gets new lists from the sources, then checks the works that have no file yet.
pub(super) async fn refresh(state: &AppState, lease: &Lease) -> anyhow::Result<Outcome> {
    let config = &state.config.acquisition;
    let mut conn = state.db.get().await?;
    let enabled: Option<bool> = sql("SELECT enabled FROM providers WHERE id = 'gutenberg'")
        .value(&mut conn)
        .await?;
    drop(conn);
    let mut result = json!({});
    let mut failed = None;
    if config.sources.iter().any(|source| source == "gutenberg")
        && enabled == Some(true)
        && state.s3.is_some()
    {
        match gutenberg::refresh(state, lease).await {
            Ok(gutenberg::Refresh::Unchanged) => result = json!({ "gutenberg": "unchanged" }),
            Ok(gutenberg::Refresh::New { books, .. }) => result = json!({ "gutenberg": books }),
            Err(error) => {
                tracing::error!(error = ?error, "the catalogue of Project Gutenberg can't be used, so the last one stays");
                failed = Some(
                    "The catalogue of Project Gutenberg can’t be used. The last one stays in use.",
                );
            }
        }
        let mut conn = state.db.get().await?;
        sql("UPDATE providers SET last_success = CASE WHEN $1 = '' THEN now() ELSE last_success END,
                last_failure = CASE WHEN $1 <> '' THEN now() ELSE last_failure END, last_error = $1 WHERE id = 'gutenberg'")
            .bind(failed.unwrap_or(""))
            .run(&mut conn)
            .await?;
    }
    // The other sources may have something new, whatever happened to this one.
    let mut conn = state.db.get().await?;
    jobs::enqueue(&mut conn, &jobs::New::of("scan", json!({})).once("scan")).await?;
    Ok(match failed {
        Some(reason) => Outcome::Retry {
            reason: reason.to_owned(),
            after: None,
        },
        None => Outcome::Done(result),
    })
}

/// Remembers how far it got, so that a worker that takes over goes on from there.
pub(super) async fn scan(state: &AppState, lease: &Lease) -> anyhow::Result<Outcome> {
    let mut conn = state.db.get().await?;
    sql("INSERT INTO schedules (name) VALUES ('scan') ON CONFLICT DO NOTHING")
        .run(&mut conn)
        .await?;
    loop {
        lease.check(&mut conn).await?;
        let after: Option<String> = sql("SELECT high_water FROM schedules WHERE name = 'scan'")
            .value(&mut conn)
            .await?;
        let next = acquire::scan(&mut conn, state, &after.context("no schedule")?).await?;
        sql("UPDATE schedules SET high_water = $1, last_finished = CASE WHEN $1 = '' THEN now() ELSE last_finished END WHERE name = 'scan'")
            .bind(next.clone().unwrap_or_default())
            .run(&mut conn)
            .await?;
        if next.is_none() {
            return Ok(Outcome::Done(Value::Null));
        }
    }
}

/// Deletes what has expired.
pub(super) async fn sweep(state: &AppState) -> anyhow::Result<Outcome> {
    let mut conn = state.db.get().await?;
    auth::clean_up(&mut conn, &state.config).await?;
    monitor::alert(&mut conn).await?;
    let uploads = uploads::sweep(&mut conn).await?;
    for old in [
        "DELETE FROM provider_cache WHERE expires_at < now() - interval '7 days'",
        "DELETE FROM jobs WHERE state IN ('done', 'partial', 'canceled') AND finished_at < now() - interval '90 days'
            AND NOT EXISTS (SELECT FROM lookup_proposals WHERE job_id = jobs.id AND work_id IS NOT NULL AND resolved_at IS NULL)",
        "DELETE FROM audit WHERE at < now() - CASE category WHEN 'security' THEN interval '30 days' ELSE interval '1 year' END",
        "DELETE FROM transfer_budget WHERE day < now() - interval '90 days'",
    ] {
        sql(old).run(&mut conn).await?;
    }
    Ok(Outcome::Done(json!({ "uploads": uploads })))
}

#[cfg(test)]
mod tests {
    use time::macros::{datetime, time};

    use super::*;

    #[test]
    fn nights_start_a_little_after_the_set_time() {
        let jitter = Duration::from_secs(600);
        for (now, expected) in [
            (
                datetime!(2027-01-02 03:10 UTC),
                datetime!(2027-01-02 03:10 UTC),
            ),
            (
                datetime!(2027-01-02 03:09 UTC),
                datetime!(2027-01-01 03:10 UTC),
            ),
            (
                datetime!(2027-01-02 23:00 UTC),
                datetime!(2027-01-02 03:10 UTC),
            ),
        ] {
            assert_eq!(due(Every::Night, now, time!(03:00), jitter), expected);
        }
        let now = datetime!(2027-01-02 03:10 UTC);
        assert_eq!(
            due(Every::Hour, now, time!(03:00), jitter),
            datetime!(2027-01-02 02:10 UTC)
        );
    }
}

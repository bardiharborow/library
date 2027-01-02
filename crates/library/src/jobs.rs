//! Work that takes too long for a request. Jobs wait in the database, where workers lease them. A
//! worker that stops loses its lease, and another one starts the job again.

use std::time::Duration;

use anyhow::Context;
use diesel_async::AsyncPgConnection;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::{AppError, sql::sql};

/// How long a worker may be silent before its job is given to another
pub const LEASE: Duration = Duration::from_secs(60);
/// The delays before trying again after a failure that may pass. Then the job is parked.
pub const RETRIES: [u64; 5] = [60, 5 * 60, 30 * 60, 2 * 3600, 12 * 3600];

/// A job to add.
#[derive(Debug, Clone)]
pub struct New {
    pub kind: &'static str,
    pub payload: Value,
    pub key: Option<String>,
    pub due_at: Option<OffsetDateTime>,
    pub created_by: Option<Uuid>,
}

impl New {
    pub fn of(kind: &'static str, payload: Value) -> Self {
        Self {
            kind,
            payload,
            key: None,
            due_at: None,
            created_by: None,
        }
    }

    /// If a job with this key is waiting, it is used instead. If one is running, it runs again.
    #[must_use]
    pub fn once(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }

    #[must_use]
    pub fn by(mut self, user: Uuid) -> Self {
        self.created_by = Some(user);
        self
    }

    #[must_use]
    pub fn at(mut self, due_at: OffsetDateTime) -> Self {
        self.due_at = Some(due_at);
        self
    }
}

/// Adds a job, and returns its ID or that of the one it was combined with.
pub async fn enqueue(conn: &mut AsyncPgConnection, job: &New) -> Result<Uuid, AppError> {
    let id = sql(
        "INSERT INTO jobs (kind, payload, dedupe_key, due_at, created_by)
        VALUES ($1, $2, $3, coalesce($4, now()), $5)
        ON CONFLICT (dedupe_key) WHERE state IN ('queued', 'running', 'retry_wait') DO UPDATE SET
            payload = excluded.payload,
            again = jobs.again OR jobs.state = 'running',
            due_at = CASE WHEN jobs.state = 'running' THEN jobs.due_at
                ELSE least(jobs.due_at, excluded.due_at) END
        RETURNING id",
    )
    .bind(job.kind)
    .bind(job.payload.clone())
    .bind(job.key.clone())
    .bind(job.due_at)
    .bind(job.created_by)
    .value(conn)
    .await?;
    Ok(id.context("the job has no ID")?)
}

/// The right to work on a job. Results are only saved while it lasts.
#[derive(Debug, Clone, Deserialize)]
pub struct Lease {
    pub id: Uuid,
    pub kind: String,
    pub payload: Value,
    pub attempts: i32,
    pub fence: i64,
    pub created_by: Option<Uuid>,
}

impl Lease {
    /// Takes the next job of these kinds, if there is one.
    pub async fn take(
        conn: &mut AsyncPgConnection,
        kinds: &[&str],
    ) -> Result<Option<Self>, AppError> {
        sql(
            "UPDATE jobs SET state = 'running', attempts = attempts + 1, fence = fence + 1,
                again = false, lease_until = now() + make_interval(secs => $1)
            WHERE id = (SELECT id FROM jobs
                WHERE (state IN ('queued', 'retry_wait') AND due_at <= now()
                    OR state = 'running' AND lease_until < now()) AND kind = ANY ($2)
                ORDER BY due_at, created_at, id LIMIT 1 FOR UPDATE SKIP LOCKED)
            RETURNING id, kind, payload, attempts, fence, created_by",
        )
        .bind(LEASE.as_secs_f64())
        .bind(kinds)
        .optional(conn)
        .await
    }

    /// Keeps the job for longer. Returns whether it is still ours.
    pub async fn renew(&self, conn: &mut AsyncPgConnection) -> Result<bool, AppError> {
        let kept = sql(
            "UPDATE jobs SET lease_until = now() + make_interval(secs => $3)
            WHERE id = $1 AND fence = $2 AND state = 'running'",
        )
        .bind(self.id)
        .bind(self.fence)
        .bind(LEASE.as_secs_f64())
        .run(conn)
        .await?;
        Ok(kept == 1)
    }

    /// Call this in the transaction that saves a result. It fails if another worker has the job now.
    pub async fn check(&self, conn: &mut AsyncPgConnection) -> Result<(), AppError> {
        let held: Option<i64> = sql("SELECT fence FROM jobs WHERE id = $1 AND fence = $2
            AND state = 'running' FOR UPDATE")
        .bind(self.id)
        .bind(self.fence)
        .value_locked(conn)
        .await?;
        if held.is_none() {
            return Err(AppError::Conflict(
                "Another worker has taken over this job.".to_owned(),
            ));
        }
        Ok(())
    }

    /// Ends the job, or puts it back in the queue if something changed in the meantime.
    pub async fn finish(
        &self,
        conn: &mut AsyncPgConnection,
        outcome: &Outcome,
    ) -> Result<(), AppError> {
        let (state, reason, result, delay) = match outcome {
            Outcome::Done(result) => ("done", "", result.clone(), None),
            Outcome::Partial(result) => ("partial", "", result.clone(), None),
            Outcome::Failed(reason) => ("failed", reason.as_str(), Value::Null, None),
            Outcome::Retry { reason, after } => {
                let attempt = usize::try_from(self.attempts - 1).unwrap_or_default();
                match (after, RETRIES.get(attempt)) {
                    (Some(after), Some(delay)) => (
                        "retry_wait",
                        reason.as_str(),
                        Value::Null,
                        Some(after.as_secs().max(*delay)),
                    ),
                    (None, Some(delay)) => {
                        ("retry_wait", reason.as_str(), Value::Null, Some(*delay))
                    }
                    (_, None) => ("failed", reason.as_str(), Value::Null, None),
                }
            }
            Outcome::Wait { reason, until } => {
                let wait = (*until - OffsetDateTime::now_utc()).whole_seconds().max(1);
                (
                    "queued",
                    reason.as_str(),
                    Value::Null,
                    u64::try_from(wait).ok(),
                )
            }
        };
        // Spread out, so that many jobs don't try again at the same moment.
        let delay = delay.map_or(0.0, |secs| {
            Duration::from_secs(secs).as_secs_f64() * (1.0 + rand::random::<f64>() / 10.0)
        });
        sql("UPDATE jobs SET reason = $4, result = nullif($5, 'null'::jsonb), lease_until = NULL,
                state = CASE WHEN again AND $3 <> 'retry_wait' THEN 'queued' ELSE $3 END,
                due_at = now() + make_interval(secs => $6),
                attempts = CASE WHEN again OR $3 = 'queued' THEN 0 ELSE attempts END,
                finished_at = CASE WHEN $3 IN ('done', 'partial', 'failed') AND NOT again THEN now() END
            WHERE id = $1 AND fence = $2 AND state = 'running'")
        .bind(self.id)
        .bind(self.fence)
        .bind(state)
        .bind(reason)
        .bind(result)
        .bind(delay)
        .run(conn)
        .await?;
        if state == "failed" {
            tracing::error!(job = %self.id, kind = self.kind, reason, "a job is parked");
        }
        Ok(())
    }
}

/// How a job ended.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Done(Value),
    /// Some of it worked, such as one of several sources.
    Partial(Value),
    /// Trying again wouldn't help.
    Failed(String),
    /// It may work later. Waits for at least `after`, if the other side asked for that.
    Retry {
        reason: String,
        after: Option<Duration>,
    },
    /// Nothing is wrong, but it isn't time yet, such as when a limit is used up.
    Wait {
        reason: String,
        until: OffsetDateTime,
    },
}

impl Outcome {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Done(_) => "done",
            Self::Partial(_) => "partial",
            Self::Failed(_) => "failed",
            Self::Retry { .. } => "retry",
            Self::Wait { .. } => "wait",
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Status {
    pub id: Uuid,
    pub kind: String,
    pub payload: Value,
    pub state: String,
    pub attempts: i32,
    #[serde(with = "time::serde::rfc3339")]
    pub due_at: OffsetDateTime,
    pub result: Option<Value>,
    pub reason: String,
    pub correlation_id: Uuid,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

const STATUS: &str =
    "SELECT id, kind, payload, state, attempts, due_at, result, reason, correlation_id,
    created_at FROM jobs";

pub async fn status(conn: &mut AsyncPgConnection, id: Uuid) -> Result<Status, AppError> {
    let status = sql(format!("{STATUS} WHERE id = $1"))
        .bind(id)
        .optional(conn)
        .await?;
    status.ok_or(AppError::NotFound)
}

/// The newest jobs in any of these states, or in any state.
pub async fn list(
    conn: &mut AsyncPgConnection,
    states: &[&str],
    kind: &str,
    limit: i64,
) -> Result<Vec<Status>, AppError> {
    sql(format!(
        "{STATUS} WHERE (cardinality($1::text[]) = 0 OR state = ANY ($1)) AND ($2 = '' OR kind = $2)
        ORDER BY created_at DESC, id LIMIT $3"
    ))
    .bind(states)
    .bind(kind)
    .bind(limit)
    .all(conn)
    .await
}

/// Starts a job again that failed or is waiting to.
pub async fn retry(conn: &mut AsyncPgConnection, id: Uuid) -> Result<(), AppError> {
    let changed = sql("UPDATE jobs SET state = 'queued', attempts = 0, due_at = now(), finished_at = NULL
        WHERE id = $1 AND state IN ('failed', 'retry_wait', 'partial')
            AND (dedupe_key IS NULL OR state = 'retry_wait' OR NOT EXISTS (SELECT FROM jobs AS other
                WHERE other.dedupe_key = jobs.dedupe_key AND other.state IN ('queued', 'running', 'retry_wait')))")
    .bind(id)
    .run(conn)
    .await?;
    if changed == 0 {
        status(conn, id).await?;
        return Err(AppError::Conflict(
            "This job can’t be started again.".to_owned(),
        ));
    }
    Ok(())
}

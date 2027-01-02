//! How the library is doing: figures for the administration page, for alerts in the log, and for a
//! file that can be sent to whoever helps with a problem.

use std::collections::BTreeMap;

use diesel_async::AsyncPgConnection;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{AppError, AppState, dates, sql::sql};

/// Only numbers and times. Nothing here says who reads what, or names a book.
#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct Figures {
    pub jobs_waiting: i64,
    /// Minutes that the oldest job has been due for
    pub oldest_job_minutes: i64,
    pub jobs_retrying: i64,
    pub jobs_parked: i64,
    /// Minutes that the oldest change has been waiting to be found in a search
    pub index_lag_minutes: i64,
    /// Files and candidates that a librarian has to decide on
    pub reviews: i64,
    /// Sources that asked to be left alone for a while
    pub sources_paused: i64,
    /// Hours since each source's list of files was fetched
    pub snapshot_age_hours: Option<i64>,
    /// Hours since the last nightly run began, and since all works were last gone through
    pub nightly_run_hours: Option<i64>,
    pub scan_hours: Option<i64>,
    pub files: i64,
    pub bytes: i64,
    pub bytes_added_in_30_days: i64,
    pub files_damaged: i64,
    pub files_rejected_in_a_day: i64,
    pub backup_age_hours: Option<i64>,
    pub last_backup_failed: bool,
    /// The time that a restored library went back to, if it is still closed
    pub restored_to: Option<String>,
    /// What was refused in the last day, by reason
    pub security_events: BTreeMap<String, i64>,
}

pub async fn figures(conn: &mut AsyncPgConnection) -> Result<Figures, AppError> {
    sql("SELECT j.*, t.reviews, p.sources_paused, s.*, f.*, b.*, e.security_events,
            (SELECT (extract(epoch FROM now() - max(fetched_at)) / 3600)::bigint FROM gutenberg_snapshots WHERE current) AS snapshot_age_hours,
            (SELECT value ->> 'recoveryPoint' FROM settings WHERE key = 'closed') AS restored_to
        FROM (SELECT count(*) FILTER (WHERE state = 'queued' AND due_at <= now()) AS jobs_waiting,
                coalesce((extract(epoch FROM now() - min(due_at) FILTER (WHERE state = 'queued' AND due_at <= now())) / 60)::bigint, 0) AS oldest_job_minutes,
                count(*) FILTER (WHERE state = 'retry_wait') AS jobs_retrying,
                count(*) FILTER (WHERE state = 'failed') AS jobs_parked,
                coalesce((extract(epoch FROM now() - min(created_at) FILTER (WHERE kind = 'reindex' AND state IN ('queued', 'running', 'retry_wait'))) / 60)::bigint, 0) AS index_lag_minutes
            FROM jobs) AS j,
        (SELECT (SELECT count(*) FROM targets WHERE state = 'needs_review')
            + (SELECT count(*) FROM uploads WHERE state = 'needs_review') AS reviews) AS t,
        (SELECT count(*) FILTER (WHERE enabled AND blocked_until > now()) AS sources_paused FROM providers) AS p,
        (SELECT (extract(epoch FROM now() - max(last_started) FILTER (WHERE name = 'refresh')) / 3600)::bigint AS nightly_run_hours,
                (extract(epoch FROM now() - max(last_finished) FILTER (WHERE name = 'scan')) / 3600)::bigint AS scan_hours
            FROM schedules) AS s,
        (SELECT count(*) AS files, coalesce(sum(size), 0)::bigint AS bytes,
                coalesce(sum(size) FILTER (WHERE created_at > now() - interval '30 days'), 0)::bigint AS bytes_added_in_30_days,
                count(*) FILTER (WHERE NOT intact) AS files_damaged,
                (SELECT count(*) FROM uploads WHERE state = 'rejected' AND created_at > now() - interval '1 day') AS files_rejected_in_a_day
            FROM asset_versions) AS f,
        (SELECT (extract(epoch FROM now() - max(started_at) FILTER (WHERE state = 'verified')) / 3600)::bigint AS backup_age_hours,
                coalesce((SELECT state = 'failed' FROM backups WHERE state <> 'running' ORDER BY started_at DESC LIMIT 1), false) AS last_backup_failed
            FROM backups) AS b,
        (SELECT coalesce(jsonb_object_agg(action, number), '{}') AS security_events
            FROM (SELECT action, count(*) AS number FROM audit WHERE category = 'security' AND at > now() - interval '1 day' GROUP BY action) AS a) AS e")
        .one(conn)
        .await
}

impl Figures {
    /// What the operator should look at, most pressing first.
    pub fn concerns(&self) -> Vec<String> {
        // Longer than a day, so that a run that takes a while is no reason to worry.
        const LATE: i64 = 26;
        let mut concerns = Vec::new();
        if self.files_damaged > 0 {
            concerns.push(format!(
                "{} files are missing from the bucket or damaged.",
                self.files_damaged
            ));
        }
        // Whatever the settings say, because only the worker should know those for backups.
        if self.last_backup_failed {
            concerns.push("The last backup failed.".to_owned());
        }
        match self.backup_age_hours {
            None => concerns.push("There is no backup yet.".to_owned()),
            Some(hours) if hours > LATE => {
                concerns.push(format!("The last good backup is {hours} hours old."));
            }
            Some(_) => {}
        }
        if let Some(hours) = self.nightly_run_hours.filter(|hours| *hours > LATE) {
            concerns.push(format!("The nightly run last started {hours} hours ago."));
        } else if let Some(hours) = self.scan_hours.filter(|hours| *hours > 2 * LATE) {
            concerns.push(format!(
                "Works without a file were last gone through {hours} hours ago."
            ));
        }
        if self.oldest_job_minutes > 60 {
            concerns.push(format!(
                "{} jobs are waiting, the oldest for {} minutes. Is a worker running?",
                self.jobs_waiting, self.oldest_job_minutes
            ));
        }
        if self.index_lag_minutes > 5 {
            concerns.push(format!(
                "Searches miss changes of the last {} minutes.",
                self.index_lag_minutes
            ));
        }
        concerns
    }

    pub fn growth(&self) -> String {
        dates::size(u64::try_from(self.bytes_added_in_30_days).unwrap_or(0))
    }

    pub fn refusals(&self) -> i64 {
        self.security_events
            .iter()
            .filter(|(event, _)| event.ends_with("refused") || event.ends_with("rejected"))
            .map(|(_, number)| number)
            .sum()
    }
}

/// Writes what is wrong to the log, where the operator's alerts come from.
pub async fn alert(conn: &mut AsyncPgConnection) -> Result<(), AppError> {
    for concern in figures(conn).await?.concerns() {
        tracing::error!(concern, "the library needs attention");
    }
    Ok(())
}

/// A file for someone who helps with a problem. It has no secrets, names, addresses or titles.
pub async fn diagnostics(
    state: &AppState,
    conn: &mut AsyncPgConnection,
) -> Result<Value, AppError> {
    let config = &state.config;
    let figures = figures(conn).await?;
    let concerns = figures.concerns();
    let database: Value = sql("SELECT jsonb_build_object(
            'server', current_setting('server_version'),
            'bytes', pg_database_size(current_database()),
            'migrations', (SELECT jsonb_agg(version ORDER BY version) FROM __diesel_schema_migrations),
            'works', (SELECT count(*) FROM entities WHERE kind = 'work'),
            'instances', (SELECT count(*) FROM instances), 'items', (SELECT count(*) FROM items),
            'quads', (SELECT count(*) FROM quads))")
        .value(conn)
        .await?
        .unwrap_or_default();
    let providers: Vec<Value> = sql("SELECT jsonb_build_object('id', id, 'enabled', enabled,
            'blockedUntil', blocked_until, 'lastSuccess', last_success, 'lastFailure', last_failure) FROM providers ORDER BY id")
        .values(conn)
        .await?;
    let schedules: Vec<Value> = sql(
        "SELECT jsonb_build_object('name', name, 'lastStarted', last_started,
            'lastFinished', last_finished) FROM schedules ORDER BY name",
    )
    .values(conn)
    .await?;
    let jobs: Vec<Value> = sql(
        "SELECT jsonb_build_object('kind', kind, 'state', state, 'number', count(*),
            'oldest', min(created_at)) FROM jobs GROUP BY kind, state ORDER BY kind, state",
    )
    .values(conn)
    .await?;
    // Their reasons can have titles in them. The log has the rest, under the same ID.
    let parked: Vec<Value> = sql(
        "SELECT jsonb_build_object('id', id, 'kind', kind, 'attempts', attempts,
            'correlationId', correlation_id, 'finishedAt', finished_at)
            FROM jobs WHERE state = 'failed' ORDER BY finished_at DESC LIMIT 50",
    )
    .values(conn)
    .await?;
    Ok(json!({
        "madeAt": time::OffsetDateTime::now_utc().unix_timestamp(),
        "version": env!("CARGO_PKG_VERSION"),
        "settings": {
            "https": config.public_url.scheme() == "https",
            "storage": config.storage.is_some(),
            "backup": config.backup.is_some(),
            "readerPairing": config.reader_pairing,
            "malwareScan": config.processor.clamd.is_some(),
            "sources": config.acquisition.sources,
            "formats": config.acquisition.formats,
            "onPublish": config.acquisition.on_publish,
        },
        "concerns": concerns,
        "figures": figures,
        "database": database,
        "providers": providers,
        "schedules": schedules,
        "jobs": jobs,
        "parkedJobs": parked,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concerns_are_about_what_stopped_working() {
        let fine = Figures {
            nightly_run_hours: Some(20),
            scan_hours: Some(30),
            backup_age_hours: Some(20),
            ..Figures::default()
        };
        assert_eq!(fine.concerns(), Vec::<String>::new());
        let bad = Figures {
            files_damaged: 1,
            last_backup_failed: true,
            backup_age_hours: Some(50),
            nightly_run_hours: Some(27),
            scan_hours: Some(99),
            jobs_waiting: 3,
            oldest_job_minutes: 61,
            index_lag_minutes: 6,
            ..Figures::default()
        };
        assert_eq!(bad.concerns().len(), 6);
        assert_eq!(Figures::default().concerns(), ["There is no backup yet."]);
    }
}

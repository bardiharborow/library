//! What librarians set for automatic imports, and trying them without changing anything.

use diesel_async::{AsyncConnection, AsyncPgConnection};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use time::{Time, macros::format_description};
use uuid::Uuid;

use super::{
    Choice, Ours, Target, choose, collect, ensure_target, missing, ours, suppressed, targets, weigh,
};
use crate::{
    AppError, AppState,
    auth::change_event,
    catalogue::search,
    config::AcquisitionConfig,
    jobs::{Lease, Outcome},
    sql::sql,
};

/// The most works that are tried at once
const WORKS: i64 = 200;

/// What librarians can set, within what the operator allows
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub daily_bytes: u64,
    pub daily_at: Time,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    daily_bytes: Option<u64>,
    daily_at: Option<String>,
}

fn parse_time(text: &str) -> Option<Time> {
    Time::parse(text, format_description!("[hour]:[minute]")).ok()
}

pub fn time_text(time: Time) -> String {
    format!("{:02}:{:02}", time.hour(), time.minute())
}

pub async fn limits(
    conn: &mut AsyncPgConnection,
    config: &AcquisitionConfig,
) -> Result<Limits, AppError> {
    let saved: Option<Saved> = sql("SELECT value FROM settings WHERE key = 'acquisition'")
        .value(conn)
        .await?;
    let saved = saved.unwrap_or_default();
    Ok(Limits {
        daily_bytes: saved
            .daily_bytes
            .unwrap_or(u64::MAX)
            .min(config.daily_bytes),
        daily_at: saved
            .daily_at
            .as_deref()
            .and_then(parse_time)
            .unwrap_or(config.daily_at),
    })
}

/// Must run in a transaction.
pub async fn set_limits(
    conn: &mut AsyncPgConnection,
    config: &AcquisitionConfig,
    user: Uuid,
    megabytes: &str,
    daily_at: &str,
) -> Result<(), AppError> {
    let bytes = megabytes
        .trim()
        .parse::<u64>()
        .ok()
        .and_then(|megabytes| megabytes.checked_mul(1_000_000));
    let bytes =
        bytes.ok_or_else(|| AppError::field("megabytes", "Enter a whole number, such as 500."))?;
    if bytes > config.daily_bytes {
        let most = config.daily_bytes / 1_000_000;
        return Err(AppError::field(
            "megabytes",
            format!("The operator allows at most {most} MB a day."),
        ));
    }
    let at = parse_time(daily_at.trim())
        .ok_or_else(|| AppError::field("at", "Enter a time in UTC, such as 03:00."))?;
    let value = json!({ "daily_bytes": bytes, "daily_at": time_text(at) });
    sql("INSERT INTO settings (key, value, updated_by) VALUES ('acquisition', $1, $2)
        ON CONFLICT (key) DO UPDATE SET value = excluded.value, updated_by = excluded.updated_by, updated_at = now()")
        .bind(value.clone())
        .bind(user)
        .run(conn)
        .await?;
    change_event(conn, user, "import limits changed", value).await
}

/// Turns a source on or off for everything. Must run in a transaction.
pub async fn switch(
    conn: &mut AsyncPgConnection,
    provider: &str,
    on: bool,
    user: Uuid,
) -> Result<(), AppError> {
    let changed = sql("UPDATE providers SET enabled = $2 WHERE id = $1")
        .bind(provider)
        .bind(on)
        .run(conn)
        .await?;
    if changed == 0 {
        return Err(AppError::NotFound);
    }
    change_event(
        conn,
        user,
        if on {
            "source turned on"
        } else {
            "source turned off"
        },
        json!({ "source": provider }),
    )
    .await
}

/// What would happen to one work
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Planned {
    pub work: String,
    pub title: String,
    pub decision: String,
    /// What would be fetched
    pub bytes: u64,
}

/// Only leaves the transaction to undo everything in it.
enum Undo {
    Tried(Vec<Planned>),
    Failed(anyhow::Error),
}

impl From<diesel::result::Error> for Undo {
    fn from(error: diesel::result::Error) -> Self {
        Self::Failed(error.into())
    }
}

/// Goes through the same steps as an import, up to the first transfer, and undoes them.
pub async fn run(state: &AppState, lease: &Lease) -> anyhow::Result<Outcome> {
    let mut conn = state.db.get().await?;
    let works: Vec<String> = sql(
        "SELECT id FROM entities w WHERE kind = 'work' AND state = 'published' AND NOT EXISTS
            (SELECT FROM assets a JOIN items ON items.id = item_id JOIN instances ON instances.id = instance_id
                WHERE work_id = w.id AND a.state IN ('active', 'withheld'))
        ORDER BY published_at DESC NULLS LAST, id LIMIT $1",
    )
    .bind(WORKS)
    .values(&mut conn)
    .await?;
    let mut all = Vec::new();
    for work in works {
        lease.check(&mut conn).await?;
        let tried = conn
            .transaction(async |conn| {
                Err::<(), Undo>(match try_work(state, conn, &work).await {
                    Ok(planned) => Undo::Tried(planned),
                    Err(error) => Undo::Failed(error),
                })
            })
            .await;
        match tried {
            Err(Undo::Tried(planned)) => all.extend(planned),
            Err(Undo::Failed(error)) => return Err(error),
            Ok(()) => {}
        }
    }
    let bytes: u64 = all.iter().map(|planned| planned.bytes).sum();
    Ok(Outcome::Done(json!({ "works": all, "bytes": bytes })))
}

async fn try_work(
    state: &AppState,
    conn: &mut AsyncPgConnection,
    work: &str,
) -> anyhow::Result<Vec<Planned>> {
    let config = &state.config.acquisition;
    let (record, language) = ours(conn, state, work).await?;
    ensure_target(conn, work, &language, &config.formats).await?;
    let mut planned = Vec::new();
    for target in targets(conn, work).await? {
        let (decision, bytes) = if let Some(reason) = suppressed(conn, work).await? {
            (format!("Turned off: {reason}"), 0)
        } else if matches!(target.state.as_str(), "blocked" | "withdrawn" | "failed") {
            (format!("{}. {}", target.state_label(), target.reason), 0)
        } else {
            decide(state, conn, &target, &Ours::new(&record, &target.language)).await?
        };
        planned.push(Planned {
            work: work.to_owned(),
            title: record.title.clone(),
            decision,
            bytes,
        });
    }
    Ok(planned)
}

async fn decide(
    state: &AppState,
    conn: &mut AsyncPgConnection,
    target: &Target,
    ours: &Ours,
) -> anyhow::Result<(String, u64)> {
    let formats = missing(conn, target).await?;
    if formats.is_empty() {
        return Ok(("The library has a file.".to_owned(), 0));
    }
    let (found, problem, _): (_, _, Value) = collect(state, conn, target, ours).await?;
    let weighed = weigh(conn, target, ours, found).await?;
    Ok(match choose(&weighed) {
        Choice::Ask(reason) => (format!("Needs a decision. {reason}"), 0),
        Choice::None => (
            problem.map_or_else(
                || "No source has this work.".to_owned(),
                |failure| failure.to_string(),
            ),
            0,
        ),
        Choice::One(chosen) => {
            let offers = formats.iter().filter_map(|format| {
                chosen
                    .facts
                    .files
                    .iter()
                    .find(|file| file.media_type == *format)
            });
            let offers: Vec<_> = offers
                .take(if target.complete { formats.len() } else { 1 })
                .collect();
            let labels: Vec<String> = offers
                .iter()
                .map(|offer| search::format_label(&offer.media_type).to_string())
                .collect();
            let bytes = offers.iter().filter_map(|offer| offer.size).sum();
            let source = crate::sources::label(&chosen.facts.provider);
            match labels.as_slice() {
                [] => (
                    format!("{source} has the work, but no file in a wanted format."),
                    0,
                ),
                labels => (
                    format!(
                        "Fetch {} of {source} {}.",
                        labels.join(" and "),
                        chosen.facts.edition
                    ),
                    bytes,
                ),
            }
        }
    })
}

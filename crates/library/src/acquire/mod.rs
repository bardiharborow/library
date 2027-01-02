//! Finding digital editions of works that the library has, and adding them without anyone asking.

pub mod gutenberg;
pub mod loc;
pub mod matching;
pub mod plan;

use std::time::Duration;

use anyhow::Context;
use diesel_async::{AsyncConnection, AsyncPgConnection};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tempfile::NamedTempFile;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::{
    AppError, AppState,
    catalogue::{
        Field, Record,
        mapping::{self, NewWork},
    },
    files::{
        assets::{self, Source},
        intake,
    },
    graph::{self, Author, ChangeSet, Evidence, Identity, State},
    jobs::{self, Lease, Outcome},
    processor::{self, Kind, Report},
    s3::hex,
    sources::{Failure, Provider},
    sql::sql,
};
use matching::{Check, Facts, Offer, Ours, Verdict};

/// Changes when files that were turned down could now be accepted.
const POLICY: &str = "1";
/// Transfers at the same time, in the whole installation
const TRANSFERS: i32 = 2;
const TRANSFER_TIMEOUT: Duration = Duration::from_secs(3600);

/// A digital edition that the library wants.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct Target {
    pub id: Uuid,
    pub work_id: String,
    pub language: String,
    pub edition: String,
    pub formats: Vec<String>,
    pub complete: bool,
    pub state: String,
    pub step: String,
    pub reason: String,
    pub checked_at: Option<String>,
    pub next_at: Option<String>,
    #[serde(default)]
    pub snapshots: Value,
}

impl Target {
    pub fn state_label(&self) -> &'static str {
        match self.state.as_str() {
            "queued" => "Waiting to be checked",
            "matching" | "preflight" => "Looking for a file",
            "fetching" => "Fetching a file",
            "quarantined" | "verified" => "Checking a file",
            "published" | "satisfied" => "Available",
            "no_match" => "Nothing found yet",
            "needs_review" => "Needs a decision",
            "suppressed" => "Turned off",
            "retry_wait" => "Will try again",
            "blocked" => "Blocked",
            "failed" => "Failed",
            "withdrawn" => "Withdrawn",
            _ => "",
        }
    }
}

/// Moves a target on, and writes it down for the work's timeline.
async fn enter(
    conn: &mut AsyncPgConnection,
    target: &Target,
    state: &str,
    step: &str,
    reason: &str,
    detail: Value,
    next: Option<OffsetDateTime>,
) -> Result<(), AppError> {
    // The same answer every night isn't worth a line in the timeline.
    sql("INSERT INTO target_events (target_id, state, summary, detail)
        SELECT id, $2, $4, $5 FROM targets WHERE id = $1 AND (state, step, reason) IS DISTINCT FROM ($2, $3, $4)")
        .bind(target.id)
        .bind(state)
        .bind(step)
        .bind(reason)
        .bind(detail)
        .run(conn)
        .await?;
    sql("UPDATE targets SET state = $2, step = $3, reason = $4, next_at = $5,
            checked_at = CASE WHEN $2 IN ('matching', 'preflight', 'fetching') THEN checked_at ELSE now() END
        WHERE id = $1 AND state <> 'withdrawn'")
        .bind(target.id)
        .bind(state)
        .bind(step)
        .bind(reason)
        .bind(next)
        .run(conn)
        .await?;
    Ok(())
}

pub async fn targets(conn: &mut AsyncPgConnection, work: &str) -> Result<Vec<Target>, AppError> {
    sql("SELECT * FROM targets WHERE work_id = $1 ORDER BY created_at, id")
        .bind(work)
        .all(conn)
        .await
}

async fn suppressed(conn: &mut AsyncPgConnection, work: &str) -> Result<Option<String>, AppError> {
    sql("SELECT reason FROM current_suppressions WHERE scope = 'work' AND work_id = $1 ORDER BY starts_at LIMIT 1")
        .bind(work)
        .value(conn)
        .await
}

async fn ours(
    conn: &mut AsyncPgConnection,
    state: &AppState,
    work: &str,
) -> Result<(Record, String), AppError> {
    let record = mapping::Description::load(conn, &state.config.public_url, work, None)
        .await?
        .record();
    let language = record.languages.first().cloned().unwrap_or_default();
    Ok((record, language))
}

/// Makes sure that the usual target exists: one usable file in the work's own language.
async fn ensure_target(
    conn: &mut AsyncPgConnection,
    work: &str,
    language: &str,
    formats: &[String],
) -> Result<(), AppError> {
    // The language may only have become known, or was corrected.
    sql("UPDATE targets SET language = $2 WHERE work_id = $1 AND edition = '' AND NOT complete AND language <> $2
            AND id = (SELECT id FROM targets WHERE work_id = $1 AND edition = '' ORDER BY created_at, id LIMIT 1)
            AND NOT EXISTS (SELECT FROM targets WHERE work_id = $1 AND edition = '' AND language = $2)")
        .bind(work)
        .bind(language)
        .run(conn)
        .await?;
    sql("INSERT INTO targets (work_id, language, formats) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING")
        .bind(work)
        .bind(language)
        .bind(formats.iter().map(|format| media_type(format).to_owned()).collect::<Vec<_>>())
        .run(conn)
        .await?;
    Ok(())
}

pub fn media_type(format: &str) -> &str {
    match format {
        "epub" => "application/epub+zip",
        "pdf" => "application/pdf",
        "txt" | "text" => "text/plain",
        other => other,
    }
}

/// The formats that a target still needs. None if it has what it wants.
async fn missing(conn: &mut AsyncPgConnection, target: &Target) -> Result<Vec<String>, AppError> {
    // An edition that someone asked for by number has to be that one. Files that staff added count.
    let have: Vec<String> = sql(
        "SELECT DISTINCT a.media_type FROM assets a JOIN items i ON i.id = a.item_id JOIN instances ON instances.id = i.instance_id
        WHERE work_id = $1 AND a.state IN ('active', 'withheld') AND ($2 = '' OR a.origin || ':' || a.source_edition = $2)",
    )
    .bind(&target.work_id)
    .bind(&target.edition)
    .values(conn)
    .await?;
    if !target.complete && target.formats.iter().any(|format| have.contains(format)) {
        return Ok(Vec::new());
    }
    Ok(target
        .formats
        .iter()
        .filter(|format| !have.contains(format))
        .cloned()
        .collect())
}

/// How checking a target went on.
enum Next {
    /// There is an answer.
    Settled,
    /// Something outside failed, and may work later.
    Later {
        reason: String,
        after: Option<Duration>,
    },
    Until {
        reason: String,
        at: OffsetDateTime,
    },
}

/// Checks every target of a work.
pub async fn run(state: &AppState, lease: &Lease) -> anyhow::Result<Outcome> {
    let work: String =
        serde_json::from_value(lease.payload.get("work").cloned().unwrap_or_default())?;
    let config = &state.config.acquisition;
    let mut conn = state.db.get().await?;
    let entity = graph::find(&mut conn, &work).await?;
    if entity.is_none_or(|entity| entity.state != State::Published) {
        return Ok(Outcome::Done(
            json!({ "skipped": "The work isn’t published." }),
        ));
    }
    if state.s3.is_none() || config.sources.is_empty() {
        return Ok(Outcome::Done(
            json!({ "skipped": "Automatic imports aren’t set up." }),
        ));
    }
    let (_, language) = ours(&mut conn, state, &work).await?;
    ensure_target(&mut conn, &work, &language, &config.formats).await?;
    let waiting = targets(&mut conn, &work).await?;
    drop(conn);
    let mut later = None;
    let mut until = None;
    for target in &waiting {
        // Only a person can take these up again.
        if matches!(target.state.as_str(), "blocked" | "withdrawn" | "failed") {
            continue;
        }
        match check(state, lease, target).await? {
            Next::Settled => {}
            Next::Later { reason, after } => {
                let parked =
                    usize::try_from(lease.attempts).unwrap_or(usize::MAX) > jobs::RETRIES.len();
                let (to, next) = if parked {
                    ("failed", None)
                } else {
                    ("retry_wait", Some(retry_at(lease.attempts, after)))
                };
                let mut conn = state.db.get().await?;
                enter(&mut conn, target, to, "source", &reason, json!({}), next).await?;
                later = Some((reason, after));
            }
            Next::Until { reason, at } => {
                let mut conn = state.db.get().await?;
                enter(
                    &mut conn,
                    target,
                    "retry_wait",
                    "limit",
                    &reason,
                    json!({}),
                    Some(at),
                )
                .await?;
                until = Some((reason, at));
            }
        }
    }
    Ok(match (later, until) {
        (Some((reason, after)), _) => Outcome::Retry { reason, after },
        (None, Some((reason, until))) => Outcome::Wait { reason, until },
        (None, None) => Outcome::Done(json!({ "work": work })),
    })
}

fn retry_at(attempts: i32, after: Option<Duration>) -> OffsetDateTime {
    let index = usize::try_from(attempts - 1).unwrap_or(0);
    let delay = Duration::from_secs(jobs::RETRIES.get(index).copied().unwrap_or(0));
    OffsetDateTime::now_utc() + delay.max(after.unwrap_or_default())
}

/// A candidate with what was found out about it.
struct Weighed {
    facts: Facts,
    verdict: Verdict,
    checks: Vec<Check>,
    confirmed: bool,
}

/// Goes through the steps for one target until it has what it wants, or nothing more can be done.
#[expect(clippy::too_many_lines, reason = "one step after another")]
async fn check(state: &AppState, lease: &Lease, target: &Target) -> anyhow::Result<Next> {
    let mut conn = state.db.get().await?;
    lease.renew(&mut conn).await?;
    if let Some(reason) = suppressed(&mut conn, &target.work_id).await? {
        enter(
            &mut conn,
            target,
            "suppressed",
            "",
            &reason,
            json!({}),
            None,
        )
        .await?;
        return Ok(Next::Settled);
    }
    let formats = missing(&mut conn, target).await?;
    if formats.is_empty() {
        enter(
            &mut conn,
            target,
            "satisfied",
            "",
            "The library has a file.",
            json!({}),
            None,
        )
        .await?;
        return Ok(Next::Settled);
    }
    enter(&mut conn, target, "matching", "", "", json!({}), None).await?;
    let (record, _) = ours(&mut conn, state, &target.work_id).await?;
    let ours = Ours::new(&record, &target.language);
    let (found, problem, snapshots) = collect(state, &mut conn, target, &ours).await?;
    let weighed = weigh(&mut conn, target, &ours, found).await?;
    sql("UPDATE targets SET snapshots = $2 WHERE id = $1")
        .bind(target.id)
        .bind(snapshots.clone())
        .run(&mut conn)
        .await?;

    let chosen = match choose(&weighed) {
        Choice::One(chosen) => chosen,
        Choice::Ask(reason) => {
            let detail = json!({ "sources": snapshots, "candidates": summary(&weighed) });
            enter(
                &mut conn,
                target,
                "needs_review",
                "match",
                reason,
                detail,
                None,
            )
            .await?;
            return Ok(Next::Settled);
        }
        Choice::None => {
            if let Some(failure) = problem {
                return Ok(Next::Later {
                    reason: failure.to_string(),
                    after: None,
                });
            }
            let detail = json!({ "sources": snapshots, "candidates": summary(&weighed) });
            enter(
                &mut conn,
                target,
                "no_match",
                "match",
                "No source has this work.",
                detail,
                None,
            )
            .await?;
            return Ok(Next::Settled);
        }
    };
    let detail = json!({ "sources": snapshots, "chosen": chosen.facts.edition, "provider": chosen.facts.provider, "checks": chosen.checks });
    enter(
        &mut conn,
        target,
        "preflight",
        "",
        &format!("{} has the work.", provider_label(&chosen.facts.provider)),
        detail,
        None,
    )
    .await?;
    drop(conn);

    let wanted: Vec<&String> = if target.complete {
        formats.iter().collect()
    } else {
        formats
            .iter()
            .filter(|format| has(&chosen.facts, format))
            .take(1)
            .collect()
    };
    let mut any = false;
    for format in wanted {
        let Some(offer) = chosen
            .facts
            .files
            .iter()
            .find(|file| file.media_type == **format)
        else {
            continue;
        };
        any = true;
        if let Some(next) = acquire(state, lease, target, &ours, chosen, offer).await? {
            return Ok(next);
        }
    }
    if !any {
        let mut conn = state.db.get().await?;
        let reason = if chosen.facts.files.is_empty() {
            "The source’s list says nothing about files."
        } else {
            "The source has no file in a format that the library wants."
        };
        enter(
            &mut conn,
            target,
            "blocked",
            "route",
            reason,
            json!({}),
            None,
        )
        .await?;
    }
    Ok(Next::Settled)
}

fn has(facts: &Facts, format: &str) -> bool {
    facts.files.iter().any(|file| file.media_type == format)
}

fn provider_label(key: &str) -> &str {
    crate::sources::label(key)
}

fn summary(weighed: &[Weighed]) -> Value {
    weighed
        .iter()
        .take(20)
        .map(|one| json!({ "provider": one.facts.provider, "edition": one.facts.edition, "title": one.facts.title, "checks": one.checks }))
        .collect()
}

/// Asks every source. One that fails doesn't hide what the others have.
async fn collect(
    state: &AppState,
    conn: &mut AsyncPgConnection,
    target: &Target,
    ours: &Ours,
) -> anyhow::Result<(Vec<(Facts, bool)>, Option<Failure>, Value)> {
    let hints: Vec<(String, String)> = sql(
        "SELECT jsonb_build_array(provider, external_id) FROM identity_links
        WHERE entity_id = $1 AND status <> 'rejected' AND provider IN ('gutenberg', 'lc_open_access')",
    )
    .bind(&target.work_id)
    .values(conn)
    .await?;
    let (mut found, mut problem, mut snapshots) = (Vec::new(), None, serde_json::Map::new());
    for source in &state.config.acquisition.sources {
        let enabled: Option<bool> = sql("SELECT enabled FROM providers WHERE id = $1")
            .bind(source)
            .value(conn)
            .await?;
        if enabled != Some(true) {
            snapshots.insert(source.clone(), json!("off"));
            continue;
        }
        let mut numbers: Vec<String> = hints
            .iter()
            .filter(|(provider, _)| provider == source)
            .map(|(_, id)| id.clone())
            .collect();
        if let Some((provider, edition)) = target.edition.split_once(':')
            && provider == source
        {
            numbers.push(edition.to_owned());
        }
        let result = if source == "gutenberg" {
            match gutenberg::snapshot(conn).await? {
                None => Err(Failure::Unavailable(
                    "The catalogue of Project Gutenberg isn’t here yet.".to_owned(),
                )),
                Some((id, at)) => {
                    snapshots.insert(source.clone(), json!({ "snapshot": id, "fetched": at }));
                    Ok(gutenberg::candidates(conn, ours, &numbers).await?)
                }
            }
        } else {
            let found = loc::candidates(state, ours).await;
            if found.is_ok() {
                snapshots.insert(
                    source.clone(),
                    json!({ "asked": OffsetDateTime::now_utc().unix_timestamp() }),
                );
            }
            found
        };
        match result {
            Ok(facts) => found.extend(facts.into_iter().map(|facts| {
                let hinted = numbers.contains(&facts.edition);
                (facts, hinted)
            })),
            Err(failure) => {
                snapshots.insert(source.clone(), json!({ "failed": failure.to_string() }));
                // A source that refuses programs is asked again tomorrow, and not before.
                if failure.is_temporary() {
                    problem = Some(failure);
                }
            }
        }
    }
    if !target.edition.is_empty() {
        found
            .retain(|(facts, _)| format!("{}:{}", facts.provider, facts.edition) == target.edition);
    }
    Ok((found, problem, Value::Object(snapshots)))
}

/// Compares every candidate with the work, and applies what librarians decided about the same facts.
async fn weigh(
    conn: &mut AsyncPgConnection,
    target: &Target,
    ours: &Ours,
    found: Vec<(Facts, bool)>,
) -> Result<Vec<Weighed>, AppError> {
    let mut weighed = Vec::new();
    for (facts, hinted) in found {
        let blocked: Option<i64> = sql("SELECT count(*) FROM current_suppressions WHERE scope = 'edition' AND provider = $1 AND source_edition = $2")
            .bind(&facts.provider)
            .bind(&facts.edition)
            .value(conn)
            .await?;
        if blocked.unwrap_or(0) > 0 {
            continue;
        }
        let digest = facts.digest(ours);
        let decision: Option<String> = sql(
            "SELECT coalesce(decision, '') FROM candidates WHERE target_id = $1 AND provider = $2 AND source_edition = $3 AND facts_digest = $4",
        )
        .bind(target.id)
        .bind(&facts.provider)
        .bind(&facts.edition)
        .bind(digest.clone())
        .value(conn)
        .await?;
        if decision.as_deref() == Some("rejected") {
            continue;
        }
        let (verdict, checks) = matching::compare(ours, &facts, hinted);
        let confirmed = decision.as_deref() == Some("confirmed");
        if verdict == Verdict::No && !confirmed {
            continue;
        }
        sql("INSERT INTO candidates (target_id, provider, source_edition, title, creators, language, evidence, facts_digest)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
            ON CONFLICT (target_id, provider, source_edition) DO UPDATE SET title = excluded.title, creators = excluded.creators,
                language = excluded.language, evidence = excluded.evidence, facts_digest = excluded.facts_digest,
                decision = CASE WHEN candidates.facts_digest = excluded.facts_digest THEN candidates.decision END,
                decided_by = CASE WHEN candidates.facts_digest = excluded.facts_digest THEN candidates.decided_by END,
                decided_at = CASE WHEN candidates.facts_digest = excluded.facts_digest THEN candidates.decided_at END")
            .bind(target.id)
            .bind(&facts.provider)
            .bind(&facts.edition)
            .bind(&facts.title)
            .bind(facts.creator_names())
            .bind(facts.languages.join(" "))
            .bind(json!({ "checks": checks, "formats": facts.files.iter().map(|file| &file.media_type).collect::<Vec<_>>() }))
            .bind(digest)
            .run(conn)
            .await?;
        weighed.push(Weighed {
            facts,
            verdict,
            checks,
            confirmed,
        });
    }
    // Those that the sources no longer have aren't a choice any more.
    let known: Vec<String> = weighed
        .iter()
        .map(|one| format!("{}:{}", one.facts.provider, one.facts.edition))
        .collect();
    sql("DELETE FROM candidates WHERE target_id = $1 AND decision IS NULL AND provider || ':' || source_edition <> ALL ($2)")
        .bind(target.id)
        .bind(known)
        .run(conn)
        .await?;
    Ok(weighed)
}

enum Choice<'a> {
    One(&'a Weighed),
    Ask(&'static str),
    None,
}

/// Several editions are never ranked, because only a person knows which one the library wants.
fn choose(weighed: &[Weighed]) -> Choice<'_> {
    let mut confirmed = weighed.iter().filter(|one| one.confirmed);
    match (confirmed.next(), confirmed.next()) {
        (Some(one), None) => return Choice::One(one),
        (Some(_), Some(_)) => return Choice::Ask("Several editions are confirmed. Choose one."),
        _ => {}
    }
    match weighed {
        [] => Choice::None,
        [one] if one.verdict == Verdict::Match => Choice::One(one),
        [_] => Choice::Ask("A source may have this work, but something is unclear."),
        _ => Choice::Ask("There are several editions that could be this work."),
    }
}

/// A lock for the length of a transfer. It ends with its connection.
async fn slot(state: &AppState, provider: &str) -> anyhow::Result<Option<AsyncPgConnection>> {
    let index = Provider::ALL
        .iter()
        .position(|known| known.key() == provider)
        .unwrap_or(0);
    let client = crate::db::client(&state.config.database_url).await?;
    let mut conn = AsyncPgConnection::try_from(client).await?;
    let lock =
        async |conn: &mut AsyncPgConnection, class: i32, key: i32| -> Result<bool, AppError> {
            let held: Option<bool> = sql("SELECT pg_try_advisory_lock($1, $2)")
                .bind(class)
                .bind(key)
                .value(conn)
                .await?;
            Ok(held == Some(true))
        };
    if !lock(&mut conn, 7_236_403, i32::try_from(index)?).await? {
        return Ok(None);
    }
    for number in 0..TRANSFERS {
        if lock(&mut conn, 7_236_404, number).await? {
            return Ok(Some(conn));
        }
    }
    Ok(None)
}

/// Sets bytes aside from today's budget. Returns whether there were enough.
async fn reserve(conn: &mut AsyncPgConnection, bytes: u64, budget: u64) -> anyhow::Result<bool> {
    sql("INSERT INTO transfer_budget (day) VALUES ((now() AT TIME ZONE 'UTC')::date) ON CONFLICT DO NOTHING").run(conn).await?;
    let changed = sql("UPDATE transfer_budget SET reserved = reserved + $1
        WHERE day = (now() AT TIME ZONE 'UTC')::date AND reserved + used + $1 <= $2")
    .bind(i64::try_from(bytes)?)
    .bind(i64::try_from(budget)?)
    .run(conn)
    .await?;
    Ok(changed == 1)
}

async fn settle(conn: &mut AsyncPgConnection, reserved: u64, used: u64) -> anyhow::Result<()> {
    sql("UPDATE transfer_budget SET reserved = greatest(reserved - $1, 0), used = used + $2 WHERE day = (now() AT TIME ZONE 'UTC')::date")
        .bind(i64::try_from(reserved)?)
        .bind(i64::try_from(used)?)
        .run(conn)
        .await?;
    Ok(())
}

fn tomorrow() -> OffsetDateTime {
    (OffsetDateTime::now_utc() + time::Duration::DAY).replace_time(time::Time::MIDNIGHT)
}

#[derive(Deserialize)]
struct Attempt {
    id: Uuid,
    state: String,
    evidence: Value,
}

/// Gets one file and publishes it. Returns nothing if the file is there or this is settled, and the
/// caller can go on.
#[expect(
    clippy::too_many_lines,
    reason = "the rules read best in the order in which they apply"
)]
async fn acquire(
    state: &AppState,
    lease: &Lease,
    target: &Target,
    ours: &Ours,
    chosen: &Weighed,
    offer: &Offer,
) -> anyhow::Result<Option<Next>> {
    let config = &state.config.acquisition;
    let facts = &chosen.facts;
    let mut conn = state.db.get().await?;
    let route = if facts.provider == "gutenberg" {
        config
            .gutenberg_mirror
            .as_ref()
            .and_then(|mirror| gutenberg::route(mirror, &facts.edition, offer))
    } else {
        loc::route(&state.config.endpoints.lc_collections, offer)
    };
    let Some(route) = route else {
        enter(
            &mut conn,
            target,
            "blocked",
            "route",
            "No mirror is set up to fetch files from this source.",
            json!({ "provider": facts.provider }),
            None,
        )
        .await?;
        return Ok(Some(Next::Settled));
    };
    let max = state.config.storage.as_ref().context("no bucket")?.max_book;
    let size = offer.size.unwrap_or(max);
    if size > max {
        enter(
            &mut conn,
            target,
            "blocked",
            "size",
            "The file is larger than the library allows.",
            json!({ "size": size }),
            None,
        )
        .await?;
        return Ok(Some(Next::Settled));
    }
    let attempt: Attempt = sql(
        "INSERT INTO acquisitions (target_id, provider, source_edition, media_type, source_revision, policy, state, evidence)
        VALUES ($1, $2, $3, $4, $5, $6, 'preflight', $7)
        ON CONFLICT (target_id, provider, source_edition, media_type, source_revision, policy) DO UPDATE SET updated_at = now()
        RETURNING id, state, evidence",
    )
    .bind(target.id)
    .bind(&facts.provider)
    .bind(&facts.edition)
    .bind(&offer.media_type)
    .bind(&offer.revision)
    .bind(POLICY)
    .bind(json!({ "checks": chosen.checks, "confirmed": chosen.confirmed }))
    .one(&mut conn)
    .await?;
    if attempt.state == "rejected" {
        enter(
            &mut conn,
            target,
            "blocked",
            "check",
            "The source’s file didn’t pass the checks.",
            json!({ "acquisition": attempt.id }),
            None,
        )
        .await?;
        return Ok(Some(Next::Settled));
    }
    let Some(held) = slot(state, &facts.provider).await? else {
        return Ok(Some(Next::Until {
            reason: "Other files are being fetched.".to_owned(),
            at: OffsetDateTime::now_utc() + time::Duration::seconds(20),
        }));
    };
    // Sizes in catalogues are often a little out of date.
    let reserved = (size + size / 10).min(max);
    let budget = plan::limits(&mut conn, config).await?.daily_bytes;
    if !reserve(&mut conn, reserved, budget).await? {
        return Ok(Some(Next::Until {
            reason: "Today’s limit for automatic transfers is used up.".to_owned(),
            at: tomorrow(),
        }));
    }
    enter(
        &mut conn,
        target,
        "fetching",
        "",
        &format!(
            "Fetching {}.",
            crate::catalogue::search::format_label(&offer.media_type)
        ),
        json!({ "acquisition": attempt.id }),
        None,
    )
    .await?;
    drop(conn);

    let transferred =
        tokio::time::timeout(TRANSFER_TIMEOUT, transfer(state, &route, reserved)).await;
    drop(held);
    let mut conn = state.db.get().await?;
    let transferred = transferred.unwrap_or_else(|_| {
        Err(Trouble::Later(
            "The transfer took too long.".to_owned(),
            None,
        ))
    });
    settle(
        &mut conn,
        reserved,
        transferred.as_ref().map_or(0, |file| file.size),
    )
    .await?;
    let fetched = match transferred {
        Ok(fetched) => fetched,
        Err(Trouble::Later(reason, after)) => {
            sql("UPDATE providers SET last_failure = now(), last_error = $2 WHERE id = $1")
                .bind(&facts.provider)
                .bind(&reason)
                .run(&mut conn)
                .await?;
            return Ok(Some(Next::Later { reason, after }));
        }
        Err(Trouble::Never(reason)) => {
            enter(
                &mut conn,
                target,
                "blocked",
                "fetch",
                &reason,
                json!({ "acquisition": attempt.id }),
                None,
            )
            .await?;
            return Ok(Some(Next::Settled));
        }
    };

    let bucket = state.bucket()?;
    let key = format!("quarantine/acquired/{}", Uuid::new_v4());
    let body = reqwest::Body::from(tokio::fs::File::open(fetched.file.path()).await?);
    let version = bucket
        .put(&key, body, fetched.size, &offer.media_type, &fetched.sha256)
        .await?;
    sql("UPDATE acquisitions SET state = 'quarantined', object_key = $2, s3_version = $3, sha256 = $4, actual_bytes = $5, updated_at = now() WHERE id = $1")
        .bind(attempt.id)
        .bind(&key)
        .bind(&version)
        .bind(fetched.sha256.clone())
        .bind(i64::try_from(fetched.size)?)
        .run(&mut conn)
        .await?;
    enter(
        &mut conn,
        target,
        "quarantined",
        "",
        "Checking the file.",
        json!({ "acquisition": attempt.id, "bytes": fetched.size }),
        None,
    )
    .await?;
    drop(conn);

    let accepted =
        attempt.evidence.get("accepted").and_then(Value::as_str) == Some(&hex(&fetched.sha256));
    let (report, scan) = match examine(state, facts, offer, fetched.file.path(), accepted).await? {
        Ok(passed) => passed,
        Err(Problem {
            state: to,
            reason,
            report,
        }) => {
            let mut conn = state.db.get().await?;
            sql("UPDATE acquisitions SET state = $2, reason = $3, report = $4, updated_at = now() WHERE id = $1")
                .bind(attempt.id)
                .bind(if to == "blocked" { "rejected" } else { to })
                .bind(&reason)
                .bind(report)
                .run(&mut conn)
                .await?;
            if to == "retry_wait" {
                return Ok(Some(Next::Later {
                    reason,
                    after: None,
                }));
            }
            enter(
                &mut conn,
                target,
                to,
                "check",
                &reason,
                json!({ "acquisition": attempt.id }),
                None,
            )
            .await?;
            return Ok(Some(Next::Settled));
        }
    };
    let asset = {
        let mut conn = state.db.get().await?;
        // A newer file of the same edition takes the place of the older one.
        let known: Option<String> = sql(
            "SELECT id FROM assets WHERE origin = $1 AND source_edition = $2 AND media_type = $3 AND state = 'active'
                AND item_id IN (SELECT items.id FROM items JOIN instances ON instances.id = instance_id WHERE work_id = $4) LIMIT 1",
        )
        .bind(&facts.provider)
        .bind(&facts.edition)
        .bind(&offer.media_type)
        .bind(&target.work_id)
        .value(&mut conn)
        .await?;
        known.unwrap_or_else(|| format!("f{}", graph::random_id(11)))
    };
    let stored = intake::keep(
        bucket,
        (&key, &version),
        (fetched.size, &fetched.sha256),
        &asset,
        &offer.media_type,
        &report,
        scan,
    )
    .await?;

    let mut conn = state.db.get().await?;
    let published = conn
        .transaction(async |conn| {
            lease.check(conn).await?;
            publish(conn, state, target, ours, facts, offer, &stored, attempt.id).await
        })
        .await;
    match published {
        Ok(Published::Yes) => Ok(None),
        // Somebody was faster or changed their mind. The copy is deleted with other leftovers.
        Ok(Published::Changed(reason)) => Ok(Some(Next::Until {
            reason,
            at: OffsetDateTime::now_utc() + time::Duration::seconds(5),
        })),
        Err(error)
            if error.status().is_client_error() && !matches!(error, AppError::Conflict(_)) =>
        {
            enter(
                &mut conn,
                target,
                "needs_review",
                "publish",
                &error.explanation(),
                json!({ "acquisition": attempt.id }),
                None,
            )
            .await?;
            Ok(Some(Next::Settled))
        }
        Err(error) => Err(error.into()),
    }
}

struct Transferred {
    file: NamedTempFile,
    size: u64,
    sha256: Vec<u8>,
}

enum Trouble {
    Later(String, Option<Duration>),
    Never(String),
}

/// Fetches a file from an address that was checked. Redirects aren't followed, because they could lead
/// anywhere.
async fn transfer(state: &AppState, route: &url::Url, limit: u64) -> Result<Transferred, Trouble> {
    let later = |reason: &str| Trouble::Later(reason.to_owned(), None);
    let response = state
        .outside
        .get(route.clone())
        .send()
        .await
        .map_err(|error| {
            tracing::warn!(error = %error.without_url(), "a file can't be fetched");
            later("The source’s server can’t be reached.")
        })?;
    let status = response.status();
    let header = |name| {
        response
            .headers()
            .get(name)
            .and_then(|value: &reqwest::header::HeaderValue| value.to_str().ok())
    };
    if status.as_u16() == 429 || status.is_server_error() {
        let after = header(reqwest::header::RETRY_AFTER)
            .and_then(|after| after.parse().ok())
            .map(Duration::from_secs);
        return Err(Trouble::Later(
            format!(
                "The source’s server answered with the status {}.",
                status.as_u16()
            ),
            after,
        ));
    }
    if !status.is_success() {
        return Err(Trouble::Never(format!(
            "The source’s server answered with the status {}.",
            status.as_u16()
        )));
    }
    if header(reqwest::header::CONTENT_TYPE).is_some_and(|value| value.starts_with("text/html")) {
        return Err(Trouble::Never(
            "The source’s server sent a page instead of a file.".to_owned(),
        ));
    }
    let file = NamedTempFile::new().map_err(|error| Trouble::Later(error.to_string(), None))?;
    match gutenberg::download(response, file.path(), limit).await {
        Ok((size, sha256)) if size > 0 => Ok(Transferred { file, size, sha256 }),
        Ok(_) => Err(later("The source’s server sent an empty file.")),
        Err(error) => {
            tracing::warn!(%error, "a transfer failed");
            Err(later(
                "The transfer broke off, or the file was larger than announced.",
            ))
        }
    }
}

struct Problem {
    state: &'static str,
    reason: String,
    report: Value,
}

/// Runs every check on a file. Nobody looks at it before it is published, so a doubt is enough to ask.
async fn examine(
    state: &AppState,
    facts: &Facts,
    offer: &Offer,
    file: &std::path::Path,
    accepted: bool,
) -> anyhow::Result<Result<(Report, &'static str), Problem>> {
    let problem = |state, reason: &str, report: Value| {
        Ok(Err(Problem {
            state,
            reason: reason.to_owned(),
            report,
        }))
    };
    let scan = intake::scan(state.config.processor.clamd.as_deref(), file).await;
    match scan {
        "infected" => {
            return problem(
                "blocked",
                "The scanner found malware in the file.",
                Value::Null,
            );
        }
        "skipped" => {
            return problem(
                "retry_wait",
                "The scanner for malware doesn’t answer.",
                Value::Null,
            );
        }
        _ => {}
    }
    let kind = Kind::of(&offer.media_type).context("unknown type")?;
    let report = processor::check(&state.config.processor, &state.http, kind, file).await?;
    let shown = serde_json::to_value(report.without_picture())?;
    if !report.problem.is_empty() {
        return problem("blocked", &report.problem, shown);
    }
    if accepted {
        return Ok(Ok((report, scan)));
    }
    if kind == Kind::Epub && report.epubcheck == "unavailable" {
        return problem(
            "needs_review",
            "EPUBCheck isn’t set up, so nobody knows whether the file is valid.",
            shown,
        );
    }
    if let Some(warning) = report.warnings.first() {
        return problem("needs_review", warning, shown);
    }
    if let Some(record) = &report.record {
        if gutenberg::names_other_title(facts, &record.title) {
            return problem(
                "needs_review",
                &format!("The file calls itself “{}”.", record.title),
                shown,
            );
        }
        let other = record
            .languages
            .first()
            .is_some_and(|language| !facts.languages.contains(language));
        if other {
            return problem(
                "needs_review",
                "The file says that it is in another language.",
                shown,
            );
        }
    }
    Ok(Ok((report, scan)))
}

enum Published {
    Yes,
    Changed(String),
}

/// The last look at everything that could have changed since the start, in the same transaction that
/// gives the file to members.
#[expect(
    clippy::too_many_arguments,
    reason = "everything that was decided comes together here"
)]
#[expect(
    clippy::too_many_lines,
    reason = "the rules read best in the order in which they apply"
)]
async fn publish(
    conn: &mut AsyncPgConnection,
    state: &AppState,
    target: &Target,
    before: &Ours,
    facts: &Facts,
    offer: &Offer,
    stored: &assets::Stored,
    attempt: Uuid,
) -> Result<Published, AppError> {
    let origin = &state.config.public_url;
    crate::inventory::take_turns(conn).await?;
    let now: Option<Target> = sql("SELECT * FROM targets WHERE id = $1")
        .bind(target.id)
        .optional(conn)
        .await?;
    let work = graph::find(conn, &target.work_id).await?;
    let (record, _) = ours(conn, state, &target.work_id).await?;
    let enabled: Option<bool> = sql("SELECT enabled FROM providers WHERE id = $1")
        .bind(&facts.provider)
        .value(conn)
        .await?;
    let edition_blocked: Option<i64> = sql("SELECT count(*) FROM current_suppressions WHERE scope = 'edition' AND provider = $1 AND source_edition = $2")
        .bind(&facts.provider)
        .bind(&facts.edition)
        .value(conn)
        .await?;
    let changed = match now {
        None => true,
        Some(now) => {
            now.state == "withdrawn"
                || missing(conn, &now)
                    .await?
                    .iter()
                    .all(|format| *format != offer.media_type)
        }
    } || work.is_none_or(|work| work.state != State::Published)
        || Ours::new(&record, &target.language) != *before
        || suppressed(conn, &target.work_id).await?.is_some()
        || edition_blocked.unwrap_or(0) > 0
        || enabled != Some(true);
    if changed {
        sql("UPDATE acquisitions SET state = 'surplus', updated_at = now() WHERE id = $1")
            .bind(attempt)
            .run(conn)
            .await?;
        return Ok(Published::Changed(
            "Something changed while the file was fetched. Checking again.".to_owned(),
        ));
    }

    let author = Author::system("acquisition");
    let known: Option<String> = sql(
        "SELECT entity_id FROM identity_links l JOIN instances ON instances.id = entity_id JOIN entities e ON e.id = entity_id
        WHERE l.provider = $1 AND l.kind = 'instance' AND external_id = $2 AND status = 'confirmed' AND work_id = $3 AND e.state <> 'merged'",
    )
    .bind(&facts.provider)
    .bind(&facts.edition)
    .bind(&target.work_id)
    .value(conn)
    .await?;
    let evidence = Evidence {
        provider: facts.provider.clone(),
        source_record: None,
        source_iri: page(facts),
        confidence: "matched".to_owned(),
        decision: "automatic".to_owned(),
    };
    let instance = if let Some(instance) = known {
        instance
    } else {
        let mut change = ChangeSet::new("add a digital edition");
        change.explanation = format!("Found at {}", provider_label(&facts.provider));
        change.evidence = Some(evidence.clone());
        change.local_only = true;
        let edition = digital_edition(facts);
        let new = NewWork {
            record: &edition,
            state: State::Published,
            digital: true,
            original: None,
            work: Some(&target.work_id),
        };
        let (_, instance) = mapping::create(conn, origin, &mut change, new).await?;
        change.identities.push(Identity {
            entity: instance.clone(),
            provider: facts.provider.clone(),
            kind: "instance",
            external_id: facts.edition.clone(),
            source_record: None,
        });
        graph::commit(conn, origin, author, &change).await?;
        instance
    };
    let source = Source {
        origin: &facts.provider,
        edition: &facts.edition,
        revision: &offer.revision,
        evidence: Some(evidence),
    };
    assets::publish(
        conn,
        origin,
        author,
        &state.config.library_name,
        &instance,
        stored,
        source,
    )
    .await?;
    sql("UPDATE acquisitions SET state = 'published', asset_id = $2, report = $3, updated_at = now() WHERE id = $1")
        .bind(attempt)
        .bind(&stored.asset)
        .bind(stored.checks.clone())
        .run(conn)
        .await?;
    let summary = format!(
        "Added {} from {}.",
        crate::catalogue::search::format_label(&offer.media_type),
        provider_label(&facts.provider)
    );
    enter(
        conn,
        target,
        "published",
        "",
        &summary,
        json!({ "acquisition": attempt, "asset": stored.asset }),
        None,
    )
    .await?;
    Ok(Published::Yes)
}

/// Where people can read about an edition at its source.
pub fn page(facts: &Facts) -> String {
    source_page(&facts.provider, &facts.edition)
}

pub fn source_page(provider: &str, edition: &str) -> String {
    match provider {
        "gutenberg" => gutenberg::page(edition),
        "lc_open_access" => loc::page(edition),
        _ => String::new(),
    }
}

/// What the source says about its edition, and nothing about the book that it was made from.
fn digital_edition(facts: &Facts) -> Record {
    let mut record = Record {
        title: facts.title.lines().next().unwrap_or("").to_owned(),
        ..Record::default()
    };
    let _ = record.set(Field::Carriers, "cr");
    if facts.provider == "gutenberg" {
        let _ = record.set(Field::Publisher, "Project Gutenberg");
        let _ = record.set(Field::Published, &facts.issued);
    }
    record.cleaned()
}

/// Goes through the works that could still get a file, a part at a time.
pub async fn scan(
    conn: &mut AsyncPgConnection,
    state: &AppState,
    after: &str,
) -> Result<Option<String>, AppError> {
    const PART: i64 = 1000;
    if after.is_empty() {
        // What was blocked only because nothing was set up, or parked while a source was down.
        if state.config.acquisition.gutenberg_mirror.is_some() {
            sql("UPDATE targets SET state = 'queued', reason = '' WHERE state = 'blocked' AND step = 'route'
                    AND reason = 'No mirror is set up to fetch files from this source.'")
                .run(conn)
                .await?;
        }
        sql(
            "UPDATE targets SET state = 'queued' WHERE state = 'failed' AND EXISTS
                (SELECT FROM providers WHERE last_success > coalesce(checked_at, '-infinity'))",
        )
        .run(conn)
        .await?;
    }
    let works: Vec<String> = sql(
        "SELECT id FROM entities w WHERE kind = 'work' AND state = 'published' AND id > $1
            AND NOT EXISTS (SELECT FROM current_suppressions WHERE work_id = w.id)
            AND (NOT EXISTS (SELECT FROM targets WHERE work_id = w.id)
                OR EXISTS (SELECT FROM targets WHERE work_id = w.id AND state NOT IN ('blocked', 'withdrawn', 'failed', 'satisfied', 'published'))
                OR NOT EXISTS (SELECT FROM assets a JOIN items ON items.id = item_id JOIN instances ON instances.id = instance_id
                    WHERE work_id = w.id AND a.state IN ('active', 'withheld'))
                    AND EXISTS (SELECT FROM targets WHERE work_id = w.id AND state IN ('satisfied', 'published')))
        ORDER BY id LIMIT $2",
    )
    .bind(after)
    .bind(PART)
    .values(conn)
    .await?;
    for work in &works {
        jobs::enqueue(
            conn,
            &jobs::New::of("acquire", json!({ "work": work })).once(format!("acquire:{work}")),
        )
        .await?;
    }
    Ok(works
        .last()
        .cloned()
        .filter(|_| i64::try_from(works.len()).unwrap_or(0) == PART))
}

async fn wake(
    conn: &mut AsyncPgConnection,
    target: Uuid,
    user: Uuid,
    summary: &str,
) -> Result<(), AppError> {
    let work: Option<String> = sql("UPDATE targets SET state = 'queued', step = '', reason = '', next_at = NULL WHERE id = $1 RETURNING work_id")
        .bind(target)
        .value(conn)
        .await?;
    let work = work.ok_or(AppError::NotFound)?;
    sql("INSERT INTO target_events (target_id, state, summary, actor) VALUES ($1, 'queued', $2, $3)")
        .bind(target)
        .bind(summary)
        .bind(user)
        .run(conn)
        .await?;
    // It may be waiting for its next attempt.
    sql("UPDATE jobs SET due_at = now(), attempts = 0 WHERE dedupe_key = $1 AND state IN ('queued', 'retry_wait')")
        .bind(format!("acquire:{work}"))
        .run(conn)
        .await?;
    jobs::enqueue(
        conn,
        &jobs::New::of("acquire", json!({ "work": work }))
            .once(format!("acquire:{work}"))
            .by(user),
    )
    .await?;
    Ok(())
}

/// Checks a target again, whatever state it is in. Must run in a transaction.
pub async fn retry(conn: &mut AsyncPgConnection, target: Uuid, user: Uuid) -> Result<(), AppError> {
    wake(conn, target, user, "A librarian asked to check again.").await
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct Candidate {
    pub id: Uuid,
    pub target_id: Uuid,
    pub work_id: String,
    pub provider: String,
    pub source_edition: String,
    pub title: String,
    pub creators: String,
    pub language: String,
    pub evidence: Evidences,
    pub decision: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Evidences {
    pub checks: Vec<Check>,
    pub formats: Vec<String>,
}

impl Candidate {
    pub fn page(&self) -> String {
        source_page(&self.provider, &self.source_edition)
    }

    pub fn source(&self) -> &str {
        provider_label(&self.provider)
    }
}

pub async fn candidates(
    conn: &mut AsyncPgConnection,
    work: &str,
) -> Result<Vec<Candidate>, AppError> {
    sql("SELECT c.*, work_id FROM candidates c JOIN targets t ON t.id = target_id WHERE work_id = $1 ORDER BY provider, length(source_edition), source_edition")
        .bind(work)
        .all(conn)
        .await
}

/// Saves what a librarian says about a candidate. Must run in a transaction.
pub async fn decide(
    conn: &mut AsyncPgConnection,
    candidate: Uuid,
    user: Uuid,
    confirm: bool,
) -> Result<String, AppError> {
    let row: Option<(Uuid, String, String)> = sql(
        "UPDATE candidates SET decision = $2, decided_by = $3, decided_at = now() FROM targets
        WHERE candidates.id = $1 AND targets.id = target_id RETURNING jsonb_build_array(target_id, work_id, title)",
    )
    .bind(candidate)
    .bind(if confirm { "confirmed" } else { "rejected" })
    .bind(user)
    .value(conn)
    .await?;
    let (target, work, title) = row.ok_or(AppError::NotFound)?;
    if confirm {
        // Only one edition can be the answer.
        sql(
            "UPDATE candidates SET decision = NULL, decided_by = NULL, decided_at = NULL
            WHERE target_id = $1 AND id <> $2 AND decision = 'confirmed'",
        )
        .bind(target)
        .bind(candidate)
        .run(conn)
        .await?;
    }
    let what = if confirm {
        "is the right one"
    } else {
        "is something else"
    };
    wake(
        conn,
        target,
        user,
        &format!(
            "A librarian said that “{}” {what}.",
            title.lines().next().unwrap_or("")
        ),
    )
    .await?;
    Ok(work)
}

/// A file that waits because of a doubt.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct Doubt {
    pub id: Uuid,
    pub work_id: String,
    pub provider: String,
    pub source_edition: String,
    pub media_type: String,
    pub reason: String,
}

pub async fn doubts(conn: &mut AsyncPgConnection, work: &str) -> Result<Vec<Doubt>, AppError> {
    sql("SELECT a.id, work_id, provider, source_edition, media_type, a.reason FROM acquisitions a JOIN targets t ON t.id = target_id
        WHERE work_id = $1 AND a.state = 'needs_review' ORDER BY a.updated_at")
        .bind(work)
        .all(conn)
        .await
}

/// Accepts exactly the file that was checked, or turns it down for good. Must run in a transaction.
pub async fn settle_doubt(
    conn: &mut AsyncPgConnection,
    id: Uuid,
    user: Uuid,
    accept: bool,
) -> Result<String, AppError> {
    let row: Option<(Uuid, String)> = sql(
        "UPDATE acquisitions a SET state = CASE WHEN $2 THEN 'preflight' ELSE 'rejected' END, updated_at = now(),
            evidence = CASE WHEN $2 THEN evidence || jsonb_build_object('accepted', encode(sha256, 'hex'), 'acceptedBy', $3) ELSE evidence END
        FROM targets t WHERE a.id = $1 AND a.state = 'needs_review' AND t.id = target_id RETURNING jsonb_build_array(t.id, work_id)",
    )
    .bind(id)
    .bind(accept)
    .bind(user)
    .value(conn)
    .await?;
    let (target, work) =
        row.ok_or_else(|| AppError::Conflict("This file was already decided.".to_owned()))?;
    wake(
        conn,
        target,
        user,
        if accept {
            "A librarian accepted the file."
        } else {
            "A librarian turned the file down."
        },
    )
    .await?;
    Ok(work)
}

/// A choice of a librarian's about what to look for
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Wish {
    /// Such as `gutenberg:158`. Empty for any edition
    pub edition: String,
    /// One of the work's languages
    pub language: String,
    pub formats: Vec<String>,
    /// Whether every one of the formats is wanted
    pub complete: bool,
}

/// Asks for more than one file in the usual format. Must run in a transaction.
pub async fn wish(
    conn: &mut AsyncPgConnection,
    state: &AppState,
    work: &str,
    user: Uuid,
    wish: &Wish,
) -> Result<Uuid, AppError> {
    graph::get_active(conn, work, graph::Kind::Work).await?;
    let (record, main) = ours(conn, state, work).await?;
    let language = if wish.language.is_empty() {
        main
    } else {
        wish.language.clone()
    };
    if !language.is_empty() && !record.languages.contains(&language) {
        // BIBFRAME describes a translation as a work of its own.
        return Err(AppError::field(
            "language",
            "Choose one of the work’s languages. A translation is a work of its own, so add that first.",
        ));
    }
    let edition = crate::catalogue::record::clean(&wish.edition, false);
    if !edition.is_empty() {
        let valid = edition.split_once(':').is_some_and(|(provider, id)| {
            matches!(provider, "gutenberg" | "lc_open_access")
                && !id.is_empty()
                && id.bytes().all(|byte| byte.is_ascii_alphanumeric())
        });
        if !valid {
            return Err(AppError::field(
                "edition",
                "Enter a source and its number, such as gutenberg:158.",
            ));
        }
    }
    let mut formats: Vec<String> = wish
        .formats
        .iter()
        .map(|format| media_type(format).to_owned())
        .collect();
    if formats.is_empty() {
        formats = state
            .config
            .acquisition
            .formats
            .iter()
            .map(|format| media_type(format).to_owned())
            .collect();
    }
    if formats
        .iter()
        .any(|format| Kind::of(format).is_none_or(|kind| kind == Kind::Picture))
    {
        return Err(AppError::field("formats", "Choose EPUB, PDF or text."));
    }
    let id: Option<Uuid> = sql(
        "INSERT INTO targets (work_id, language, edition, formats, complete) VALUES ($1, $2, $3, $4, $5)
        ON CONFLICT (work_id, language, edition) DO UPDATE SET formats = excluded.formats, complete = excluded.complete RETURNING id",
    )
    .bind(work)
    .bind(&language)
    .bind(&edition)
    .bind(formats)
    .bind(wish.complete)
    .value(conn)
    .await?;
    let id = id.context("no target")?;
    wake(conn, id, user, "A librarian asked for this.").await?;
    Ok(id)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct Suppression {
    pub id: Uuid,
    pub scope: String,
    pub work_id: Option<String>,
    pub provider: Option<String>,
    pub source_edition: Option<String>,
    pub reason: String,
    pub version: i32,
    pub starts_at: String,
    pub ends_at: Option<String>,
}

/// What is turned off now, for one work or for all.
pub async fn suppressions(
    conn: &mut AsyncPgConnection,
    work: Option<&str>,
) -> Result<Vec<Suppression>, AppError> {
    sql("SELECT id, scope, work_id, provider, source_edition, reason, version, starts_at, ends_at FROM current_suppressions
        WHERE $1 = '' OR work_id = $1 ORDER BY starts_at DESC LIMIT 200")
        .bind(work.unwrap_or(""))
        .all(conn)
        .await
}

/// Keeps the app from adding files to a work. Must run in a transaction.
pub async fn suppress(
    conn: &mut AsyncPgConnection,
    work: &str,
    user: Uuid,
    reason: &str,
) -> Result<(), AppError> {
    graph::get_active(conn, work, graph::Kind::Work).await?;
    let reason = crate::catalogue::record::clean(reason, false);
    if reason.is_empty() {
        return Err(AppError::field("reason", "Say why."));
    }
    if suppressed(conn, work).await?.is_some() {
        return Ok(());
    }
    sql(
        "INSERT INTO suppressions (scope, work_id, reason, created_by) VALUES ('work', $1, $2, $3)",
    )
    .bind(work)
    .bind(&reason)
    .bind(user)
    .run(conn)
    .await?;
    sql("WITH changed AS (UPDATE targets SET state = 'suppressed', reason = $2 WHERE work_id = $1
            AND state NOT IN ('satisfied', 'published', 'withdrawn') RETURNING id)
        INSERT INTO target_events (target_id, state, summary, actor) SELECT id, 'suppressed', $2, $3 FROM changed")
        .bind(work)
        .bind(&reason)
        .bind(user)
        .run(conn)
        .await?;
    Ok(())
}

/// What blocks a work, or an edition of a source.
pub async fn suppression(
    conn: &mut AsyncPgConnection,
    work: &str,
    edition: (&str, &str),
) -> Result<Suppression, AppError> {
    sql("SELECT id, scope, work_id, provider, source_edition, reason, version, starts_at, ends_at FROM current_suppressions
        WHERE work_id = $1 OR provider = $2 AND source_edition = $3 ORDER BY starts_at LIMIT 1")
        .bind(work)
        .bind(edition.0)
        .bind(edition.1)
        .one(conn)
        .await
}

/// Keeps one edition of a source from being added to any work. Must run in a transaction.
pub async fn suppress_edition(
    conn: &mut AsyncPgConnection,
    provider: &str,
    edition: &str,
    user: Uuid,
    reason: &str,
) -> Result<(), AppError> {
    let (reason, edition) = (
        crate::catalogue::record::clean(reason, false),
        crate::catalogue::record::clean(edition, false),
    );
    let mut errors = Vec::new();
    if !matches!(provider, "gutenberg" | "lc_open_access") {
        errors.push(crate::error::FieldError::new(
            "provider",
            "Files only come from gutenberg and lc_open_access.",
        ));
    }
    if edition.is_empty() {
        errors.push(crate::error::FieldError::new(
            "sourceEdition",
            "Say which edition of the source.",
        ));
    }
    if reason.is_empty() {
        errors.push(crate::error::FieldError::new("reason", "Say why."));
    }
    if !errors.is_empty() {
        return Err(AppError::Invalid {
            message: "Some values are missing.".to_owned(),
            fields: errors,
        });
    }
    sql("INSERT INTO suppressions (scope, provider, source_edition, reason, created_by) SELECT 'edition', $1, $2, $3, $4
        WHERE NOT EXISTS (SELECT FROM current_suppressions WHERE scope = 'edition' AND provider = $1 AND source_edition = $2)")
        .bind(provider)
        .bind(edition)
        .bind(reason)
        .bind(user)
        .run(conn)
        .await?;
    Ok(())
}

/// Lets the app look for files again. Must run in a transaction.
pub async fn lift(
    conn: &mut AsyncPgConnection,
    suppression: Uuid,
    user: Uuid,
) -> Result<Option<String>, AppError> {
    let work: Option<Option<String>> = sql(
        "UPDATE suppressions SET lifted_by = $2, lifted_at = now(), version = version + 1 WHERE id = $1 AND lifted_at IS NULL RETURNING work_id",
    )
    .bind(suppression)
    .bind(user)
    .value(conn)
    .await?;
    let work = work.ok_or(AppError::NotFound)?;
    if let Some(work) = &work {
        for target in targets(conn, work).await? {
            wake(conn, target.id, user, "A librarian turned this on again.").await?;
        }
    }
    Ok(work)
}

/// A line of a work's timeline
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct Event {
    pub at: String,
    pub state: String,
    pub summary: String,
    pub detail: Value,
    pub actor: Option<String>,
}

impl Event {
    /// The comparisons that led to a decision
    pub fn checks(&self) -> Vec<Check> {
        self.detail
            .get("checks")
            .and_then(|checks| serde_json::from_value(checks.clone()).ok())
            .unwrap_or_default()
    }

    /// The sources that were asked, and how they were
    pub fn sources(&self) -> Vec<String> {
        let sources = self.detail.get("sources").and_then(Value::as_object);
        sources
            .into_iter()
            .flatten()
            .map(
                |(key, value)| match value.get("failed").and_then(Value::as_str) {
                    Some(reason) => format!("{}: {reason}", provider_label(key)),
                    None if value == "off" => format!("{}: turned off", provider_label(key)),
                    None => format!("{}: checked", provider_label(key)),
                },
            )
            .collect()
    }
}

pub async fn timeline(conn: &mut AsyncPgConnection, work: &str) -> Result<Vec<Event>, AppError> {
    sql("SELECT at, e.state, summary, detail, users.name AS actor FROM target_events e JOIN targets t ON t.id = target_id
        LEFT JOIN users ON users.id = actor WHERE work_id = $1 AND summary <> '' ORDER BY e.id DESC LIMIT 100")
        .bind(work)
        .all(conn)
        .await
}

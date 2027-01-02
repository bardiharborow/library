//! The process that does what takes too long for a request. Any number of them can run at once.

pub mod schedule;

use std::{future::Future, time::Duration};

use diesel_async::AsyncConnection;
use serde_json::json;
use uuid::Uuid;

use crate::{
    AppError, AppState, acquire, backup,
    catalogue::{import, search},
    files::{exports, intake, reconcile},
    graph::Author,
    inventory::{
        batch::{self, Batch},
        copies::Desk,
    },
    jobs::{LEASE, Lease, Outcome},
    sources::{enrich, lookup},
    sql::sql,
};

/// How long running jobs may go on after the process was asked to stop
const DRAIN: Duration = Duration::from_secs(25);

/// Jobs that share a place in the queue, so that long ones don't hold up those that people wait for
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lane {
    Quick,
    Files,
    Acquire,
    Long,
}

impl Lane {
    const ALL: [(Self, usize); 4] = [
        (Self::Quick, 2),
        (Self::Files, 1),
        (Self::Acquire, 2),
        (Self::Long, 1),
    ];

    fn kinds(self) -> &'static [&'static str] {
        match self {
            Self::Quick => &["lookup", "reindex", "import"],
            Self::Files => &["intake", "export", "purge", "repair"],
            Self::Acquire => &["acquire", "enrich"],
            Self::Long => &[
                "refresh",
                "scan",
                "reconcile",
                "verify",
                "rescan",
                "backup",
                "sweep",
                "dry_run",
            ],
        }
    }
}

/// Works until `stop` completes.
pub async fn run(
    state: AppState,
    stop: impl Future<Output = ()> + Send + 'static,
) -> anyhow::Result<()> {
    let (stopping, stopped) = tokio::sync::watch::channel(false);
    let mut tasks = tokio::task::JoinSet::new();
    for (lane, places) in Lane::ALL {
        for _ in 0..places {
            tasks.spawn(work(state.clone(), lane, stopped.clone()));
        }
    }
    tasks.spawn(schedule::run(state.clone(), stopped.clone()));
    tracing::info!("the worker has started");
    tokio::select! {
        () = stop => {}
        // None of them should ever end by itself.
        ended = tasks.join_next() => {
            if let Some(Err(error)) = ended {
                return Err(anyhow::Error::new(error).context("a part of the worker failed"));
            }
        }
    }
    let _ = stopping.send(true);
    tracing::info!("the worker is stopping");
    if tokio::time::timeout(DRAIN, async { while tasks.join_next().await.is_some() {} })
        .await
        .is_err()
    {
        // Their leases run out, and another worker starts them again.
        tracing::warn!("some jobs weren't finished in time");
    }
    Ok(())
}

async fn work(state: AppState, lane: Lane, mut stopped: tokio::sync::watch::Receiver<bool>) {
    while !*stopped.borrow() {
        let pause = match Box::pin(step(&state, lane.kinds())).await {
            Ok(true) => continue,
            Ok(false) => Duration::from_millis(if lane == Lane::Quick { 300 } else { 1000 }),
            Err(error) => {
                tracing::error!(error = ?error, "the worker can't get a job");
                Duration::from_secs(5)
            }
        };
        tokio::select! {
            () = tokio::time::sleep(pause) => {}
            _ = stopped.changed() => {}
        }
    }
}

/// Takes and finishes one job of these kinds. Returns whether there was one.
pub async fn step(state: &AppState, kinds: &[&str]) -> Result<bool, AppError> {
    let mut conn = state.db.get().await?;
    let kinds: Vec<&str> = if backup::closed(&mut conn).await?.is_some() {
        // A restored library doesn't fetch anything until a librarian has looked at it.
        kinds
            .iter()
            .copied()
            .filter(|kind| {
                !matches!(
                    *kind,
                    "acquire" | "enrich" | "refresh" | "dry_run" | "scan" | "purge" | "reconcile"
                )
            })
            .collect()
    } else {
        kinds.to_vec()
    };
    let lease = Lease::take(&mut conn, &kinds).await?;
    drop(conn);
    let Some(lease) = lease else { return Ok(false) };
    let started = std::time::Instant::now();
    let outcome = tokio::select! {
        outcome = handle(state, &lease) => outcome,
        () = keep(state, &lease) => {
            tracing::warn!(job = %lease.id, kind = lease.kind, "another worker has taken over a job");
            return Ok(true);
        }
    };
    let outcome = outcome.unwrap_or_else(|error| {
        let known = error.downcast_ref::<AppError>();
        match known {
            // The request itself can't be done.
            Some(error)
                if error.status().is_client_error() && !matches!(error, AppError::Conflict(_)) =>
            {
                Outcome::Failed(error.explanation())
            }
            _ => {
                tracing::warn!(job = %lease.id, kind = lease.kind, error = ?error, "a job failed");
                Outcome::Retry {
                    reason: known
                        .map_or_else(|| "Something went wrong.".to_owned(), AppError::explanation),
                    after: None,
                }
            }
        }
    });
    tracing::info!(job = %lease.id, kind = lease.kind, attempts = lease.attempts, ms = started.elapsed().as_millis(), outcome = outcome.name(), "a job ended");
    let mut conn = state.db.get().await?;
    lease.finish(&mut conn, &outcome).await?;
    Ok(true)
}

/// Keeps a job for as long as this process works on it. Completes if the job is lost.
async fn keep(state: &AppState, lease: &Lease) {
    let mut misses = 0;
    loop {
        tokio::time::sleep(LEASE / 4).await;
        let renewed = async { lease.renew(&mut *state.db.get().await?).await }.await;
        match renewed {
            Ok(true) => misses = 0,
            // The database may come back before the lease runs out.
            Err(_) if misses < 2 => misses += 1,
            Ok(false) | Err(_) => return,
        }
    }
}

async fn handle(state: &AppState, lease: &Lease) -> anyhow::Result<Outcome> {
    let payload = |name: &str| lease.payload.get(name).cloned().unwrap_or_default();
    match lease.kind.as_str() {
        "lookup" => Ok(lookup::run(state, lease).await?),
        "enrich" => Ok(enrich::run(state, lease).await?),
        "acquire" => acquire::run(state, lease).await,
        "intake" => intake::run(state, lease).await,
        "export" => exports::run(state, lease).await,
        "backup" => backup::run(state, lease).await,
        "reindex" => {
            let works: Vec<String> = serde_json::from_value(payload("works"))?;
            search::reindex(&mut *state.db.get().await?, &works).await?;
            Ok(Outcome::Done(json!({ "works": works.len() })))
        }
        "import" => import_job(state, lease).await,
        "purge" => Ok(Outcome::Done(
            json!({ "deleted": reconcile::purge(state, lease).await? }),
        )),
        "repair" => {
            let version: Uuid = serde_json::from_value(payload("version"))?;
            Ok(if reconcile::repair(state, version).await? {
                Outcome::Done(json!({}))
            } else {
                Outcome::Failed(
                    "No backup has this file. Upload it again, or withdraw it.".to_owned(),
                )
            })
        }
        "reconcile" => Ok(Outcome::Done(serde_json::to_value(
            reconcile::run(state, lease).await?,
        )?)),
        "verify" => Ok(Outcome::Done(
            json!({ "damaged": reconcile::verify(state, 200).await? }),
        )),
        "rescan" => Ok(Outcome::Done(
            json!({ "scanned": intake::rescan(state, 100).await? }),
        )),
        "refresh" => schedule::refresh(state, lease).await,
        "dry_run" => acquire::plan::run(state, lease).await,
        "scan" => schedule::scan(state, lease).await,
        "sweep" => schedule::sweep(state).await,
        kind => Ok(Outcome::Failed(format!(
            "This version doesn’t know jobs of the kind “{kind}”."
        ))),
    }
}

/// Takes over what someone confirmed.
async fn import_job(state: &AppState, lease: &Lease) -> anyhow::Result<Outcome> {
    let id: Uuid =
        serde_json::from_value(lease.payload.get("import").cloned().unwrap_or_default())?;
    let choices =
        serde_json::from_value(lease.payload.get("choices").cloned().unwrap_or_default())?;
    let author = lease
        .created_by
        .map_or(Author::system("import"), |user| Author {
            user: Some(user),
            origin: "import",
        });
    let origin = &state.config.public_url;
    let mut conn = state.db.get().await?;
    let staged = import::staged(&mut conn, id).await?;
    let kind = staged.kind;
    let failed = conn
        .transaction(async |conn| {
            lease.check(conn).await?;
            if staged.results.is_some() {
                // A worker that lost its lease had already finished.
                return Ok(0);
            }
            if kind == "rdf" {
                let outcomes = import::commit(conn, origin, author, id, &choices).await?;
                return Ok(outcomes
                    .iter()
                    .filter(|outcome| outcome.work.is_none())
                    .count());
            }
            let preview = serde_json::from_value(staged.preview).map_err(anyhow::Error::new)?;
            let batch = if kind == "moves" {
                Batch::Moves
            } else {
                Batch::Copies
            };
            let mut desk = Desk {
                conn,
                origin,
                author,
                library: &state.config.library_name,
                key: None,
            };
            let results = batch::commit(&mut desk, batch, preview).await?;
            sql("UPDATE staged_imports SET results = $2 WHERE id = $1")
                .bind(id)
                .bind(serde_json::to_value(&results).map_err(anyhow::Error::new)?)
                .run(conn)
                .await?;
            Ok::<_, AppError>(
                results
                    .lines
                    .iter()
                    .filter(|line| !line.problem.is_empty())
                    .count(),
            )
        })
        .await?;
    let result = json!({ "import": id, "failed": failed });
    Ok(if failed > 0 {
        Outcome::Partial(result)
    } else {
        Outcome::Done(result)
    })
}

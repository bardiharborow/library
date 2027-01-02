use std::{io::Write, net::SocketAddr, path::PathBuf, pin::Pin, time::Duration};

use anyhow::{Context, bail, ensure};
use app::{
    AppState, Config, backup,
    config::{LogFormat, ProcessorConfig},
    db,
    files::exports,
    monitor, processor, reporting, router, security_txt, telemetry, worker,
};
use sentry::integrations::anyhow::capture_anyhow;
use tokio::{net::TcpListener, signal, sync::oneshot, time::sleep};

const USAGE: &str = "usage: server <command>

  web               serve pages, feeds and the API (the default)
  worker            look things up, fetch files and make backups
  all               both in one process, for development
  processor         check untrusted files, without a database or network
  migrate           bring the database up to date, and stop
  backup            make a backup now
  restore [name]    fill an empty database and bucket from a backup
  export <folder>   write descriptions, lists, files and where they came from, to move elsewhere
  reindex           build the search index again
  diagnostics       print how the library is doing, without secrets or titles
  health [worker|address]   whether another process here works, such as 127.0.0.1:3001/health/live
  inspect <kind> <file>   check one file (used by the processor)";

fn main() -> anyhow::Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    // These read untrusted files, so they don't even look at the settings of the others.
    match arguments.as_slice() {
        ["inspect", kind, file] => return processor::inspect(kind, file.as_ref()),
        ["processor"] => return check_files(),
        ["health"] => return health("127.0.0.1:3000/healthz"),
        ["health", "worker"] => {
            ensure!(worker::schedule::alive(), "the worker isn't working");
            return Ok(());
        }
        ["health", address] => return health(address),
        _ => {}
    }
    // Changes the process environment, so it must run before any threads start.
    match dotenvy::dotenv() {
        Err(e) if !e.not_found() => return Err(e).context("failed to load .env"),
        _ => {}
    }
    let command = match arguments.as_slice() {
        [] | ["web"] => Command::Web,
        ["worker"] => Command::Worker,
        ["all"] => Command::All,
        ["migrate"] => Command::Migrate,
        ["backup"] => Command::Backup,
        ["restore"] => Command::Restore(None),
        ["restore", name] => Command::Restore(Some((*name).to_owned())),
        ["export", folder] => Command::Export((*folder).into()),
        ["reindex"] => Command::Reindex,
        ["diagnostics"] => Command::Diagnostics,
        _ => bail!("{USAGE}"),
    };
    let config = Config::from_env()?;
    let _sentry = reporting::init(&config.sentry);
    telemetry::init(config.log_format, reporting::log_layer())?;

    run(config, command).inspect_err(|e| {
        capture_anyhow(e);
    })
}

enum Command {
    Web,
    Worker,
    All,
    Migrate,
    Backup,
    Restore(Option<String>),
    Export(PathBuf),
    Reindex,
    Diagnostics,
}

/// For health checks in images that have no other programs
#[tokio::main(flavor = "current_thread")]
async fn health(address: &str) -> anyhow::Result<()> {
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5));
    let url = format!("http://{address}");
    client.build()?.get(url).send().await?.error_for_status()?;
    Ok(())
}

/// The service that looks into files. It has no settings that are worth stealing.
#[tokio::main]
async fn check_files() -> anyhow::Result<()> {
    telemetry::init(LogFormat::Json, None::<tracing_subscriber::layer::Identity>)?;
    let shutdown = shutdown_signal()?;
    let addr = std::env::var("PROCESSOR_ADDR").unwrap_or_else(|_| "0.0.0.0:3001".to_owned());
    let addr: SocketAddr = addr
        .parse()
        .with_context(|| format!("invalid PROCESSOR_ADDR `{addr}`"))?;
    let listener = TcpListener::bind(addr)
        .await
        .with_context(|| format!("failed to bind {addr}"))?;
    tracing::info!("checking files at http://{}", listener.local_addr()?);
    processor::service::serve(listener, ProcessorConfig::from_env()?, shutdown).await
}

#[tokio::main]
async fn run(config: Config, command: Command) -> anyhow::Result<()> {
    // Installed before anything slow, because Linux ignores SIGTERM for a container's main
    // process until it has a handler.
    let mut shutdown: Pin<Box<dyn Future<Output = ()> + Send>> = Box::pin(shutdown_signal()?);

    // Stops waiting for the database or the migration lock on shutdown. A migration that has
    // already started blocks this task, so it finishes first.
    tokio::select! {
        biased;
        () = &mut shutdown => return Ok(()),
        result = prepare(&config, &command) => result?,
    }
    let pool = db::pool(&config);
    let contact = config.security_txt.clone();
    let state = AppState::new(config, pool)?;
    let work = async {
        match command {
            Command::Migrate => tracing::info!("the database is up to date"),
            Command::Backup => {
                let made = Box::pin(backup::now(&state)).await?;
                tracing::info!(name = made, "the backup is complete");
            }
            Command::Restore(name) => {
                let done = backup::restore(&state, name.as_deref()).await?;
                tracing::info!(
                    recovery_point = done.recovery_point,
                    tables = done.tables,
                    rows = done.rows,
                    files = done.files,
                    "restored. Members can't get in until a librarian opens the library on the administration page"
                );
                for file in &done.missing {
                    tracing::error!(file, "the backup doesn't have this file");
                }
            }
            Command::Export(folder) => {
                let left = Box::pin(exports::everything(&state, &folder)).await?;
                for problem in &left.problems {
                    tracing::error!(problem, "a file couldn't be exported");
                }
                tracing::info!(files = left.files, "the library is in the folder");
            }
            Command::Reindex => {
                let works = backup::reindex(&mut *state.db.get().await?).await?;
                tracing::info!(works, "the search index is new");
            }
            Command::Diagnostics => {
                let mut conn = state.db.get().await?;
                let found = monitor::diagnostics(&state, &mut conn).await?;
                writeln!(std::io::stdout(), "{found:#}")?;
            }
            Command::Web | Command::Worker | Command::All => return Ok(Some(command)),
        }
        Ok::<_, anyhow::Error>(None)
    };
    let command = tokio::select! {
        biased;
        () = &mut shutdown => return Ok(()),
        command = work => command?,
    };
    match command {
        Some(Command::Worker) => worker::run(state, shutdown).await,
        Some(Command::All) => {
            let (stop, stopped) = oneshot::channel::<()>();
            let worker = tokio::spawn(worker::run(state.clone(), async {
                let _ = stopped.await;
            }));
            let result = serve(state, contact, shutdown).await;
            let _ = stop.send(());
            worker.await.context("the worker failed")??;
            result
        }
        Some(_) => serve(state, contact, shutdown).await,
        None => Ok(()),
    }
}

/// Brings the database up to date. Backups are made before upgrades too, which must not change it.
async fn prepare(config: &Config, command: &Command) -> anyhow::Result<()> {
    if matches!(
        command,
        Command::Backup | Command::Diagnostics | Command::Export(_)
    ) {
        Ok(())
    } else {
        db::migrate(config).await
    }
}

async fn serve(
    state: AppState,
    contact: Option<security_txt::SecurityTxt>,
    shutdown: Pin<Box<dyn Future<Output = ()> + Send>>,
) -> anyhow::Result<()> {
    if let Some(security_txt) = contact {
        tokio::spawn(security_txt::report_expiry(security_txt.expires));
    }
    let addr = state.config.addr;
    let shutdown_timeout = state.config.shutdown_timeout;
    let listener = TcpListener::bind(addr)
        .await
        .with_context(|| format!("failed to bind {addr}"))?;
    tracing::info!("listening on http://{}", listener.local_addr()?);

    let (draining, drain_started) = oneshot::channel();
    // The address of the other side is needed to slow down those who guess passwords.
    let app = router(state).into_make_service_with_connect_info::<SocketAddr>();
    let server = axum::serve(listener, app).with_graceful_shutdown(async move {
        shutdown.await;
        tracing::info!("waiting for in-flight requests");
        let _ = draining.send(());
    });
    // Otherwise, one stalled client could keep the process alive forever.
    let deadline = async {
        let _ = drain_started.await;
        sleep(shutdown_timeout).await;
    };

    tokio::select! {
        result = server => result.context("server error"),
        () = deadline => {
            tracing::warn!("closing connections that are still open");
            Ok(())
        }
    }
}

/// Starts listening for Ctrl+C and, on Unix, SIGTERM (sent by Docker, Kubernetes, systemd).
/// The returned future resolves when one arrives.
#[cfg_attr(
    not(unix),
    expect(clippy::unnecessary_wraps, reason = "only fails on Unix")
)]
fn shutdown_signal() -> anyhow::Result<impl Future<Output = ()> + Send + 'static> {
    #[cfg(unix)]
    let (mut interrupt, mut terminate) = {
        use signal::unix::{SignalKind, signal};
        (
            signal(SignalKind::interrupt()).context("failed to install Ctrl+C handler")?,
            signal(SignalKind::terminate()).context("failed to install SIGTERM handler")?,
        )
    };

    Ok(async move {
        #[cfg(unix)]
        tokio::select! {
            _ = interrupt.recv() => {}
            _ = terminate.recv() => {}
        }
        #[cfg(not(unix))]
        #[expect(
            clippy::expect_used,
            reason = "without it, the server couldn't shut down"
        )]
        signal::ctrl_c()
            .await
            .expect("failed to install Ctrl+C handler");

        tracing::info!("shutting down");
    })
}

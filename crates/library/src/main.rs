use anyhow::Context;
use app::{AppState, Config, db, jobs, reporting, router, security_txt, telemetry};
use sentry::integrations::anyhow::capture_anyhow;
use tokio::{net::TcpListener, signal, sync::oneshot, time::sleep};

fn main() -> anyhow::Result<()> {
    // Changes the process environment, so it must run before any threads start.
    match dotenvy::dotenv() {
        Err(e) if !e.not_found() => return Err(e).context("failed to load .env"),
        _ => {}
    }
    let config = Config::from_env()?;
    let _sentry = reporting::init(&config.sentry);
    telemetry::init(config.log_format, reporting::log_layer())?;

    run(config).inspect_err(|e| {
        capture_anyhow(e);
    })
}

#[tokio::main]
async fn run(config: Config) -> anyhow::Result<()> {
    // Installed before anything slow, because Linux ignores SIGTERM for a container's main
    // process until it has a handler.
    let mut shutdown = Box::pin(shutdown_signal()?);

    // Stops waiting for the database or the migration lock on shutdown. A migration that has
    // already started blocks this task, so it finishes first.
    tokio::select! {
        biased;
        () = &mut shutdown => return Ok(()),
        result = db::migrate(&config) => result?,
    }
    let pool = db::pool(&config);

    if let Some(security_txt) = &config.security_txt {
        tokio::spawn(security_txt::report_expiry(security_txt.expires));
    }

    let addr = config.addr;
    let shutdown_timeout = config.shutdown_timeout;
    let state = AppState::new(config, pool)?;
    tokio::spawn(jobs::work(state.clone()));
    tokio::spawn(jobs::keep_house(state.clone()));
    let app = router(state);

    let listener = TcpListener::bind(addr)
        .await
        .with_context(|| format!("failed to bind {addr}"))?;
    tracing::info!("listening on http://{}", listener.local_addr()?);

    let (draining, drain_started) = oneshot::channel();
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

//! The checks as a service, for a container that has neither a network nor secrets.

use std::sync::Arc;

use anyhow::Context;
use axum::{
    Json, Router,
    body::Body,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use futures_util::StreamExt;
use tokio::{io::AsyncWriteExt, net::TcpListener, sync::Semaphore};

use super::{Kind, check_here};
use crate::config::ProcessorConfig;

/// Checks need a lot of memory, so others wait.
const AT_ONCE: usize = 2;

#[derive(Clone)]
struct Service {
    config: Arc<ProcessorConfig>,
    free: Arc<Semaphore>,
}

pub async fn serve(
    listener: TcpListener,
    config: ProcessorConfig,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> anyhow::Result<()> {
    let service = Service {
        config: Arc::new(config),
        free: Arc::new(Semaphore::new(AT_ONCE)),
    };
    let app = Router::new()
        .route("/health/live", get(StatusCode::OK))
        .route("/check/{kind}", post(check))
        .with_state(service);
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown)
        .await
        .context("server error")
}

async fn check(State(service): State<Service>, Path(kind): Path<String>, body: Body) -> Response {
    let Some(kind) = Kind::parse(&kind) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let work = async {
        let _permit = service.free.acquire().await?;
        let file = tempfile::NamedTempFile::new()?;
        let mut writer = tokio::fs::File::create(file.path()).await?;
        // The worker limits sizes, and the container limits the disk.
        let mut content = body.into_data_stream();
        while let Some(chunk) = content.next().await {
            writer.write_all(&chunk?).await?;
        }
        writer.flush().await?;
        check_here(&service.config, kind, file.path()).await
    };
    match work.await {
        Ok(report) => Json(report).into_response(),
        Err(error) => {
            tracing::error!(error = ?error, "a file couldn't be checked");
            StatusCode::SERVICE_UNAVAILABLE.into_response()
        }
    }
}

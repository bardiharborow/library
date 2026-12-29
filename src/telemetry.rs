use std::{
    env,
    io::{IsTerminal, stdout},
};

use anyhow::Context;
use axum::extract::Request;
use tower_http::request_id::RequestId;
use tracing_subscriber::{
    EnvFilter, Layer, Registry, fmt, layer::SubscriberExt, util::SubscriberInitExt,
};

use crate::config::LogFormat;

/// Installs the global log subscriber. `RUST_LOG` overrides the default filter for log
/// output, but doesn't affect `extra`, which also receives every event and span.
pub fn init(format: LogFormat, extra: impl Layer<Registry> + Send + Sync) -> anyhow::Result<()> {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,tower_http=debug"));
    // Colour codes would clutter files and log collectors. See https://no-color.org.
    let no_color = env::var_os("NO_COLOR").is_some_and(|value| !value.is_empty());
    let use_color = stdout().is_terminal() && !no_color;
    let output = match format {
        LogFormat::Text => fmt::layer().with_ansi(use_color).boxed(),
        LogFormat::Json => fmt::layer().json().boxed(),
    };

    tracing_subscriber::registry()
        .with(extra)
        .with(output.with_filter(filter))
        .try_init()
        .context("failed to initialise logging")
}

/// Name of the span that adds request details to log lines.
pub(crate) const REQUEST_SPAN: &str = "request";

/// Adds request details to every log line written while handling the request.
pub(crate) fn request_span(request: &Request) -> tracing::Span {
    let request_id = request
        .extensions()
        .get::<RequestId>()
        .and_then(|id| id.header_value().to_str().ok())
        .unwrap_or_default();
    // Path only: query strings can contain secrets.
    tracing::info_span!(
        REQUEST_SPAN,
        method = %request.method(),
        path = request.uri().path(),
        request_id,
    )
}

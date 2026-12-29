use axum::{Router, extract::State, http::StatusCode, routing::get};

use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/healthz", get(healthz))
        .route("/readyz", get(readyz))
}

/// Liveness only: reports that the process is serving requests.
async fn healthz() -> StatusCode {
    StatusCode::NO_CONTENT
}

/// Readiness: also checks that the database is reachable.
async fn readyz(State(state): State<AppState>) -> StatusCode {
    // The pool pings a connection before handing it out.
    match state.db.get().await {
        Ok(_) => StatusCode::NO_CONTENT,
        Err(e) => {
            tracing::warn!("not ready, database unavailable: {e}");
            StatusCode::SERVICE_UNAVAILABLE
        }
    }
}

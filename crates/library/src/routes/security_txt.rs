use axum::{Router, extract::State, routing::get};

use crate::{AppError, AppState};

pub fn router() -> Router<AppState> {
    Router::new().route("/.well-known/security.txt", get(security_txt))
}

async fn security_txt(State(state): State<AppState>) -> Result<String, AppError> {
    let security_txt = state.config.security_txt.as_ref();
    Ok(security_txt.ok_or(AppError::NotFound)?.to_string())
}

use std::error::Error;

use axum::{
    Json,
    extract::{
        multipart::{MultipartError, MultipartRejection},
        rejection::{BytesRejection, FormRejection, PathRejection, QueryRejection},
    },
    http::StatusCode,
    response::{IntoResponse, Response},
};
use diesel_async::pooled_connection::bb8::RunError;
use serde_json::json;

/// Error type for handlers, rendered as `{"error": "<message>"}`.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("not found")]
    NotFound,
    #[error("method not allowed")]
    MethodNotAllowed,
    #[error("{0}")]
    Conflict(String),
    /// The page needs a signed-in user. Browsers are sent to sign in.
    #[error("sign in first")]
    Unauthenticated,
    #[error("{0}")]
    Forbidden(&'static str),
    /// The identity provider or browser sent something wrong. Trying again usually helps.
    #[error("Sign-in failed. {0}")]
    SignIn(String),
    /// Well-formed input that breaks a business rule. The message is sent to the client.
    #[error("{0}")]
    Validation(String),
    #[error("{}", .0.body_text())]
    Body(#[from] BytesRejection),
    #[error("{}", .0.body_text())]
    Form(#[from] FormRejection),
    #[error("{}", .0.body_text())]
    Query(#[from] QueryRejection),
    #[error("{}", .0.body_text())]
    Upload(#[from] MultipartError),
    #[error("{}", .0.body_text())]
    NotAnUpload(#[from] MultipartRejection),
    #[error("service unavailable")]
    Unavailable(#[source] RunError),
    #[error("service unavailable")]
    QueryCanceled(#[source] diesel::result::Error),
    #[error("request timed out")]
    Timeout,
    /// The deadline passed while the client was still sending the request body.
    #[error("request timed out")]
    BodyTimeout,
    #[error("internal server error")]
    Panic,
    /// Anything unexpected. The cause is logged, reported to Sentry and never sent to the client.
    #[error("internal server error")]
    Internal(#[from] anyhow::Error),
}

impl AppError {
    fn status(&self) -> StatusCode {
        match self {
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::MethodNotAllowed => StatusCode::METHOD_NOT_ALLOWED,
            Self::Conflict(_) => StatusCode::CONFLICT,
            Self::Validation(_) => StatusCode::UNPROCESSABLE_ENTITY,
            Self::Unauthenticated => StatusCode::UNAUTHORIZED,
            Self::Forbidden(_) => StatusCode::FORBIDDEN,
            Self::SignIn(_) => StatusCode::BAD_REQUEST,
            Self::Body(rejection) => rejection.status(),
            Self::Form(rejection) => rejection.status(),
            Self::Query(rejection) => rejection.status(),
            Self::Upload(rejection) => rejection.status(),
            Self::NotAnUpload(rejection) => rejection.status(),
            Self::Unavailable(_) | Self::QueryCanceled(_) | Self::Timeout | Self::BodyTimeout => {
                StatusCode::SERVICE_UNAVAILABLE
            }
            Self::Panic | Self::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

impl From<PathRejection> for AppError {
    fn from(rejection: PathRejection) -> Self {
        // A mistake in our code, such as extracting more parameters than the route has.
        if rejection.status().is_server_error() {
            return Self::Internal(
                anyhow::Error::new(rejection).context("failed to extract path parameters"),
            );
        }
        // Every parameter is a UUID, so nothing can be there.
        Self::NotFound
    }
}

impl From<diesel::result::Error> for AppError {
    fn from(e: diesel::result::Error) -> Self {
        // PostgreSQL uses the same SQLSTATE for statement timeouts and explicit cancellation.
        if let diesel::result::Error::DatabaseError(_, info) = &e
            && info.sqlstate() == Some(diesel::pg::sql_state::QUERY_CANCELED)
        {
            return Self::QueryCanceled(e);
        }
        Self::Internal(anyhow::Error::new(e).context("database query failed"))
    }
}

impl From<RunError> for AppError {
    fn from(e: RunError) -> Self {
        match e {
            RunError::TimedOut => Self::Unavailable(e),
            RunError::User(_) => {
                Self::Internal(anyhow::Error::new(e).context("failed to get a database connection"))
            }
        }
    }
}

impl AppError {
    /// Reports what went wrong, if it's the server's fault. Becoming a response does this too.
    pub(crate) fn log(&self) {
        match self {
            Self::QueryCanceled(error) => tracing::error!(%error, "database query canceled"),
            Self::Timeout => tracing::error!("request timed out"),
            // Not an error, or slow clients could use up the Sentry quota.
            Self::BodyTimeout => tracing::warn!("timed out reading the request body"),
            // The pool retries failed connections until it times out, so this is also how a
            // database outage appears.
            Self::Unavailable(error) => {
                let error: &(dyn Error + 'static) = error;
                tracing::error!(error, "database pool unavailable");
            }
            Self::Internal(cause) => {
                // Passed as an error, not text, so that Sentry gets each cause separately.
                let cause: &(dyn Error + 'static) = cause.as_ref();
                tracing::error!(error = cause, "internal error");
            }
            _ => {}
        }
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        self.log();
        let message = self.to_string();
        let mut response = (self.status(), Json(json!({ "error": message }))).into_response();
        response.extensions_mut().insert(ErrorMessage(message));
        response
    }
}

/// A response extension, for showing the error as a page instead. See `routes::pages`.
#[derive(Debug, Clone)]
pub(crate) struct ErrorMessage(pub String);

#[cfg(test)]
mod tests {
    use axum::{Router, body::Body, extract::Request, routing::get};
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    use super::*;
    use crate::extract::Path;

    #[tokio::test]
    async fn internal_errors_do_not_leak_their_cause() {
        let response = AppError::from(anyhow::anyhow!("db password is hunter2")).into_response();
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);

        let body = response.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(&body[..], br#"{"error":"internal server error"}"#);
    }

    #[tokio::test]
    async fn mistakes_in_path_extraction_are_internal_errors() {
        let app = Router::new().route("/{id}", get(async |_: Path<(i64, i64)>| ()));
        let request = Request::get("/1").body(Body::empty()).unwrap();
        let response = app.oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);

        let body = response.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(&body[..], br#"{"error":"internal server error"}"#);
    }
}

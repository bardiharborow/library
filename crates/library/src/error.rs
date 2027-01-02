use std::error::Error;

use axum::{
    extract::rejection::{
        BytesRejection, FormRejection, JsonRejection, PathRejection, QueryRejection,
    },
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use diesel_async::pooled_connection::bb8::RunError;
use serde::Serialize;
use serde_json::json;

/// What is wrong with one value that was sent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FieldError {
    /// A form field, a JSON pointer or a property path
    pub path: String,
    pub message: String,
}

impl FieldError {
    pub fn new(path: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            message: message.into(),
        }
    }
}

/// Error type for handlers. Becomes a page for browsers, and otherwise problem details,
/// <https://www.rfc-editor.org/rfc/rfc9457.html>.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    /// Also for things that exist but that this person may not know about
    #[error("not found")]
    NotFound,
    #[error("method not allowed")]
    MethodNotAllowed,
    /// The request can't be understood.
    #[error("{0}")]
    BadRequest(String),
    #[error("{0}")]
    Conflict(String),
    /// Someone else changed the same thing in the meantime.
    #[error("{0}")]
    Stale(String),
    #[error("send the revision that you are changing in If-Match")]
    PreconditionRequired,
    #[error("none of the accepted types is available")]
    NotAcceptable,
    #[error("{0}")]
    UnsupportedType(String),
    #[error("too many attempts, so try again later")]
    Throttled {
        /// In seconds
        retry_after: u64,
    },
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
    /// Like `Validation`, with what is wrong in each place.
    #[error("{message}")]
    Invalid {
        message: String,
        fields: Vec<FieldError>,
    },
    #[error("{}", .0.body_text())]
    Body(#[from] BytesRejection),
    #[error("{}", .0.body_text())]
    Form(#[from] FormRejection),
    #[error("{}", .0.body_text())]
    Json(#[from] JsonRejection),
    #[error("{}", .0.body_text())]
    Query(#[from] QueryRejection),
    #[error("service unavailable")]
    Unavailable(#[source] RunError),
    /// Another service that this needs doesn't work, or isn't set up.
    #[error("{0}")]
    Dependency(String),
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
    /// A single invalid value.
    pub fn field(path: impl Into<String>, message: impl Into<String>) -> Self {
        let message = message.into();
        Self::Invalid {
            fields: vec![FieldError::new(path, message.clone())],
            message,
        }
    }

    /// What is wrong in full, for a list with other results.
    pub fn explanation(&self) -> String {
        match self {
            Self::Invalid { message, fields } if !fields.is_empty() => {
                let fields: Vec<&str> = fields.iter().map(|field| field.message.as_str()).collect();
                format!("{message} {}", fields.join(" "))
            }
            other => other.to_string(),
        }
    }

    pub fn status(&self) -> StatusCode {
        match self {
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::MethodNotAllowed => StatusCode::METHOD_NOT_ALLOWED,
            Self::BadRequest(_) | Self::SignIn(_) => StatusCode::BAD_REQUEST,
            Self::Conflict(_) => StatusCode::CONFLICT,
            Self::Stale(_) => StatusCode::PRECONDITION_FAILED,
            Self::PreconditionRequired => StatusCode::PRECONDITION_REQUIRED,
            Self::NotAcceptable => StatusCode::NOT_ACCEPTABLE,
            Self::UnsupportedType(_) => StatusCode::UNSUPPORTED_MEDIA_TYPE,
            Self::Throttled { .. } => StatusCode::TOO_MANY_REQUESTS,
            Self::Validation(_) | Self::Invalid { .. } => StatusCode::UNPROCESSABLE_ENTITY,
            Self::Unauthenticated => StatusCode::UNAUTHORIZED,
            Self::Forbidden(_) => StatusCode::FORBIDDEN,
            Self::Body(rejection) => rejection.status(),
            Self::Form(rejection) => rejection.status(),
            Self::Json(rejection) => rejection.status(),
            Self::Query(rejection) => rejection.status(),
            Self::Unavailable(_)
            | Self::Dependency(_)
            | Self::QueryCanceled(_)
            | Self::Timeout
            | Self::BodyTimeout => StatusCode::SERVICE_UNAVAILABLE,
            Self::Panic | Self::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    /// For programs. These never change, unlike the messages.
    fn code(&self) -> &'static str {
        match self {
            Self::SignIn(_) => "sign_in_failed",
            Self::Stale(_) => "stale_revision",
            _ => match self.status() {
                StatusCode::BAD_REQUEST => "invalid_syntax",
                StatusCode::UNAUTHORIZED => "unauthenticated",
                StatusCode::FORBIDDEN => "forbidden",
                StatusCode::NOT_FOUND => "not_found",
                StatusCode::METHOD_NOT_ALLOWED => "method_not_allowed",
                StatusCode::NOT_ACCEPTABLE => "not_acceptable",
                StatusCode::CONFLICT => "conflict",
                StatusCode::PAYLOAD_TOO_LARGE => "too_large",
                StatusCode::UNSUPPORTED_MEDIA_TYPE => "unsupported_type",
                StatusCode::UNPROCESSABLE_ENTITY => "validation_failed",
                StatusCode::PRECONDITION_REQUIRED => "revision_required",
                StatusCode::TOO_MANY_REQUESTS => "throttled",
                StatusCode::SERVICE_UNAVAILABLE => "unavailable",
                _ => "internal_error",
            },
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
        // Parameters are text or UUIDs, so nothing can be there.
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
        let problem = Problem {
            status: self.status(),
            code: self.code(),
            message: self.to_string(),
            fields: match &self {
                Self::Invalid { fields, .. } => fields.clone(),
                _ => Vec::new(),
            },
        };
        let mut response = problem.respond("");
        if let Self::Throttled { retry_after } = self {
            response
                .headers_mut()
                .insert(header::RETRY_AFTER, HeaderValue::from(retry_after));
        }
        response.extensions_mut().insert(problem);
        response
    }
}

/// Also a response extension, for showing the error in another way. See `routes::pages`.
#[derive(Debug, Clone)]
pub(crate) struct Problem {
    pub status: StatusCode,
    pub code: &'static str,
    pub message: String,
    pub fields: Vec<FieldError>,
}

impl Problem {
    pub fn respond(&self, correlation_id: &str) -> Response {
        let mut body = json!({
            "type": format!("urn:library:problem:{}", self.code),
            "title": self.message,
            "status": self.status.as_u16(),
            "code": self.code,
        });
        if let Some(body) = body.as_object_mut() {
            if !correlation_id.is_empty() {
                body.insert("correlationId".to_owned(), correlation_id.into());
            }
            if !self.fields.is_empty() {
                body.insert("errors".to_owned(), json!(self.fields));
            }
        }
        let content_type = [(header::CONTENT_TYPE, "application/problem+json")];
        (self.status, content_type, body.to_string()).into_response()
    }
}

#[cfg(test)]
mod tests {
    use axum::{Router, body::Body, extract::Request, routing::get};
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    use super::*;
    use crate::extract::Path;

    const INTERNAL: &str = r#"{"code":"internal_error","status":500,"title":"internal server error","type":"urn:library:problem:internal_error"}"#;

    #[tokio::test]
    async fn internal_errors_do_not_leak_their_cause() {
        let response = AppError::from(anyhow::anyhow!("db password is hunter2")).into_response();
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);

        let body = response.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(&body[..], INTERNAL.as_bytes());
    }

    #[tokio::test]
    async fn mistakes_in_path_extraction_are_internal_errors() {
        let app = Router::new().route("/{id}", get(async |_: Path<(i64, i64)>| ()));
        let request = Request::get("/1").body(Body::empty()).unwrap();
        let response = app.oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);

        let body = response.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(&body[..], INTERNAL.as_bytes());
    }
}

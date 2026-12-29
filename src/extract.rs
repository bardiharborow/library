use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use axum::extract::{FromRequest, FromRequestParts, Request};
use serde::de::DeserializeOwned;

use crate::AppError;

/// Like [`axum::Form`], but rejects bad request bodies with an [`AppError`].
#[derive(Debug)]
pub struct Form<T>(pub T);

impl<T, S> FromRequest<S> for Form<T>
where
    T: DeserializeOwned,
    S: Send + Sync,
{
    type Rejection = AppError;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        let reading = ReadingBody::of(&request);
        reading.set(true);
        let result = axum::Form::from_request(request, state).await;
        reading.set(false);
        Ok(Self(result?.0))
    }
}

/// The first file in a `multipart/form-data` body, as UTF-8 text.
#[derive(Debug)]
pub struct Upload(pub String);

impl<S: Send + Sync> FromRequest<S> for Upload {
    type Rejection = AppError;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        let reading = ReadingBody::of(&request);
        let mut body = axum::extract::Multipart::from_request(request, state).await?;
        reading.set(true);
        let field = match body.next_field().await? {
            Some(field) => field.bytes().await?,
            None => return Err(AppError::Validation("Choose a file.".to_owned())),
        };
        reading.set(false);
        let text = String::from_utf8(field.into())
            .map_err(|_error| AppError::Validation("The file isn't UTF-8 text.".to_owned()))?;
        Ok(Self(text))
    }
}

/// A request extension that is set while [`Form`] or [`Upload`] waits for the client to send the body, so that
/// a timeout can be blamed on the client instead of the server.
#[derive(Debug, Clone, Default)]
pub(crate) struct ReadingBody(Arc<AtomicBool>);

impl ReadingBody {
    fn of(request: &Request) -> Self {
        request
            .extensions()
            .get::<Self>()
            .cloned()
            .unwrap_or_default()
    }

    fn set(&self, reading: bool) {
        self.0.store(reading, Ordering::Relaxed);
    }

    pub(crate) fn get(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// Like [`axum::extract::Path`], but rejects bad path parameters with an [`AppError`].
#[derive(Debug, FromRequestParts)]
#[from_request(via(axum::extract::Path), rejection(AppError))]
pub struct Path<T>(pub T);

/// Like [`axum::extract::Query`], but rejects bad query strings with an [`AppError`].
#[derive(Debug, FromRequestParts)]
#[from_request(via(axum::extract::Query), rejection(AppError))]
pub struct Query<T>(pub T);

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use axum::{
    body::Bytes,
    extract::{FromRequest, FromRequestParts, Request, rejection::JsonRejection},
};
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

/// Like [`axum::Json`], but rejects bad request bodies with an [`AppError`].
#[derive(Debug)]
pub struct Json<T>(pub T);

impl<T, S> FromRequest<S> for Json<T>
where
    T: DeserializeOwned,
    S: Send + Sync,
{
    type Rejection = AppError;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        let reading = ReadingBody::of(&request);
        reading.set(true);
        let result = axum::Json::from_request(request, state).await;
        reading.set(false);
        // The message starts with the path to what is wrong.
        if let Err(JsonRejection::JsonDataError(error)) = &result {
            let text = error.body_text();
            let detail = text
                .split_once("target type: ")
                .map_or(text.as_str(), |(_, detail)| detail);
            let (path, message) = detail
                .split_once(": ")
                .filter(|(path, _)| !path.contains(' '))
                .unwrap_or((".", detail));
            return Err(AppError::field(path.trim_matches('.'), message));
        }
        Ok(Self(result?.0))
    }
}

/// A form in the order that it was sent, with every value of fields that repeat.
#[derive(Debug, Default, Clone)]
pub struct Fields(pub Vec<(String, String)>);

impl Fields {
    pub fn get(&self, name: &str) -> &str {
        self.0
            .iter()
            .find(|(known, _)| known == name)
            .map_or("", |(_, value)| value)
    }

    pub fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> {
        self.0
            .iter()
            .filter(move |(known, _)| known == name)
            .map(|(_, value)| value.as_str())
    }

    pub fn has(&self, name: &str) -> bool {
        self.all(name).next().is_some()
    }
}

impl<S: Send + Sync> FromRequest<S> for Fields {
    type Rejection = AppError;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        Ok(Self(
            Form::<Vec<(String, String)>>::from_request(request, state)
                .await?
                .0,
        ))
    }
}

/// A whole request, once the client has sent all of its body.
#[derive(Debug)]
pub struct Complete(pub Request);

impl<S: Send + Sync> FromRequest<S> for Complete {
    type Rejection = AppError;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        let reading = ReadingBody::of(&request);
        let (parts, body) = request.into_parts();
        let request = Request::from_parts(parts.clone(), body);
        reading.set(true);
        let body = Bytes::from_request(request, state).await;
        reading.set(false);
        Ok(Self(Request::from_parts(parts, body?.into())))
    }
}

/// A request extension that is set while [`Form`], [`Json`] or [`Complete`] waits for the client to
/// send the body, so that a timeout can be blamed on the client instead of the server.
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

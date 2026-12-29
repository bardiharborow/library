//! Turns templates and errors into pages.

use askama::Template;
use axum::{
    extract::Request,
    http::{HeaderValue, StatusCode, header},
    middleware::Next,
    response::{Html, IntoResponse, Redirect, Response},
};

use crate::{AppError, auth::User, error::ErrorMessage, security};

/// Pages have no scripts at all, so the policy needs no nonces. Nothing can run even if text from
/// another catalogue were shown as HTML.
const POLICY: &str = "default-src 'none'; style-src 'self'; form-action 'self'; img-src 'self'; \
                      base-uri 'none'; frame-ancestors 'none'";

pub fn render(template: &impl Template) -> Result<Response, AppError> {
    render_with_policy(template, POLICY)
}

/// Renders a page whose forms can also be sent to another origin.
pub fn render_with_form_to(template: &impl Template, origin: &str) -> Result<Response, AppError> {
    let allowed = format!("form-action 'self' {origin}");
    render_with_policy(template, &POLICY.replace("form-action 'self'", &allowed))
}

fn render_with_policy(template: &impl Template, policy: &str) -> Result<Response, AppError> {
    let html = template
        .render()
        .map_err(|e| anyhow::Error::new(e).context("failed to render a page"))?;
    let policy = security::content_security_policy(policy)?;
    Ok(([(header::CONTENT_SECURITY_POLICY, policy)], Html(html)).into_response())
}

#[derive(Template)]
#[template(path = "message.html")]
struct Message<'a> {
    user: Option<User>,
    title: &'a str,
    text: &'a str,
}

pub fn message(title: &str, text: &str) -> Result<Response, AppError> {
    render(&Message {
        user: None,
        title,
        text,
    })
}

/// Shows errors as pages to browsers, and sends people who aren't signed in to do so.
pub async fn show_errors(request: Request, next: Next) -> Response {
    let wants_html = request
        .headers()
        .get(header::ACCEPT)
        .and_then(|accept| accept.to_str().ok())
        .is_some_and(|accept| accept.contains("text/html"));
    let page = if request.method().is_safe() {
        request.uri().path_and_query().map(ToString::to_string)
    } else {
        None
    };
    let response = next.run(request).await;
    let Some(ErrorMessage(text)) = response.extensions().get().cloned() else {
        return response;
    };
    if !wants_html {
        return response;
    }
    let status = response.status();
    if status == StatusCode::UNAUTHORIZED {
        let next = page.unwrap_or_else(|| "/".to_owned());
        let next: String = url::form_urlencoded::byte_serialize(next.as_bytes()).collect();
        return Redirect::to(&format!("/auth/login?next={next}")).into_response();
    }
    let title = match status {
        StatusCode::NOT_FOUND => "Page not found",
        StatusCode::FORBIDDEN => "Not allowed",
        _ if status.is_server_error() => "Something went wrong",
        _ => "That didn’t work",
    };
    let mut text = text;
    if let Some(first) = text.get(..1).map(str::to_uppercase) {
        text.replace_range(..1, &first);
    }
    if !text.ends_with(['.', '!', '?']) {
        text.push('.');
    }
    match message(title, &text) {
        Ok(mut page) => {
            *page.status_mut() = status;
            // Keeps headers such as the request ID.
            for (name, value) in response.headers() {
                if name != header::CONTENT_TYPE && name != header::CONTENT_LENGTH {
                    page.headers_mut().insert(name.clone(), value.clone());
                }
            }
            page
        }
        Err(_) => response,
    }
}

pub async fn style() -> Response {
    asset(
        "text/css; charset=utf-8",
        include_str!("../../templates/style.css"),
    )
}

/// Without an icon, browsers ask for `/favicon.ico`.
pub async fn icon() -> Response {
    asset("image/svg+xml", include_str!("../../templates/icon.svg"))
}

fn asset(content_type: &'static str, content: &'static str) -> Response {
    let headers = [
        (header::CONTENT_TYPE, HeaderValue::from_static(content_type)),
        (
            header::CACHE_CONTROL,
            HeaderValue::from_static("public, max-age=3600"),
        ),
    ];
    (headers, content).into_response()
}

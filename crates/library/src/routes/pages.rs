//! Turns templates and errors into pages.

use std::convert::Infallible;

use askama::Template;
use axum::{
    extract::{FromRequestParts, Request, State},
    http::{HeaderValue, StatusCode, header, request::Parts},
    middleware::Next,
    response::{Html, IntoResponse, Redirect, Response},
};
use base64::{Engine, prelude::BASE64_STANDARD};
use tower_http::request_id::RequestId;
use uuid::Uuid;

use crate::{
    AppError, AppState,
    auth::User,
    error::{FieldError, Problem},
    guard::NothingDone,
    security,
};

/// What every page needs, whatever it shows.
#[derive(Debug, Clone)]
pub struct Shell {
    pub user: Option<User>,
    pub library: String,
    /// What the addresses of the library's own things start with
    pub origin: String,
    /// Allows the page's script
    pub nonce: String,
    /// The bucket, which covers come from
    bucket: String,
    /// Whether the page has a form that sends a file to the bucket
    uploads: bool,
    /// Stops the same form from having an effect twice
    pub key: Uuid,
}

impl FromRequestParts<AppState> for Shell {
    type Rejection = Infallible;

    fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> impl Future<Output = Result<Self, Self::Rejection>> + Send {
        std::future::ready(Ok(Self::new(state, parts.extensions.get().cloned())))
    }
}

impl Shell {
    pub fn new(state: &AppState, user: Option<User>) -> Self {
        Self {
            user,
            library: state.config.library_name.clone(),
            origin: state.origin(),
            nonce: BASE64_STANDARD.encode(rand::random::<[u8; 16]>()),
            bucket: state.s3.as_ref().map_or_default(crate::s3::S3::origin),
            uploads: false,
            key: Uuid::new_v4(),
        }
    }

    /// For pages with a form that sends a file to the bucket.
    #[must_use]
    pub fn with_uploads(mut self) -> Self {
        self.uploads = true;
        self
    }

    pub fn csrf(&self) -> &str {
        self.user.as_ref().map_or("", |user| user.csrf.as_str())
    }

    pub fn librarian(&self) -> bool {
        self.user.as_ref().is_some_and(|user| user.librarian)
    }

    fn policy(&self) -> String {
        let Self { nonce, bucket, .. } = self;
        let upload = if self.uploads { bucket.as_str() } else { "" };
        format!(
            "default-src 'none'; script-src 'nonce-{nonce}'; style-src 'self'; font-src 'self'; \
             connect-src 'self'; img-src 'self' {bucket}; form-action 'self' {upload}; base-uri 'none'; \
             frame-ancestors 'none'; require-trusted-types-for 'script'"
        )
        .replace(" ;", ";")
    }
}

/// A template with a page's frame.
pub trait Page: Template {
    fn shell(&self) -> &Shell;
}

/// Implements [`Page`] for templates with a field `shell`.
macro_rules! pages {
    ($($template:ty),* $(,)?) => {$(
        impl $crate::routes::pages::Page for $template {
            fn shell(&self) -> &$crate::routes::pages::Shell { &self.shell }
        }
    )*};
}
pub(crate) use pages;

pub fn render(page: &impl Page) -> Result<Response, AppError> {
    let html = page
        .render()
        .map_err(|e| anyhow::Error::new(e).context("failed to render a page"))?;
    let policy = security::content_security_policy(&page.shell().policy())?;
    Ok(([(header::CONTENT_SECURITY_POLICY, policy)], Html(html)).into_response())
}

/// Shows a form again with what is wrong, using the same status as the API.
pub fn render_with(status: StatusCode, page: &impl Page) -> Result<Response, AppError> {
    let mut response = render(page)?;
    *response.status_mut() = status;
    Ok(response)
}

/// Shows a form again that nothing was done with yet.
pub fn render_draft(page: &impl Page) -> Result<Response, AppError> {
    let mut response = render(page)?;
    response.extensions_mut().insert(NothingDone);
    Ok(response)
}

/// What is wrong with a form. Everything else isn't for the form to explain.
pub fn form_errors(error: AppError) -> Result<(StatusCode, Vec<FieldError>), AppError> {
    let status = error.status();
    match error {
        AppError::Invalid { fields, .. } if !fields.is_empty() => Ok((status, fields)),
        AppError::Invalid { message, .. }
        | AppError::Validation(message)
        | AppError::Conflict(message)
        | AppError::Stale(message)
        | AppError::BadRequest(message) => Ok((status, vec![FieldError::new("", message)])),
        error => Err(error),
    }
}

/// The message for one field of a form.
pub fn message_for<'a>(errors: &'a [FieldError], field: &str) -> &'a str {
    errors
        .iter()
        .find(|error| error.path == field)
        .map_or("", |error| error.message.as_str())
}

/// How to draw a cover for a book that has none, in `art.html`. A work always gets the same one.
pub struct MadeCover {
    /// Which colors to use, of the eight in `style.css`
    pub paint: u8,
    /// Which drawing to show, of eight
    pub drawing: u8,
    /// A class for the size of the title, so that it stays clear of the drawing
    pub size: &'static str,
}

impl MadeCover {
    pub fn new(work: &str, title: &str) -> Self {
        // These characters are random in the IDs that the library makes.
        let mut last = work.bytes().rev();
        let (paint, drawing) = (last.next().unwrap_or(0), last.next().unwrap_or(0));
        let longest = title.split_whitespace().map(|word| word.chars().count());
        let size = match (longest.max().unwrap_or(0), title.chars().count()) {
            (..=8, ..=22) => "large",
            (..=12, ..=40) => "medium",
            _ => "small",
        };
        Self {
            paint: paint % 8,
            drawing: drawing % 8,
            size,
        }
    }
}

#[derive(Template)]
#[template(path = "message.html")]
struct Message<'a> {
    shell: Shell,
    title: &'a str,
    text: &'a str,
    /// Where to sign in, if that's the problem
    sign_in: String,
    errors: &'a [FieldError],
    request: &'a str,
}
impl Page for Message<'_> {
    fn shell(&self) -> &Shell {
        &self.shell
    }
}

/// Paths whose clients aren't people looking at a page, even if a browser asks.
fn is_page(path: &str) -> bool {
    !["/api/", "/opds", "/covers/", "/mcp"]
        .iter()
        .any(|prefix| path.starts_with(prefix))
}

/// Shows errors as pages to browsers, and sends people who aren't signed in to do so.
pub async fn show_errors(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let accept = request
        .headers()
        .get(header::ACCEPT)
        .and_then(|accept| accept.to_str().ok());
    let wants_html =
        accept.is_some_and(|accept| accept.contains("text/html")) && is_page(request.uri().path());
    let page = request
        .uri()
        .path_and_query()
        .filter(|_| request.method().is_safe());
    let page = page.map(ToString::to_string);
    let mut response = next.run(request).await;
    let Some(problem) = response.extensions_mut().remove::<Problem>() else {
        return response;
    };
    let id = response.extensions().get::<RequestId>();
    let id = id
        .and_then(|id| id.header_value().to_str().ok())
        .unwrap_or("")
        .to_owned();
    let status = response.status();
    if wants_html
        && status == StatusCode::UNAUTHORIZED
        && let Some(page) = &page
    {
        let next: String = url::form_urlencoded::byte_serialize(page.as_bytes()).collect();
        return Redirect::to(&format!("/sign-in?next={next}")).into_response();
    }
    let shown = if wants_html {
        error_page(&state, &problem, &id)
    } else {
        Ok(problem.respond(&id))
    };
    let Ok(mut shown) = shown else {
        return response;
    };
    // Keeps headers such as the request ID.
    for (name, value) in response.headers() {
        if !shown.headers().contains_key(name) && name != header::CONTENT_LENGTH {
            shown.headers_mut().append(name.clone(), value.clone());
        }
    }
    *shown.extensions_mut() = std::mem::take(response.extensions_mut());
    shown
}

fn error_page(state: &AppState, problem: &Problem, request: &str) -> Result<Response, AppError> {
    let title = match problem.status {
        StatusCode::UNAUTHORIZED => "You’re signed out",
        StatusCode::NOT_FOUND => "Page not found",
        StatusCode::FORBIDDEN => "Not allowed",
        _ if problem.status.is_server_error() => "Something went wrong",
        _ => "That didn’t work",
    };
    let signed_out = problem.status == StatusCode::UNAUTHORIZED;
    let mut text = if signed_out {
        "Nothing was changed. Sign in, then go back to the form and send it again.".to_owned()
    } else {
        problem.message.clone()
    };
    if let Some(first) = text.get(..1).map(str::to_uppercase) {
        text.replace_range(..1, &first);
    }
    if !text.ends_with(['.', '!', '?']) {
        text.push('.');
    }
    let fields = if problem.fields.len() > 1 {
        problem.fields.as_slice()
    } else {
        &[]
    };
    let page = Message {
        shell: Shell::new(state, None),
        title,
        text: &text,
        sign_in: if signed_out {
            "/sign-in".to_owned()
        } else {
            String::new()
        },
        errors: fields,
        request: if problem.status.is_server_error() {
            request
        } else {
            ""
        },
    };
    render_with(problem.status, &page)
}

pub async fn style() -> Response {
    asset(
        "text/css; charset=utf-8",
        include_str!("../../templates/style.css"),
    )
}

pub async fn script() -> Response {
    asset(
        "text/javascript; charset=utf-8",
        include_str!("../../templates/script.js"),
    )
}

/// Without an icon, browsers ask for `/favicon.ico`.
pub async fn icon() -> Response {
    asset("image/svg+xml", include_str!("../../templates/icon.svg"))
}

pub async fn heading_font() -> Response {
    asset(
        "font/woff2",
        include_bytes!("../../templates/fonts/bricolage-grotesque.woff2").as_slice(),
    )
}

pub async fn text_font() -> Response {
    asset(
        "font/woff2",
        include_bytes!("../../templates/fonts/figtree.woff2").as_slice(),
    )
}

/// Part of the addresses of these files, so that a new version is never mixed with old ones.
pub fn assets_version() -> &'static str {
    static VERSION: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
        use sha2::{Digest, Sha256};
        let mut digest = Sha256::new();
        digest.update(include_str!("../../templates/style.css"));
        digest.update(include_str!("../../templates/script.js"));
        crate::s3::hex(&digest.finalize())
            .chars()
            .take(12)
            .collect()
    });
    &VERSION
}

fn asset(content_type: &'static str, content: impl IntoResponse) -> Response {
    let headers = [
        (header::CONTENT_TYPE, HeaderValue::from_static(content_type)),
        (
            header::CACHE_CONTROL,
            HeaderValue::from_static("public, max-age=86400"),
        ),
    ];
    (headers, content).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn made_covers_depend_on_the_work_and_fit_its_title() {
        let cover = MadeCover::new("w0000000000n", "Emma");
        assert_eq!((cover.paint, cover.drawing), (b'n' % 8, b'0' % 8));
        for (title, size) in [
            ("", "large"),
            ("Jane Eyre", "large"),
            ("Persuasion", "medium"),
            ("One Hundred Years of Solitude", "medium"),
            ("Incomprehensibilities", "small"),
            (
                "The Life and Strange Surprizing Adventures of Robinson Crusoe",
                "small",
            ),
        ] {
            assert_eq!(MadeCover::new("w1", title).size, size, "{title}");
        }
    }
}

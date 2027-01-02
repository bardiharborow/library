mod add;
mod admin;
mod api;
mod collections;
mod devices;
mod files;
mod graph;
mod health;
mod home;
mod imports;
mod inventory;
mod mcp;
mod opds;
pub mod pages;
mod search;
mod security_txt;
mod session;
mod work;

use std::{any::Any, time::Duration};

use axum::{
    Router,
    extract::{DefaultBodyLimit, Request},
    http::{StatusCode, Uri, header},
    middleware::{Next, from_fn, from_fn_with_state},
    response::{IntoResponse, Response},
    routing::get,
};
use tokio::time::{Instant, timeout_at};
use tower::ServiceBuilder;
use tower_http::{
    ServiceBuilderExt,
    catch_panic::{CatchPanicLayer, DefaultResponseForPanic, ResponseForPanic},
    request_id::MakeRequestUuid,
    trace::TraceLayer,
};

use crate::{
    AppError, AppState,
    auth::{self, User},
    backup,
    db::Conn,
    extract::ReadingBody,
    guard, reporting, security, telemetry,
};

/// Builds the whole application. Tests call this directly, without a socket.
pub fn router(state: AppState) -> Router {
    let timeout = state.config.request_timeout;
    // Layers run top to bottom on requests, and bottom to top on responses.
    let middleware = ServiceBuilder::new()
        .map_response(security::add_headers(state.config.hsts_subdomains))
        .layer(from_fn_with_state(state.clone(), pages::show_errors))
        // Only server-generated identifiers are used for correlation.
        .map_request(|mut request: Request| {
            request.headers_mut().remove("x-request-id");
            request
        })
        .set_x_request_id(MakeRequestUuid)
        .map_request(hide_query)
        .layer(reporting::request_layer())
        .layer(TraceLayer::new_for_http().make_span_with(telemetry::request_span))
        .map_request(restore_query)
        .propagate_x_request_id()
        .layer(from_fn(move |request, next| {
            with_timeout(request, next, timeout)
        }))
        .layer(CatchPanicLayer::custom(panic_response));

    // Whole groups are protected at once, so that a new route can't be left open by mistake.
    let members = Router::new()
        .merge(home::router())
        .merge(search::router())
        .merge(work::router())
        .merge(api::members());
    let librarians = Router::new()
        .merge(add::router())
        .merge(graph::router())
        .merge(inventory::router());
    let librarians = librarians
        .merge(imports::router())
        .merge(files::router())
        .merge(collections::router())
        .merge(admin::router())
        .merge(api::librarians());
    let librarians = librarians
        .route_layer(from_fn_with_state(state.clone(), guard::guard))
        .route_layer(from_fn_with_state(state.clone(), auth::require_librarian));
    let members = members
        .route_layer(from_fn_with_state(state.clone(), while_open))
        .merge(devices::router())
        .merge(api::devices())
        .merge(session::members())
        .route_layer(from_fn_with_state(state.clone(), guard::guard))
        .route_layer(from_fn_with_state(state.clone(), auth::require_member));

    // Needs an access token instead of a session.
    let assistants = mcp::router(&state)
        .route_layer(from_fn_with_state(state.clone(), while_open))
        .route_layer(from_fn_with_state(state.clone(), auth::require_token))
        .layer(from_fn(mcp::explain_sign_in));

    Router::new()
        .merge(health::router())
        .merge(security_txt::router())
        .merge(session::router())
        .route("/style.css", get(pages::style))
        .route("/script.js", get(pages::script))
        .route("/icon.svg", get(pages::icon))
        .route("/fonts/bricolage-grotesque.woff2", get(pages::heading_font))
        .route("/fonts/figtree.woff2", get(pages::text_font))
        .merge(members)
        .merge(librarians)
        .merge(opds::router(&state))
        .merge(assistants)
        .fallback(async || AppError::NotFound)
        .method_not_allowed_fallback(async || AppError::MethodNotAllowed)
        .layer(DefaultBodyLimit::max(guard::MAX_BODY))
        .layer(middleware)
        .with_state(state)
}

/// After a backup was restored, only librarians get in until one of them opens the library. Before
/// that, withdrawals made since the backup have to be repeated.
async fn while_open(conn: Conn, user: User, request: Request, next: Next) -> Response {
    let Conn(mut conn) = conn;
    if !user.librarian {
        match backup::closed(&mut conn).await {
            Ok(None) => {}
            Ok(Some(_)) => {
                let message = "The library was restored from a backup, and opens when a librarian has checked it.";
                return AppError::Dependency(message.to_owned()).into_response();
            }
            Err(error) => return error.into_response(),
        }
    }
    drop(conn);
    next.run(request).await
}

/// Sends someone to a file in the bucket. The link works for anyone, so nobody may keep it.
fn signed(url: &url::Url) -> Response {
    (
        StatusCode::FOUND,
        [
            (header::LOCATION, url.as_str()),
            (header::CACHE_CONTROL, "private, no-store"),
        ],
    )
        .into_response()
}

/// Covers don't change, so browsers may keep them for a while.
fn signed_cover(url: &url::Url, seconds: u32, vary: &'static str) -> Response {
    let cache = format!("private, max-age={seconds}");
    (
        StatusCode::FOUND,
        [
            (header::LOCATION, url.as_str()),
            (header::CACHE_CONTROL, &cache),
            (header::VARY, vary),
        ],
    )
        .into_response()
}

/// The address that a request was really sent to.
#[derive(Clone)]
struct FullUri(Uri);

/// Queries say what someone looks for, so neither logs nor error reports may have them.
fn hide_query(mut request: Request) -> Request {
    let uri = request.uri().clone();
    if uri.query().is_some() {
        let mut parts = uri.clone().into_parts();
        parts.path_and_query = uri.path().parse().ok();
        if let Ok(path) = Uri::from_parts(parts) {
            *request.uri_mut() = path;
        }
        request.extensions_mut().insert(FullUri(uri));
    }
    // It names the page before, which can be a search. Nothing here reads it.
    request.headers_mut().remove(header::REFERER);
    request
}

fn restore_query(mut request: Request) -> Request {
    if let Some(FullUri(uri)) = request.extensions_mut().remove() {
        *request.uri_mut() = uri;
    }
    request
}

pub(crate) async fn with_timeout(mut request: Request, next: Next, timeout: Duration) -> Response {
    let deadline = Instant::now() + timeout;
    request
        .extensions_mut()
        .insert(crate::db::Deadline(deadline));
    let reading_body = ReadingBody::default();
    request.extensions_mut().insert(reading_body.clone());
    match timeout_at(deadline, next.run(request)).await {
        Ok(response) => response,
        Err(_) if reading_body.get() => AppError::BodyTimeout.into_response(),
        Err(_) => AppError::Timeout.into_response(),
    }
}

pub(crate) fn panic_response(cause: Box<dyn Any + Send>) -> Response {
    // Only for its log line, which has the request's details, unlike the panic hook's output.
    // `reporting::log_layer` ignores it, because Sentry's panic hook already captured the cause.
    let _ = DefaultResponseForPanic::default().response_for_panic(cause);
    AppError::Panic.into_response()
}

#[cfg(test)]
mod tests {
    use axum::body::Body;

    use super::*;

    #[test]
    fn error_reports_never_see_searches() {
        let request = Request::get("http://library.test/search?q=secret")
            .header(header::REFERER, "http://library.test/search?q=earlier")
            .body(Body::empty())
            .unwrap();
        let hidden = hide_query(request);
        assert_eq!(hidden.uri(), "http://library.test/search");
        assert!(!hidden.headers().contains_key(header::REFERER));
        let restored = restore_query(hidden);
        assert_eq!(restored.uri(), "http://library.test/search?q=secret");
    }
}

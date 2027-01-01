mod account;
mod agents;
mod browse;
mod covers;
mod desk;
mod edit;
mod files;
mod health;
mod ids;
mod lookup;
mod mcp;
mod opds;
pub(crate) mod pages;
mod security_txt;
mod session;

use std::{any::Any, time::Duration};

use axum::{
    Router,
    extract::Request,
    middleware::{Next, from_fn, from_fn_with_state},
    response::{IntoResponse, Response},
};
use tokio::time::{Instant, timeout_at};
use tower::ServiceBuilder;
use tower_http::{
    ServiceBuilderExt,
    catch_panic::{CatchPanicLayer, DefaultResponseForPanic, ResponseForPanic},
    request_id::MakeRequestUuid,
    trace::TraceLayer,
};

use crate::{AppError, AppState, auth, extract::ReadingBody, reporting, security, telemetry};

/// Builds the whole application. Tests call this directly, without a socket.
pub fn router(state: AppState) -> Router {
    let timeout = state.config.request_timeout;
    // Layers run top to bottom on requests, and bottom to top on responses.
    let middleware = ServiceBuilder::new()
        .map_response(security::add_headers())
        .layer(from_fn(pages::show_errors))
        // Only server-generated identifiers are used for correlation.
        .map_request(|mut request: Request| {
            request.headers_mut().remove("x-request-id");
            request
        })
        .set_x_request_id(MakeRequestUuid)
        .layer(reporting::request_layer())
        .layer(TraceLayer::new_for_http().make_span_with(telemetry::request_span))
        .propagate_x_request_id()
        .layer(from_fn(move |request, next| {
            with_timeout(request, next, timeout)
        }))
        .layer(CatchPanicLayer::custom(panic_response));

    // Whole groups are protected at once, so that a new route can't be left open by mistake.
    let members = Router::new()
        .merge(account::router())
        .merge(browse::router())
        .merge(covers::members())
        .merge(files::members())
        .route_layer(from_fn_with_state(state.clone(), auth::require_member));
    let librarians = Router::new()
        .merge(agents::router())
        .merge(covers::librarians())
        .merge(desk::router())
        .merge(edit::router())
        .merge(files::librarians())
        .merge(lookup::router())
        .route_layer(from_fn_with_state(state.clone(), auth::require_librarian));
    let apps = opds::router()
        .route_layer(from_fn_with_state(
            state.clone(),
            auth::require_app_password,
        ))
        .layer(from_fn_with_state(state.clone(), opds::explain_sign_in));
    let assistants = mcp::router(&state)
        .route_layer(from_fn_with_state(
            state.clone(),
            auth::require_app_password,
        ))
        .layer(from_fn(mcp::explain_sign_in));

    Router::new()
        .merge(health::router())
        .merge(security_txt::router())
        .merge(session::router())
        .route("/style.css", axum::routing::get(pages::style))
        .route("/icon.svg", axum::routing::get(pages::icon))
        .route(
            "/fonts/bricolage-grotesque.woff2",
            axum::routing::get(pages::heading_font),
        )
        .route("/fonts/figtree.woff2", axum::routing::get(pages::text_font))
        .merge(members)
        .merge(librarians)
        .merge(apps)
        .layer(from_fn_with_state(state.clone(), auth::check_origin))
        // Not browsers, so they send no origin. It checks that itself.
        .merge(assistants)
        .fallback(async || AppError::NotFound)
        .method_not_allowed_fallback(async || AppError::MethodNotAllowed)
        .layer(middleware)
        .with_state(state)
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

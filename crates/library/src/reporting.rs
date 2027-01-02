//! Error and performance reporting to Sentry. Does nothing unless a DSN is configured.

use std::env;

use axum::extract::Request;
use sentry::{
    ClientInitGuard, ClientOptions,
    integrations::{
        tower::{NewSentryLayer, SentryHttpLayer},
        tracing::{BreadcrumbLayer, ErrorLayer, SpanLayer},
    },
};
use tracing::{Level, Subscriber};
use tracing_subscriber::{Layer, filter::filter_fn, registry::LookupSpan};

use crate::{config::SentryConfig, telemetry::REQUEST_SPAN};

/// Call this before starting the Tokio runtime, so that its threads inherit the client.
/// Dropping the guard sends any reports still queued.
pub fn init(config: &SentryConfig) -> ClientInitGuard {
    sentry::init(client_options(config))
}

fn client_options(config: &SentryConfig) -> ClientOptions {
    // Without this, Sentry also highlights frames from axum, tokio and other dependencies.
    // These are the crate names of the library and binary, from `Cargo.toml`.
    let mut options = ClientOptions::new().in_app_include(["app::", "server::"]);
    // Setting a rate of 0 wouldn't always turn timings off, because trusted callers could
    // still ask for them with a `sentry-trace` header.
    let rate = config.traces_sample_rate;
    let trust_caller = config.trust_incoming_traces;
    if rate > 0.0 {
        options = options.traces_sampler(move |context| match context.name() {
            // Frequent and uninteresting.
            "GET /healthz" | "GET /readyz" => 0.0,
            // If a trusted caller already decided whether to sample this trace, follow that.
            // Anyone else could use it to exhaust the Sentry quota.
            _ if trust_caller => context.sampled().map_or(rate, f32::from),
            _ => rate,
        });
    }
    options.dsn.clone_from(&config.dsn);
    // The SDK reads SENTRY_ENVIRONMENT and SENTRY_RELEASE itself, but a release set here would
    // override the latter.
    if env::var_os("SENTRY_RELEASE").is_none() {
        options = options.maybe_release(sentry::release_name!());
    }
    options
}

/// Gives each request its own Sentry scope, and times it as a transaction named after its
/// route. The first layer must be the outer one, or requests would share a scope.
///
/// This sends URLs, whose queries `routes::hide_query` removes first, and all headers except well-known sensitive
/// ones such as `Authorization` and `Cookie`.
pub fn request_layer() -> (NewSentryLayer<Request>, SentryHttpLayer) {
    (
        NewSentryLayer::new_from_top(),
        SentryHttpLayer::new().enable_transaction(),
    )
}

/// Reports `ERROR` events to Sentry, with earlier `INFO` and `WARN` events as context. Spans
/// at `INFO` and above, such as from `#[tracing::instrument]`, appear in request timings.
pub fn log_layer<S>() -> impl Layer<S>
where
    S: Subscriber + for<'a> LookupSpan<'a>,
{
    let breadcrumbs = BreadcrumbLayer::new().with_filter(filter_fn(|metadata| {
        matches!(*metadata.level(), Level::INFO | Level::WARN)
    }));
    // tower-http logs every 5xx and caught panic as an error. The causes are already
    // reported, by `AppError` and Sentry's panic hook.
    let errors = ErrorLayer::new().with_filter(filter_fn(|metadata| {
        *metadata.level() == Level::ERROR && !metadata.target().starts_with("tower_http")
    }));
    // `request_layer` already times the request as a whole.
    let spans = SpanLayer::new().with_filter(filter_fn(|metadata| {
        *metadata.level() <= Level::INFO && metadata.name() != REQUEST_SPAN
    }));
    breadcrumbs.and_then(errors).and_then(spans)
}

#[cfg(test)]
mod tests {
    use anyhow::anyhow;
    use axum::{Router, body::Body, routing::get};
    use http_body_util::BodyExt;
    use sentry::{
        Envelope,
        integrations::{backtrace::ProcessStacktraceIntegration, panic::PanicIntegration},
        protocol::EnvelopeItem,
        test::with_captured_envelopes_options,
    };
    use tower::{ServiceBuilder, ServiceExt};
    use tower_http::catch_panic::CatchPanicLayer;
    use tracing::{Instrument, info_span};
    use tracing_subscriber::layer::SubscriberExt;

    use super::*;
    use crate::AppError;

    #[tracing::instrument]
    async fn load_thing() {
        load_detail().await;
    }

    #[tracing::instrument(level = "debug")]
    async fn load_detail() {}

    async fn no_database() -> AppError {
        AppError::from(diesel_async::pooled_connection::bb8::RunError::TimedOut)
    }

    async fn query_canceled() -> AppError {
        AppError::QueryCanceled(diesel::result::Error::NotFound)
    }

    /// Sends one request, and returns what would have been sent to Sentry.
    fn reports_for(uri: &str) -> Vec<Envelope> {
        reports_with(uri, 1.0, false)
    }

    fn reports_with(uri: &str, sample_rate: f32, trust_caller: bool) -> Vec<Envelope> {
        let app = Router::new()
            .route("/ok/{id}", get(async || "ok"))
            .route(
                "/instrumented",
                get(async || load_thing().instrument(info_span!(REQUEST_SPAN)).await),
            )
            .route(
                "/timeout",
                get(std::future::pending::<()>).layer(axum::middleware::from_fn(
                    |request, next| {
                        crate::routes::with_timeout(
                            request,
                            next,
                            std::time::Duration::from_millis(1),
                        )
                    },
                )),
            )
            .route(
                "/slow-body",
                get(async |_: crate::extract::Form<()>| ()).layer(axum::middleware::from_fn(
                    |mut request: Request, next| {
                        // Like a client that stops sending partway.
                        let stalled = Body::from("nu").with_trailers(std::future::pending());
                        *request.body_mut() = Body::new(stalled);
                        *request.method_mut() = axum::http::Method::POST;
                        request.headers_mut().insert(
                            "content-type",
                            "application/x-www-form-urlencoded".parse().unwrap(),
                        );
                        crate::routes::with_timeout(
                            request,
                            next,
                            std::time::Duration::from_millis(1),
                        )
                    },
                )),
            )
            .route("/no-database", get(no_database))
            .route("/query-canceled", get(query_canceled))
            .route("/slow", get(std::future::pending::<()>))
            .route("/healthz", get(async || "ok"))
            .route(
                "/error",
                get(async || AppError::from(anyhow!("root cause").context("it broke"))),
            )
            .route("/panic", get(async || -> () { panic!("oh no") }))
            .layer(CatchPanicLayer::custom(crate::routes::panic_response))
            .layer(ServiceBuilder::new().layer(request_layer()));
        let request = Request::get(uri)
            .header("host", "localhost")
            .header("authorization", "Bearer hunter2")
            .header("cookie", "session=hunter2")
            .header("x-request-id", "request-1")
            // A caller asking for this request to be sampled.
            .header(
                "sentry-trace",
                "09e04486820349518ac7b5d2adbf6ba5-9cf635fa5b870b3a-1",
            )
            .body(Body::empty())
            .unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        let subscriber = tracing_subscriber::registry().with(log_layer());

        let config = SentryConfig {
            dsn: None,
            traces_sample_rate: sample_rate,
            trust_incoming_traces: trust_caller,
        };
        let options = client_options(&config)
            .add_integration(PanicIntegration::new())
            .add_integration(ProcessStacktraceIntegration);
        with_captured_envelopes_options(
            || {
                tracing::subscriber::with_default(subscriber, || {
                    runtime.block_on(async {
                        if uri == "/panic" {
                            let response = app.oneshot(request).await.unwrap();
                            assert_eq!(response.status(), 500);
                            let bytes = response.into_body().collect().await.unwrap().to_bytes();
                            let problem: serde_json::Value =
                                serde_json::from_slice(&bytes).unwrap();
                            assert_eq!(problem["title"], "internal server error");
                            return;
                        }
                        if ["/timeout", "/slow-body"].contains(&uri) {
                            let response = app.oneshot(request).await.unwrap();
                            assert_eq!(response.status(), 503);
                            return;
                        }
                        // `/slow` never finishes, so it's dropped like a disconnected client.
                        tokio::select! {
                            biased;
                            response = app.oneshot(request) => drop(response),
                            () = std::future::ready(()) => {}
                        }
                    });
                });
            },
            options,
        )
    }

    fn to_text(report: &Envelope) -> String {
        let mut bytes = Vec::new();
        report.to_writer(&mut bytes).unwrap();
        String::from_utf8(bytes).unwrap()
    }

    fn exceptions(reports: &[Envelope]) -> Vec<Vec<String>> {
        reports
            .iter()
            .filter_map(Envelope::event)
            .map(|event| {
                let exceptions = event.exception.iter();
                exceptions.filter_map(|e| e.value.clone()).collect()
            })
            .collect()
    }

    fn transactions(reports: &[Envelope]) -> Vec<String> {
        reports
            .iter()
            .flat_map(Envelope::items)
            .filter_map(|item| match item {
                EnvelopeItem::Transaction(t) => t.name.clone(),
                _ => None,
            })
            .collect()
    }

    fn span_names(reports: &[Envelope]) -> Vec<String> {
        reports
            .iter()
            .flat_map(Envelope::items)
            .filter_map(|item| match item {
                EnvelopeItem::Transaction(t) => Some(&t.spans),
                _ => None,
            })
            .flatten()
            .filter_map(|span| span.description.clone())
            .collect()
    }

    #[test]
    fn internal_errors_are_reported_once_with_their_causes() {
        let reports = reports_for("/error");
        assert_eq!(exceptions(&reports), [["root cause", "it broke"]]);

        let event = reports.iter().find_map(Envelope::event).unwrap();
        let url = event.request.as_ref().unwrap().url.as_ref().unwrap();
        assert_eq!(url.as_str(), "http://localhost/error");
    }

    #[test]
    fn panics_are_reported_once() {
        assert_eq!(exceptions(&reports_for("/panic")), [["oh no"]]);
    }

    #[test]
    fn only_our_own_code_is_highlighted_in_backtraces() {
        let reports = reports_for("/panic");
        let event = reports.iter().find_map(Envelope::event).unwrap();
        let frames = &event.exception[0].stacktrace.as_ref().unwrap().frames;
        let highlighted: Vec<_> = frames
            .iter()
            .filter(|frame| frame.in_app == Some(true))
            .filter_map(|frame| frame.function.as_deref())
            .collect();

        assert!(!highlighted.is_empty());
        for function in highlighted {
            assert!(function.contains("app::"), "{function}");
        }
    }

    #[test]
    fn successful_requests_are_timed_by_route() {
        let reports = reports_for("/ok/1");
        assert!(exceptions(&reports).is_empty());
        assert_eq!(transactions(&reports), ["GET /ok/{id}"]);
    }

    #[test]
    fn timeout_is_reported_once_without_tracing() {
        let reports = reports_with("/timeout", 0.0, false);
        let events: Vec<_> = reports.iter().filter_map(Envelope::event).collect();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].message.as_deref(), Some("request timed out"));
        assert!(transactions(&reports).is_empty());
    }

    #[test]
    fn slow_request_bodies_are_not_reported() {
        assert!(reports_with("/slow-body", 0.0, false).is_empty());
    }

    #[test]
    fn database_outages_are_reported() {
        let reports = reports_with("/no-database", 0.0, false);
        assert_eq!(exceptions(&reports).len(), 1);
        assert_eq!(exceptions(&reports)[0].len(), 1);
    }

    #[test]
    fn canceled_queries_are_reported() {
        let reports = reports_with("/query-canceled", 0.0, false);
        let events: Vec<_> = reports.iter().filter_map(Envelope::event).collect();
        assert_eq!(events.len(), 1);
        assert_eq!(
            events[0].message.as_deref(),
            Some("database query canceled")
        );
    }

    #[test]
    fn nothing_is_timed_at_rate_zero_even_if_the_caller_asks() {
        assert!(reports_with("/ok/1", 0.0, false).is_empty());
        assert!(reports_with("/ok/1", 0.0, true).is_empty());
    }

    #[test]
    fn only_trusted_callers_can_override_the_sample_rate() {
        // Above zero, but too low to be sampled by chance.
        let rate = f32::MIN_POSITIVE;
        assert!(reports_with("/ok/1", rate, false).is_empty());
        assert_eq!(
            transactions(&reports_with("/ok/1", rate, true)),
            ["GET /ok/{id}"]
        );
    }

    #[test]
    fn abandoned_requests_are_timed_as_aborted() {
        let reports = reports_for("/slow");
        assert_eq!(transactions(&reports), ["GET /slow"]);
        assert!(to_text(&reports[0]).contains(r#""status":"aborted""#));
    }

    #[test]
    fn instrumented_functions_appear_in_timings() {
        let reports = reports_for("/instrumented");
        assert_eq!(transactions(&reports), ["GET /instrumented"]);
        // Leaves out `load_detail`, below `INFO`, and the span that adds request details to logs.
        assert_eq!(span_names(&reports), ["load_thing"]);
    }

    #[test]
    fn health_checks_are_not_timed() {
        assert!(reports_for("/healthz").is_empty());
    }

    #[test]
    fn credentials_in_headers_are_not_sent() {
        for path in ["/error", "/panic", "/ok/1"] {
            let reports = reports_for(path);
            assert!(!reports.is_empty());
            for report in reports {
                let report = to_text(&report);
                assert!(!report.contains("hunter2"));
                assert!(report.contains("request-1"));
            }
        }
    }
}

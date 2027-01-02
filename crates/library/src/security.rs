//! Security headers for every response. Content Security Policy violations are reported to
//! Sentry if it is on.

use std::sync::Arc;

use anyhow::Context;
use axum::http::{HeaderName, HeaderValue, Response, header};
use sentry::Hub;

/// Blocks everything. Handlers that serve HTML should replace it, using
/// [`content_security_policy`].
///
/// `default-src` doesn't cover the other directives, so without them anything would be allowed.
const POLICY: &str =
    "default-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

/// Returns a function that adds the security headers to a response. A handler can replace any of
/// them by setting its own.
///
/// Call this after Sentry is initialised, or policy violations won't be reported.
pub fn add_headers<B>(hsts_subdomains: bool) -> impl Fn(Response<B>) -> Response<B> + Clone {
    let defaults: Arc<[_]> = default_headers(hsts_subdomains).into();
    move |mut response| {
        for (name, value) in defaults.iter() {
            response
                .headers_mut()
                .entry(name)
                .or_insert_with(|| value.clone());
        }
        response
    }
}

/// Builds a `Content-Security-Policy` header for a handler to set, in place of the default one that
/// blocks everything. Unlike a header built by hand, violations are still reported to Sentry.
///
/// To serve HTML, start from these directives:
///
/// ```text
/// default-src 'self'; script-src 'nonce-{nonce}' 'strict-dynamic' 'report-sample';
/// object-src 'none'; base-uri 'none'; form-action 'self'; frame-ancestors 'none';
/// require-trusted-types-for 'script'
/// ```
///
/// Write them on one line, because headers can't contain line breaks. Replace `{nonce}` with at
/// least 16 random bytes in Base64, new for every response, and put the same value in the `nonce`
/// attribute of your own `<script>` tags. Don't add it to finished HTML by search and replace,
/// which would also approve scripts that an attacker injected.
pub fn content_security_policy(directives: &str) -> anyhow::Result<HeaderValue> {
    let policy = match report_url() {
        // Older browsers only support `report-uri`, and newer ones prefer `report-to`.
        // Reports aren't subject to the policy, so `connect-src` needn't allow Sentry's origin.
        Some(url) => format!("{directives}; report-uri {url}; report-to csp-endpoint"),
        None => directives.to_owned(),
    };
    policy.parse().context("invalid Content Security Policy")
}

fn default_headers(hsts_subdomains: bool) -> Vec<(HeaderName, HeaderValue)> {
    let mut headers = vec![
        (
            header::CONTENT_SECURITY_POLICY,
            content_security_policy(POLICY).unwrap_or(HeaderValue::from_static(POLICY)),
        ),
        // Stops browsers from guessing another content type, such as a script.
        (
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ),
        // Responses can be private, so a handler has to opt in to caching.
        (
            header::CACHE_CONTROL,
            HeaderValue::from_static("private, no-cache"),
        ),
        // Stops other sites from embedding responses. Requests allowed by CORS still work.
        (
            HeaderName::from_static("cross-origin-resource-policy"),
            HeaderValue::from_static("same-origin"),
        ),
        // Browsers ignore this over plain HTTP. They remember it for a year, so don't add
        // `includeSubDomains` unless every subdomain supports HTTPS.
        (
            header::STRICT_TRANSPORT_SECURITY,
            HeaderValue::from_static(if hsts_subdomains {
                "max-age=31536000; includeSubDomains"
            } else {
                "max-age=31536000"
            }),
        ),
        // The rest only affect HTML pages. This one cuts off pages on other sites that opened ours,
        // but still allows sign-in and payment popups that ours open.
        (
            HeaderName::from_static("cross-origin-opener-policy"),
            HeaderValue::from_static("same-origin-allow-popups"),
        ),
        // Tells other sites nothing. With `no-referrer`, browsers would send `Origin: null` with the
        // library's own forms.
        (
            header::REFERRER_POLICY,
            HeaderValue::from_static("same-origin"),
        ),
        // Turns these features off for the page and any frames in it.
        (
            HeaderName::from_static("permissions-policy"),
            HeaderValue::from_static("camera=(), geolocation=(), microphone=()"),
        ),
    ];
    if let Some(endpoints) = reporting_endpoints() {
        headers.push((HeaderName::from_static("reporting-endpoints"), endpoints));
    }
    headers
}

/// Defines the `csp-endpoint` group that the policy's `report-to` refers to.
fn reporting_endpoints() -> Option<HeaderValue> {
    let url = report_url()?;
    format!("csp-endpoint=\"{url}\"").parse().ok()
}

/// Where browsers send policy violations, if Sentry is on.
fn report_url() -> Option<String> {
    let client = Hub::current().client()?;
    let dsn = client.dsn()?;
    let mut url = dsn.envelope_api_url();
    let path = url.path().replace("/envelope/", "/security/");
    url.set_path(&path);

    // Browsers see this key. That's safe, because it can only be used to send reports.
    let mut query = url.query_pairs_mut();
    query.append_pair("sentry_key", dsn.public_key());
    if let Some(environment) = &client.options().environment {
        query.append_pair("sentry_environment", environment);
    }
    if let Some(release) = &client.options().release {
        query.append_pair("sentry_release", release);
    }
    drop(query);
    Some(url.into())
}

#[cfg(test)]
mod tests {
    use sentry::{Client, ClientOptions};

    use super::*;

    #[test]
    fn handlers_can_replace_a_header() {
        let mut response = Response::new(());
        let cache = HeaderValue::from_static("max-age=60");
        response.headers_mut().insert(header::CACHE_CONTROL, cache);

        let response = add_headers(false)(response);
        let values: Vec<_> = response
            .headers()
            .get_all(header::CACHE_CONTROL)
            .iter()
            .collect();
        assert_eq!(values, ["max-age=60"]);
        assert_eq!(
            response.headers()[header::X_CONTENT_TYPE_OPTIONS],
            "nosniff"
        );
    }

    fn with_client<R>(client: Option<Client>, f: impl FnOnce() -> R) -> R {
        let hub = Hub::new(client.map(Arc::new), Arc::default());
        Hub::run(Arc::new(hub), f)
    }

    #[test]
    fn no_reporting_without_sentry() {
        with_client(None, || {
            assert_eq!(content_security_policy(POLICY).unwrap(), POLICY);
            assert_eq!(reporting_endpoints(), None);
        });
    }

    #[test]
    fn violations_are_reported_to_the_sentry_project() {
        let client = Client::from(
            ClientOptions::new()
                .dsn("https://key@o1.ingest.sentry.io/42")
                .environment("a; b")
                .release("app@1.0"),
        );
        // The `;` must be escaped, or it would end the directive.
        let url = "https://o1.ingest.sentry.io/api/42/security/\
                   ?sentry_key=key&sentry_environment=a%3B+b&sentry_release=app%401.0";
        let reporting = format!("report-uri {url}; report-to csp-endpoint");

        with_client(Some(client), || {
            let add_headers = add_headers(false);
            let response = add_headers(Response::new(()));
            let policy = &response.headers()[header::CONTENT_SECURITY_POLICY];
            assert_eq!(policy, &format!("{POLICY}; {reporting}"));

            // A handler's own policy is reported to the same place.
            let mut response = Response::new(());
            response.headers_mut().insert(
                header::CONTENT_SECURITY_POLICY,
                content_security_policy("default-src 'self'").unwrap(),
            );
            let response = add_headers(response);
            let policy = &response.headers()[header::CONTENT_SECURITY_POLICY];
            assert_eq!(policy, &format!("default-src 'self'; {reporting}"));
            assert_eq!(
                response.headers()["reporting-endpoints"],
                format!("csp-endpoint=\"{url}\"")
            );
        });
    }

    #[test]
    fn policy_must_be_a_valid_header() {
        assert!(content_security_policy("default-src 'self'\n").is_err());
    }
}

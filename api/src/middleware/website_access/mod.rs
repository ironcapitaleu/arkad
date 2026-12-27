//! # Website Access
//!
//! Provides [`website_access`], the layer that lets a page of our website read the answers of a
//! route in a browser. A browser hides an answer from a page of another origin unless the answer
//! allows that origin.

use std::time::Duration;

use axum::http::header::{AUTHORIZATION, CONTENT_TYPE};
use axum::http::{HeaderValue, Method};
use tower_http::cors::{AllowOrigin, CorsLayer};

/// How long a browser can reuse the answer to a preflight request.
const PREFLIGHT_LIFETIME: Duration = Duration::from_hours(1);

/// Creates the layer that allows `website_origin` to send `GET` and `POST` requests with the
/// headers `Authorization` and `Content-Type`. With `None`, the layer allows no origin.
///
/// The layer answers every `OPTIONS` request itself, so a preflight request needs no credential
/// and costs no call. A browser sends a preflight request without the `Authorization` header. The
/// layer refuses no request of another origin: the browser hides the answer from the page.
pub fn website_access(website_origin: Option<HeaderValue>) -> CorsLayer {
    CorsLayer::new()
        .allow_origin(AllowOrigin::list(website_origin))
        .allow_methods([Method::GET, Method::POST])
        .allow_headers([AUTHORIZATION, CONTENT_TYPE])
        .max_age(PREFLIGHT_LIFETIME)
}

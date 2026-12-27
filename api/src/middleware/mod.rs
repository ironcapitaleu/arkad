//! # Middleware
//!
//! Provides the middleware that the router runs on every request, and the extractors that check a
//! request before a handler runs.
//!
//! ## Modules
//!
//! - [`authentication`]: Checks the credential of a request before a handler runs.
//! - [`problem`]: Writes the problem body of an error response.
//! - [`quota`]: Counts each call against the daily and the per-minute limit of its account.
//! - [`request_id`]: Gives every request an ID and returns it in the `X-Request-Id` header.
//! - [`website_access`]: Lets a page of our website read the answers in a browser.

use serde_json::json;

use crate::error::ApiError;
use crate::logging::ApiEvent;

pub mod authentication;
pub mod problem;
pub mod quota;
pub mod request_id;
pub mod website_access;

/// Logs a failure of a request as an `error` event, and returns the
/// [`ApiError::InternalError`] that the client gets.
pub(crate) fn log_failure(message: &str, path: &str) -> ApiError {
    tracing::error!(
        event = %ApiEvent::RequestFailed,
        message = %message,
        context = %json!({ "path": path }),
    );
    ApiError::InternalError
}

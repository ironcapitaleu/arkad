//! # API Key Only
//!
//! Provides [`require_api_key`], the middleware of the routes that accept an API key only, such as
//! `/mcp`.

use axum::extract::Request;
use axum::middleware::Next;
use axum::response::Response;

use super::{API_KEY_PREFIX, bearer_token};
use crate::error::ApiError;

/// Answers [`ApiError::ApiKeyRequired`] for a request whose bearer credential does not start
/// with `ak_`, such as a login token.
///
/// The middleware runs before [`check_access`](super::check_access), which gives a login token of a
/// sign-in on our website API access on every plan. A request without a credential goes on to
/// `check_access`, which rejects it.
///
/// # Errors
///
/// Returns [`ApiError::ApiKeyRequired`] if the bearer credential does not start with `ak_`.
pub async fn require_api_key(request: Request, next: Next) -> Result<Response, ApiError> {
    if bearer_token(request.headers()).is_some_and(|token| !token.starts_with(API_KEY_PREFIX)) {
        return Err(ApiError::ApiKeyRequired);
    }
    Ok(next.run(request).await)
}

//! # MCP Credential
//!
//! Provides [`require_mcp_credential`], the middleware that selects the credentials of `/mcp`.

use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::HeaderValue;
use axum::http::header::WWW_AUTHENTICATE;
use axum::middleware::Next;
use axum::response::Response;

use super::{API_KEY_PREFIX, AcceptedToken, bearer_token};
use crate::error::ApiError;
use crate::shared::protected_resource::ProtectedResource;

/// Lets an API key pass, and the token of an OAuth client if the state holds a
/// [`ProtectedResource`]. With or without one, the token of a sign-in on our website never reaches the
/// handler.
///
/// The middleware runs before [`check_access`](super::check_access), which checks the credential.
/// With a [`ProtectedResource`], the middleware tells `check_access` to accept
/// [`AcceptedToken::OAuthClient`], and each `401` names the metadata of the resource in its challenge. So an AI client without a
/// valid credential finds the server where a person signs in.
///
/// # Errors
///
/// Returns [`ApiError::ApiKeyRequired`] if the state holds no [`ProtectedResource`] and the bearer
/// credential does not start with `ak_`.
///
/// # Panics
///
/// Panics if the address of the resource holds a character that no header value can hold. A URL that
/// the configuration parsed holds none.
pub async fn require_mcp_credential(
    State(resource): State<Option<Arc<ProtectedResource>>>,
    mut request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let Some(resource) = resource else {
        if bearer_token(request.headers()).is_some_and(|token| !token.starts_with(API_KEY_PREFIX)) {
            return Err(ApiError::ApiKeyRequired);
        }
        return Ok(next.run(request).await);
    };
    request.extensions_mut().insert(AcceptedToken::OAuthClient);
    let mut response = next.run(request).await;
    let error = response.extensions().get::<ApiError>();
    if let Some(challenge) = error.and_then(|error| error.challenge()) {
        let challenge = HeaderValue::from_str(&resource.challenge(challenge)).expect(
            "Given a parsed URL, which holds only visible ASCII, the header value should always be valid",
        );
        response.headers_mut().insert(WWW_AUTHENTICATE, challenge);
    }
    Ok(response)
}

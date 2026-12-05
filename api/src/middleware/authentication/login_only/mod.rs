//! # Login Only
//!
//! Provides [`require_login_token`], the middleware of the routes that accept a login token only,
//! such as the key routes under `/v1/account/api-keys`.

use axum::extract::Request;
use axum::middleware::Next;
use axum::response::Response;

use super::{API_KEY_PREFIX, bearer_token};
use crate::error::ApiError;

/// Answers [`ApiError::LoginRequired`] for a request whose bearer credential starts with `ak_`.
///
/// The middleware runs before [`check_access`](super::check_access), so every `ak_` credential
/// gets `403`, a malformed, unknown, or revoked key too. Every other request goes on to the next
/// layer.
///
/// # Errors
///
/// Returns [`ApiError::LoginRequired`] if the bearer credential starts with `ak_`.
pub async fn require_login_token(request: Request, next: Next) -> Result<Response, ApiError> {
    if bearer_token(request.headers()).is_some_and(|token| token.starts_with(API_KEY_PREFIX)) {
        return Err(ApiError::LoginRequired);
    }
    Ok(next.run(request).await)
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::body::Body;
    use axum::http::header::AUTHORIZATION;
    use axum::http::{Request, StatusCode};
    use axum::middleware::from_fn;
    use axum::routing::get;
    use pretty_assertions::assert_eq;
    use tower::ServiceExt;

    use super::*;

    /// Sends `GET /` with `authorization` through the middleware to a handler that answers `200`.
    async fn status(authorization: &str) -> StatusCode {
        let router = Router::new()
            .route("/", get(|| async { StatusCode::OK }))
            .layer(from_fn(require_login_token));
        let request = Request::get("/")
            .header(AUTHORIZATION, authorization)
            .body(Body::empty())
            .expect("Given a hardcoded method, path, and header, building the request should always succeed");
        router
            .oneshot(request)
            .await
            .expect("Given a router whose handler cannot fail, the call should always succeed")
            .status()
    }

    #[tokio::test]
    async fn should_answer_403_when_the_credential_is_a_malformed_api_key() {
        let authorization = "Bearer ak_not_a_key";

        let expected_result = StatusCode::FORBIDDEN;

        let result = status(authorization).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_reach_the_handler_when_the_credential_is_a_login_token() {
        let authorization = "Bearer login-token";

        let expected_result = StatusCode::OK;

        let result = status(authorization).await;

        assert_eq!(result, expected_result);
    }
}

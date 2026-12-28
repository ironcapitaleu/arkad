//! # Problem
//!
//! Provides the [`render_problem`] middleware, which writes the [`Problem`] body of an
//! [`ApiError`].

use axum::extract::Request;
use axum::http::HeaderValue;
use axum::http::header::{CONTENT_LENGTH, CONTENT_TYPE, WWW_AUTHENTICATE};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::error::{ApiError, Problem};
use crate::middleware::request_id::RequestId;

/// Replaces the response of an [`ApiError`] with its [`Problem`] body.
///
/// The body carries the [`RequestId`] from the request extensions. If the request holds no
/// [`RequestId`], the middleware creates one, so an error response always has a body. That ID
/// matches no `X-Request-Id` header.
///
/// The problem response keeps every header of the error response but `Content-Type` and
/// `Content-Length`, such as the `Retry-After` of a `429`. If the error has a
/// [`challenge`](ApiError::challenge), the response carries it in the `WWW-Authenticate` header,
/// unless the error response already has that header.
pub async fn render_problem(request: Request, next: Next) -> Response {
    let request_id = request.extensions().get::<RequestId>().cloned();
    let response = next.run(request).await;
    let Some(&error) = response.extensions().get::<ApiError>() else {
        return response;
    };
    let request_id = request_id.unwrap_or_else(RequestId::generate);
    let mut problem_response = Problem::new(error, request_id.as_str()).into_response();
    let headers = problem_response.headers_mut();
    for (name, value) in response.headers() {
        if name != CONTENT_TYPE && name != CONTENT_LENGTH {
            headers.append(name, value.clone());
        }
    }
    if let Some(challenge) = error.challenge() {
        headers
            .entry(WWW_AUTHENTICATE)
            .or_insert(HeaderValue::from_static(challenge));
    }
    problem_response
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::body::Body;
    use axum::http::header::RETRY_AFTER;
    use axum::middleware::from_fn;
    use http_body_util::BodyExt;
    use jiff::Timestamp;
    use pretty_assertions::assert_eq;
    use serde_json::Value;
    use tower::ServiceExt;

    use super::*;
    use crate::error::not_found;

    /// Answers with [`ApiError::MissingCredentials`] and a `WWW-Authenticate` header of its own.
    async fn own_challenge() -> Response {
        let mut response = ApiError::MissingCredentials.into_response();
        response.headers_mut().insert(
            WWW_AUTHENTICATE,
            HeaderValue::from_static(r#"Bearer realm="mcp""#),
        );
        response
    }

    /// Answers with [`ApiError::RateLimited`], a `Retry-After` header, and a `Content-Type` that
    /// the problem body replaces.
    async fn rate_limited() -> Response {
        let mut response = ApiError::RateLimited {
            resets_at: Timestamp::UNIX_EPOCH,
        }
        .into_response();
        let headers = response.headers_mut();
        headers.insert(RETRY_AFTER, HeaderValue::from_static("21"));
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("text/plain"));
        response
    }

    #[tokio::test]
    async fn should_keep_the_headers_of_the_error_response_when_writing_the_problem_body() {
        let router = Router::new()
            .fallback(rate_limited)
            .layer(from_fn(render_problem));
        let request = Request::get("/limited").body(Body::empty()).expect(
            "Given a hardcoded method and path, building the request should always succeed",
        );

        let expected_result = (
            Some(HeaderValue::from_static("21")),
            vec![HeaderValue::from_static("application/problem+json")],
        );

        let response = router
            .oneshot(request)
            .await
            .expect("Given the router's infallible service, calling it should always succeed");
        let result = (
            response.headers().get(RETRY_AFTER).cloned(),
            response
                .headers()
                .get_all(CONTENT_TYPE)
                .iter()
                .cloned()
                .collect::<Vec<_>>(),
        );

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_keep_the_challenge_of_the_error_response_when_the_error_also_has_one() {
        let router = Router::new()
            .fallback(own_challenge)
            .layer(from_fn(render_problem));
        let request = Request::get("/mcp").body(Body::empty()).expect(
            "Given a hardcoded method and path, building the request should always succeed",
        );

        let expected_result = vec![HeaderValue::from_static(r#"Bearer realm="mcp""#)];

        let response = router
            .oneshot(request)
            .await
            .expect("Given the router's infallible service, calling it should always succeed");
        let result = response
            .headers()
            .get_all(WWW_AUTHENTICATE)
            .iter()
            .cloned()
            .collect::<Vec<_>>();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_write_the_problem_body_when_the_request_holds_no_request_id() {
        let router = Router::new()
            .fallback(not_found)
            .layer(from_fn(render_problem));
        let request = Request::get("/unknown").body(Body::empty()).expect(
            "Given a hardcoded method and path, building the request should always succeed",
        );

        let expected_result = Some("not_found");

        let response = router
            .oneshot(request)
            .await
            .expect("Given the router's infallible service, calling it should always succeed");
        let body = response
            .into_body()
            .collect()
            .await
            .expect("Given a fully buffered JSON body, collecting it should always succeed")
            .to_bytes();
        let problem: Value = serde_json::from_slice(&body)
            .expect("Given a problem body, parsing it should always succeed");
        let result = problem["code"].as_str();

        assert_eq!(result, expected_result);
    }
}

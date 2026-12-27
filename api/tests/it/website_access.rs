//! # Website Access Integration Tests
//!
//! Sends requests with an `Origin` header through the router of the crate. The state knows the
//! origin of our website and rejects every login token.
//!
//! ## External Dependencies
//!
//! - None. The tests run in memory.

use api::config::InternalDocs;
use api::tests::fixtures::fake_app_state::fake_app_state;
use axum::body::Body;
use axum::http::header::{
    ACCESS_CONTROL_ALLOW_HEADERS, ACCESS_CONTROL_ALLOW_METHODS, ACCESS_CONTROL_ALLOW_ORIGIN,
    ACCESS_CONTROL_REQUEST_METHOD, HeaderName, ORIGIN,
};
use axum::http::{HeaderValue, Method, Request, StatusCode};
use axum::response::Response;
use pretty_assertions::assert_eq;
use tower::ServiceExt;

const WEBSITE: &str = "https://arkadic.dev";
const OTHER_SITE: &str = "https://example.com";
const API_KEYS_PATH: &str = "/v1/account/api-keys";

/// Sends a request without a credential from a page of `origin`, as a browser does.
async fn send(method: Method, path: &str, origin: &str) -> Response {
    let state = fake_app_state().with_website_origin(HeaderValue::from_static(WEBSITE));
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header(ORIGIN, origin)
        .header(ACCESS_CONTROL_REQUEST_METHOD, "POST")
        .body(Body::empty())
        .expect("Given hardcoded parts, building the request should always succeed");
    api::router(InternalDocs::Disabled, state)
        .oneshot(request)
        .await
        .expect("Given the router's infallible service, calling it should always succeed")
}

/// Returns the text of the header `name`, or `None` if `response` has no such header.
fn header(response: &Response, name: HeaderName) -> Option<&str> {
    response.headers().get(name)?.to_str().ok()
}

#[tokio::test]
async fn should_answer_200_when_the_website_sends_a_preflight_without_a_credential() {
    let method = Method::OPTIONS;

    let expected_result = StatusCode::OK;

    let result = send(method, API_KEYS_PATH, WEBSITE).await.status();

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_allow_the_origin_when_the_website_sends_a_preflight_to_revoke_a_key() {
    let path = "/v1/account/api-keys/019a5f3c-7e2b-7d4e-8f1a-2b3c4d5e6f70/revoke";

    let expected_result = Some("https://arkadic.dev");

    let response = send(Method::OPTIONS, path, WEBSITE).await;
    let result = header(&response, ACCESS_CONTROL_ALLOW_ORIGIN);

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_allow_the_login_token_when_the_website_sends_a_preflight() {
    let method = Method::OPTIONS;

    let expected_result = Some("authorization,content-type");

    let response = send(method, API_KEYS_PATH, WEBSITE).await;
    let result = header(&response, ACCESS_CONTROL_ALLOW_HEADERS);

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_allow_get_and_post_when_the_website_sends_a_preflight() {
    let method = Method::OPTIONS;

    let expected_result = Some("GET,POST");

    let response = send(method, API_KEYS_PATH, WEBSITE).await;
    let result = header(&response, ACCESS_CONTROL_ALLOW_METHODS);

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_let_the_website_read_the_error_when_the_login_token_is_missing() {
    let method = Method::GET;

    let expected_result = (StatusCode::UNAUTHORIZED, Some("https://arkadic.dev"));

    let response = send(method, API_KEYS_PATH, WEBSITE).await;
    let result = (
        response.status(),
        header(&response, ACCESS_CONTROL_ALLOW_ORIGIN),
    );

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_allow_no_origin_when_another_site_sends_a_preflight() {
    let origin = OTHER_SITE;

    let expected_result = None;

    let response = send(Method::OPTIONS, API_KEYS_PATH, origin).await;
    let result = header(&response, ACCESS_CONTROL_ALLOW_ORIGIN);

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_allow_no_origin_when_the_website_sends_a_preflight_to_mcp() {
    let path = "/mcp";

    let expected_result = None;

    let response = send(Method::OPTIONS, path, WEBSITE).await;
    let result = header(&response, ACCESS_CONTROL_ALLOW_ORIGIN);

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_allow_no_origin_when_the_website_reads_a_route_outside_the_account() {
    let path = "/v1/concepts";

    let expected_result = None;

    let response = send(Method::GET, path, WEBSITE).await;
    let result = header(&response, ACCESS_CONTROL_ALLOW_ORIGIN);

    assert_eq!(result, expected_result);
}

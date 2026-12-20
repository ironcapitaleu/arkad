//! # `SecResponse` Integration Tests
//!
//! Validates that [`SecResponse`] correctly parses real HTTP responses (status codes, content
//! types, and JSON bodies).
//!
//! ## External Dependencies
//!
//! - `jsonplaceholder.typicode.com` — JSON responses with `application/json` content type
//! - `example.com` — HTML responses with `text/html` content type (IANA-maintained, stable)
//! - `mock.codes` — Canned HTTP status code responses
//!
//! The tests call live services, so they are `#[ignore]`. Run them with
//! `cargo test -p sec --test sec_response -- --ignored`.

use pretty_assertions::assert_eq;
use reqwest::{Method, Request};

use sec::shared::content_type::ContentType;
use sec::shared::http_client::InnerClient;
use sec::shared::response::SecResponse as SecResponseTrait;
use sec::shared::response::implementations::sec_response::error::ErrorReason;
use sec::shared::response::implementations::sec_response::{JsonBody, SecResponse};
use sec::shared::status_code::StatusCode;

/// Creates a reqwest client for testing. Connection pooling is disabled
/// since tests do not benefit from connection reuse.
fn test_client() -> reqwest::Client {
    reqwest::Client::builder()
        .pool_max_idle_per_host(0)
        .build()
        .expect("Building a reqwest Client with default settings should always succeed")
}

#[tokio::test]
#[ignore = "Calls the live services mock.codes, example.com, and jsonplaceholder.typicode.com"]
async fn should_create_sec_response_when_response_is_valid_json_with_success_status() {
    let client = test_client();
    let url = "https://jsonplaceholder.typicode.com/posts/1"; // Returns 200 OK with application/json content type and valid JSON body
    let request_url = reqwest::Url::parse(url).expect("The hardcoded URL should always be valid");
    let request = Request::new(Method::GET, request_url);
    let response = client
        .execute_request(request)
        .await
        .expect("A request to jsonplaceholder should always succeed");

    let expected_result = None;

    let result = SecResponse::<JsonBody>::from_inner(response).await.err();

    assert_eq!(result, expected_result);
}

#[tokio::test]
#[ignore = "Calls the live services mock.codes, example.com, and jsonplaceholder.typicode.com"]
async fn should_return_json_content_type_when_sec_response_is_created_successfully() {
    let client = test_client();
    let url = "https://jsonplaceholder.typicode.com/posts/1";
    let request_url = reqwest::Url::parse(url).expect("The hardcoded URL should always be valid");
    let request = Request::new(Method::GET, request_url);

    let response = client
        .execute_request(request)
        .await
        .expect("A request to jsonplaceholder should always succeed");

    let expected_result = ContentType::Json;

    let result = SecResponse::<JsonBody>::from_inner(response)
        .await
        .expect("A valid JSON response with 200 status should create an SecResponse")
        .content_type();

    assert_eq!(result, expected_result);
}

#[tokio::test]
#[ignore = "Calls the live services mock.codes, example.com, and jsonplaceholder.typicode.com"]
async fn should_return_ok_status_code_when_sec_response_is_created_successfully() {
    let client = test_client();
    let url = "https://jsonplaceholder.typicode.com/posts/1";
    let request_url = reqwest::Url::parse(url).expect("The hardcoded URL should always be valid");
    let request = Request::new(Method::GET, request_url);

    let response = client
        .execute_request(request)
        .await
        .expect("A request to jsonplaceholder should always succeed");

    let expected_result = StatusCode::Ok;

    let result = SecResponse::<JsonBody>::from_inner(response)
        .await
        .expect("A valid JSON response with 200 status should create an SecResponse")
        .status_code();

    assert_eq!(result, expected_result);
}

#[tokio::test]
#[ignore = "Calls the live services mock.codes, example.com, and jsonplaceholder.typicode.com"]
async fn should_fail_with_invalid_status_code_when_response_is_not_success() {
    let client = test_client();
    let url = "https://mock.codes/404"; // Returns 404 Not Found
    let request_url = reqwest::Url::parse(url).expect("The hardcoded URL should always be valid");
    let request = Request::new(Method::GET, request_url);

    let response = client
        .execute_request(request)
        .await
        .expect("A request to mock.codes should always succeed");

    let expected_result = ErrorReason::InvalidStatusCode {
        status_code: StatusCode::NotFound,
    };

    let result = SecResponse::<JsonBody>::from_inner(response)
        .await
        .expect_err("A 404 response should fail to create an SecResponse")
        .reason;

    assert_eq!(result, expected_result);
}

#[tokio::test]
#[ignore = "Calls the live services mock.codes, example.com, and jsonplaceholder.typicode.com"]
async fn should_fail_with_invalid_content_type_when_response_is_not_json() {
    let client = test_client();
    let url = "https://example.com"; // Returns 200 OK with text/html content type
    let request_url = reqwest::Url::parse(url).expect("The hardcoded URL should always be valid");
    let request = Request::new(Method::GET, request_url);

    let response = client
        .execute_request(request)
        .await
        .expect("A request to example.com should always succeed");

    let expected_result = ErrorReason::InvalidContentType {
        content_type: ContentType::Html,
    };

    let result = SecResponse::<JsonBody>::from_inner(response)
        .await
        .expect_err("An HTML response should fail to create an SecResponse")
        .reason;

    assert_eq!(result, expected_result);
}

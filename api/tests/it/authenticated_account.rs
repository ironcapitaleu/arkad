//! # Authenticated Account Integration Tests
//!
//! Sends requests through a router with a route that takes an `AuthenticatedAccount`, the access
//! check, the problem middleware, and the request ID middleware. A `FakeTokenVerifier` checks the
//! login tokens, a `FakeApiKeyRepository` stores the API keys, and a `FakeAccountPlanRepository`
//! holds the plans.
//!
//! ## External Dependencies
//!
//! - None. The tests run in memory.

use std::sync::Arc;

use api::AppState;
use api::middleware::authentication::{AuthenticatedAccount, check_access};
use api::middleware::problem::render_problem;
use api::middleware::request_id::assign_request_id;
use api::routes::v1::account::ApiKeys;
use api::shared::account_id::AccountId;
use api::shared::account_plan::AccountPlan;
use api::shared::api_key::ApiKey;
use api::shared::api_key_id::ApiKeyId;
use api::shared::api_key_name::ApiKeyName;
use api::shared::api_key_record::ApiKeyRecord;
use api::shared::depth::Depth;
use api::shared::key_environment::KeyEnvironment;
use api::tests::fixtures::fake_account_plan_repository::FakeAccountPlanRepository;
use api::tests::fixtures::fake_api_key_repository::FakeApiKeyRepository;
use api::tests::fixtures::fake_token_verifier::FakeTokenVerifier;
use api::tests::fixtures::sample_plan_limits::sample_plan_limits;
use api::traits::token_verifier::VerifiedToken;
use axum::body::Body;
use axum::http::header::AUTHORIZATION;
use axum::http::{Request, StatusCode};
use axum::middleware::{from_fn, from_fn_with_state};
use axum::response::Response;
use axum::routing::get;
use axum::{Json, Router};
use http_body_util::BodyExt;
use jiff::Timestamp;
use pretty_assertions::assert_eq;
use serde_json::{Value, json};
use storage::WriteRepository;
use tower::ServiceExt;
use uuid::Uuid;

const ACCOUNT_PATH: &str = "/account";
const VALID_TOKEN: &str = "valid-token";

/// Answers with what the handler reads from the [`AuthenticatedAccount`].
async fn account(account: AuthenticatedAccount) -> Json<Value> {
    let depth = match account.depth() {
        Depth::Recent { fiscal_years } => json!({ "kind": "recent", "fiscal_years": fiscal_years }),
        Depth::Full => json!({ "kind": "full" }),
    };
    Json(json!({
        "account_id": account.account_id().to_string(),
        "channel": account.channel().as_str(),
        "plan": account.plan().as_str(),
        "depth": depth,
    }))
}

const fn account_id(number: u128) -> AccountId {
    AccountId::from_uuid(Uuid::from_u128(number))
}

fn new_key() -> ApiKey {
    ApiKey::generate(KeyEnvironment::Test).expect(
        "Given the random source of the operating system, generating a key should always succeed",
    )
}

/// The record of `api_key` for `account`, revoked if `revoked`.
fn stored_key(api_key: &ApiKey, account: AccountId, revoked: bool) -> ApiKeyRecord {
    ApiKeyRecord {
        key_id: ApiKeyId::from_uuid(Uuid::from_u128(1)),
        account_id: account,
        name: ApiKeyName::new("Key 1".to_owned())
            .expect("Given a short hardcoded name, the creation should always succeed"),
        digest: api_key.digest(),
        display_prefix: api_key.display_prefix().to_owned(),
        environment: KeyEnvironment::Test,
        created_at: Timestamp::UNIX_EPOCH,
        last_used_at: None,
        revoked_at: revoked.then_some(Timestamp::UNIX_EPOCH),
    }
}

/// Returns a router whose state holds `stored_key`, if any. [`VALID_TOKEN`] signs in account 1,
/// which is on Free. Account 2 is on API Developer, which the sample limits give no API access.
async fn router(stored_key: Option<ApiKeyRecord>) -> Router {
    let verified_token = VerifiedToken {
        account_id: account_id(1),
        session_id: "session-1".to_owned(),
        expires_at: Timestamp::MAX,
        oauth_client_id: None,
    };
    let verifier = FakeTokenVerifier::default().accepting(VALID_TOKEN, verified_token);
    let repository = FakeApiKeyRepository::default();
    if let Some(record) = stored_key {
        repository
            .persist(record)
            .await
            .expect("Given an empty store, persisting one key should always succeed");
    }
    let plans =
        FakeAccountPlanRepository::initialized([(account_id(2), AccountPlan::ApiDeveloper)]);
    let state = AppState::new(Arc::new(verifier), sample_plan_limits())
        .with_api_keys(ApiKeys::new(Arc::new(repository), KeyEnvironment::Test))
        .with_account_plans(Arc::new(plans));
    Router::new()
        .route(ACCOUNT_PATH, get(account))
        .route_layer(from_fn_with_state(state.clone(), check_access))
        .layer(from_fn(render_problem))
        .layer(from_fn(assign_request_id))
        .with_state(state)
}

async fn get_account(authorization: Option<&str>) -> Response {
    get_account_with(None, authorization).await
}

async fn get_account_with(
    stored_key: Option<ApiKeyRecord>,
    authorization: Option<&str>,
) -> Response {
    let mut request = Request::get(ACCOUNT_PATH);
    if let Some(value) = authorization {
        request = request.header(AUTHORIZATION, value);
    }
    let request = request.body(Body::empty()).expect(
        "Given a hardcoded method, path, and header, building the request should always succeed",
    );
    router(stored_key)
        .await
        .oneshot(request)
        .await
        .expect("Given the router's infallible service, calling it should always succeed")
}

fn header_text<'a>(response: &'a Response, name: &str) -> Option<&'a str> {
    response
        .headers()
        .get(name)
        .and_then(|value| value.to_str().ok())
}

fn request_id(response: &Response) -> String {
    header_text(response, "x-request-id")
        .expect("Given the request ID middleware, every response should always carry X-Request-Id")
        .to_owned()
}

async fn body_bytes(response: Response) -> Vec<u8> {
    response
        .into_body()
        .collect()
        .await
        .expect("Given a fully buffered body, collecting it should always succeed")
        .to_bytes()
        .to_vec()
}

#[tokio::test]
async fn should_give_the_handler_the_account_channel_plan_and_depth_when_the_login_token_is_valid()
{
    let authorization = Some("Bearer valid-token");

    let expected_result = (
        StatusCode::OK,
        json!({
            "account_id": "00000000-0000-0000-0000-000000000001",
            "channel": "login",
            "plan": "free",
            "depth": { "kind": "full" },
        }),
    );

    let response = get_account(authorization).await;
    let status = response.status();
    let body: Value = serde_json::from_slice(&body_bytes(response).await)
        .expect("Given the JSON body of the handler, parsing it should always succeed");
    let result = (status, body);

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_give_the_handler_the_account_channel_plan_and_depth_when_the_api_key_is_active() {
    let api_key = new_key();
    let stored_key = Some(stored_key(&api_key, account_id(1), false));
    let authorization = Some(format!("Bearer {}", api_key.expose_secret()));

    let expected_result = (
        StatusCode::OK,
        json!({
            "account_id": "00000000-0000-0000-0000-000000000001",
            "channel": "api_key",
            "plan": "free",
            "depth": { "kind": "recent", "fiscal_years": 3 },
        }),
    );

    let response = get_account_with(stored_key, authorization.as_deref()).await;
    let status = response.status();
    let body: Value = serde_json::from_slice(&body_bytes(response).await)
        .expect("Given the JSON body of the handler, parsing it should always succeed");
    let result = (status, body);

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_401_revoked_api_key_problem_when_the_api_key_is_revoked() {
    let api_key = new_key();
    let stored_key = Some(stored_key(&api_key, account_id(1), true));
    let authorization = Some(format!("Bearer {}", api_key.expose_secret()));
    // The request ID is random, so the expected body takes it from the response. That forces the
    // call before the definition of the expected result.
    let response = get_account_with(stored_key, authorization.as_deref()).await;
    let request_id = request_id(&response);

    let expected_result = (
        StatusCode::UNAUTHORIZED,
        Some(r#"Bearer error="invalid_token""#.to_owned()),
        json!({
            "type": "/errors/revoked_api_key",
            "title": "Revoked API key",
            "status": 401,
            "detail": "The API key is revoked. Create a new key to call the API.",
            "code": "revoked_api_key",
            "request_id": request_id,
        }),
    );

    let status = response.status();
    let challenge = header_text(&response, "www-authenticate").map(str::to_owned);
    let body: Value = serde_json::from_slice(&body_bytes(response).await)
        .expect("Given the problem body of the access check, parsing it should always succeed");
    let result = (status, challenge, body);

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_403_plan_required_problem_when_the_plan_gives_api_keys_no_access() {
    let api_key = new_key();
    let stored_key = Some(stored_key(&api_key, account_id(2), false));
    let authorization = Some(format!("Bearer {}", api_key.expose_secret()));
    // The request ID is random, so the expected body takes it from the response. That forces the
    // call before the definition of the expected result.
    let response = get_account_with(stored_key, authorization.as_deref()).await;
    let request_id = request_id(&response);

    let expected_result = (
        StatusCode::FORBIDDEN,
        json!({
            "type": "/errors/plan_required",
            "title": "Plan required",
            "status": 403,
            "detail": "The plan of the account does not include this request.",
            "code": "plan_required",
            "request_id": request_id,
        }),
    );

    let status = response.status();
    let body: Value = serde_json::from_slice(&body_bytes(response).await)
        .expect("Given the problem body of the access check, parsing it should always succeed");
    let result = (status, body);

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_401_missing_credentials_problem_when_the_request_has_no_authorization_header()
 {
    let authorization = None;
    // The request ID is random, so the expected body takes it from the response. That forces the
    // call before the definition of the expected result.
    let response = get_account(authorization).await;
    let request_id = request_id(&response);

    let expected_result = (
        StatusCode::UNAUTHORIZED,
        json!({
            "type": "/errors/missing_credentials",
            "title": "Missing credentials",
            "status": 401,
            "detail": "The request has no `Authorization: Bearer` header.",
            "code": "missing_credentials",
            "request_id": request_id,
        }),
    );

    let status = response.status();
    let body: Value = serde_json::from_slice(&body_bytes(response).await)
        .expect("Given the problem body of the access check, parsing it should always succeed");
    let result = (status, body);

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_401_invalid_credentials_problem_when_the_verifier_rejects_the_token() {
    let authorization = Some("Bearer forged-token");
    // The request ID is random, so the expected body takes it from the response. That forces the
    // call before the definition of the expected result.
    let response = get_account(authorization).await;
    let request_id = request_id(&response);

    let expected_result = (
        StatusCode::UNAUTHORIZED,
        json!({
            "type": "/errors/invalid_credentials",
            "title": "Invalid credentials",
            "status": 401,
            "detail": "The API key is unknown, or the login token fails its check. A token fails if it is malformed, expired, not signed by Supabase, or of a kind that this route does not accept.",
            "code": "invalid_credentials",
            "request_id": request_id,
        }),
    );

    let status = response.status();
    let body: Value = serde_json::from_slice(&body_bytes(response).await)
        .expect("Given the problem body of the access check, parsing it should always succeed");
    let result = (status, body);

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_the_bearer_challenge_when_the_request_has_no_authorization_header() {
    let authorization = None;

    let expected_result = Some("Bearer");

    let response = get_account(authorization).await;
    let result = header_text(&response, "www-authenticate");

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_the_invalid_token_challenge_when_the_verifier_rejects_the_token() {
    let authorization = Some("Bearer forged-token");

    let expected_result = Some(r#"Bearer error="invalid_token""#);

    let response = get_account(authorization).await;
    let result = header_text(&response, "www-authenticate");

    assert_eq!(result, expected_result);
}

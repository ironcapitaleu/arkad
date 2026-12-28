//! # Account API Key Integration Tests
//!
//! Sends requests to the routes under `/v1/account/api-keys` through the router of the crate. A
//! `FakeTokenVerifier` checks the login tokens, a `FakeAccountPlanRepository` holds the plans, a
//! `FakeQuotaStore` counts the calls, and a `FakeApiKeyRepository` stores the keys.
//!
//! ## External Dependencies
//!
//! - None. The tests run in memory.

use std::sync::Arc;

use api::AppState;
use api::config::InternalDocs;
use api::routes::v1::account::ApiKeys;
use api::shared::account_id::AccountId;
use api::shared::api_key::ApiKey;
use api::shared::api_key_id::ApiKeyId;
use api::shared::api_key_name::ApiKeyName;
use api::shared::api_key_record::ApiKeyRecord;
use api::shared::key_environment::KeyEnvironment;
use api::tests::fixtures::fake_account_plan_repository::FakeAccountPlanRepository;
use api::tests::fixtures::fake_api_key_repository::FakeApiKeyRepository;
use api::tests::fixtures::fake_quota_store::{FakeClock, FakeQuotaStore};
use api::tests::fixtures::fake_token_verifier::FakeTokenVerifier;
use api::tests::fixtures::sample_plan_limits::sample_plan_limits;
use api::traits::token_verifier::VerifiedToken;
use axum::body::Body;
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE};
use axum::http::{Request, StatusCode};
use axum::response::Response;
use http_body_util::BodyExt;
use jiff::Timestamp;
use pretty_assertions::assert_eq;
use serde_json::{Value, json};
use storage::{ReadRepository, Sha256Digest, WriteRepository};
use tower::ServiceExt;
use uuid::Uuid;

const API_KEYS_PATH: &str = "/v1/account/api-keys";
const LOGIN_TOKEN: &str = "valid-token";
/// The login token that an OAuth client, such as an AI client, got for the account.
const OAUTH_TOKEN: &str = "oauth-token";
const API_KEY: &str = "ak_test_003aUlTJC7tjlCTQj2uNU3MFagCXG9LRKRcwGkBIDlf_0gEjkX";

const fn account_id() -> AccountId {
    AccountId::from_uuid(Uuid::from_u128(1))
}

fn verifier() -> FakeTokenVerifier {
    let verified_token = VerifiedToken {
        account_id: account_id(),
        session_id: "session-1".to_owned(),
        expires_at: Timestamp::MAX,
        oauth_client_id: None,
    };
    let oauth_token = VerifiedToken {
        oauth_client_id: Some("client-1".to_owned()),
        ..verified_token.clone()
    };
    FakeTokenVerifier::default()
        .accepting(LOGIN_TOKEN, verified_token)
        .accepting(OAUTH_TOKEN, oauth_token)
}

/// Returns a state with the plan store and a new quota store, and without the key store.
fn state_without_key_store() -> AppState {
    state_with_quota_store(Arc::new(FakeQuotaStore::new(FakeClock::default())))
}

/// Returns a state with the plan store and `quota_store`, and without the key store.
fn state_with_quota_store(quota_store: Arc<FakeQuotaStore>) -> AppState {
    AppState::new(Arc::new(verifier()), sample_plan_limits())
        .with_account_plans(Arc::new(FakeAccountPlanRepository::default()))
        .with_quota_store(quota_store)
}

/// Returns a state whose key routes store keys of the `test` environment in `repository`.
fn state(repository: &Arc<FakeApiKeyRepository>) -> AppState {
    state_without_key_store().with_api_keys(ApiKeys::new(
        Arc::clone(repository) as _,
        KeyEnvironment::Test,
    ))
}

/// Returns an active key of the account, with the ID and the digest of `number`.
fn stored_key(number: u128) -> ApiKeyRecord {
    stored_key_of(number, account_id(), 0)
}

/// Returns an active key of `account`, with the ID and the digest of `number`, created at
/// `created_at_second` seconds after the Unix epoch.
fn stored_key_of(number: u128, account: AccountId, created_at_second: i64) -> ApiKeyRecord {
    ApiKeyRecord {
        key_id: ApiKeyId::from_uuid(Uuid::from_u128(number)),
        account_id: account,
        name: ApiKeyName::new(format!("Key {number}"))
            .expect("Given a short generated name, the creation should always succeed"),
        digest: Sha256Digest::of(format!("ak_test_key_{number}")),
        display_prefix: "ak_test_abcd".to_owned(),
        environment: KeyEnvironment::Test,
        created_at: Timestamp::from_second(created_at_second)
            .expect("Given a small number of seconds, the timestamp should always be in range"),
        last_used_at: None,
        revoked_at: None,
    }
}

/// Returns a repository that holds `records`.
async fn repository_with(records: Vec<ApiKeyRecord>) -> Arc<FakeApiKeyRepository> {
    let repository = Arc::new(FakeApiKeyRepository::default());
    for record in records {
        repository
            .persist(record)
            .await
            .expect("Given fewer than 10 active keys per account, the persist should succeed");
    }
    repository
}

async fn post_api_key(state: AppState, authorization: &str, body: &str) -> Response {
    let request = Request::post(API_KEYS_PATH)
        .header(AUTHORIZATION, authorization)
        .header(CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_owned()))
        .expect("Given a hardcoded method, path, and headers, building the request should always succeed");
    api::router(InternalDocs::Disabled, state)
        .oneshot(request)
        .await
        .expect("Given the router's infallible service, calling it should always succeed")
}

async fn get_api_keys(state: AppState, authorization: &str) -> Response {
    let request = Request::get(API_KEYS_PATH)
        .header(AUTHORIZATION, authorization)
        .body(Body::empty())
        .expect("Given a hardcoded method, path, and header, building the request should always succeed");
    api::router(InternalDocs::Disabled, state)
        .oneshot(request)
        .await
        .expect("Given the router's infallible service, calling it should always succeed")
}

async fn post_revoke(state: AppState, authorization: &str, key_id: &str) -> Response {
    let request = Request::post(format!("{API_KEYS_PATH}/{key_id}/revoke"))
        .header(AUTHORIZATION, authorization)
        .body(Body::empty())
        .expect("Given a hardcoded method, path, and header, building the request should always succeed");
    api::router(InternalDocs::Disabled, state)
        .oneshot(request)
        .await
        .expect("Given the router's infallible service, calling it should always succeed")
}

async fn body_json(response: Response) -> Value {
    let bytes = response
        .into_body()
        .collect()
        .await
        .expect("Given a fully buffered body, collecting it should always succeed")
        .to_bytes();
    serde_json::from_slice(&bytes)
        .expect("Given a JSON response of the router, parsing it should always succeed")
}

/// Returns the status and the `code` of a problem response.
async fn status_and_code(response: Response) -> (StatusCode, Value) {
    let status = response.status();
    let body = body_json(response).await;
    (status, body["code"].clone())
}

#[tokio::test]
async fn should_answer_201_when_a_login_token_creates_a_key() {
    let repository = Arc::new(FakeApiKeyRepository::default());
    let body = r#"{ "name": "CI pipeline" }"#;

    let expected_result = StatusCode::CREATED;

    let response = post_api_key(state(&repository), "Bearer valid-token", body).await;
    let result = response.status();

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_401_invalid_credentials_when_an_oauth_client_creates_a_key() {
    let repository = Arc::new(FakeApiKeyRepository::default());
    let authorization = format!("Bearer {OAUTH_TOKEN}");
    let body = r#"{ "name": "CI pipeline" }"#;

    let expected_result = (StatusCode::UNAUTHORIZED, json!("invalid_credentials"));

    let response = post_api_key(state(&repository), &authorization, body).await;
    let result = status_and_code(response).await;

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_401_invalid_credentials_when_an_oauth_client_lists_the_keys() {
    let repository = Arc::new(FakeApiKeyRepository::default());
    let authorization = format!("Bearer {OAUTH_TOKEN}");

    let expected_result = (StatusCode::UNAUTHORIZED, json!("invalid_credentials"));

    let response = get_api_keys(state(&repository), &authorization).await;
    let result = status_and_code(response).await;

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_give_the_kind_as_a_reason_in_the_detail_when_an_oauth_client_lists_the_keys() {
    let repository = Arc::new(FakeApiKeyRepository::default());
    let authorization = format!("Bearer {OAUTH_TOKEN}");

    let expected_result = json!(
        "The API key is unknown, or the login token fails its check. A token fails if it is malformed, expired, not signed by Supabase, or of a kind that this route does not accept."
    );

    let response = get_api_keys(state(&repository), &authorization).await;
    let result = body_json(response).await["detail"].clone();

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_401_invalid_credentials_when_an_oauth_client_revokes_a_key() {
    let repository = repository_with(vec![stored_key(1)]).await;
    let authorization = format!("Bearer {OAUTH_TOKEN}");
    let key_id = "00000000-0000-0000-0000-000000000001";

    let expected_result = (StatusCode::UNAUTHORIZED, json!("invalid_credentials"));

    let response = post_revoke(state(&repository), &authorization, key_id).await;
    let result = status_and_code(response).await;

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_return_the_name_and_the_environment_when_a_login_token_creates_a_key() {
    let repository = Arc::new(FakeApiKeyRepository::default());
    let body = r#"{ "name": "CI pipeline" }"#;

    let expected_result = json!({ "name": "CI pipeline", "environment": "test" });

    let response = post_api_key(state(&repository), "Bearer valid-token", body).await;
    let mut data = body_json(response).await["data"].take();
    // The key, its ID, its prefix, and the time are random, so the test leaves them out.
    for random_field in ["key", "key_id", "display_prefix", "created_at"] {
        data.as_object_mut()
            .expect("Given a created key, `data` should always be an object")
            .remove(random_field);
    }
    let result = data;

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_store_the_digest_of_the_returned_key_when_a_login_token_creates_a_key() {
    let repository = Arc::new(FakeApiKeyRepository::default());
    let body = r#"{ "name": "CI pipeline" }"#;
    // The key and its ID are random, so the expected ID comes from the response. That forces the
    // call before the definition of the expected result.
    let response = post_api_key(state(&repository), "Bearer valid-token", body).await;
    let data = body_json(response).await["data"].take();
    let key_text = data["key"]
        .as_str()
        .expect("Given a created key, `key` should always be a string");
    let returned_key = ApiKey::parse(key_text)
        .expect("Given a key that the route generated, parsing it should always succeed");
    let key_id = data["key_id"]
        .as_str()
        .expect("Given a created key, `key_id` should always be a string");

    let expected_result = Some(key_id.to_owned());

    let result = repository
        .get(returned_key.digest())
        .await
        .expect("Given the in-memory fake, the read should always succeed")
        .map(|record| record.key_id.to_string());

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_return_the_display_prefix_of_the_returned_key_when_a_login_token_creates_a_key() {
    let repository = Arc::new(FakeApiKeyRepository::default());
    let body = r#"{ "name": "CI pipeline" }"#;
    // The key is random, so the expected prefix comes from the returned key. That forces the call
    // before the definition of the expected result.
    let response = post_api_key(state(&repository), "Bearer valid-token", body).await;
    let data = body_json(response).await["data"].take();
    let key_text = data["key"]
        .as_str()
        .expect("Given a created key, `key` should always be a string");
    let returned_key = ApiKey::parse(key_text)
        .expect("Given a key that the route generated, parsing it should always succeed");

    let expected_result = json!(returned_key.display_prefix());

    let result = data["display_prefix"].clone();

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_write_created_at_in_whole_seconds_when_a_login_token_creates_a_key() {
    let repository = Arc::new(FakeApiKeyRepository::default());
    let body = r#"{ "name": "CI pipeline" }"#;

    let expected_result = Some(0);

    let response = post_api_key(state(&repository), "Bearer valid-token", body).await;
    let data = body_json(response).await["data"].take();
    let result = data["created_at"]
        .as_str()
        .and_then(|text| text.parse::<Timestamp>().ok())
        .map(Timestamp::subsec_nanosecond);

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_name_the_content_type_as_the_invalid_parameter_when_the_request_has_no_json_content_type()
 {
    let repository = Arc::new(FakeApiKeyRepository::default());
    let request = Request::post(API_KEYS_PATH)
        .header(AUTHORIZATION, "Bearer valid-token")
        .body(Body::from(r#"{ "name": "CI pipeline" }"#))
        .expect("Given a hardcoded method, path, and header, building the request should always succeed");

    let expected_result = (StatusCode::BAD_REQUEST, json!("Content-Type"));

    let response = api::router(InternalDocs::Disabled, state(&repository))
        .oneshot(request)
        .await
        .expect("Given the router's infallible service, calling it should always succeed");
    let status = response.status();
    let problem = body_json(response).await;
    let result = (status, problem["errors"][0]["parameter"].clone());

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_say_the_body_cannot_be_read_when_the_body_exceeds_the_size_limit() {
    let repository = Arc::new(FakeApiKeyRepository::default());
    let body = format!(r#"{{ "name": "{}" }}"#, "a".repeat(3 * 1024 * 1024));

    let expected_result = (
        StatusCode::BAD_REQUEST,
        json!("cannot be read in full, or is larger than 2 MB"),
    );

    let response = post_api_key(state(&repository), "Bearer valid-token", &body).await;
    let status = response.status();
    let problem = body_json(response).await;
    let result = (status, problem["errors"][0]["reason"].clone());

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_409_api_key_limit_reached_when_the_account_holds_ten_active_keys() {
    let repository = Arc::new(FakeApiKeyRepository::default());
    for number in 1..=10 {
        repository
            .persist(stored_key(number))
            .await
            .expect("Given fewer than 10 active keys of the account, the persist should succeed");
    }
    let body = r#"{ "name": "Eleventh key" }"#;

    let expected_result = (StatusCode::CONFLICT, json!("api_key_limit_reached"));

    let response = post_api_key(state(&repository), "Bearer valid-token", body).await;
    let result = status_and_code(response).await;

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_409_api_key_name_taken_when_an_active_key_has_the_name() {
    let repository = repository_with(vec![stored_key(1)]).await;
    let body = r#"{ "name": "key 1 " }"#;

    let expected_result = (StatusCode::CONFLICT, json!("api_key_name_taken"));

    let response = post_api_key(state(&repository), "Bearer valid-token", body).await;
    let result = status_and_code(response).await;

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_400_invalid_parameter_problem_when_the_name_is_empty() {
    let repository = Arc::new(FakeApiKeyRepository::default());
    let body = r#"{ "name": "" }"#;

    let expected_result = json!({
        "type": "/errors/invalid_parameter",
        "title": "Invalid parameter",
        "status": 400,
        "detail": "1 parameter is invalid.",
        "code": "invalid_parameter",
        "errors": [
            { "parameter": "name", "reason": "must hold 1 to 100 characters and no control characters" }
        ],
    });

    let response = post_api_key(state(&repository), "Bearer valid-token", body).await;
    let mut problem = body_json(response).await;
    // The request ID is random, so the test leaves it out.
    problem
        .as_object_mut()
        .expect("Given a problem body, it should always be an object")
        .remove("request_id");
    let result = problem;

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_name_the_body_as_the_invalid_parameter_when_the_body_is_not_json() {
    let repository = Arc::new(FakeApiKeyRepository::default());
    let body = "name=CI";

    let expected_result = (StatusCode::BAD_REQUEST, json!("body"));

    let response = post_api_key(state(&repository), "Bearer valid-token", body).await;
    let status = response.status();
    let problem = body_json(response).await;
    let result = (status, problem["errors"][0]["parameter"].clone());

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_403_login_required_when_the_credential_is_an_api_key() {
    let repository = Arc::new(FakeApiKeyRepository::default());
    let authorization = format!("Bearer {API_KEY}");
    let body = r#"{ "name": "CI pipeline" }"#;

    let expected_result = (StatusCode::FORBIDDEN, json!("login_required"));

    let response = post_api_key(state(&repository), &authorization, body).await;
    let result = status_and_code(response).await;

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_501_not_implemented_when_creating_and_the_state_holds_no_key_store() {
    let state = state_without_key_store();
    let body = r#"{ "name": "CI pipeline" }"#;

    let expected_result = (StatusCode::NOT_IMPLEMENTED, json!("not_implemented"));

    let response = post_api_key(state, "Bearer valid-token", body).await;
    let result = status_and_code(response).await;

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_list_the_keys_newest_first_without_a_digest_for_the_account_of_the_login_token() {
    let revoked_key = ApiKeyRecord {
        revoked_at: Some(
            Timestamp::from_second(250)
                .expect("Given a small number of seconds, the timestamp should always be in range"),
        ),
        ..stored_key_of(2, account_id(), 200)
    };
    let other_account = AccountId::from_uuid(Uuid::from_u128(2));
    let used_key = ApiKeyRecord {
        last_used_at: Some(
            Timestamp::from_second(150)
                .expect("Given a small number of seconds, the timestamp should always be in range"),
        ),
        ..stored_key_of(1, account_id(), 100)
    };
    let repository = repository_with(vec![
        used_key,
        revoked_key,
        stored_key_of(3, other_account, 300),
    ])
    .await;

    let expected_result = json!([
        {
            "key_id": "00000000-0000-0000-0000-000000000002",
            "name": "Key 2",
            "display_prefix": "ak_test_abcd",
            "environment": "test",
            "created_at": "1970-01-01T00:03:20Z",
            "last_used_at": null,
            "revoked_at": "1970-01-01T00:04:10Z",
        },
        {
            "key_id": "00000000-0000-0000-0000-000000000001",
            "name": "Key 1",
            "display_prefix": "ak_test_abcd",
            "environment": "test",
            "created_at": "1970-01-01T00:01:40Z",
            "last_used_at": "1970-01-01T00:02:30Z",
            "revoked_at": null,
        },
    ]);

    let response = get_api_keys(state(&repository), "Bearer valid-token").await;
    let result = body_json(response).await["data"].take();

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_403_login_required_when_an_api_key_lists_the_keys() {
    let repository = Arc::new(FakeApiKeyRepository::default());
    let authorization = format!("Bearer {API_KEY}");

    let expected_result = (StatusCode::FORBIDDEN, json!("login_required"));

    let response = get_api_keys(state(&repository), &authorization).await;
    let result = status_and_code(response).await;

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_204_when_revoking_an_active_key_of_the_account() {
    let repository = repository_with(vec![stored_key(1)]).await;
    let key_id = "00000000-0000-0000-0000-000000000001";

    let expected_result = StatusCode::NO_CONTENT;

    let response = post_revoke(state(&repository), "Bearer valid-token", key_id).await;
    let result = response.status();

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_store_the_key_as_revoked_when_revoking_an_active_key_of_the_account() {
    let repository = repository_with(vec![stored_key(1)]).await;
    let key_id = "00000000-0000-0000-0000-000000000001";

    let expected_result = Some(false);

    post_revoke(state(&repository), "Bearer valid-token", key_id).await;
    let result = repository
        .get(Sha256Digest::of("ak_test_key_1"))
        .await
        .expect("Given the in-memory fake, the read should always succeed")
        .map(|record| record.is_active());

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_204_when_revoking_a_revoked_key_of_the_account() {
    let revoked_key = ApiKeyRecord {
        revoked_at: Some(Timestamp::UNIX_EPOCH),
        ..stored_key(1)
    };
    let repository = repository_with(vec![revoked_key]).await;
    let key_id = "00000000-0000-0000-0000-000000000001";

    let expected_result = StatusCode::NO_CONTENT;

    let response = post_revoke(state(&repository), "Bearer valid-token", key_id).await;
    let result = response.status();

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_404_api_key_not_found_when_revoking_the_key_of_another_account() {
    let other_account = AccountId::from_uuid(Uuid::from_u128(2));
    let repository = repository_with(vec![stored_key_of(1, other_account, 0)]).await;
    let key_id = "00000000-0000-0000-0000-000000000001";

    let expected_result = (StatusCode::NOT_FOUND, json!("api_key_not_found"));

    let response = post_revoke(state(&repository), "Bearer valid-token", key_id).await;
    let result = status_and_code(response).await;

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_404_api_key_not_found_when_revoking_an_unknown_key() {
    let repository = Arc::new(FakeApiKeyRepository::default());
    let key_id = "00000000-0000-0000-0000-000000000099";

    let expected_result = (StatusCode::NOT_FOUND, json!("api_key_not_found"));

    let response = post_revoke(state(&repository), "Bearer valid-token", key_id).await;
    let result = status_and_code(response).await;

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_400_invalid_parameter_when_the_key_id_is_not_a_uuid() {
    let repository = Arc::new(FakeApiKeyRepository::default());
    let key_id = "not-a-uuid";

    let expected_result = (StatusCode::BAD_REQUEST, json!("key_id"));

    let response = post_revoke(state(&repository), "Bearer valid-token", key_id).await;
    let status = response.status();
    let problem = body_json(response).await;
    let result = (status, problem["errors"][0]["parameter"].clone());

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_403_login_required_when_an_api_key_revokes_a_key() {
    let repository = repository_with(vec![stored_key(1)]).await;
    let authorization = format!("Bearer {API_KEY}");
    let key_id = "00000000-0000-0000-0000-000000000001";

    let expected_result = (StatusCode::FORBIDDEN, json!("login_required"));

    let response = post_revoke(state(&repository), &authorization, key_id).await;
    let result = status_and_code(response).await;

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_list_no_keys_when_the_account_has_no_keys() {
    let other_account = AccountId::from_uuid(Uuid::from_u128(2));
    let repository = repository_with(vec![stored_key_of(1, other_account, 0)]).await;

    let expected_result = json!([]);

    let response = get_api_keys(state(&repository), "Bearer valid-token").await;
    let result = body_json(response).await["data"].take();

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_count_one_call_when_a_login_token_lists_the_keys() {
    let quota_store = Arc::new(FakeQuotaStore::new(FakeClock::default()));
    let state = state_with_quota_store(Arc::clone(&quota_store)).with_api_keys(ApiKeys::new(
        Arc::new(FakeApiKeyRepository::default()),
        KeyEnvironment::Test,
    ));

    let expected_result = (StatusCode::OK, 1);

    let response = get_api_keys(state, "Bearer valid-token").await;
    let result = (response.status(), quota_store.consumes());

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_501_not_implemented_when_listing_and_the_state_holds_no_key_store() {
    let state = state_without_key_store();

    let expected_result = (StatusCode::NOT_IMPLEMENTED, json!("not_implemented"));

    let response = get_api_keys(state, "Bearer valid-token").await;
    let result = status_and_code(response).await;

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_501_not_implemented_when_revoking_and_the_state_holds_no_key_store() {
    let state = state_without_key_store();
    let key_id = "not-a-uuid";

    let expected_result = (StatusCode::NOT_IMPLEMENTED, json!("not_implemented"));

    let response = post_revoke(state, "Bearer valid-token", key_id).await;
    let result = status_and_code(response).await;

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_400_invalid_parameter_when_the_key_id_is_not_utf_8() {
    let repository = Arc::new(FakeApiKeyRepository::default());
    let key_id = "%FF";

    let expected_result = (StatusCode::BAD_REQUEST, json!("key_id"));

    let response = post_revoke(state(&repository), "Bearer valid-token", key_id).await;
    let status = response.status();
    let problem = body_json(response).await;
    let result = (status, problem["errors"][0]["parameter"].clone());

    assert_eq!(result, expected_result);
}

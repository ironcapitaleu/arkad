//! # Account Usage Integration Tests
//!
//! Sends requests to `GET /v1/account/usage` through the router of the crate. A `FakeTokenVerifier`
//! checks the login tokens, a `FakeAccountPlanRepository` holds the plans, a `FakeQuotaStore`
//! counts and lists the calls, and a `FakeSourceUsageStore` counts them per source.
//!
//! ## External Dependencies
//!
//! - None. The tests run in memory.

use std::num::NonZeroU32;
use std::sync::Arc;

use api::AppState;
use api::config::InternalDocs;
use api::routes::v1::account::ApiKeys;
use api::shared::account_id::AccountId;
use api::shared::api_key_id::ApiKeyId;
use api::shared::api_key_name::ApiKeyName;
use api::shared::api_key_record::ApiKeyRecord;
use api::shared::call_source::CallSource;
use api::shared::channel::Channel;
use api::shared::counted_call::CountedCall;
use api::shared::key_environment::KeyEnvironment;
use api::shared::quota::QuotaRequest;
use api::tests::fixtures::fake_account_plan_repository::FakeAccountPlanRepository;
use api::tests::fixtures::fake_api_key_repository::FakeApiKeyRepository;
use api::tests::fixtures::fake_quota_store::{FakeClock, FakeQuotaStore};
use api::tests::fixtures::fake_source_usage_store::FakeSourceUsageStore;
use api::tests::fixtures::fake_token_verifier::FakeTokenVerifier;
use api::tests::fixtures::sample_plan_limits::sample_plan_limits;
use api::traits::quota_store::QuotaStore;
use api::traits::source_usage_store::SourceUsageStore;
use api::traits::token_verifier::VerifiedToken;
use axum::body::Body;
use axum::http::header::AUTHORIZATION;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use jiff::civil::Date;
use jiff::tz::Offset;
use jiff::{Timestamp, ToSpan};
use pretty_assertions::assert_eq;
use serde_json::{Value, json};
use storage::{Sha256Digest, WriteRepository};
use tower::ServiceExt;
use uuid::Uuid;

const LOGIN_TOKEN: &str = "valid-token";
/// The login token that an OAuth client, such as an AI client, got for the account.
const OAUTH_TOKEN: &str = "oauth-token";
const API_KEY: &str = "ak_test_003aUlTJC7tjlCTQj2uNU3MFagCXG9LRKRcwGkBIDlf_0gEjkX";

const fn account_id() -> AccountId {
    AccountId::from_uuid(Uuid::from_u128(1))
}

/// Returns a store whose clock shows the current time.
fn quota_store() -> Arc<FakeQuotaStore> {
    let clock = FakeClock::default();
    clock.set(Timestamp::now());
    Arc::new(FakeQuotaStore::new(clock))
}

/// Returns a state that counts calls in `store`, and holds no store of the usage or of the keys.
fn state_without_history(store: &Arc<FakeQuotaStore>) -> AppState {
    let login_token = VerifiedToken {
        account_id: account_id(),
        session_id: "session-1".to_owned(),
        expires_at: Timestamp::MAX,
        oauth_client_id: None,
    };
    let oauth_token = VerifiedToken {
        oauth_client_id: Some("client-1".to_owned()),
        ..login_token.clone()
    };
    let verifier = FakeTokenVerifier::default()
        .accepting(LOGIN_TOKEN, login_token)
        .accepting(OAUTH_TOKEN, oauth_token);
    AppState::new(Arc::new(verifier), sample_plan_limits())
        .with_account_plans(Arc::new(FakeAccountPlanRepository::default()))
        .with_quota_store(Arc::clone(store) as _)
}

fn state(store: &Arc<FakeQuotaStore>) -> AppState {
    state_without_history(store)
        .with_usage_history(Arc::clone(store) as _)
        .with_source_usage_store(Arc::new(FakeSourceUsageStore::default()))
        .with_api_keys(no_keys())
}

/// Returns the setup of the key routes with a store that holds no key.
fn no_keys() -> ApiKeys {
    ApiKeys::new(
        Arc::new(FakeApiKeyRepository::default()),
        KeyEnvironment::Test,
    )
}

/// Returns an active key of the account with the name `laptop`.
fn laptop_key() -> ApiKeyRecord {
    ApiKeyRecord {
        key_id: ApiKeyId::from_uuid(Uuid::from_u128(7)),
        account_id: account_id(),
        name: ApiKeyName::new("laptop")
            .expect("Given a short hardcoded name, the creation should always succeed"),
        digest: Sha256Digest::of("ak_test_key_7"),
        display_prefix: "ak_test_abcd".to_owned(),
        environment: KeyEnvironment::Test,
        created_at: Timestamp::UNIX_EPOCH,
        last_used_at: None,
        revoked_at: None,
    }
}

/// Returns an allowed call of the account from `source` on `day`.
const fn counted_call(source: CallSource, day: Date) -> CountedCall {
    CountedCall {
        account_id: account_id(),
        source,
        day,
        weight: 1,
        rejected_by: None,
    }
}

/// Returns the UTC day that is `days` days before today.
fn days_ago(days: i64) -> Date {
    Offset::UTC
        .to_datetime(Timestamp::now())
        .date()
        .saturating_sub(days.days())
}

/// Returns the status and the body of a request with `credential`.
async fn get_usage(state: AppState, credential: &str) -> (StatusCode, Value) {
    let request = Request::get("/v1/account/usage")
        .header(AUTHORIZATION, format!("Bearer {credential}"))
        .body(Body::empty())
        .expect("Given a hardcoded path and header, building the request should always succeed");
    let response = api::router(InternalDocs::Disabled, state)
        .oneshot(request)
        .await
        .expect("Given the router's infallible service, calling it should always succeed");
    let status = response.status();
    let body = response
        .into_body()
        .collect()
        .await
        .expect("Given a body in memory, reading it should always succeed")
        .to_bytes();
    let body = serde_json::from_slice(&body)
        .expect("Given a route that answers JSON, parsing the body should always succeed");
    (status, body)
}

/// Returns the calls of all days, or `None` if the body lists no days. A test that reads one day
/// fails if the day changes during it.
fn total_calls(body: &Value) -> Option<u64> {
    let days = body["data"]["days"].as_array()?;
    days.iter().map(|day| day["calls"].as_u64()).sum()
}

/// The sample limits give the plan Free 11 calls a day and 2 a minute with an API key.
#[tokio::test]
async fn should_return_the_api_calls_of_30_days_and_the_limits_for_a_login_token() {
    let store = quota_store();
    let api_call = QuotaRequest {
        account_id: account_id(),
        channel: Channel::ApiKey,
        weight: NonZeroU32::MIN,
        daily_limit: 11,
        minute_limit: 2,
    };
    store
        .consume(api_call)
        .await
        .expect("Given a store that can write, the count should always succeed");

    let expected_result = json!({
        "days": 30, "calls": 1, "daily_limit": 11, "minute_limit": 2
    });

    let (_, body) = get_usage(state(&store), LOGIN_TOKEN).await;
    let data = &body["data"];
    let result = json!({
        "days": data["days"].as_array().map(Vec::len),
        "calls": total_calls(&body),
        "daily_limit": data["daily_limit"],
        "minute_limit": data["minute_limit"],
    });

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_not_count_as_an_api_call_when_the_website_reads_the_usage() {
    let store = quota_store();
    let _first_read = get_usage(state(&store), LOGIN_TOKEN).await;

    let expected_result = Some(0);

    let (_, body) = get_usage(state(&store), LOGIN_TOKEN).await;
    let result = total_calls(&body);

    assert_eq!(result, expected_result);
}

/// The counts are 1 day before today, so they stay in the 30 days, and `calls_today` stays 0, if the
/// day changes during the test.
#[tokio::test]
async fn should_return_the_calls_per_key_and_of_the_connected_apps_when_both_have_calls() {
    let store = quota_store();
    let keys = FakeApiKeyRepository::default();
    keys.persist(laptop_key())
        .await
        .expect("Given a repository without keys, the persist should always succeed");
    let source_usage_store = Arc::new(FakeSourceUsageStore::default());
    let laptop = CallSource::ApiKey(laptop_key().key_id);
    for source in [laptop, laptop, CallSource::ConnectedApp] {
        source_usage_store
            .count(counted_call(source, days_ago(1)))
            .await
            .expect("Given a store that can write, the count should always succeed");
    }
    let state = state(&store)
        .with_source_usage_store(source_usage_store)
        .with_api_keys(ApiKeys::new(Arc::new(keys), KeyEnvironment::Test));

    let expected_result = json!([
        {
            "kind": "api_key",
            "key_id": "00000000-0000-0000-0000-000000000007",
            "name": "laptop",
            "is_revoked": false,
            "calls_today": 0,
            "calls": 2,
            "rejected_by_daily_limit": 0,
            "rejected_by_minute_limit": 0,
        },
        {
            "kind": "connected_apps",
            "key_id": null,
            "name": null,
            "is_revoked": false,
            "calls_today": 0,
            "calls": 1,
            "rejected_by_daily_limit": 0,
            "rejected_by_minute_limit": 0,
        },
    ]);

    let (_, body) = get_usage(state, LOGIN_TOKEN).await;
    let result = body["data"]["sources"].clone();

    assert_eq!(result, expected_result);
}

/// The two counts are 1 and 2 days before today, so both stay in the 30 days if the day changes during
/// the test.
#[tokio::test]
async fn should_return_the_first_day_with_a_count_when_sources_have_counts_on_two_days() {
    let store = quota_store();
    let source_usage_store = Arc::new(FakeSourceUsageStore::default());
    let first_day = days_ago(2);
    for day in [days_ago(1), first_day] {
        source_usage_store
            .count(counted_call(CallSource::ConnectedApp, day))
            .await
            .expect("Given a store that can write, the count should always succeed");
    }
    let state = state(&store).with_source_usage_store(source_usage_store);

    let expected_result = json!(first_day.to_string());

    let (_, body) = get_usage(state, LOGIN_TOKEN).await;
    let result = body["data"]["sources_since"].clone();

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_count_no_source_when_the_website_reads_the_usage() {
    let store = quota_store();
    let source_usage_store = Arc::new(FakeSourceUsageStore::default());
    let state = state(&store).with_source_usage_store(Arc::clone(&source_usage_store) as _);

    let expected_result = (StatusCode::OK, Ok(Vec::new()));

    let (status, _) = get_usage(state, LOGIN_TOKEN).await;
    let counts = source_usage_store.list_since(account_id(), Date::MIN).await;
    let result = (status, counts);

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_403_login_required_when_the_credential_is_an_api_key() {
    let store = quota_store();

    let expected_result = (StatusCode::FORBIDDEN, json!("login_required"));

    let (status, body) = get_usage(state(&store), API_KEY).await;
    let result = (status, body["code"].clone());

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_401_invalid_credentials_when_an_oauth_client_reads_the_usage() {
    let store = quota_store();

    let expected_result = (StatusCode::UNAUTHORIZED, json!("invalid_credentials"));

    let (status, body) = get_usage(state(&store), OAUTH_TOKEN).await;
    let result = (status, body["code"].clone());

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_501_not_implemented_when_the_state_holds_no_usage_history() {
    let store = quota_store();
    let state = state_without_history(&store)
        .with_source_usage_store(Arc::new(FakeSourceUsageStore::default()))
        .with_api_keys(no_keys());

    let expected_result = (StatusCode::NOT_IMPLEMENTED, json!("not_implemented"));

    let (status, body) = get_usage(state, LOGIN_TOKEN).await;
    let result = (status, body["code"].clone());

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_501_not_implemented_when_the_state_holds_no_source_usage_store() {
    let store = quota_store();
    let state = state_without_history(&store)
        .with_usage_history(Arc::clone(&store) as _)
        .with_api_keys(no_keys());

    let expected_result = (StatusCode::NOT_IMPLEMENTED, json!("not_implemented"));

    let (status, body) = get_usage(state, LOGIN_TOKEN).await;
    let result = (status, body["code"].clone());

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_501_not_implemented_when_the_state_holds_no_api_keys() {
    let store = quota_store();
    let state = state_without_history(&store)
        .with_usage_history(Arc::clone(&store) as _)
        .with_source_usage_store(Arc::new(FakeSourceUsageStore::default()));

    let expected_result = (StatusCode::NOT_IMPLEMENTED, json!("not_implemented"));

    let (status, body) = get_usage(state, LOGIN_TOKEN).await;
    let result = (status, body["code"].clone());

    assert_eq!(result, expected_result);
}

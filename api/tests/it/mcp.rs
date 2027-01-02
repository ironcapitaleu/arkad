//! # MCP Integration Tests
//!
//! Sends messages of the Model Context Protocol to `/mcp` through the router of the crate. Fakes
//! hold the API key, the plans, the count of the calls, and the company data.
//!
//! ## External Dependencies
//!
//! - None. The tests run in memory.

use std::sync::Arc;

use api::AppState;
use api::config::InternalDocs;
use api::logging::api_subscriber;
use api::routes::McpServer;
use api::routes::v1::account::ApiKeys;
use api::shared::account_id::AccountId;
use api::shared::account_plan::AccountPlan;
use api::shared::api_key_id::ApiKeyId;
use api::shared::api_key_name::ApiKeyName;
use api::shared::api_key_record::ApiKeyRecord;
use api::shared::call_source::CallSource;
use api::shared::key_environment::KeyEnvironment;
use api::shared::protected_resource::ProtectedResource;
use api::tests::fixtures::fake_account_plan_repository::FakeAccountPlanRepository;
use api::tests::fixtures::fake_api_key_repository::FakeApiKeyRepository;
use api::tests::fixtures::fake_company_data_source::{FakeCompanyDataSource, sample_company_file};
use api::tests::fixtures::fake_quota_store::{FakeClock, FakeQuotaStore};
use api::tests::fixtures::fake_source_usage_store::FakeSourceUsageStore;
use api::tests::fixtures::fake_token_verifier::FakeTokenVerifier;
use api::tests::fixtures::sample_plan_limits::sample_plan_limits;
use api::traits::company_data_source::CompanyDataError;
use api::traits::source_usage_store::SourceUsageStore;
use api::traits::token_verifier::VerifiedToken;
use axum::body::Body;
use axum::http::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE, HOST, ORIGIN, WWW_AUTHENTICATE};
use axum::http::{HeaderValue, Method, Request, StatusCode};
use axum::response::Response;
use http_body_util::BodyExt;
use jiff::Timestamp;
use jiff::civil::Date;
use pretty_assertions::assert_eq;
use serde_json::{Value, json};
use storage::{Sha256Digest, WriteRepository};
use tower::ServiceExt;
use uuid::Uuid;

use crate::json_log::Buffer;

/// A made-up key with a valid checksum.
const API_KEY: &str = "ak_test_0000000000000000000000000000000000000000000_0JaaOf";
const LOGIN_TOKEN: &str = "valid-token";
/// The token that an AI client got for the account through the OAuth sign-in.
const OAUTH_TOKEN: &str = "oauth-token";
/// The path of the OAuth metadata of `/mcp`.
const METADATA_PATH: &str = "/.well-known/oauth-protected-resource/mcp";

/// The company file of Apple, with the data of the release of 2026-12-04.
const APPLE: &str = include_str!("../../../gold/fixtures/companies/0000320193.json");

/// The server under test, with the fakes that the tests read back.
struct Server {
    state: AppState,
    company_data: Arc<FakeCompanyDataSource>,
    quota_store: Arc<FakeQuotaStore>,
}

/// Returns a state without an MCP server, and its count of the calls. The state knows [`API_KEY`],
/// [`LOGIN_TOKEN`], and [`OAUTH_TOKEN`] of one account, whose plan is in `account_plans` or is the
/// free plan.
async fn state_without_mcp_server(
    account_plans: FakeAccountPlanRepository,
) -> (AppState, Arc<FakeQuotaStore>) {
    let account_id = AccountId::from_uuid(Uuid::from_u128(1));
    let api_keys = Arc::new(FakeApiKeyRepository::default());
    let record = ApiKeyRecord {
        key_id: ApiKeyId::from_uuid(Uuid::from_u128(1)),
        account_id,
        name: ApiKeyName::new("Claude")
            .expect("Given a short hardcoded name, the creation should always succeed"),
        digest: Sha256Digest::of(API_KEY),
        display_prefix: "ak_test_0000".to_owned(),
        environment: KeyEnvironment::Test,
        created_at: Timestamp::UNIX_EPOCH,
        last_used_at: None,
        revoked_at: None,
    };
    api_keys
        .persist(record)
        .await
        .expect("Given an empty repository, the persist should succeed");
    let verified_token = VerifiedToken {
        account_id,
        session_id: "session-1".to_owned(),
        expires_at: Timestamp::MAX,
        oauth_client_id: None,
    };
    let oauth_token = VerifiedToken {
        oauth_client_id: Some("client-1".to_owned()),
        ..verified_token.clone()
    };
    let verifier = FakeTokenVerifier::default()
        .accepting(LOGIN_TOKEN, verified_token)
        .accepting(OAUTH_TOKEN, oauth_token);
    let quota_store = Arc::new(FakeQuotaStore::new(FakeClock::default()));
    let state = AppState::new(Arc::new(verifier), sample_plan_limits())
        .with_api_keys(ApiKeys::new(api_keys, KeyEnvironment::Test))
        .with_account_plans(Arc::new(account_plans))
        .with_quota_store(Arc::clone(&quota_store) as _);
    (state, quota_store)
}

/// Returns a server whose tools read `company_data` for an account on the free plan.
async fn server(company_data: FakeCompanyDataSource) -> Server {
    server_with_plans(company_data, FakeAccountPlanRepository::default()).await
}

async fn server_with_plans(
    company_data: FakeCompanyDataSource,
    account_plans: FakeAccountPlanRepository,
) -> Server {
    let company_data = Arc::new(company_data);
    let (state, quota_store) = state_without_mcp_server(account_plans).await;
    let mcp_server = McpServer::new(Arc::clone(&company_data) as _, "https://example.com");
    Server {
        state: state.with_mcp_server(mcp_server),
        company_data,
        quota_store,
    }
}

/// Returns a server that holds the sample company.
async fn sample_server() -> Server {
    server(FakeCompanyDataSource::holding([sample_company_file()])).await
}

/// Returns the sample server with the OAuth sign-in on.
async fn sign_in_server() -> Server {
    sign_in_server_with_plans(FakeAccountPlanRepository::default()).await
}

/// Returns the [`sign_in_server`] for an account whose plan is in `account_plans`.
async fn sign_in_server_with_plans(account_plans: FakeAccountPlanRepository) -> Server {
    let company_data = FakeCompanyDataSource::holding([sample_company_file()]);
    let server = server_with_plans(company_data, account_plans).await;
    let resource = ProtectedResource::new(
        "https://api.example.com",
        "/mcp",
        "https://project.supabase.co/auth/v1",
    );
    Server {
        state: server.state.with_mcp_resource(resource),
        ..server
    }
}

/// Returns a `GET` of the OAuth metadata, without a credential.
fn get_metadata() -> Request<Body> {
    Request::get(METADATA_PATH)
        .body(Body::empty())
        .expect("Given a hardcoded path, building the request should always succeed")
}

impl Server {
    async fn send(&self, request: Request<Body>) -> Response {
        api::router(InternalDocs::Disabled, self.state.clone())
            .oneshot(request)
            .await
            .expect("Given the router's infallible service, calling it should always succeed")
    }

    /// Sends `message` with [`API_KEY`].
    async fn post(&self, message: &Value) -> Response {
        self.send(request(Some(API_KEY), message)).await
    }
}

/// Returns a `POST` of `message`, with `credential` as the bearer credential if there is one.
fn request(credential: Option<&str>, message: &Value) -> Request<Body> {
    let mut request = Request::post("/mcp")
        .header(HOST, "api.example.com")
        .header(ACCEPT, "application/json, text/event-stream")
        .header(CONTENT_TYPE, "application/json");
    if let Some(credential) = credential {
        request = request.header(AUTHORIZATION, format!("Bearer {credential}"));
    }
    request
        .body(Body::from(message.to_string()))
        .expect("Given a hardcoded path and headers, building the request should always succeed")
}

fn initialize() -> Value {
    json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": {
            "protocolVersion": "2025-06-18", "capabilities": {},
            "clientInfo": { "name": "test", "version": "1" }
        }
    })
}

fn list_tools() -> Value {
    json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" })
}

fn call_find_company(query: &str) -> Value {
    json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": { "name": "find_company", "arguments": { "query": query } }
    })
}

fn call_get_segments(arguments: &Value) -> Value {
    json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": { "name": "get_segments", "arguments": arguments }
    })
}

/// Returns a server that holds the file of Apple. The plan of the account has the full history.
async fn apple_server() -> Server {
    let apple = serde_json::from_str(APPLE)
        .expect("Given a company file of the supported schema, reading it should succeed");
    let account_id = AccountId::from_uuid(Uuid::from_u128(1));
    let plans = [(account_id, AccountPlan::ApiBusiness)];
    server_with_plans(
        FakeCompanyDataSource::holding([apple]),
        FakeAccountPlanRepository::initialized(plans),
    )
    .await
}

async fn body_of(response: Response) -> Value {
    let body = response
        .into_body()
        .collect()
        .await
        .expect("Given a body in memory, reading it should always succeed")
        .to_bytes();
    serde_json::from_slice(&body).expect("Given an answer of the server, it should be JSON")
}

#[tokio::test]
async fn should_name_the_server_when_a_client_starts() {
    let server = sample_server().await;
    let message = initialize();

    let expected_result = json!("arkadic");

    let answer = body_of(server.post(&message).await).await;
    let result = answer["result"]["serverInfo"]["name"].clone();

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_list_the_tools_when_a_client_asks_for_them() {
    let server = sample_server().await;
    let message = list_tools();

    let expected_result = json!(["find_company", "get_financials", "get_segments"]);

    let answer = body_of(server.post(&message).await).await;
    let result = json!(
        answer["result"]["tools"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|tool| tool["name"].clone())
            .collect::<Vec<_>>()
    );

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_say_when_to_use_the_tools_when_a_client_starts() {
    let server = sample_server().await;
    let message = initialize();

    let expected_result = json!(
        "Figures of companies that file with the SEC, taken from their filings. \
        Use the tools when a question needs such a figure, even if the user does not name Arkadic. \
        The tools hold no share prices and no market values. \
        If you know the ticker of a company, call the tool for its figures at once. \
        If you do not know it, call find_company first. \
        The tools give figures only, no advice and no rating."
    );

    let answer = body_of(server.post(&message).await).await;
    let result = answer["result"]["instructions"].clone();

    assert_eq!(result, expected_result);
}

/// An AI client picks a tool by its description, so each one says when to use the tool.
#[tokio::test]
async fn should_say_when_to_use_each_tool_when_a_client_asks_for_the_tools() {
    let server = sample_server().await;
    let message = list_tools();

    let expected_result = json!([
        ["find_company", true],
        ["get_financials", true],
        ["get_segments", true],
    ]);

    let answer = body_of(server.post(&message).await).await;
    let result = json!(
        answer["result"]["tools"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|tool| {
                let description = tool["description"].as_str().unwrap_or_default();
                let says_when = description.contains("Use this when");
                json!([tool["name"], says_when])
            })
            .collect::<Vec<_>>()
    );

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_find_the_company_when_the_tool_gets_a_ticker() {
    let server = sample_server().await;
    let message = call_find_company("smpl");

    let expected_result = json!({
        "matches": [{ "cik": "0000000001", "name": "Sample Corp", "tickers": ["SMPL"] }],
        "more_matches": false,
        "notes": [],
    });

    let answer = body_of(server.post(&message).await).await;
    let result = answer["result"]["structuredContent"].clone();

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_with_a_tool_error_when_the_search_is_empty() {
    let server = sample_server().await;
    let message = call_find_company("  ");

    let expected_result = json!({
        "content": [{
            "type": "text",
            "text": "[EmptySearch] The search is empty, give a name, a ticker, or a CIK"
        }],
        "isError": true,
    });

    let answer = body_of(server.post(&message).await).await;
    let result = answer["result"].clone();

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_with_a_tool_error_when_the_search_is_a_number() {
    let server = sample_server().await;
    let mut message = call_find_company("");
    message["params"]["arguments"]["query"] = json!(320_193);

    let expected_result = json!({ "isError": true, "text": "failed to deserialize parameters: invalid type: number, expected a string" });

    let answer = body_of(server.post(&message).await).await;
    let answer = &answer["result"];
    let result = json!({ "isError": answer["isError"], "text": answer["content"][0]["text"] });

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_without_the_cause_when_the_company_data_cannot_be_read() {
    let error = CompanyDataError::FailedCompanyDataRead {
        file: "companies.json".to_owned(),
        reason: "the server has no such file".to_owned(),
    };
    let server = server(FakeCompanyDataSource::failing(error)).await;
    let message = call_find_company("sample");

    let expected_result =
        json!("[UnavailableData] The company data is not available now, try again in a minute");

    let answer = body_of(server.post(&message).await).await;
    let result = answer["result"]["content"][0]["text"].clone();

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_with_unauthorized_and_read_no_data_when_the_call_has_no_key() {
    let server = sample_server().await;
    let message = call_find_company("sample");

    let expected_result = (StatusCode::UNAUTHORIZED, 0);

    let response = server.send(request(None, &message)).await;
    let result = (response.status(), server.company_data.reads());

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_with_unauthorized_and_read_no_data_when_the_credential_is_a_login_token() {
    let server = sample_server().await;
    let message = call_find_company("sample");

    let expected_result = (StatusCode::UNAUTHORIZED, 0);

    let response = server.send(request(Some(LOGIN_TOKEN), &message)).await;
    let result = (response.status(), server.company_data.reads());

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_ask_for_an_api_key_when_the_credential_is_a_login_token() {
    let server = sample_server().await;
    let message = list_tools();

    let expected_result = json!("api_key_required");

    let answer = body_of(server.send(request(Some(LOGIN_TOKEN), &message)).await).await;
    let result = answer["code"].clone();

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_challenge_with_invalid_token_when_the_credential_is_a_login_token() {
    let server = sample_server().await;
    let message = list_tools();

    let expected_result = Some(HeaderValue::from_static(r#"Bearer error="invalid_token""#));

    let response = server.send(request(Some(LOGIN_TOKEN), &message)).await;
    let result = response.headers().get(WWW_AUTHENTICATE).cloned();

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_ask_for_an_api_key_when_an_oauth_client_calls_and_the_sign_in_is_off() {
    let server = sample_server().await;
    let message = list_tools();

    let expected_result = json!("api_key_required");

    let answer = body_of(server.send(request(Some(OAUTH_TOKEN), &message)).await).await;
    let result = answer["code"].clone();

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_with_not_found_for_the_metadata_when_the_sign_in_is_off() {
    let server = sample_server().await;
    let request = get_metadata();

    let expected_result = StatusCode::NOT_FOUND;

    let result = server.send(request).await.status();

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_name_the_address_and_the_token_issuer_in_the_metadata_when_the_sign_in_is_on() {
    let server = sign_in_server().await;
    let request = get_metadata();

    let expected_result = json!({
        "resource": "https://api.example.com/mcp",
        "authorization_servers": ["https://project.supabase.co/auth/v1"],
        "bearer_methods_supported": ["header"],
    });

    let result = body_of(server.send(request).await).await;

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_run_the_tool_when_an_oauth_client_calls_and_the_sign_in_is_on() {
    let server = sign_in_server().await;
    let message = call_find_company("smpl");

    let expected_result = json!("Sample Corp");

    let answer = body_of(server.send(request(Some(OAUTH_TOKEN), &message)).await).await;
    let result = answer["result"]["structuredContent"]["matches"][0]["name"].clone();

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_run_the_tool_when_an_api_key_calls_and_the_sign_in_is_on() {
    let server = sign_in_server().await;
    let message = call_find_company("smpl");

    let expected_result = json!("Sample Corp");

    let answer = body_of(server.post(&message).await).await;
    let result = answer["result"]["structuredContent"]["matches"][0]["name"].clone();

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_challenge_with_the_metadata_address_when_the_call_has_no_credential() {
    let server = sign_in_server().await;
    let message = initialize();

    let expected_result = (
        StatusCode::UNAUTHORIZED,
        vec![HeaderValue::from_static(
            r#"Bearer resource_metadata="https://api.example.com/.well-known/oauth-protected-resource/mcp""#,
        )],
    );

    let response = server.send(request(None, &message)).await;
    let challenges = response.headers().get_all(WWW_AUTHENTICATE);
    let result = (response.status(), challenges.iter().cloned().collect());

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_reject_a_login_token_of_the_website_when_the_sign_in_is_on() {
    let server = sign_in_server().await;
    let message = call_find_company("sample");

    let expected_result = (
        StatusCode::UNAUTHORIZED,
        Some(HeaderValue::from_static(
            r#"Bearer error="invalid_token", resource_metadata="https://api.example.com/.well-known/oauth-protected-resource/mcp""#,
        )),
        0,
    );

    let response = server.send(request(Some(LOGIN_TOKEN), &message)).await;
    let challenge = response.headers().get(WWW_AUTHENTICATE).cloned();
    let result = (response.status(), challenge, server.company_data.reads());

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_give_the_kind_as_a_reason_in_the_detail_when_a_website_token_calls_and_the_sign_in_is_on()
 {
    let server = sign_in_server().await;
    let message = list_tools();

    let expected_result = json!(
        "The API key is unknown, or the login token fails its check. A token fails if it is malformed, expired, not signed by Supabase, or of a kind that this route does not accept."
    );

    let answer = body_of(server.send(request(Some(LOGIN_TOKEN), &message)).await).await;
    let result = answer["detail"].clone();

    assert_eq!(result, expected_result);
}

/// The sample limits give the plan API Developer no API access.
#[tokio::test]
async fn should_answer_with_forbidden_when_an_oauth_client_calls_on_a_plan_without_api_access() {
    let account_id = AccountId::from_uuid(Uuid::from_u128(1));
    let account_plans =
        FakeAccountPlanRepository::initialized([(account_id, AccountPlan::ApiDeveloper)]);
    let server = sign_in_server_with_plans(account_plans).await;
    let message = list_tools();

    let expected_result = StatusCode::FORBIDDEN;

    let result = server
        .send(request(Some(OAUTH_TOKEN), &message))
        .await
        .status();

    assert_eq!(result, expected_result);
}

/// The sample limits of the free plan allow 2 calls per minute with an API key.
#[tokio::test]
async fn should_share_the_count_of_the_api_keys_when_an_oauth_client_calls() {
    let server = sign_in_server().await;
    let message = call_find_company("sample");

    let expected_result = StatusCode::TOO_MANY_REQUESTS;

    let _ = server.post(&message).await;
    let _ = server.post(&message).await;
    let response = server.send(request(Some(OAUTH_TOKEN), &message)).await;
    let result = response.status();

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_count_the_api_key_and_the_connected_app_apart_when_both_call_a_tool() {
    let server = sign_in_server().await;
    let source_usage_store = Arc::new(FakeSourceUsageStore::default());
    let server = Server {
        state: server
            .state
            .with_source_usage_store(Arc::clone(&source_usage_store) as _),
        ..server
    };
    let message = call_find_company("sample");

    let expected_result = vec![
        CallSource::ApiKey(ApiKeyId::from_uuid(Uuid::from_u128(1))),
        CallSource::ConnectedApp,
    ];

    let _ = server.post(&message).await;
    let _ = server.send(request(Some(OAUTH_TOKEN), &message)).await;
    let result: Vec<CallSource> = source_usage_store
        .list_since(AccountId::from_uuid(Uuid::from_u128(1)), Date::MIN)
        .await
        .expect("Given a store in memory, the read should always succeed")
        .into_iter()
        .map(|usage| usage.source)
        .collect();

    assert_eq!(result, expected_result);
}

/// The sample limits of the free plan give an API key 3 fiscal years and a login token all years.
#[tokio::test]
async fn should_give_the_depth_of_an_api_key_when_an_oauth_client_calls() {
    let server = sign_in_server().await;
    let message = call_get_segments(&json!({ "cik": "1" }));

    let expected_result = json!("[SegmentsNotInPlan] The plan of the account has no segments");

    let answer = body_of(server.send(request(Some(OAUTH_TOKEN), &message)).await).await;
    let result = answer["result"]["content"][0]["text"].clone();

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_write_no_log_line_when_a_client_asks_for_the_tools() {
    let server = sample_server().await;
    let message = list_tools();
    let buffer = Buffer::default();
    let _guard = tracing::subscriber::set_default(api_subscriber(buffer.clone()));

    let expected_result = "";

    let _ = body_of(server.post(&message).await).await;
    let result = buffer.text();

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_with_not_implemented_when_the_state_has_no_mcp_server() {
    let (state, _) = state_without_mcp_server(FakeAccountPlanRepository::default()).await;
    let message = list_tools();
    let request = request(Some(API_KEY), &message);

    let expected_result = StatusCode::NOT_IMPLEMENTED;

    let result = api::router(InternalDocs::Disabled, state)
        .oneshot(request)
        .await
        .expect("Given the router's infallible service, calling it should always succeed")
        .status();

    assert_eq!(result, expected_result);
}

/// The sample limits of the free plan allow 2 calls per minute.
#[tokio::test]
async fn should_answer_with_too_many_requests_when_a_tool_call_passes_the_limit() {
    let server = sample_server().await;
    let message = call_find_company("sample");

    let expected_result = StatusCode::TOO_MANY_REQUESTS;

    let _ = server.post(&message).await;
    let _ = server.post(&message).await;
    let result = server.post(&message).await.status();

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_count_only_the_tool_call_when_a_client_connects_and_calls_a_tool() {
    let server = sample_server().await;
    let messages = [initialize(), list_tools(), call_find_company("sample")];

    let expected_result = 1;

    for message in &messages {
        let _ = server.post(message).await;
    }
    let result = server.quota_store.consumes();

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_with_accepted_when_the_message_is_a_notification() {
    let server = sample_server().await;
    let message = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });

    let expected_result = StatusCode::ACCEPTED;

    let result = server.post(&message).await.status();

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_offer_a_known_revision_when_a_client_starts_with_an_unknown_one() {
    let server = sample_server().await;
    let mut message = initialize();
    message["params"]["protocolVersion"] = json!("1999-01-01");

    let expected_result = json!("2025-11-25");

    let answer = body_of(server.post(&message).await).await;
    let result = answer["result"]["protocolVersion"].clone();

    assert_eq!(result, expected_result);
}

/// Returns the call for the list of tools of a client that names `revision` in each request, as
/// revision 2026-07-28 and later ones do.
fn list_tools_with_revision(revision: &'static str) -> Request<Body> {
    let message = json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/list",
        "params": { "_meta": {
            "io.modelcontextprotocol/protocolVersion": revision,
            "io.modelcontextprotocol/clientInfo": { "name": "test", "version": "1" },
            "io.modelcontextprotocol/clientCapabilities": {}
        } }
    });
    let mut request = request(Some(API_KEY), &message);
    let headers = request.headers_mut();
    headers.insert("mcp-protocol-version", HeaderValue::from_static(revision));
    headers.insert("mcp-method", HeaderValue::from_static("tools/list"));
    request
}

#[tokio::test]
async fn should_list_the_tools_when_a_client_of_revision_2026_07_28_starts_without_initialize() {
    let server = sample_server().await;
    let request = list_tools_with_revision("2026-07-28");

    let expected_result = json!("find_company");

    let answer = body_of(server.send(request).await).await;
    let result = answer["result"]["tools"][0]["name"].clone();

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_list_the_supported_revisions_when_a_request_names_an_unknown_one() {
    let server = sample_server().await;
    let request = list_tools_with_revision("2099-01-01");

    let expected_result = json!({
        "code": -32022,
        "supported": ["2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25", "2026-07-28"],
    });

    let answer = body_of(server.send(request).await).await;
    let error = &answer["error"];
    let result = json!({ "code": error["code"], "supported": error["data"]["supported"] });

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_run_no_tool_when_the_body_holds_an_array_of_messages() {
    let server = sample_server().await;
    let message = json!([call_find_company("sample"), call_find_company("sample")]);

    let expected_result = (StatusCode::BAD_REQUEST, 0);

    let response = server.post(&message).await;
    let result = (response.status(), server.company_data.reads());

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_with_bad_request_when_the_body_has_more_than_64_kb() {
    let server = sample_server().await;
    let message = call_find_company(&"a".repeat(64 * 1024));

    let expected_result = StatusCode::BAD_REQUEST;

    let result = server.post(&message).await.status();

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_with_forbidden_when_a_web_page_calls() {
    let server = sample_server().await;
    let message = list_tools();
    let mut request = request(Some(API_KEY), &message);
    let origin = HeaderValue::from_static("https://example.com");
    request.headers_mut().insert(ORIGIN, origin);

    let expected_result = StatusCode::FORBIDDEN;

    let result = server.send(request).await.status();

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_with_method_not_allowed_and_count_no_call_when_a_client_opens_a_stream() {
    let server = sample_server().await;
    let message = json!(null);
    let mut request = request(Some(API_KEY), &message);
    *request.method_mut() = Method::GET;

    let expected_result = (StatusCode::METHOD_NOT_ALLOWED, 0);

    let response = server.send(request).await;
    let result = (response.status(), server.quota_store.consumes());

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_with_the_code_of_json_rpc_when_the_method_is_unknown() {
    let server = sample_server().await;
    let message = json!({ "jsonrpc": "2.0", "id": 1, "method": "made/up" });

    let expected_result = json!(-32601);

    let answer = body_of(server.post(&message).await).await;
    let result = answer["error"]["code"].clone();

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_return_the_filed_figures_for_the_business_segments_of_apple() {
    let server = apple_server().await;
    let message = call_get_segments(&json!({ "cik": "320193", "periods": 1, "axis": "business" }));

    let expected_result = json!({
        "company": { "cik": "0000320193", "name": "Apple Inc.", "tickers": ["AAPL"] },
        "currency": "USD",
        "data_date": "2026-12-04",
        "company_page": "https://example.com/companies/0000320193",
        "fiscal_year_ends": ["2026-09-26"],
        "segments": [
            {
                "axis": "business", "name": "Americas", "part_of": null,
                "revenue": [198_083_000_000_i64], "operating_income": [86_008_000_000_i64]
            },
            {
                "axis": "business", "name": "Europe", "part_of": null,
                "revenue": [127_604_000_000_i64], "operating_income": [58_098_000_000_i64]
            },
            {
                "axis": "business", "name": "Greater China", "part_of": null,
                "revenue": [82_378_000_000_i64], "operating_income": [35_326_000_000_i64]
            },
            {
                "axis": "business", "name": "Japan", "part_of": null,
                "revenue": [30_908_000_000_i64], "operating_income": [14_650_000_000_i64]
            },
            {
                "axis": "business", "name": "Rest of Asia Pacific", "part_of": null,
                "revenue": [39_861_000_000_i64], "operating_income": [18_386_000_000_i64]
            }
        ],
        "notes": ["Never add entries of two axes. Never add an entry with part_of to one without it. Entries of one axis can overlap too, so their sum can differ from the revenue of the company."],
    });

    let answer = body_of(server.post(&message).await).await;
    let result = answer["result"]["structuredContent"].clone();

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_not_say_that_we_lack_the_company_when_the_text_is_a_cusip_of_nine_digits() {
    let server = apple_server().await;
    let message = call_get_segments(&json!({ "company": "037833100" }));

    let expected_result = json!(
        "[UnlistedIdentifierKind] Our list holds no CUSIP, so we can still have the company, call \
        again with its ticker, its full name, or its CIK"
    );

    let answer = body_of(server.post(&message).await).await;
    let result = answer["result"]["content"][0]["text"].clone();

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_say_that_we_do_not_cover_a_cik_when_no_company_has_it() {
    let server = apple_server().await;
    let message = call_get_segments(&json!({ "cik": "2" }));

    let expected_result = json!(
        "[UncoveredIdentifier] We do not cover the CIK '2', call find_company with the name of the \
        company, because it can have another identifier in our list, and if it finds none, tell \
        the user so"
    );

    let answer = body_of(server.post(&message).await).await;
    let result = answer["result"]["content"][0]["text"].clone();

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_return_the_segments_of_the_company_for_its_ticker() {
    let server = apple_server().await;
    let message = call_get_segments(&json!({ "company": "AAPL" }));

    let expected_result = json!("0000320193");

    let answer = body_of(server.post(&message).await).await;
    let result = answer["result"]["structuredContent"]["company"]["cik"].clone();

    assert_eq!(result, expected_result);
}

/// A client can hold an older list of the tools, in which the input has the name `cik`.
#[tokio::test]
async fn should_return_the_financials_of_the_company_when_the_client_sends_the_input_cik() {
    let server = apple_server().await;
    let message = json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": { "name": "get_financials", "arguments": { "cik": "320193" } }
    });

    let expected_result = json!("0000320193");

    let answer = body_of(server.post(&message).await).await;
    let result = answer["result"]["structuredContent"]["company"]["cik"].clone();

    assert_eq!(result, expected_result);
}

/// A client can hold an older list of the tools, in which the input has the name `cik`.
#[tokio::test]
async fn should_return_the_segments_of_the_company_when_the_client_sends_the_input_cik() {
    let server = apple_server().await;
    let message = call_get_segments(&json!({ "cik": "320193" }));

    let expected_result = json!("0000320193");

    let answer = body_of(server.post(&message).await).await;
    let result = answer["result"]["structuredContent"]["company"]["cik"].clone();

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_return_the_financials_of_the_company_for_its_ticker() {
    let server = apple_server().await;
    let message = json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": { "name": "get_financials", "arguments": { "company": "AAPL" } }
    });

    let expected_result = json!("0000320193");

    let answer = body_of(server.post(&message).await).await;
    let result = answer["result"]["structuredContent"]["company"]["cik"].clone();

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_name_the_candidates_when_the_text_is_a_part_of_a_name() {
    let server = apple_server().await;
    let message = call_get_segments(&json!({ "company": "Apple" }));

    let expected_result = json!(
        "[AmbiguousCompany] The text does not name exactly one company, if this list lacks the \
         right one, call find_company with a longer name, otherwise call again with the CIK of the \
         right one: Apple Inc. (CIK 0000320193, AAPL)"
    );

    let answer = body_of(server.post(&message).await).await;
    let result = answer["result"]["content"][0]["text"].clone();

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_return_three_years_of_financials_when_the_plan_has_three_years() {
    let apple = serde_json::from_str(APPLE)
        .expect("Given a company file of the supported schema, reading it should succeed");
    let server = server(FakeCompanyDataSource::holding([apple])).await;
    let message = json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": { "name": "get_financials", "arguments": { "cik": "320193", "periods": 12 } }
    });

    let expected_result = json!(["2024-09-28", "2025-09-27", "2026-09-26"]);

    let answer = body_of(server.post(&message).await).await;
    let result = answer["result"]["structuredContent"]["period_ends"].clone();

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_give_no_segments_when_the_plan_has_recent_years_only() {
    let server = sample_server().await;
    let message = call_get_segments(&json!({ "cik": "1" }));

    let expected_result = json!("[SegmentsNotInPlan] The plan of the account has no segments");

    let answer = body_of(server.post(&message).await).await;
    let result = answer["result"]["content"][0]["text"].clone();

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_read_no_file_when_the_plan_has_no_segments() {
    let server = sample_server().await;
    let message = call_get_segments(&json!({ "cik": "1" }));

    let expected_result = 0;

    server.post(&message).await;
    let result = server.company_data.reads();

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_answer_with_a_tool_error_when_the_axis_is_not_in_the_list() {
    let server = apple_server().await;
    let message = call_get_segments(&json!({ "cik": "320193", "axis": "planet" }));

    let expected_result = json!({ "isError": true, "names_the_axes": true });

    let answer = body_of(server.post(&message).await).await;
    let answer = &answer["result"];
    let text = answer["content"][0]["text"].to_string();
    let names_the_axes = ["business", "geographic", "product", "subsegment"]
        .iter()
        .all(|axis| text.contains(axis));
    let result = json!({ "isError": answer["isError"], "names_the_axes": names_the_axes });

    assert_eq!(result, expected_result);
}

#[tokio::test]
async fn should_return_the_filed_figures_for_two_lines_of_apple() {
    let server = apple_server().await;
    let message = json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {
            "name": "get_financials",
            "arguments": { "cik": "320193", "periods": 1, "lines": ["Revenue", "gross_margin"] }
        }
    });

    let expected_result = json!({
        "company": { "cik": "0000320193", "name": "Apple Inc.", "tickers": ["AAPL"] },
        "currency": "USD",
        "data_date": "2026-12-04",
        "company_page": "https://example.com/companies/0000320193",
        "period": "annual",
        "period_ends": ["2026-09-26"],
        "lines": [
            { "name": "Revenue", "unit": "USD", "values": [478_834_000_000_i64] },
            { "name": "gross_margin", "unit": "ratio", "values": [0.487_856] }
        ],
        "notes": [],
    });

    let answer = body_of(server.post(&message).await).await;
    let result = answer["result"]["structuredContent"].clone();

    assert_eq!(result, expected_result);
}

fn call_bulk_financials(companies: &[&str]) -> Value {
    json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {
            "name": "get_financials",
            "arguments": { "companies": companies, "periods": 1, "lines": ["Revenue"] }
        }
    })
}

#[tokio::test]
async fn should_return_the_other_companies_when_one_company_of_the_list_fails() {
    let apple = serde_json::from_str(APPLE)
        .expect("Given a company file of the supported schema, reading it should succeed");
    let account_id = AccountId::from_uuid(Uuid::from_u128(1));
    let plans = [(account_id, AccountPlan::ApiBusiness)];
    let server = server_with_plans(
        FakeCompanyDataSource::holding([apple, sample_company_file()]),
        FakeAccountPlanRepository::initialized(plans),
    )
    .await;
    let message = call_bulk_financials(&["SMPL", "ZZZZ", "AAPL"]);

    let expected_result = json!({
        "figures": [["Sample Corp", [120]], ["Apple Inc.", [478_834_000_000_i64]]],
        "failed": [{
            "company": "ZZZZ",
            "error": "[UncoveredIdentifier] We do not cover the ticker 'ZZZZ', call find_company \
                with the name of the company, because it can have another identifier in our list, \
                and if it finds none, tell the user so"
        }],
    });

    let answer = body_of(server.post(&message).await).await;
    let answer = &answer["result"]["structuredContent"];
    let figures = [0, 1].map(|index| {
        let company = &answer["companies"][index];
        json!([company["company"]["name"], company["lines"][0]["values"]])
    });
    let result = json!({ "figures": figures, "failed": answer["failed"] });

    assert_eq!(result, expected_result);
}

/// The sample limits of the free plan allow 2 calls per minute.
#[tokio::test]
async fn should_count_each_company_when_the_call_has_a_list() {
    let server = sample_server().await;
    let list = call_bulk_financials(&["SMPL", "ZZZZ"]);
    let next = call_find_company("sample");

    let expected_result = [StatusCode::OK, StatusCode::TOO_MANY_REQUESTS];

    let first = server.post(&list).await.status();
    let second = server.post(&next).await.status();
    let result = [first, second];

    assert_eq!(result, expected_result);
}

/// The sample limits of the free plan allow 2 calls per minute, so waiting does not help.
#[tokio::test]
async fn should_refuse_without_a_count_when_the_list_is_longer_than_the_limit_per_minute() {
    let server = sample_server().await;
    let too_long = call_bulk_financials(&["SMPL", "SMPL", "SMPL"]);
    let allowed = call_bulk_financials(&["SMPL", "SMPL"]);

    let expected_result = [StatusCode::BAD_REQUEST, StatusCode::OK];

    let first = server.post(&too_long).await.status();
    let second = server.post(&allowed).await.status();
    let result = [first, second];

    assert_eq!(result, expected_result);
}

/// The sample limits of the free plan allow 2 calls per minute, so 1 call is left for the list.
#[tokio::test]
async fn should_ask_for_fewer_companies_when_the_list_is_longer_than_the_calls_left() {
    let server = sample_server().await;
    let first = call_find_company("sample");
    let list = call_bulk_financials(&["SMPL", "SMPL"]);

    let expected_result = StatusCode::BAD_REQUEST;

    server.post(&first).await;
    let result = server.post(&list).await.status();

    assert_eq!(result, expected_result);
}

/// The count cannot read a message with two lists, but the tool reads the second one.
#[tokio::test]
async fn should_give_no_figures_when_the_message_hides_a_list_from_the_count() {
    let server = sample_server().await;
    let body = r#"{ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {
        "name": "get_financials",
        "arguments": { "companies": ["SMPL"], "companies": ["SMPL", "SMPL"] }
    } }"#;
    let mut request = request(Some(API_KEY), &json!({}));
    *request.body_mut() = Body::from(body);

    let expected_result =
        json!("[UncountedCompanies] The message is ambiguous, give the list of companies one time");

    let answer = body_of(server.send(request).await).await;
    let result = answer["result"]["content"][0]["text"].clone();

    assert_eq!(result, expected_result);
}

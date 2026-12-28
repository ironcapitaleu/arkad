//! # Access Check
//!
//! Provides [`check_access`], the middleware that checks the credential and the plan of a call to
//! `/v1` or `/mcp` before the handler runs.

use std::sync::Arc;

use axum::extract::{Request, State};
use axum::middleware::Next;
use axum::response::Response;
use storage::{ReadRepository, Sha256Digest};

use super::{API_KEY_PREFIX, AuthenticatedAccount, bearer_token};
use crate::config::PlanLimits;
use crate::error::ApiError;
use crate::middleware::log_failure;
use crate::shared::account_id::AccountId;
use crate::shared::api_key::ApiKey;
use crate::shared::api_key_id::ApiKeyId;
use crate::shared::api_key_record::ApiKeyRecord;
use crate::shared::call_source::CallSource;
use crate::shared::channel::Channel;
use crate::shared::key_environment::KeyEnvironment;
use crate::traits::account_plan_repository::AccountPlanRepository;
use crate::traits::token_verifier::{TokenError, TokenVerifier};

/// The API key store, read by digest, and the environment of the server, which the access check
/// uses to find an API key.
///
/// The store is the read part of
/// [`ApiKeyRepository`](crate::traits::api_key_repository::ApiKeyRepository). A key of another
/// environment fails before the store is read.
#[derive(Clone)]
pub struct ApiKeyLookup {
    store: Arc<dyn ReadRepository<Key = Sha256Digest, Record = ApiKeyRecord>>,
    environment: KeyEnvironment,
}

impl ApiKeyLookup {
    /// Creates a lookup in `store` for the keys of `environment`.
    #[must_use]
    pub fn new(
        store: Arc<dyn ReadRepository<Key = Sha256Digest, Record = ApiKeyRecord>>,
        environment: KeyEnvironment,
    ) -> Self {
        Self { store, environment }
    }
}

/// Whose login tokens a route accepts next to an API key.
///
/// [`check_access`] reads the value from the extensions of the request. Without one, it takes
/// [`AcceptedToken::Website`], so a route accepts the token of an OAuth client only if it asks for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AcceptedToken {
    /// The token of a sign-in on our website.
    #[default]
    Website,
    /// The token of an OAuth client, such as an AI client that a person connected.
    OAuthClient,
}

/// Checks the credential and the plan of a request, and gives the handler an
/// [`AuthenticatedAccount`] in the extensions of the request.
///
/// A credential that starts with `ak_` is an API key. Every other credential is a login token. A
/// request that fails a check never reaches the handler:
///
/// | Failure | Error |
/// | ------- | ----- |
/// | No `Authorization: Bearer` header | [`ApiError::MissingCredentials`] |
/// | The API key has a bad prefix, length, or checksum, or belongs to another environment. No store is read | [`ApiError::InvalidCredentials`] |
/// | No stored key has the digest of the API key | [`ApiError::InvalidCredentials`] |
/// | The API key is revoked | [`ApiError::RevokedApiKey`] |
/// | The verifier rejects the login token | [`ApiError::InvalidCredentials`] |
/// | The login token is not of the kind that [`AcceptedToken`] names | [`ApiError::InvalidCredentials`] |
/// | The plan has no API access, and the call counts as [`Channel::ApiKey`] | [`ApiError::PlanRequired`] |
///
/// The token of an OAuth client counts as a call of [`Channel::ApiKey`], so it gets the limits and
/// the depth of the API keys of the account, and shares their counts.
///
/// A call that counts as [`Channel::ApiKey`] also gets its [`CallSource`] in the extensions of the
/// request.
///
/// # Errors
///
/// Returns the error of the table above. Also returns:
/// - [`ApiError::NotImplemented`] if the state holds no [`ApiKeyLookup`] for a well-formed API
///   key, or no [`AccountPlanRepository`].
/// - [`ApiError::InternalError`] if the key read, the fetch of the signing keys, or the plan read
///   fails, or if the plan store returns no plan. The middleware logs the cause.
pub async fn check_access(
    State(token_verifier): State<Arc<dyn TokenVerifier>>,
    State(api_key_lookup): State<Option<ApiKeyLookup>>,
    State(account_plans): State<Option<Arc<dyn AccountPlanRepository>>>,
    State(plan_limits): State<Arc<PlanLimits>>,
    mut request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let path = request.uri().path().to_owned();
    let token = bearer_token(request.headers()).ok_or(ApiError::MissingCredentials)?;
    let (account_id, channel, source) = if token.starts_with(API_KEY_PREFIX) {
        let (account_id, key_id) = api_key_account(token, api_key_lookup.as_ref(), &path).await?;
        let source = CallSource::ApiKey(key_id);
        (account_id, Channel::ApiKey, Some(source))
    } else {
        let accepted = request
            .extensions()
            .get::<AcceptedToken>()
            .copied()
            .unwrap_or_default();
        let (account_id, channel) =
            token_account(token, accepted, token_verifier.as_ref(), &path).await?;
        let source = (channel == Channel::ApiKey).then_some(CallSource::ConnectedApp);
        (account_id, channel, source)
    };
    let account_plans = account_plans.ok_or(ApiError::NotImplemented)?;
    let plan = account_plans
        .get(account_id)
        .await
        .map_err(|error| {
            log_failure(
                &format!(
                    "[FailedPlanRead] Failed to read the plan of the account, Caused by: {error}"
                ),
                &path,
            )
        })?
        .ok_or_else(|| {
            log_failure(
                "[MissingAccountPlan] The plan store returned no plan for the account",
                &path,
            )
        })?;
    let limits = plan_limits.for_call(plan, channel);
    if !limits.api_access {
        return Err(ApiError::PlanRequired);
    }
    request.extensions_mut().insert(AuthenticatedAccount::new(
        account_id,
        channel,
        plan,
        limits.depth,
    ));
    if let Some(source) = source {
        request.extensions_mut().insert(source);
    }
    Ok(next.run(request).await)
}

/// Returns the account and the ID of the active API key `token`.
///
/// The format check and the environment check run before any read, so a malformed key and a key of
/// another environment never reach the store.
async fn api_key_account(
    token: &str,
    api_key_lookup: Option<&ApiKeyLookup>,
    path: &str,
) -> Result<(AccountId, ApiKeyId), ApiError> {
    let api_key = ApiKey::parse(token).map_err(|_| ApiError::InvalidCredentials)?;
    let api_key_lookup = api_key_lookup.ok_or(ApiError::NotImplemented)?;
    if api_key.environment() != api_key_lookup.environment {
        return Err(ApiError::InvalidCredentials);
    }
    let record = api_key_lookup
        .store
        .get(api_key.digest())
        .await
        .map_err(|error| {
            log_failure(
                &format!("[FailedApiKeyRead] Failed to read the API key, Caused by: {error}"),
                path,
            )
        })?
        .ok_or(ApiError::InvalidCredentials)?;
    if record.is_active() {
        Ok((record.account_id, record.key_id))
    } else {
        Err(ApiError::RevokedApiKey)
    }
}

/// Returns the account and the channel of the login token `token`.
///
/// A token of another kind than `accepted` fails. So an AI client that a person connects never acts
/// as the person on a route for login tokens of our website.
async fn token_account(
    token: &str,
    accepted: AcceptedToken,
    token_verifier: &dyn TokenVerifier,
    path: &str,
) -> Result<(AccountId, Channel), ApiError> {
    let verified = token_verifier
        .verify(token)
        .await
        .map_err(|error| match error {
            TokenError::FailedKeyFetch { .. } => log_failure(
                &format!("[FailedTokenCheck] Failed to check the login token, Caused by: {error}"),
                path,
            ),
            error => ApiError::from(error),
        })?;
    match (accepted, verified.oauth_client_id) {
        (AcceptedToken::Website, None) => Ok((verified.account_id, Channel::Login)),
        (AcceptedToken::OAuthClient, Some(_)) => Ok((verified.account_id, Channel::ApiKey)),
        _ => Err(ApiError::InvalidCredentials),
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU16;

    use async_trait::async_trait;
    use axum::Router;
    use axum::body::Body;
    use axum::http::header::AUTHORIZATION;
    use axum::http::{Request, StatusCode};
    use axum::middleware::from_fn_with_state;
    use axum::response::IntoResponse;
    use axum::routing::get;
    use jiff::Timestamp;
    use jsonwebtoken::jwk::JwkSet;
    use pretty_assertions::assert_eq;
    use serde_json::json;
    use storage::{BackendError, ReadError, WriteRepository};
    use tower::ServiceExt;
    use uuid::Uuid;

    use super::*;
    use crate::implementations::SupabaseTokenVerifier;
    use crate::routes::AppState;
    use crate::routes::v1::account::ApiKeys;
    use crate::shared::account_plan::AccountPlan;
    use crate::shared::api_key_id::ApiKeyId;
    use crate::shared::api_key_name::ApiKeyName;
    use crate::shared::depth::Depth;
    use crate::shared::key_environment::KeyEnvironment;
    use crate::tests::fixtures::fake_account_plan_repository::FakeAccountPlanRepository;
    use crate::tests::fixtures::fake_api_key_repository::FakeApiKeyRepository;
    use crate::tests::fixtures::fake_jwks_source::FakeJwksSource;
    use crate::tests::fixtures::fake_token_verifier::FakeTokenVerifier;
    use crate::tests::fixtures::sample_plan_limits::sample_plan_limits;
    use crate::tests::fixtures::test_signing_key::TestSigningKey;
    use crate::traits::token_verifier::VerifiedToken;

    const LOGIN_TOKEN: &str = "login-token";

    /// A plan store that breaks its contract: it holds no plan for any account.
    struct PlanlessRepository;

    #[async_trait]
    impl ReadRepository for PlanlessRepository {
        type Record = AccountPlan;
        type Key = AccountId;

        async fn get(&self, _key: AccountId) -> Result<Option<AccountPlan>, ReadError> {
            Ok(None)
        }
    }

    impl AccountPlanRepository for PlanlessRepository {}

    fn account(number: u128) -> AccountId {
        AccountId::from_uuid(Uuid::from_u128(number))
    }

    /// Account 1 signs in with [`LOGIN_TOKEN`]. Account 2 is on Free. Account 3 is on API
    /// Developer, which the sample limits give no API access.
    fn account_plans() -> Arc<dyn AccountPlanRepository> {
        Arc::new(FakeAccountPlanRepository::initialized([(
            account(3),
            AccountPlan::ApiDeveloper,
        )]))
    }

    fn token_verifier() -> Arc<dyn TokenVerifier> {
        let verified = VerifiedToken {
            account_id: account(1),
            session_id: "session-1".to_owned(),
            expires_at: Timestamp::MAX,
            oauth_client_id: None,
        };
        Arc::new(FakeTokenVerifier::default().accepting(LOGIN_TOKEN, verified))
    }

    fn read_error() -> ReadError {
        ReadError::from(BackendError::unreachable_storage(
            "the made-up store is down",
        ))
    }

    fn new_key() -> ApiKey {
        ApiKey::generate(KeyEnvironment::Test)
            .expect("Given the random source of the operating system, generating a key should always succeed")
    }

    /// Stores `key` for `account_id`, revoked if `revoked`, and returns the store.
    async fn store_key(
        repository: FakeApiKeyRepository,
        key: &ApiKey,
        account_id: AccountId,
        revoked: bool,
    ) -> FakeApiKeyRepository {
        let record = ApiKeyRecord {
            key_id: ApiKeyId::from_uuid(Uuid::now_v7()),
            account_id,
            name: ApiKeyName::new("test key".to_owned())
                .expect("Given a hardcoded name of 8 characters, the name should always be valid"),
            digest: key.digest(),
            display_prefix: key.display_prefix().to_owned(),
            environment: key.environment(),
            created_at: Timestamp::UNIX_EPOCH,
            last_used_at: None,
            revoked_at: revoked.then_some(Timestamp::UNIX_EPOCH),
        };
        repository
            .persist(record)
            .await
            .expect("Given an empty store and a new key, persisting it should always succeed");
        repository
    }

    /// Returns a state with the plans of [`account_plans`] and the key store `repository`.
    fn state(repository: FakeApiKeyRepository) -> AppState {
        AppState::new(token_verifier(), sample_plan_limits())
            .with_api_keys(ApiKeys::new(Arc::new(repository), KeyEnvironment::Test))
            .with_account_plans(account_plans())
    }

    /// Sends `GET /` with `authorization` through [`check_access`] to a handler that returns the
    /// [`AuthenticatedAccount`] it gets. Returns that account, or the error of the middleware.
    async fn check(
        state: AppState,
        authorization: Option<String>,
    ) -> Result<AuthenticatedAccount, ApiError> {
        let router = Router::new()
            .route(
                "/",
                get(|account: AuthenticatedAccount| async move {
                    let mut response = StatusCode::OK.into_response();
                    response.extensions_mut().insert(account);
                    response
                }),
            )
            .route_layer(from_fn_with_state(state.clone(), check_access))
            .with_state(state);
        let mut request = Request::get("/");
        if let Some(value) = authorization {
            request = request.header(AUTHORIZATION, value);
        }
        let request = request
            .body(Body::empty())
            .expect("Given a hardcoded method, path, and header, building the request should always succeed");
        let response = router
            .oneshot(request)
            .await
            .expect("Given a router whose handler cannot fail, the call should always succeed");
        let extensions = response.extensions();
        extensions
            .get::<AuthenticatedAccount>()
            .copied()
            .ok_or_else(|| {
                *extensions.get::<ApiError>().expect(
                    "Given a response without an account, the middleware should always have answered with an ApiError",
                )
            })
    }

    fn bearer(token: &str) -> String {
        format!("Bearer {token}")
    }

    fn recent(fiscal_years: u16) -> Depth {
        Depth::Recent {
            fiscal_years: NonZeroU16::new(fiscal_years).expect(
                "Given a hardcoded nonzero number of years, building it should always succeed",
            ),
        }
    }

    #[tokio::test]
    async fn should_give_the_handler_the_account_plan_and_api_key_depth_when_the_api_key_is_active()
    {
        let key = new_key();
        let state =
            state(store_key(FakeApiKeyRepository::default(), &key, account(2), false).await);
        let authorization = Some(bearer(key.expose_secret()));

        let expected_result = Ok(AuthenticatedAccount::new(
            account(2),
            Channel::ApiKey,
            AccountPlan::Free,
            recent(3),
        ));

        let result = check(state, authorization).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_give_the_handler_the_account_plan_and_login_depth_when_the_login_token_is_valid()
     {
        let state = state(FakeApiKeyRepository::default());
        let authorization = Some(bearer(LOGIN_TOKEN));

        let expected_result = Ok(AuthenticatedAccount::new(
            account(1),
            Channel::Login,
            AccountPlan::Free,
            Depth::Full,
        ));

        let result = check(state, authorization).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_reject_with_missing_credentials_when_the_request_has_no_bearer_credential() {
        let state = state(FakeApiKeyRepository::default());
        let authorization = None;

        let expected_result = Err(ApiError::MissingCredentials);

        let result = check(state, authorization).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_reject_with_invalid_credentials_without_a_key_read_when_the_api_key_is_malformed()
     {
        // The key store fails every read, so a read would answer `500` instead.
        let state = state(FakeApiKeyRepository::failing(read_error()));
        let authorization = Some(bearer("ak_test_not_a_well_formed_key"));

        let expected_result = Err(ApiError::InvalidCredentials);

        let result = check(state, authorization).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_reject_with_invalid_credentials_when_no_stored_key_has_the_digest() {
        let state = state(FakeApiKeyRepository::default());
        let key = new_key();
        let authorization = Some(bearer(key.expose_secret()));

        let expected_result = Err(ApiError::InvalidCredentials);

        let result = check(state, authorization).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_reject_with_revoked_api_key_when_the_api_key_is_revoked() {
        let key = new_key();
        let state = state(store_key(FakeApiKeyRepository::default(), &key, account(2), true).await);
        let authorization = Some(bearer(key.expose_secret()));

        let expected_result = Err(ApiError::RevokedApiKey);

        let result = check(state, authorization).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_reject_with_invalid_credentials_when_the_verifier_rejects_the_login_token() {
        let state = state(FakeApiKeyRepository::default());
        let authorization = Some(bearer("forged-token"));

        let expected_result = Err(ApiError::InvalidCredentials);

        let result = check(state, authorization).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_reject_with_invalid_credentials_when_a_signed_token_has_a_client_id() {
        let key = TestSigningKey::es256("key-1");
        let source = FakeJwksSource::answering(vec![Ok(JwkSet {
            keys: vec![key.jwk()],
        })]);
        let issuer = "http://127.0.0.1:54321/auth/v1";
        let token_verifier = SupabaseTokenVerifier::with_source(Box::new(source), issuer)
            .await
            .expect("Given a source with decodable test keys, creating the verifier should always succeed");
        let state = AppState::new(Arc::new(token_verifier), sample_plan_limits())
            .with_account_plans(account_plans());
        let token = key.sign(&json!({
            "iss": issuer,
            "aud": "authenticated",
            // 2100-01-01 00:00:00 UTC, so the token never expires in a test.
            "exp": 4_102_444_800_i64,
            "role": "authenticated",
            "is_anonymous": false,
            "sub": "0193b2c1-7d4e-7a2b-9c3d-4e5f6a7b8c9d",
            "session_id": "session-1",
            "client_id": "9a8b7c6d-5e4f-3a2b-1c0d-9e8f7a6b5c4d",
        }));
        let authorization = Some(bearer(&token));

        let expected_result = Err(ApiError::InvalidCredentials);

        let result = check(state, authorization).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_reject_with_plan_required_when_the_plan_gives_api_keys_no_access() {
        let key = new_key();
        let state =
            state(store_key(FakeApiKeyRepository::default(), &key, account(3), false).await);
        let authorization = Some(bearer(key.expose_secret()));

        let expected_result = Err(ApiError::PlanRequired);

        let result = check(state, authorization).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_give_the_handler_the_login_depth_when_the_plan_gives_api_keys_no_access() {
        let verified = VerifiedToken {
            account_id: account(3),
            session_id: "session-3".to_owned(),
            expires_at: Timestamp::MAX,
            oauth_client_id: None,
        };
        let token_verifier = FakeTokenVerifier::default().accepting(LOGIN_TOKEN, verified);
        let state = AppState::new(Arc::new(token_verifier), sample_plan_limits())
            .with_account_plans(account_plans());
        let authorization = Some(bearer(LOGIN_TOKEN));

        let expected_result = Ok(AuthenticatedAccount::new(
            account(3),
            Channel::Login,
            AccountPlan::ApiDeveloper,
            recent(2),
        ));

        let result = check(state, authorization).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_reject_with_internal_error_when_the_key_read_fails() {
        let state = state(FakeApiKeyRepository::failing(read_error()));
        let key = new_key();
        let authorization = Some(bearer(key.expose_secret()));

        let expected_result = Err(ApiError::InternalError);

        let result = check(state, authorization).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_reject_with_internal_error_when_the_verifier_cannot_fetch_its_keys() {
        let token_verifier = FakeTokenVerifier::failing(TokenError::FailedKeyFetch {
            reason: "the JWKS endpoint answered 503".to_owned(),
        });
        let state = AppState::new(Arc::new(token_verifier), sample_plan_limits())
            .with_account_plans(account_plans());
        let authorization = Some(bearer(LOGIN_TOKEN));

        let expected_result = Err(ApiError::InternalError);

        let result = check(state, authorization).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_reject_with_internal_error_when_the_plan_read_fails() {
        let state = AppState::new(token_verifier(), sample_plan_limits())
            .with_account_plans(Arc::new(FakeAccountPlanRepository::failing(read_error())));
        let authorization = Some(bearer(LOGIN_TOKEN));

        let expected_result = Err(ApiError::InternalError);

        let result = check(state, authorization).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_reject_with_internal_error_when_the_plan_store_returns_no_plan() {
        let state = AppState::new(token_verifier(), sample_plan_limits())
            .with_account_plans(Arc::new(PlanlessRepository));
        let authorization = Some(bearer(LOGIN_TOKEN));

        let expected_result = Err(ApiError::InternalError);

        let result = check(state, authorization).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_reject_with_not_implemented_when_the_state_holds_no_key_store() {
        let state = AppState::new(token_verifier(), sample_plan_limits())
            .with_account_plans(account_plans());
        let key = new_key();
        let authorization = Some(bearer(key.expose_secret()));

        let expected_result = Err(ApiError::NotImplemented);

        let result = check(state, authorization).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_reject_with_not_implemented_when_the_state_holds_no_plan_store() {
        let state = AppState::new(token_verifier(), sample_plan_limits());
        let authorization = Some(bearer(LOGIN_TOKEN));

        let expected_result = Err(ApiError::NotImplemented);

        let result = check(state, authorization).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_reject_with_invalid_credentials_without_a_key_read_when_the_key_is_of_another_environment()
     {
        // The key store fails every read, so a read would answer `500` instead.
        let state = state(FakeApiKeyRepository::failing(read_error()));
        let key = ApiKey::generate(KeyEnvironment::Live)
            .expect("Given the random source of the operating system, generating a key should always succeed");
        let authorization = Some(bearer(key.expose_secret()));

        let expected_result = Err(ApiError::InvalidCredentials);

        let result = check(state, authorization).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_read_the_key_store_once_when_one_api_key_calls_twice() {
        let key = new_key();
        let repository =
            Arc::new(store_key(FakeApiKeyRepository::default(), &key, account(2), false).await);
        let state = AppState::new(token_verifier(), sample_plan_limits())
            .with_api_keys(ApiKeys::new(
                Arc::clone(&repository) as _,
                KeyEnvironment::Test,
            ))
            .with_account_plans(account_plans());
        let authorization = Some(bearer(key.expose_secret()));
        let _ = check(state.clone(), authorization.clone()).await;

        let expected_result = 1;

        let _ = check(state, authorization).await;
        let result = repository.reads();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_read_the_plan_store_once_when_one_login_token_calls_twice() {
        let plans = Arc::new(FakeAccountPlanRepository::default());
        let state = AppState::new(token_verifier(), sample_plan_limits())
            .with_account_plans(Arc::clone(&plans) as _);
        let authorization = Some(bearer(LOGIN_TOKEN));
        let _ = check(state.clone(), authorization.clone()).await;

        let expected_result = 1;

        let _ = check(state, authorization).await;
        let result = plans.reads();

        assert_eq!(result, expected_result);
    }
}

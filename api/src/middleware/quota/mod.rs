//! # Quota
//!
//! Provides [`enforce_quota`], the middleware that counts each call against the daily and the
//! per-minute limit of its account, and sets the rate-limit headers of the response.
//!
//! ## Modules
//!
//! - [`constants`]: The names of the rate-limit headers, the lengths of the two windows, the
//!   weight of a call, and the longest wait for the count per source.

use std::num::NonZeroU32;
use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::header::RETRY_AFTER;
use axum::http::{HeaderMap, HeaderValue};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use jiff::Timestamp;
use serde_json::json;

use crate::config::{CallLimits, PlanLimits};
use crate::error::ApiError;
use crate::logging::ApiEvent;
use crate::middleware::authentication::AuthenticatedAccount;
use crate::middleware::log_failure;
use crate::shared::call_source::CallSource;
use crate::shared::counted_call::CountedCall;
use crate::shared::quota::{QuotaDecision, QuotaRequest, QuotaState};
use crate::shared::window::Window;
use crate::traits::quota_store::QuotaStore;
use crate::traits::source_usage_store::SourceUsageStore;

pub mod constants;

pub use constants::{
    CALL_WEIGHT, RATE_LIMIT, RATE_LIMIT_POLICY, SECONDS_PER_DAY, SECONDS_PER_MINUTE,
    SOURCE_COUNT_WAIT,
};

/// How much the call of a request counts against both limits. A middleware puts it into the extensions
/// of the request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CallWeight(pub NonZeroU32);

/// Counts the call once with [`QuotaStore::consume`], before the handler runs, and sets the
/// `RateLimit-Policy` and `RateLimit` headers of the response.
///
/// The middleware runs after [`check_access`](crate::middleware::authentication::check_access),
/// and reads the [`AuthenticatedAccount`] it puts into the extensions of the request. The limits
/// come from [`PlanLimits::for_call`] for the plan and the channel of the account. The call
/// counts the [`CallWeight`] of the request, or [`CALL_WEIGHT`] without one.
///
/// The headers follow the table "Headers From the Result" of the access control design:
///
/// | Value | Computed from |
/// | ----- | ------------- |
/// | `day` `q`, `minute` `q` | The daily and the per-minute limit |
/// | `day` `r`, `minute` `r` | The limit minus the calls of the window |
/// | `day` `t` | The seconds from the count to the next 00:00 UTC |
/// | `minute` `t` | The seconds from the count to the next clock minute |
///
/// A call that a limit rejects never reaches the handler. It gets [`ApiError::QuotaExceeded`]
/// for the day window, or [`ApiError::RateLimited`] for the minute window, with `Retry-After`
/// set to the `t` of that window. If the call counts more than 1 and both windows have calls left,
/// it gets [`ApiError::InvalidParameter`] instead, because a call that counts less can succeed now. If
/// only the minute window has no call left, it gets [`ApiError::RateLimited`].
///
/// If the request holds a [`CallSource`], the [`SourceUsageStore`] counts the call too, also one that a
/// limit rejects. That count runs at the same time as the handler, and the response waits for it for
/// [`SOURCE_COUNT_WAIT`] at most. It never changes the answer: if it fails, the middleware logs the
/// cause, and without a store it does not run.
///
/// # Errors
///
/// Returns:
/// - [`ApiError::NotImplemented`] if the state holds no [`QuotaStore`].
/// - [`ApiError::InvalidParameter`] if the call counts more than one of the limits allows. It can
///   never succeed, so the error does not ask the client to wait.
/// - [`ApiError::InternalError`] if the request holds no [`AuthenticatedAccount`], if the count
///   fails, or if the reset of a rejecting window is past the last time that a timestamp holds.
///   The middleware logs the cause, and the handler does not run.
pub async fn enforce_quota(
    State(quota_store): State<Option<Arc<dyn QuotaStore>>>,
    State(source_usage_store): State<Option<Arc<dyn SourceUsageStore>>>,
    State(plan_limits): State<Arc<PlanLimits>>,
    request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let path = request.uri().path().to_owned();
    let account = request
        .extensions()
        .get::<AuthenticatedAccount>()
        .copied()
        .ok_or_else(|| {
            log_failure(
                "[MissingAuthenticatedAccount] The quota step runs on a request without the access check",
                &path,
            )
        })?;
    let quota_store = quota_store.ok_or(ApiError::NotImplemented)?;
    let limits = plan_limits.for_call(account.plan(), account.channel());
    let weight = request.extensions().get::<CallWeight>();
    let weight = weight.map_or(CALL_WEIGHT, |weight| weight.0);
    if !can_allow(&limits, weight) {
        return Err(ApiError::InvalidParameter {
            parameter: "body",
            reason: "The message counts as more calls than the plan allows per minute or per day. Each company counts as one call, so ask for fewer companies.",
        });
    }
    let quota_request = QuotaRequest {
        account_id: account.account_id(),
        channel: account.channel(),
        weight,
        daily_limit: limits.daily_limit.get(),
        minute_limit: limits.minute_limit.get(),
    };
    let decision = quota_store.consume(quota_request).await.map_err(|error| {
        log_failure(
            &format!("[FailedQuotaCount] Failed to count the call, Caused by: {error}"),
            &path,
        )
    })?;
    let counted_call = request
        .extensions()
        .get::<CallSource>()
        .map(|source| CountedCall::new(&quota_request, *source, &decision));
    let source_count = count_source(source_usage_store, counted_call, path.clone());
    let (mut response, state) = match decision {
        QuotaDecision::Allowed(state) => {
            let (response, ()) = tokio::join!(next.run(request), source_count);
            (response, state)
        }
        QuotaDecision::Rejected { window, state } => {
            source_count.await;
            let day_left = limits.daily_limit.get() > state.day_calls;
            let minute_left = limits.minute_limit.get() > state.minute_calls;
            let response = match (day_left, minute_left) {
                (true, true) if weight > CALL_WEIGHT => TOO_FEW_CALLS_LEFT.into_response(),
                (true, false) => rejection(Window::Minute, &state, &path)?,
                _ => rejection(window, &state, &path)?,
            };
            (response, state)
        }
    };
    insert_rate_limit_headers(response.headers_mut(), &limits, &state);
    Ok(response)
}

/// The error of a call that counts more than the calls left, if both windows have calls left. A call
/// that counts less can succeed now.
const TOO_FEW_CALLS_LEFT: ApiError = ApiError::InvalidParameter {
    parameter: "body",
    reason: "The message counts as more calls than the account has left now. Each company counts as one call, so ask for fewer companies, or wait until the limit resets. The RateLimit header names the calls left.",
};

/// Returns `true` if `limits` allow a call of `weight` in windows without another call.
fn can_allow(limits: &CallLimits, weight: NonZeroU32) -> bool {
    weight <= limits.minute_limit && weight <= limits.daily_limit
}

/// Counts `counted_call` for its source, or logs the cause if the count fails.
///
/// The count runs in its own task. This function returns after [`SOURCE_COUNT_WAIT`] at the latest.
/// The task goes on after that, and also if the client disconnects.
async fn count_source(
    source_usage_store: Option<Arc<dyn SourceUsageStore>>,
    counted_call: Option<CountedCall>,
    path: String,
) {
    let (Some(store), Some(counted_call)) = (source_usage_store, counted_call) else {
        return;
    };
    let count = tokio::spawn(async move {
        if let Err(error) = store.count(counted_call).await {
            tracing::warn!(
                event = %ApiEvent::SourceCountFailed,
                message = %format!("[FailedSourceCount] Failed to count the call for its source, Caused by: {error}"),
                context = %json!({ "path": path }),
            );
        }
    });
    let _ = tokio::time::timeout(SOURCE_COUNT_WAIT, count).await;
}

/// Returns the `429` error of a call that the limit of `window` rejected, with `Retry-After` set
/// to the seconds until the window resets.
fn rejection(window: Window, state: &QuotaState, path: &str) -> Result<Response, ApiError> {
    let window_seconds = match window {
        Window::Day => SECONDS_PER_DAY,
        Window::Minute => SECONDS_PER_MINUTE,
    };
    let retry_after = seconds_to_reset(state.counted_at, window_seconds);
    let resets_at = Timestamp::from_second(state.counted_at.as_second() + retry_after)
        .map_err(|error| {
            log_failure(
                &format!("[FailedResetComputation] Failed to compute the reset of the window, Caused by: {error}"),
                path,
            )
        })?;
    let error = match window {
        Window::Day => ApiError::QuotaExceeded { resets_at },
        Window::Minute => ApiError::RateLimited { resets_at },
    };
    let mut response = error.into_response();
    response
        .headers_mut()
        .insert(RETRY_AFTER, HeaderValue::from(retry_after));
    Ok(response)
}

/// The message of the `expect` on a rate-limit header value.
const HEADER_VALUE_EXPECT: &str = "Given only ASCII digits, the names of the windows, and the punctuation of the header, the header value should always be valid";

/// Sets `RateLimit-Policy` and `RateLimit` for the day and the minute window.
///
/// The function returns no error, so a response that the handler built always reaches the client.
///
/// # Panics
///
/// Does not panic: the values hold only ASCII digits, the window names, and header punctuation.
fn insert_rate_limit_headers(headers: &mut HeaderMap, limits: &CallLimits, state: &QuotaState) {
    let day = Window::Day.as_str();
    let minute = Window::Minute.as_str();
    let daily_limit = limits.daily_limit.get();
    let minute_limit = limits.minute_limit.get();
    let policy = format!(
        "\"{day}\";q={daily_limit};w={SECONDS_PER_DAY}, \"{minute}\";q={minute_limit};w={SECONDS_PER_MINUTE}"
    );
    let state_of_limits = format!(
        "\"{day}\";r={};t={}, \"{minute}\";r={};t={}",
        daily_limit.saturating_sub(state.day_calls),
        seconds_to_reset(state.counted_at, SECONDS_PER_DAY),
        minute_limit.saturating_sub(state.minute_calls),
        seconds_to_reset(state.counted_at, SECONDS_PER_MINUTE),
    );
    headers.insert(
        RATE_LIMIT_POLICY,
        HeaderValue::from_str(&policy).expect(HEADER_VALUE_EXPECT),
    );
    headers.insert(
        RATE_LIMIT,
        HeaderValue::from_str(&state_of_limits).expect(HEADER_VALUE_EXPECT),
    );
}

/// Returns the seconds from `counted_at` to the end of its window of `window_seconds`, counted
/// from the Unix epoch. A count at the first second of a window gets the whole window.
fn seconds_to_reset(counted_at: Timestamp, window_seconds: i64) -> i64 {
    window_seconds - counted_at.as_second().rem_euclid(window_seconds)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use axum::body::Body;
    use axum::http::{HeaderName, StatusCode};
    use axum::middleware::{from_fn, from_fn_with_state};
    use axum::routing::get;
    use axum::{Extension, Router};
    use http_body_util::BodyExt;
    use jiff::civil::date;
    use jiff::tz::TimeZone;
    use pretty_assertions::assert_eq;
    use serde_json::Value;
    use storage::{BackendError, WriteError};
    use tower::ServiceExt;
    use uuid::Uuid;

    use super::*;
    use crate::middleware::problem::render_problem;
    use crate::routes::AppState;
    use crate::shared::account_id::AccountId;
    use crate::shared::account_plan::AccountPlan;
    use crate::shared::api_key_id::ApiKeyId;
    use crate::shared::channel::Channel;
    use crate::shared::depth::Depth;
    use crate::shared::source_usage::SourceUsage;
    use crate::tests::fixtures::fake_quota_store::{FakeClock, FakeQuotaStore};
    use crate::tests::fixtures::fake_source_usage_store::FakeSourceUsageStore;
    use crate::tests::fixtures::fake_token_verifier::FakeTokenVerifier;
    use crate::tests::fixtures::sample_plan_limits::sample_plan_limits;

    /// The path of the test route.
    const PATH: &str = "/limited";

    /// The source of each test call that counts as an API call.
    const SOURCE: CallSource = CallSource::ApiKey(ApiKeyId::from_uuid(Uuid::from_u128(7)));

    /// Returns the UTC time of October `day`, 2026, at `hour`, `minute`, and `second`.
    fn at(day: i8, hour: i8, minute: i8, second: i8) -> Timestamp {
        TimeZone::UTC
            .to_timestamp(date(2026, 10, day).at(hour, minute, second, 0))
            .expect("Given a valid hardcoded UTC time, building it should always succeed")
    }

    /// Account 1 on Free, which calls with `channel`. The sample limits give Free 11 calls a day
    /// and 2 a minute for API keys, and 40 a day and 4 a minute for login tokens.
    fn free_account(channel: Channel) -> AuthenticatedAccount {
        AuthenticatedAccount::new(
            AccountId::from_uuid(Uuid::from_u128(1)),
            channel,
            AccountPlan::Free,
            Depth::Full,
        )
    }

    /// The store, its clock, and the number of handler runs of one test.
    struct Setup {
        store: Arc<FakeQuotaStore>,
        source_usage_store: Arc<FakeSourceUsageStore>,
        clock: FakeClock,
        handler_runs: Arc<AtomicUsize>,
        /// How much each call counts, or `None` for a request without a [`CallWeight`].
        weight: Option<NonZeroU32>,
    }

    impl Setup {
        /// A store whose clock shows 2026-10-30 14:31:39 UTC.
        fn new() -> Self {
            let clock = FakeClock::default();
            clock.set(at(30, 14, 31, 39));
            Self {
                store: Arc::new(FakeQuotaStore::new(clock.clone())),
                source_usage_store: Arc::new(FakeSourceUsageStore::default()),
                clock,
                weight: None,
                handler_runs: Arc::new(AtomicUsize::new(0)),
            }
        }

        /// A store whose counts fail.
        fn failing() -> Self {
            Self {
                store: Arc::new(FakeQuotaStore::failing(WriteError::from(
                    BackendError::unreachable_storage("the made-up store is down"),
                ))),
                ..Self::new()
            }
        }

        /// A store whose counts per source fail.
        fn failing_for_sources() -> Self {
            Self {
                source_usage_store: Arc::new(FakeSourceUsageStore::failing(WriteError::from(
                    BackendError::unreachable_storage("the made-up store is down"),
                ))),
                ..Self::new()
            }
        }

        /// A store whose counts per source never end.
        fn stuck_for_sources() -> Self {
            Self {
                source_usage_store: Arc::new(FakeSourceUsageStore::stuck()),
                ..Self::new()
            }
        }

        /// Returns the counts per source of the Free account from October 30 on.
        async fn source_usages(&self) -> Vec<SourceUsage> {
            self.source_usage_store
                .list_since(
                    free_account(Channel::ApiKey).account_id(),
                    date(2026, 10, 30),
                )
                .await
                .expect("Given a store in memory, the read should always succeed")
        }

        /// Counts `calls` calls of the Free API key account at the time of the clock.
        async fn count(&self, calls: usize) {
            for _ in 0..calls {
                let _decision = self
                    .store
                    .consume(QuotaRequest {
                        account_id: free_account(Channel::ApiKey).account_id(),
                        channel: Channel::ApiKey,
                        weight: CALL_WEIGHT,
                        daily_limit: 11,
                        minute_limit: 2,
                    })
                    .await
                    .expect("Given a store that does not fail, the count should always succeed");
            }
        }

        /// Uses the 11 calls of the day of the Free API key account, and both calls of the minute
        /// 14:05 UTC.
        async fn use_daily_limit(&self) {
            for (minute, calls) in [(0, 1), (1, 2), (2, 2), (3, 2), (4, 2), (5, 2)] {
                self.clock.set(at(30, 14, minute, 0));
                self.count(calls).await;
            }
        }

        /// Sends one call of `account`, or of a request that the access check did not see, through
        /// the quota step. The handler answers `status`.
        async fn call(
            &self,
            account: Option<AuthenticatedAccount>,
            with_store: bool,
            status: StatusCode,
        ) -> Response {
            let state = AppState::new(Arc::new(FakeTokenVerifier::default()), sample_plan_limits());
            let state = state.with_source_usage_store(Arc::clone(&self.source_usage_store) as _);
            let state = if with_store {
                state.with_quota_store(Arc::clone(&self.store) as _)
            } else {
                state
            };
            let runs = Arc::clone(&self.handler_runs);
            let handler = move || {
                runs.fetch_add(1, Ordering::SeqCst);
                async move {
                    if status == StatusCode::OK {
                        status.into_response()
                    } else {
                        ApiError::NotFound.into_response()
                    }
                }
            };
            let router = Router::new()
                .route(PATH, get(handler))
                .route_layer(from_fn_with_state(state.clone(), enforce_quota))
                .with_state(state);
            let router = match account {
                Some(account) if account.channel() == Channel::ApiKey => {
                    router.layer(Extension(account)).layer(Extension(SOURCE))
                }
                Some(account) => router.layer(Extension(account)),
                None => router,
            };
            let router = match self.weight {
                Some(weight) => router.layer(Extension(CallWeight(weight))),
                None => router,
            };
            let request = Request::get(PATH).body(Body::empty()).expect(
                "Given a hardcoded method and path, building the request should always succeed",
            );
            router
                .layer(from_fn(render_problem))
                .oneshot(request)
                .await
                .expect("Given the router's infallible service, calling it should always succeed")
        }

        /// Sends one call of the Free API key account to a handler that answers `200`.
        async fn call_with_api_key(&self) -> Response {
            self.call(Some(free_account(Channel::ApiKey)), true, StatusCode::OK)
                .await
        }

        fn handler_runs(&self) -> usize {
            self.handler_runs.load(Ordering::SeqCst)
        }
    }

    /// Returns the value of the header `name`, or an empty string if the response has none.
    fn header(response: &Response, name: &HeaderName) -> String {
        response
            .headers()
            .get(name)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_owned()
    }

    async fn body_json(response: Response) -> Value {
        let bytes = response
            .into_body()
            .collect()
            .await
            .expect("Given a fully buffered body, collecting it should always succeed")
            .to_bytes();
        serde_json::from_slice(&bytes)
            .expect("Given a problem body, parsing it should always succeed")
    }

    #[tokio::test]
    async fn should_run_the_handler_once_when_the_quota_allows_the_call() {
        let setup = Setup::new();

        let expected_result = (StatusCode::OK, 1);

        let response = setup.call_with_api_key().await;
        let result = (response.status(), setup.handler_runs());

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_count_the_call_once_with_weight_one_when_the_quota_allows_it() {
        let setup = Setup::new();

        let expected_result = (1, "\"day\";r=10;t=34101, \"minute\";r=1;t=21".to_owned());

        let response = setup.call_with_api_key().await;
        let result = (setup.store.consumes(), header(&response, &RATE_LIMIT));

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_count_the_call_for_its_api_key_when_the_quota_allows_it() {
        let setup = Setup::new();

        let expected_result = vec![SourceUsage {
            source: SOURCE,
            day: date(2026, 10, 30),
            calls: 1,
            day_rejected: 0,
            minute_rejected: 0,
        }];

        setup.call_with_api_key().await;
        let result = setup.source_usages().await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_count_a_rejection_for_the_api_key_when_the_minute_limit_rejects_the_call() {
        let setup = Setup::new();
        setup.count(2).await;

        let expected_result = vec![SourceUsage {
            source: SOURCE,
            day: date(2026, 10, 30),
            calls: 0,
            day_rejected: 0,
            minute_rejected: 1,
        }];

        setup.call_with_api_key().await;
        let result = setup.source_usages().await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_count_a_rejection_for_the_api_key_when_the_daily_limit_rejects_the_call() {
        let setup = Setup::new();
        setup.use_daily_limit().await;
        setup.clock.set(at(30, 14, 31, 39));

        let expected_result = vec![SourceUsage {
            source: SOURCE,
            day: date(2026, 10, 30),
            calls: 0,
            day_rejected: 1,
            minute_rejected: 0,
        }];

        setup.call_with_api_key().await;
        let result = setup.source_usages().await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_count_no_source_when_the_request_holds_no_call_source() {
        let setup = Setup::new();

        let expected_result = Vec::new();

        setup
            .call(Some(free_account(Channel::Login)), true, StatusCode::OK)
            .await;
        let result = setup.source_usages().await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_answer_the_call_when_the_count_for_its_source_fails() {
        let setup = Setup::failing_for_sources();

        let expected_result = (StatusCode::OK, 1);

        let response = setup.call_with_api_key().await;
        let result = (response.status(), setup.handler_runs());

        assert_eq!(result, expected_result);
    }

    // Paused time jumps to the next timer, so the test does not wait. Without a limit on the wait,
    // the outer timeout ends the call.
    #[tokio::test(start_paused = true)]
    async fn should_answer_the_call_when_the_count_for_its_source_never_ends() {
        let setup = Setup::stuck_for_sources();
        let longest_wait = SOURCE_COUNT_WAIT * 2;

        let expected_result = Ok(StatusCode::OK);

        let result = tokio::time::timeout(longest_wait, setup.call_with_api_key())
            .await
            .map(|response| response.status());

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_set_the_rate_limit_headers_when_the_quota_allows_the_call() {
        let setup = Setup::new();
        setup.count(1).await;

        let expected_result = (
            "\"day\";q=11;w=86400, \"minute\";q=2;w=60".to_owned(),
            "\"day\";r=9;t=34101, \"minute\";r=0;t=21".to_owned(),
        );

        let response = setup.call_with_api_key().await;
        let result = (
            header(&response, &RATE_LIMIT_POLICY),
            header(&response, &RATE_LIMIT),
        );

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_use_the_limits_of_the_login_channel_when_a_login_token_calls() {
        let setup = Setup::new();

        let expected_result = "\"day\";q=40;w=86400, \"minute\";q=4;w=60";

        let response = setup
            .call(Some(free_account(Channel::Login)), true, StatusCode::OK)
            .await;
        let result = header(&response, &RATE_LIMIT_POLICY);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_keep_the_rate_limit_headers_when_the_handler_answers_an_error() {
        let setup = Setup::new();

        let expected_result = (
            StatusCode::NOT_FOUND,
            "\"day\";r=10;t=34101, \"minute\";r=1;t=21".to_owned(),
        );

        let response = setup
            .call(
                Some(free_account(Channel::ApiKey)),
                true,
                StatusCode::NOT_FOUND,
            )
            .await;
        let result = (response.status(), header(&response, &RATE_LIMIT));

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_answer_429_quota_exceeded_when_the_daily_limit_rejects_the_call() {
        let setup = Setup::new();
        setup.use_daily_limit().await;

        let expected_result = (
            StatusCode::TOO_MANY_REQUESTS,
            "35700".to_owned(),
            Value::from("quota_exceeded"),
            Value::from("day"),
            Value::from("2026-10-31T00:00:00Z"),
        );

        let response = setup.call_with_api_key().await;
        let status = response.status();
        let retry_after = header(&response, &RETRY_AFTER);
        let problem = body_json(response).await;
        let result = (
            status,
            retry_after,
            problem["code"].clone(),
            problem["policy"].clone(),
            problem["resets_at"].clone(),
        );

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_answer_429_rate_limited_when_the_minute_limit_rejects_the_call() {
        let setup = Setup::new();
        setup.count(2).await;

        let expected_result = (
            StatusCode::TOO_MANY_REQUESTS,
            "21".to_owned(),
            Value::from("rate_limited"),
            Value::from("minute"),
            Value::from("2026-10-30T14:32:00Z"),
        );

        let response = setup.call_with_api_key().await;
        let status = response.status();
        let retry_after = header(&response, &RETRY_AFTER);
        let problem = body_json(response).await;
        let result = (
            status,
            retry_after,
            problem["code"].clone(),
            problem["policy"].clone(),
            problem["resets_at"].clone(),
        );

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_set_the_rate_limit_headers_when_the_quota_rejects_the_call() {
        let setup = Setup::new();
        setup.count(2).await;

        let expected_result = (
            "\"day\";q=11;w=86400, \"minute\";q=2;w=60".to_owned(),
            "\"day\";r=9;t=34101, \"minute\";r=0;t=21".to_owned(),
        );

        let response = setup.call_with_api_key().await;
        let result = (
            header(&response, &RATE_LIMIT_POLICY),
            header(&response, &RATE_LIMIT),
        );

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_not_run_the_handler_when_the_quota_rejects_the_call() {
        let setup = Setup::new();
        setup.count(2).await;

        let expected_result = 0;

        let _response = setup.call_with_api_key().await;
        let result = setup.handler_runs();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_answer_429_with_one_second_to_retry_at_the_last_second_of_the_day() {
        let setup = Setup::new();
        setup.use_daily_limit().await;
        setup.clock.set(at(30, 23, 59, 59));

        let expected_result = (StatusCode::TOO_MANY_REQUESTS, "1".to_owned());

        let response = setup.call_with_api_key().await;
        let result = (response.status(), header(&response, &RETRY_AFTER));

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_allow_the_call_when_a_new_utc_day_starts_after_the_daily_limit() {
        let setup = Setup::new();
        setup.use_daily_limit().await;
        setup.clock.set(at(31, 0, 0, 0));

        let expected_result = (
            StatusCode::OK,
            "\"day\";r=10;t=86400, \"minute\";r=1;t=60".to_owned(),
        );

        let response = setup.call_with_api_key().await;
        let result = (response.status(), header(&response, &RATE_LIMIT));

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_answer_500_without_the_handler_when_the_count_fails() {
        let setup = Setup::failing();

        let expected_result = (StatusCode::INTERNAL_SERVER_ERROR, 0);

        let response = setup.call_with_api_key().await;
        let result = (response.status(), setup.handler_runs());

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_answer_501_without_the_handler_when_the_state_holds_no_quota_store() {
        let setup = Setup::new();

        let expected_result = (StatusCode::NOT_IMPLEMENTED, 0);

        let response = setup
            .call(Some(free_account(Channel::ApiKey)), false, StatusCode::OK)
            .await;
        let result = (response.status(), setup.handler_runs());

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_answer_500_without_a_count_when_the_access_check_did_not_run() {
        let setup = Setup::new();

        let expected_result = (StatusCode::INTERNAL_SERVER_ERROR, 0, 0);

        let response = setup.call(None, true, StatusCode::OK).await;
        let result = (
            response.status(),
            setup.store.consumes(),
            setup.handler_runs(),
        );

        assert_eq!(result, expected_result);
    }

    /// Returns a setup at `time` whose calls count 2, after 10 of the 11 calls of the day, 2 a minute
    /// from 14:00 UTC.
    async fn setup_with_one_call_left_today(time: Timestamp) -> Setup {
        let setup = Setup {
            weight: Some(weight(2)),
            ..Setup::new()
        };
        for minute in 0..5 {
            setup.clock.set(at(30, 14, minute, 0));
            setup.count(2).await;
        }
        setup.clock.set(time);
        setup
    }

    #[tokio::test]
    async fn should_ask_to_wait_for_a_minute_when_calls_are_left_today_but_none_this_minute() {
        let setup = setup_with_one_call_left_today(at(30, 14, 4, 0)).await;

        let expected_result = (StatusCode::TOO_MANY_REQUESTS, "60".to_owned());

        let response = setup.call_with_api_key().await;
        let result = (response.status(), header(&response, &RETRY_AFTER));

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_answer_400_when_a_call_that_counts_less_can_succeed_now() {
        let setup = setup_with_one_call_left_today(at(30, 14, 31, 39)).await;

        let expected_result = StatusCode::BAD_REQUEST;

        let result = setup.call_with_api_key().await.status();

        assert_eq!(result, expected_result);
    }

    /// Returns limits with made-up numbers.
    fn limits(daily_limit: u32, minute_limit: u32) -> CallLimits {
        CallLimits {
            api_access: true,
            depth: Depth::Full,
            daily_limit: weight(daily_limit),
            minute_limit: weight(minute_limit),
        }
    }

    fn weight(calls: u32) -> NonZeroU32 {
        NonZeroU32::new(calls).expect("Given a hardcoded number above 0, it should never be zero")
    }

    #[test]
    fn should_allow_a_call_only_up_to_the_daily_limit_when_it_is_the_lower_one() {
        let limits = limits(5, 30);
        let weights = [weight(5), weight(6)];

        let expected_result = [true, false];

        let result = weights.map(|weight| can_allow(&limits, weight));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_whole_window_when_the_count_falls_on_its_first_second() {
        let counted_at = at(30, 0, 0, 0);

        let expected_result = SECONDS_PER_DAY;

        let result = seconds_to_reset(counted_at, SECONDS_PER_DAY);

        assert_eq!(result, expected_result);
    }
}

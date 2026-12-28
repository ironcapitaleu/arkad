//! # Usage
//!
//! Provides the route `GET /v1/account/usage`, which returns the API calls of the caller per UTC day
//! and per call source, and the limits of the plan.
//!
//! The route answers `501 not_implemented` while the [`AppState`](crate::AppState) holds no
//! [`UsageHistory`], no [`SourceUsageStore`], no [`ApiKeys`], or no store for the access check or the
//! quota.
//!
//! ## Modules
//!
//! - [`source_calls`](mod@source_calls): The calls per API key and of the connected apps.

use std::collections::HashMap;
use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use jiff::civil::Date;
use jiff::tz::Offset;
use jiff::{Timestamp, ToSpan};
use serde::Serialize;
use utoipa::ToSchema;

use crate::config::{CallLimits, PlanLimits};
use crate::error::{ApiError, Problem};
use crate::middleware::authentication::AuthenticatedAccount;
use crate::middleware::log_failure;
use crate::routes::v1::account::api_keys::ApiKeys;
use crate::routes::v1::account::rfc_3339;
use crate::shared::account_id::AccountId;
use crate::shared::api_key_record::ApiKeyRecord;
use crate::shared::channel::Channel;
use crate::shared::daily_usage::DailyUsage;
use crate::shared::source_usage::SourceUsage;
use crate::traits::source_usage_store::SourceUsageStore;
use crate::traits::usage_history::UsageHistory;

pub mod source_calls;

use source_calls::{SourceCalls, source_calls};

/// The path of the usage of the caller.
const USAGE_PATH: &str = "/v1/account/usage";

/// How many UTC days an answer holds, with today.
const DAYS: usize = 30;

/// The API calls of one UTC day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct DayCalls {
    /// The day in UTC.
    #[schema(format = Date, example = "2026-10-30")]
    pub day: String,
    /// The calls that the API counted. A call that a limit rejected does not count.
    #[schema(example = 12)]
    pub calls: u32,
}

/// The API calls of the account, and the limits of its plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct Usage {
    /// The last 30 days, the oldest first and today last. A day without a call has 0 calls.
    pub days: Vec<DayCalls>,
    /// The most calls per UTC day, or `null` if the plan has no API access. All keys and connected
    /// apps of the account share it.
    #[schema(required = true)]
    pub daily_limit: Option<u32>,
    /// The most calls per clock minute, or `null` if the plan has no API access.
    #[schema(required = true)]
    pub minute_limit: Option<u32>,
    /// The time when the count of today starts again at 0, RFC 3339 in UTC.
    #[schema(format = DateTime, example = "2026-10-31T00:00:00Z")]
    pub resets_at: String,
    /// The calls per API key and of all connected apps together, the most calls first. An active key
    /// is always in the list. A revoked key and the connected apps are in it only if they have a
    /// count in the last 30 days.
    pub sources: Vec<SourceCalls>,
    /// The first of the 30 days with a count per source, or `null` if there is none. `days` can hold
    /// calls of this day, or of an earlier day, that no entry of `sources` holds.
    #[schema(required = true, format = Date, example = "2026-10-12")]
    pub sources_since: Option<String>,
}

/// The body of a `GET /v1/account/usage` response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct UsageResponse {
    /// The API calls and the limits.
    pub data: Usage,
    /// The time of the response, RFC 3339 in UTC.
    #[schema(format = DateTime, example = "2026-10-30T06:00:00Z")]
    pub as_of: String,
}

/// Answers `GET /v1/account/usage`: the API calls of the account of the login token.
///
/// The answer counts the calls with an API key and the calls of connected apps, but no call of the
/// website.
///
/// # Errors
///
/// Returns:
/// - [`ApiError::NotImplemented`] if the state holds no [`UsageHistory`], no [`SourceUsageStore`], or
///   no [`ApiKeys`].
/// - [`ApiError::InternalError`] if a store cannot list the calls or the keys, or if the next day
///   is past the last time that a timestamp holds. The handler logs the cause.
#[utoipa::path(
    get,
    path = "/account/usage",
    tag = "account",
    description = "Returns the limits of the plan and the API calls of the last 30 days in UTC, per day and per API key. The account is the one of the login token. Calls of the website do not count.",
    responses(
        (status = 200, description = "The calls and the limits", body = UsageResponse),
        (status = 401, description = "The login token is missing or invalid", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The credential is an API key, not a login token", body = Problem, content_type = "application/problem+json"),
        (status = 500, description = "The server failed to list the calls or the keys", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "The account passed its daily or its per-minute limit for login tokens", body = Problem, content_type = "application/problem+json"),
        (status = 501, description = "The server has no usage history, no store for the calls per key, no key store, no plan store, or no quota store yet", body = Problem, content_type = "application/problem+json"),
    ),
)]
pub async fn get_usage(
    account: AuthenticatedAccount,
    State(history): State<Option<Arc<dyn UsageHistory>>>,
    State(source_usage_store): State<Option<Arc<dyn SourceUsageStore>>>,
    State(api_keys): State<Option<ApiKeys>>,
    State(plan_limits): State<Arc<PlanLimits>>,
) -> Result<Json<UsageResponse>, ApiError> {
    let history = history.ok_or(ApiError::NotImplemented)?;
    let source_usage_store = source_usage_store.ok_or(ApiError::NotImplemented)?;
    let api_keys = api_keys.ok_or(ApiError::NotImplemented)?;
    let limits = plan_limits.for_call(account.plan(), Channel::ApiKey);
    let now = Timestamp::now();
    let days = last_days(now);
    let (counted, (source_usages, keys)) = tokio::try_join!(
        read_calls(history.as_ref(), account.account_id(), &days),
        read_sources(
            source_usage_store.as_ref(),
            &api_keys,
            account.account_id(),
            &days
        ),
    )?;
    let resets_at = next_utc_day(now).map_err(|error| {
        log_failure(
            &format!("[FailedResetComputation] Failed to compute the next day, Caused by: {error}"),
            USAGE_PATH,
        )
    })?;
    Ok(Json(UsageResponse {
        data: usage(&days, &counted, &limits, resets_at, &source_usages, &keys),
        as_of: rfc_3339(now),
    }))
}

/// Returns the API calls of `account_id` per UTC day from the first of `days` on.
async fn read_calls(
    history: &dyn UsageHistory,
    account_id: AccountId,
    days: &[Date; DAYS],
) -> Result<Vec<DailyUsage>, ApiError> {
    history
        .list_since(account_id, Channel::ApiKey, days[0])
        .await
        .map_err(|error| {
            log_failure(
                &format!("[FailedUsageRead] Failed to list the calls, Caused by: {error}"),
                USAGE_PATH,
            )
        })
}

/// Returns the counts per source of `account_id` from the first of `days` on, and the API keys of
/// the account.
async fn read_sources(
    source_usage_store: &dyn SourceUsageStore,
    api_keys: &ApiKeys,
    account_id: AccountId,
    days: &[Date; DAYS],
) -> Result<(Vec<SourceUsage>, Vec<ApiKeyRecord>), ApiError> {
    let repository = api_keys.repository();
    let (source_usages, keys) = tokio::join!(
        source_usage_store.list_since(account_id, days[0]),
        repository.list_by_account(&account_id),
    );
    let source_usages = source_usages.map_err(|error| {
        log_failure(
            &format!(
                "[FailedSourceUsageRead] Failed to list the calls per source, Caused by: {error}"
            ),
            USAGE_PATH,
        )
    })?;
    let keys = keys.map_err(|error| {
        log_failure(
            &format!("[FailedApiKeyList] Failed to list the API keys, Caused by: {error}"),
            USAGE_PATH,
        )
    })?;
    Ok((source_usages, keys))
}

fn usage(
    days: &[Date; DAYS],
    counted: &[DailyUsage],
    limits: &CallLimits,
    resets_at: Timestamp,
    source_usages: &[SourceUsage],
    keys: &[ApiKeyRecord],
) -> Usage {
    let calls: HashMap<Date, u32> = counted
        .iter()
        .map(|usage| (usage.key.day(), usage.calls))
        .collect();
    Usage {
        days: days
            .iter()
            .map(|day| DayCalls {
                day: day.to_string(),
                calls: calls.get(day).copied().unwrap_or(0),
            })
            .collect(),
        daily_limit: limits.api_access.then_some(limits.daily_limit.get()),
        minute_limit: limits.api_access.then_some(limits.minute_limit.get()),
        resets_at: rfc_3339(resets_at),
        sources: source_calls(keys, source_usages, days[DAYS - 1]),
        sources_since: source_usages
            .iter()
            .map(|usage| usage.day)
            .min()
            .map(|day| day.to_string()),
    }
}

/// Returns the UTC day of `now` and the days before it, the oldest first.
fn last_days(now: Timestamp) -> [Date; DAYS] {
    let mut day = Offset::UTC.to_datetime(now).date();
    let mut days = [day; DAYS];
    for slot in days.iter_mut().rev() {
        *slot = day;
        day = day.saturating_sub(1.day());
    }
    days
}

/// Returns the next 00:00 UTC after `now`.
fn next_utc_day(now: Timestamp) -> Result<Timestamp, jiff::Error> {
    let tomorrow = Offset::UTC.to_datetime(now).date().tomorrow()?;
    Offset::UTC.to_timestamp(tomorrow.at(0, 0, 0, 0))
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU32;

    use jiff::civil::date;
    use pretty_assertions::assert_eq;
    use uuid::Uuid;

    use super::*;
    use crate::shared::account_plan::AccountPlan;
    use crate::shared::call_source::CallSource;
    use crate::shared::counted_call::CountedCall;
    use crate::shared::key_environment::KeyEnvironment;
    use crate::shared::quota::QuotaRequest;
    use crate::shared::usage_key::UsageKey;
    use crate::tests::fixtures::fake_api_key_repository::FakeApiKeyRepository;
    use crate::tests::fixtures::fake_quota_store::{FakeClock, FakeQuotaStore};
    use crate::tests::fixtures::fake_source_usage_store::FakeSourceUsageStore;
    use crate::tests::fixtures::sample_plan_limits::sample_plan_limits;
    use crate::traits::quota_store::QuotaStore;

    fn at(text: &str) -> Timestamp {
        text.parse()
            .expect("Given a hardcoded RFC 3339 time, the parse should always succeed")
    }

    /// Returns the usage on 2026-10-30 of an account on `plan` with `counted` calls.
    fn usage_on(plan: AccountPlan, counted: &[DailyUsage]) -> Usage {
        let now = at("2026-10-30T14:31:39Z");
        let limits = sample_plan_limits().for_call(plan, Channel::ApiKey);
        usage(
            &last_days(now),
            counted,
            &limits,
            at("2026-10-31T00:00:00Z"),
            &[],
            &[],
        )
    }

    fn day_calls(day: &str, calls: u32) -> DayCalls {
        DayCalls {
            day: day.to_owned(),
            calls,
        }
    }

    /// The call is at the first instant of 2026-10-01, and the read is in the last second of
    /// 2026-10-30.
    #[tokio::test]
    async fn should_return_the_calls_of_the_oldest_day_when_it_is_29_days_before_today() {
        let account_id = AccountId::from_uuid(Uuid::from_u128(1));
        let clock = FakeClock::default();
        clock.set(at("2026-10-01T00:00:00Z"));
        let store = FakeQuotaStore::new(clock);
        store
            .consume(QuotaRequest {
                account_id,
                channel: Channel::ApiKey,
                weight: NonZeroU32::MIN,
                daily_limit: 11,
                minute_limit: 2,
            })
            .await
            .expect("Given a store that can write, the count should always succeed");
        let days = last_days(at("2026-10-30T23:59:59Z"));

        let expected_result = day_calls("2026-10-01", 1);

        let counted = read_calls(&store, account_id, &days)
            .await
            .expect("Given a store that can read, the calls should always load");
        let result = usage_on(AccountPlan::Free, &counted).days[0].clone();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_leave_out_the_counts_per_source_when_they_are_30_days_before_today() {
        let account_id = AccountId::from_uuid(Uuid::from_u128(1));
        let store = FakeSourceUsageStore::default();
        for day in [date(2026, 9, 30), date(2026, 10, 1)] {
            store
                .count(CountedCall {
                    account_id,
                    source: CallSource::ConnectedApp,
                    day,
                    weight: 1,
                    rejected_by: None,
                })
                .await
                .expect("Given a store that can write, the count should always succeed");
        }
        let api_keys = ApiKeys::new(
            Arc::new(FakeApiKeyRepository::default()),
            KeyEnvironment::Test,
        );
        let days = last_days(at("2026-10-30T23:59:59Z"));

        let expected_result = vec![SourceUsage {
            source: CallSource::ConnectedApp,
            day: date(2026, 10, 1),
            calls: 1,
            day_rejected: 0,
            minute_rejected: 0,
        }];

        let (result, _) = read_sources(&store, &api_keys, account_id, &days)
            .await
            .expect("Given stores that can read, the counts should always load");

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_only_the_last_day_as_today_when_a_source_has_calls_on_two_days() {
        let days = last_days(at("2026-10-30T14:31:39Z"));
        let limits = sample_plan_limits().for_call(AccountPlan::Free, Channel::ApiKey);
        let resets_at = at("2026-10-31T00:00:00Z");
        let source_usages =
            [(date(2026, 10, 29), 5), (date(2026, 10, 30), 3)].map(|(day, calls)| SourceUsage {
                source: CallSource::ConnectedApp,
                day,
                calls,
                day_rejected: 0,
                minute_rejected: 0,
            });

        let expected_result = (3, 8);

        let usage = usage(&days, &[], &limits, resets_at, &source_usages, &[]);
        let result = (usage.sources[0].calls_today, usage.sources[0].calls);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_0_calls_for_a_day_without_a_count() {
        let account_id = AccountId::from_uuid(Uuid::from_u128(1));
        let counted = [DailyUsage {
            key: UsageKey::new(account_id, Channel::ApiKey, date(2026, 10, 30)),
            calls: 7,
        }];

        let expected_result = vec![day_calls("2026-10-29", 0), day_calls("2026-10-30", 7)];

        let usage = usage_on(AccountPlan::Free, &counted);
        let result = usage.days[28..].to_vec();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_api_key_limits_for_a_plan_with_api_access() {
        let plan = AccountPlan::Free;

        let expected_result = (Some(11), Some(2));

        let usage = usage_on(plan, &[]);
        let result = (usage.daily_limit, usage.minute_limit);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_limit_for_a_plan_without_api_access() {
        let plan = AccountPlan::ApiDeveloper;

        let expected_result = (None, None);

        let usage = usage_on(plan, &[]);
        let result = (usage.daily_limit, usage.minute_limit);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_start_29_days_before_today_and_end_today_for_the_last_days() {
        let now = at("2026-10-30T23:59:59Z");

        let expected_result = (date(2026, 10, 1), date(2026, 10, 30));

        let days = last_days(now);
        let result = (days[0], days[DAYS - 1]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_reset_at_the_next_midnight_when_the_day_just_started() {
        let now = at("2026-10-30T00:00:00Z");

        let expected_result = at("2026-10-31T00:00:00Z");

        let result = next_utc_day(now)
            .expect("Given a time in 2026, the next day should always be in range");

        assert_eq!(result, expected_result);
    }
}

//! # Usage History Contract
//!
//! Provides one check per rule of the [`UsageHistory`] contract. Each check takes an empty store
//! that also counts calls as a [`QuotaStore`], and a function that sets the clock of the store.

use std::num::NonZeroU32;

use jiff::Timestamp;
use jiff::civil::Date;
use pretty_assertions::assert_eq;
use uuid::Uuid;

use crate::shared::account_id::AccountId;
use crate::shared::channel::Channel;
use crate::shared::daily_usage::DailyUsage;
use crate::shared::quota::QuotaRequest;
use crate::shared::usage_key::UsageKey;
use crate::traits::quota_store::QuotaStore;
use crate::traits::usage_history::UsageHistory;

/// Returns the account with the UUID `number`.
fn account(number: u128) -> AccountId {
    AccountId::from_uuid(Uuid::from_u128(number))
}

/// Returns November `day`, 2026.
fn november(day: i8) -> Date {
    Date::new(2026, 11, day)
        .expect("Given a real calendar date, the creation of a date should always succeed")
}

/// Counts one call of `account_id` on `channel` at the time of the clock.
async fn count_call<S: QuotaStore>(store: &S, account_id: AccountId, channel: Channel) {
    let request = QuotaRequest {
        account_id,
        channel,
        weight: NonZeroU32::MIN,
        daily_limit: 10,
        minute_limit: 10,
    };
    store
        .consume(request)
        .await
        .expect("Given a store that can write, the count should always succeed");
}

/// The first day is in the list, the day before it is not, and the oldest day comes first.
pub(crate) async fn should_list_the_days_from_the_first_day_on_when_older_days_have_calls<
    S: QuotaStore + UsageHistory,
>(
    store: S,
    set_time: impl Fn(Timestamp),
) {
    for time in [
        "2026-11-24T23:59:59Z",
        "2026-11-25T00:00:00Z",
        "2026-11-27T12:00:00Z",
        "2026-11-27T12:00:01Z",
    ] {
        set_time(
            time.parse()
                .expect("Given a hardcoded RFC 3339 time, the parse should always succeed"),
        );
        count_call(&store, account(1), Channel::ApiKey).await;
    }
    let first_day = november(25);

    let expected_result = Ok(vec![
        DailyUsage {
            key: UsageKey::new(account(1), Channel::ApiKey, november(25)),
            calls: 1,
        },
        DailyUsage {
            key: UsageKey::new(account(1), Channel::ApiKey, november(27)),
            calls: 2,
        },
    ]);

    let result = store
        .list_since(account(1), Channel::ApiKey, first_day)
        .await;

    assert_eq!(result, expected_result);
}

/// The calls of another account and of another channel are not in the list.
pub(crate) async fn should_list_only_the_channel_of_the_account_when_others_have_calls<
    S: QuotaStore + UsageHistory,
>(
    store: S,
    set_time: impl Fn(Timestamp),
) {
    set_time(
        "2026-11-26T12:00:00Z"
            .parse()
            .expect("Given a hardcoded RFC 3339 time, the parse should always succeed"),
    );
    count_call(&store, account(1), Channel::ApiKey).await;
    count_call(&store, account(1), Channel::Login).await;
    count_call(&store, account(2), Channel::ApiKey).await;
    let first_day = november(1);

    let expected_result = Ok(vec![DailyUsage {
        key: UsageKey::new(account(1), Channel::ApiKey, november(26)),
        calls: 1,
    }]);

    let result = store
        .list_since(account(1), Channel::ApiKey, first_day)
        .await;

    assert_eq!(result, expected_result);
}

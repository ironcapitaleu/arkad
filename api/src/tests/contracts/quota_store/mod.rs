//! # Quota Store Contract
//!
//! Provides one check per rule of the [`QuotaStore`] contract. Each check takes an empty store and
//! a function that sets the clock of the store, and holds its own assertion. A `#[tokio::test]` of
//! the implementor calls the check with a new store.
//!
//! Each check sets the clock before its first count, so the counts never cross a minute that the
//! check does not choose. An implementor that takes its time from the database runs the checks
//! only if a test can set that time.

use std::num::NonZeroU32;
use std::sync::Arc;

use jiff::Timestamp;
use jiff::civil::Date;
use pretty_assertions::assert_eq;
use tokio::sync::Barrier;
use tokio::task::JoinSet;
use uuid::Uuid;

use crate::shared::account_id::AccountId;
use crate::shared::channel::Channel;
use crate::shared::daily_usage::DailyUsage;
use crate::shared::quota::{QuotaDecision, QuotaRequest, QuotaState};
use crate::shared::usage_key::UsageKey;
use crate::shared::window::Window;
use crate::traits::quota_store::QuotaStore;

/// Returns the account with the UUID `number`.
fn account(number: u128) -> AccountId {
    AccountId::from_uuid(Uuid::from_u128(number))
}

/// Returns the time of an RFC 3339 text, such as `2026-11-26T12:00:10Z`.
fn at(text: &str) -> Timestamp {
    text.parse()
        .expect("Given a hardcoded RFC 3339 time, the parse should always succeed")
}

/// Returns a request of account 1 on the API key channel, with invented limits.
fn request(weight: u32, daily_limit: u32, minute_limit: u32) -> QuotaRequest {
    QuotaRequest {
        account_id: account(1),
        channel: Channel::ApiKey,
        weight: NonZeroU32::new(weight)
            .expect("Given a hardcoded weight above 0, the creation should always succeed"),
        daily_limit,
        minute_limit,
    }
}

/// Counts a call that the check needs as a step before the call under test.
async fn consume_step<S: QuotaStore>(store: &S, request: QuotaRequest) -> QuotaDecision {
    store
        .consume(request)
        .await
        .expect("Given a store that can write, the count should always succeed")
}

/// The first call counts with its weight on both windows.
pub(crate) async fn should_allow_the_first_call_with_its_weight_when_no_call_counted_yet<
    S: QuotaStore,
>(
    store: S,
    set_time: impl Fn(Timestamp),
) {
    set_time(at("2026-11-26T12:00:10Z"));
    let first_call = request(3, 100, 10);

    let expected_result = Ok(QuotaDecision::Allowed(QuotaState {
        day_calls: 3,
        minute_calls: 3,
        counted_at: at("2026-11-26T12:00:10Z"),
    }));

    let result = store.consume(first_call).await;

    assert_eq!(result, expected_result);
}

/// Calls in one minute add their weights on both windows.
pub(crate) async fn should_add_the_weights_when_calls_fall_in_one_minute<S: QuotaStore>(
    store: S,
    set_time: impl Fn(Timestamp),
) {
    set_time(at("2026-11-26T12:00:10Z"));
    consume_step(&store, request(2, 100, 10)).await;
    set_time(at("2026-11-26T12:00:50Z"));
    let second_call = request(3, 100, 10);

    let expected_result = Ok(QuotaDecision::Allowed(QuotaState {
        day_calls: 5,
        minute_calls: 5,
        counted_at: at("2026-11-26T12:00:50Z"),
    }));

    let result = store.consume(second_call).await;

    assert_eq!(result, expected_result);
}

/// A call whose weight brings both counts to their limits exactly still counts.
pub(crate) async fn should_allow_the_call_when_the_weight_reaches_both_limits_exactly<
    S: QuotaStore,
>(
    store: S,
    set_time: impl Fn(Timestamp),
) {
    set_time(at("2026-11-26T12:00:10Z"));
    consume_step(&store, request(2, 5, 5)).await;
    let call_at_the_limits = request(3, 5, 5);

    let expected_result = Ok(QuotaDecision::Allowed(QuotaState {
        day_calls: 5,
        minute_calls: 5,
        counted_at: at("2026-11-26T12:00:10Z"),
    }));

    let result = store.consume(call_at_the_limits).await;

    assert_eq!(result, expected_result);
}

/// The daily limit rejects a call with the day window and the counts without the call.
pub(crate) async fn should_reject_with_the_day_window_when_the_daily_limit_does_not_allow_the_call<
    S: QuotaStore,
>(
    store: S,
    set_time: impl Fn(Timestamp),
) {
    set_time(at("2026-11-26T12:00:10Z"));
    consume_step(&store, request(3, 4, 10)).await;
    let call_past_the_day = request(2, 4, 10);

    let expected_result = Ok(QuotaDecision::Rejected {
        window: Window::Day,
        state: QuotaState {
            day_calls: 3,
            minute_calls: 3,
            counted_at: at("2026-11-26T12:00:10Z"),
        },
    });

    let result = store.consume(call_past_the_day).await;

    assert_eq!(result, expected_result);
}

/// The minute limit rejects a call with the minute window and the counts without the call.
pub(crate) async fn should_reject_with_the_minute_window_when_the_minute_limit_does_not_allow_the_call<
    S: QuotaStore,
>(
    store: S,
    set_time: impl Fn(Timestamp),
) {
    set_time(at("2026-11-26T12:00:10Z"));
    consume_step(&store, request(3, 100, 4)).await;
    let call_past_the_minute = request(2, 100, 4);

    let expected_result = Ok(QuotaDecision::Rejected {
        window: Window::Minute,
        state: QuotaState {
            day_calls: 3,
            minute_calls: 3,
            counted_at: at("2026-11-26T12:00:10Z"),
        },
    });

    let result = store.consume(call_past_the_minute).await;

    assert_eq!(result, expected_result);
}

/// If both limits reject a call, the decision names the day window.
pub(crate) async fn should_reject_with_the_day_window_when_both_limits_do_not_allow_the_call<
    S: QuotaStore,
>(
    store: S,
    set_time: impl Fn(Timestamp),
) {
    set_time(at("2026-11-26T12:00:10Z"));
    consume_step(&store, request(3, 4, 4)).await;
    let call_past_both = request(2, 4, 4);

    let expected_result = Ok(QuotaDecision::Rejected {
        window: Window::Day,
        state: QuotaState {
            day_calls: 3,
            minute_calls: 3,
            counted_at: at("2026-11-26T12:00:10Z"),
        },
    });

    let result = store.consume(call_past_both).await;

    assert_eq!(result, expected_result);
}

/// The limits hold for the first call of a day too, with counts of 0 in the decision.
pub(crate) async fn should_reject_the_first_call_of_a_day_when_its_weight_passes_a_limit<
    S: QuotaStore,
>(
    store: S,
    set_time: impl Fn(Timestamp),
) {
    set_time(at("2026-11-26T12:00:10Z"));
    let heavy_first_call = request(5, 4, 10);

    let expected_result = Ok(QuotaDecision::Rejected {
        window: Window::Day,
        state: QuotaState {
            day_calls: 0,
            minute_calls: 0,
            counted_at: at("2026-11-26T12:00:10Z"),
        },
    });

    let result = store.consume(heavy_first_call).await;

    assert_eq!(result, expected_result);
}

/// A rejected first call writes no count, so `get` returns `Ok(None)`.
pub(crate) async fn should_return_none_when_the_only_call_of_the_day_was_rejected<S: QuotaStore>(
    store: S,
    set_time: impl Fn(Timestamp),
) {
    set_time(at("2026-11-26T12:00:10Z"));
    consume_step(&store, request(5, 4, 10)).await;
    let day = Date::new(2026, 11, 26)
        .expect("Given a real calendar date, the creation of a date should always succeed");
    let key = UsageKey::new(account(1), Channel::ApiKey, day);

    let expected_result = Ok(None);

    let result = store.get(key).await;

    assert_eq!(result, expected_result);
}

/// A rejected call in a new clock minute reports a minute count of 0, not the count of the old
/// minute.
pub(crate) async fn should_report_a_minute_count_of_zero_when_a_call_in_a_new_minute_is_rejected<
    S: QuotaStore,
>(
    store: S,
    set_time: impl Fn(Timestamp),
) {
    set_time(at("2026-11-26T12:00:10Z"));
    consume_step(&store, request(3, 4, 10)).await;
    set_time(at("2026-11-26T12:01:10Z"));
    let call_past_the_day = request(2, 4, 10);

    let expected_result = Ok(QuotaDecision::Rejected {
        window: Window::Day,
        state: QuotaState {
            day_calls: 3,
            minute_calls: 0,
            counted_at: at("2026-11-26T12:01:10Z"),
        },
    });

    let result = store.consume(call_past_the_day).await;

    assert_eq!(result, expected_result);
}

/// Calls at the same time never take the count of the day past the daily limit.
///
/// The check starts 20 calls of weight 1 against a daily limit of 5, each as its own task. A
/// barrier holds every task until all 20 have started, so on a multi-thread runtime the calls
/// overlap.
pub(crate) async fn should_count_at_most_the_daily_limit_when_calls_run_at_the_same_time<
    S: QuotaStore + 'static,
>(
    store: S,
    set_time: impl Fn(Timestamp),
) {
    set_time(at("2026-11-26T12:00:10Z"));
    let store = Arc::new(store);
    let start = Arc::new(Barrier::new(20));
    let mut calls = JoinSet::new();
    for _ in 0..20 {
        let store = Arc::clone(&store);
        let start = Arc::clone(&start);
        calls.spawn(async move {
            start.wait().await;
            consume_step(store.as_ref(), request(1, 5, 100)).await
        });
    }
    calls.join_all().await;
    let day = Date::new(2026, 11, 26)
        .expect("Given a real calendar date, the creation of a date should always succeed");
    let key = UsageKey::new(account(1), Channel::ApiKey, day);

    let expected_result = Ok(Some(DailyUsage { key, calls: 5 }));

    let result = store.get(key).await;

    assert_eq!(result, expected_result);
}

/// A rejected call does not count, so a later call that fits counts from the earlier total.
pub(crate) async fn should_not_count_a_rejected_call_when_a_later_call_fits<S: QuotaStore>(
    store: S,
    set_time: impl Fn(Timestamp),
) {
    set_time(at("2026-11-26T12:00:10Z"));
    consume_step(&store, request(3, 4, 10)).await;
    consume_step(&store, request(2, 4, 10)).await;
    let call_that_fits = request(1, 4, 10);

    let expected_result = Ok(QuotaDecision::Allowed(QuotaState {
        day_calls: 4,
        minute_calls: 4,
        counted_at: at("2026-11-26T12:00:10Z"),
    }));

    let result = store.consume(call_that_fits).await;

    assert_eq!(result, expected_result);
}

/// A new clock minute in the same UTC day starts the minute count from the weight and keeps the
/// day count.
pub(crate) async fn should_start_the_minute_count_from_the_weight_when_a_new_minute_starts<
    S: QuotaStore,
>(
    store: S,
    set_time: impl Fn(Timestamp),
) {
    set_time(at("2026-11-26T12:00:59Z"));
    consume_step(&store, request(3, 100, 3)).await;
    set_time(at("2026-11-26T12:01:00Z"));
    let call_in_the_next_minute = request(2, 100, 3);

    let expected_result = Ok(QuotaDecision::Allowed(QuotaState {
        day_calls: 5,
        minute_calls: 2,
        counted_at: at("2026-11-26T12:01:00Z"),
    }));

    let result = store.consume(call_in_the_next_minute).await;

    assert_eq!(result, expected_result);
}

/// A new UTC day starts both counts from the weight.
pub(crate) async fn should_start_both_counts_from_the_weight_when_a_new_utc_day_starts<
    S: QuotaStore,
>(
    store: S,
    set_time: impl Fn(Timestamp),
) {
    set_time(at("2026-11-26T23:59:59Z"));
    consume_step(&store, request(4, 4, 10)).await;
    set_time(at("2026-11-27T00:00:00Z"));
    let call_on_the_next_day = request(2, 4, 10);

    let expected_result = Ok(QuotaDecision::Allowed(QuotaState {
        day_calls: 2,
        minute_calls: 2,
        counted_at: at("2026-11-27T00:00:00Z"),
    }));

    let result = store.consume(call_on_the_next_day).await;

    assert_eq!(result, expected_result);
}

/// The two channels of one account count apart.
pub(crate) async fn should_count_each_channel_apart_when_one_account_uses_both<S: QuotaStore>(
    store: S,
    set_time: impl Fn(Timestamp),
) {
    set_time(at("2026-11-26T12:00:10Z"));
    consume_step(&store, request(4, 4, 4)).await;
    let login_call = QuotaRequest {
        channel: Channel::Login,
        ..request(2, 4, 4)
    };

    let expected_result = Ok(QuotaDecision::Allowed(QuotaState {
        day_calls: 2,
        minute_calls: 2,
        counted_at: at("2026-11-26T12:00:10Z"),
    }));

    let result = store.consume(login_call).await;

    assert_eq!(result, expected_result);
}

/// Two accounts on one channel count apart.
pub(crate) async fn should_count_each_account_apart_when_two_accounts_use_one_channel<
    S: QuotaStore,
>(
    store: S,
    set_time: impl Fn(Timestamp),
) {
    set_time(at("2026-11-26T12:00:10Z"));
    consume_step(&store, request(4, 4, 4)).await;
    let call_of_another_account = QuotaRequest {
        account_id: account(2),
        ..request(2, 4, 4)
    };

    let expected_result = Ok(QuotaDecision::Allowed(QuotaState {
        day_calls: 2,
        minute_calls: 2,
        counted_at: at("2026-11-26T12:00:10Z"),
    }));

    let result = store.consume(call_of_another_account).await;

    assert_eq!(result, expected_result);
}

/// `get` returns the calls of the day that the store counted, without the rejected ones.
pub(crate) async fn should_return_the_calls_of_the_day_when_getting_a_counted_key<S: QuotaStore>(
    store: S,
    set_time: impl Fn(Timestamp),
) {
    set_time(at("2026-11-26T12:00:10Z"));
    consume_step(&store, request(2, 4, 10)).await;
    set_time(at("2026-11-26T12:05:10Z"));
    consume_step(&store, request(1, 4, 10)).await;
    consume_step(&store, request(2, 4, 10)).await;
    let day = Date::new(2026, 11, 26)
        .expect("Given a real calendar date, the creation of a date should always succeed");
    let key = UsageKey::new(account(1), Channel::ApiKey, day);

    let expected_result = Ok(Some(DailyUsage { key, calls: 3 }));

    let result = store.get(key).await;

    assert_eq!(result, expected_result);
}

/// `get` returns `Ok(None)` for a key whose day has no counted call.
pub(crate) async fn should_return_none_when_getting_a_key_without_calls<S: QuotaStore>(
    store: S,
    set_time: impl Fn(Timestamp),
) {
    set_time(at("2026-11-26T12:00:10Z"));
    consume_step(&store, request(2, 4, 10)).await;
    let other_day = Date::new(2026, 11, 25)
        .expect("Given a real calendar date, the creation of a date should always succeed");
    let key = UsageKey::new(account(1), Channel::ApiKey, other_day);

    let expected_result = Ok(None);

    let result = store.get(key).await;

    assert_eq!(result, expected_result);
}

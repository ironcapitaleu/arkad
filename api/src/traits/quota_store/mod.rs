//! # Quota Store
//!
//! Provides [`QuotaStore`], the port that counts the `/v1` calls of each account and enforces
//! the daily and the per-minute limit.
//!
//! ## Usage
//!
//! The access middleware counts each call before the handler runs:
//!
//! ```rust
//! use api::shared::quota::{QuotaDecision, QuotaRequest};
//! use api::traits::quota_store::QuotaStore;
//! use storage::WriteError;
//!
//! async fn allows_the_call<S: QuotaStore>(
//!     store: &S,
//!     request: QuotaRequest,
//! ) -> Result<bool, WriteError> {
//!     let decision = store.consume(request).await?;
//!     Ok(matches!(decision, QuotaDecision::Allowed(_)))
//! }
//! ```

use async_trait::async_trait;
use storage::ReadRepository;
use storage::WriteError;

use crate::shared::daily_usage::DailyUsage;
use crate::shared::quota::{QuotaDecision, QuotaRequest};
use crate::shared::usage_key::UsageKey;

/// Counts the calls of each account per channel and UTC day, and enforces the daily and the
/// per-minute limit.
///
/// The clock of the store sets the UTC day and the clock minute of a count. An implementor must
/// keep this contract:
///
/// - [`consume`](QuotaStore::consume) works as its doc says.
/// - [`get`](ReadRepository::get) returns the [`DailyUsage`] of the key, or `Ok(None)` if the
///   store counted no call for the key.
///
/// # Required Traits
///
/// - [`ReadRepository`]: gives the store its [`get`](ReadRepository::get) method, keyed by the
///   [`UsageKey`] of one account, channel, and UTC day.
#[async_trait]
pub trait QuotaStore: ReadRepository<Key = UsageKey, Record = DailyUsage> {
    /// Counts one call if both limits allow it, in one atomic step.
    ///
    /// The call counts only if the calls of the day plus the weight stay at or below
    /// `daily_limit`, and the calls of the minute plus the weight stay at or below
    /// `minute_limit`. This holds for the first call of a day too. A new UTC day and a new clock
    /// minute start their counts at 0. The limits hold when calls for one account run at the same
    /// time.
    ///
    /// Returns [`QuotaDecision::Allowed`] with the counts that include the call. Returns
    /// [`QuotaDecision::Rejected`] with the counts without the call if a limit does not allow it.
    /// A rejected call does not count. If both limits reject the call,
    /// [`Window::Day`](crate::shared::window::Window::Day) is the window of the decision.
    ///
    /// # Errors
    ///
    /// Returns a [`WriteError`] if the count cannot be written.
    async fn consume(&self, request: QuotaRequest) -> Result<QuotaDecision, WriteError>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::contracts::quota_store as contract;
    use crate::tests::fixtures::fake_quota_store::{FakeClock, FakeQuotaStore};

    const fn implements_quota_store<T: QuotaStore>() {}
    #[test]
    const fn should_implement_quota_store_for_fake_quota_store() {
        implements_quota_store::<FakeQuotaStore>();
    }

    /// Runs one contract check against a new fake whose clock the check sets.
    macro_rules! run_check {
        ($check:ident) => {{
            let clock = FakeClock::default();
            let store = FakeQuotaStore::new(clock.clone());
            contract::$check(store, |at| clock.set(at)).await;
        }};
    }

    #[tokio::test]
    async fn should_allow_the_first_call_with_its_weight_when_no_call_counted_yet() {
        run_check!(should_allow_the_first_call_with_its_weight_when_no_call_counted_yet);
    }

    #[tokio::test]
    async fn should_add_the_weights_when_calls_fall_in_one_minute() {
        run_check!(should_add_the_weights_when_calls_fall_in_one_minute);
    }

    #[tokio::test]
    async fn should_allow_the_call_when_the_weight_reaches_both_limits_exactly() {
        run_check!(should_allow_the_call_when_the_weight_reaches_both_limits_exactly);
    }

    #[tokio::test]
    async fn should_reject_with_the_day_window_when_the_daily_limit_does_not_allow_the_call() {
        run_check!(should_reject_with_the_day_window_when_the_daily_limit_does_not_allow_the_call);
    }

    #[tokio::test]
    async fn should_reject_with_the_minute_window_when_the_minute_limit_does_not_allow_the_call() {
        run_check!(
            should_reject_with_the_minute_window_when_the_minute_limit_does_not_allow_the_call
        );
    }

    #[tokio::test]
    async fn should_reject_with_the_day_window_when_both_limits_do_not_allow_the_call() {
        run_check!(should_reject_with_the_day_window_when_both_limits_do_not_allow_the_call);
    }

    #[tokio::test]
    async fn should_reject_the_first_call_of_a_day_when_its_weight_passes_a_limit() {
        run_check!(should_reject_the_first_call_of_a_day_when_its_weight_passes_a_limit);
    }

    #[tokio::test]
    async fn should_return_none_when_the_only_call_of_the_day_was_rejected() {
        run_check!(should_return_none_when_the_only_call_of_the_day_was_rejected);
    }

    #[tokio::test]
    async fn should_report_a_minute_count_of_zero_when_a_call_in_a_new_minute_is_rejected() {
        run_check!(should_report_a_minute_count_of_zero_when_a_call_in_a_new_minute_is_rejected);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn should_count_at_most_the_daily_limit_when_calls_run_at_the_same_time() {
        run_check!(should_count_at_most_the_daily_limit_when_calls_run_at_the_same_time);
    }

    #[tokio::test]
    async fn should_not_count_a_rejected_call_when_a_later_call_fits() {
        run_check!(should_not_count_a_rejected_call_when_a_later_call_fits);
    }

    #[tokio::test]
    async fn should_start_the_minute_count_from_the_weight_when_a_new_minute_starts() {
        run_check!(should_start_the_minute_count_from_the_weight_when_a_new_minute_starts);
    }

    #[tokio::test]
    async fn should_start_both_counts_from_the_weight_when_a_new_utc_day_starts() {
        run_check!(should_start_both_counts_from_the_weight_when_a_new_utc_day_starts);
    }

    #[tokio::test]
    async fn should_count_each_channel_apart_when_one_account_uses_both() {
        run_check!(should_count_each_channel_apart_when_one_account_uses_both);
    }

    #[tokio::test]
    async fn should_count_each_account_apart_when_two_accounts_use_one_channel() {
        run_check!(should_count_each_account_apart_when_two_accounts_use_one_channel);
    }

    #[tokio::test]
    async fn should_return_the_calls_of_the_day_when_getting_a_counted_key() {
        run_check!(should_return_the_calls_of_the_day_when_getting_a_counted_key);
    }

    #[tokio::test]
    async fn should_return_none_when_getting_a_key_without_calls() {
        run_check!(should_return_none_when_getting_a_key_without_calls);
    }
}

//! # Usage History
//!
//! Provides [`UsageHistory`], the port that lists the counted calls of an account per UTC day.

use async_trait::async_trait;
use jiff::civil::Date;
use storage::ReadError;

use crate::shared::account_id::AccountId;
use crate::shared::channel::Channel;
use crate::shared::daily_usage::DailyUsage;

/// Lists the counted calls of an account per UTC day, for the account area.
#[async_trait]
pub trait UsageHistory: Send + Sync {
    /// Returns the [`DailyUsage`] of each UTC day from `first_day` on with a counted call of
    /// `account_id` on `channel`, the oldest day first.
    ///
    /// A day without a counted call is not in the list.
    ///
    /// # Errors
    ///
    /// Returns a [`ReadError`] if the counts cannot be read.
    async fn list_since(
        &self,
        account_id: AccountId,
        channel: Channel,
        first_day: Date,
    ) -> Result<Vec<DailyUsage>, ReadError>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::contracts::usage_history as contract;
    use crate::tests::fixtures::fake_quota_store::{FakeClock, FakeQuotaStore};

    const fn implements_usage_history<T: UsageHistory>() {}
    #[test]
    const fn should_implement_usage_history_for_fake_quota_store() {
        implements_usage_history::<FakeQuotaStore>();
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
    async fn should_list_the_days_from_the_first_day_on_when_older_days_have_calls() {
        run_check!(should_list_the_days_from_the_first_day_on_when_older_days_have_calls);
    }

    #[tokio::test]
    async fn should_list_only_the_channel_of_the_account_when_others_have_calls() {
        run_check!(should_list_only_the_channel_of_the_account_when_others_have_calls);
    }
}

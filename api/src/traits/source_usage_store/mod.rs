//! # Source Usage Store
//!
//! Provides [`SourceUsageStore`], the port that counts the API calls of an account per call source.

use async_trait::async_trait;
use jiff::civil::Date;
use storage::{ReadError, WriteError};

use crate::shared::account_id::AccountId;
use crate::shared::counted_call::CountedCall;
use crate::shared::source_usage::SourceUsage;

/// Counts the API calls of an account per call source and UTC day, for the account area.
///
/// The counts never decide on a call. A [`QuotaStore`](crate::traits::quota_store::QuotaStore)
/// does that.
#[async_trait]
pub trait SourceUsageStore: Send + Sync {
    /// Adds `call` to the counts of its account, source, and day.
    ///
    /// An allowed call adds its weight to the calls. A rejected call adds 1 to the rejections of
    /// its window. No count is lost when calls run at the same time.
    ///
    /// # Errors
    ///
    /// Returns a [`WriteError`] if the count cannot be written.
    async fn count(&self, call: CountedCall) -> Result<(), WriteError>;

    /// Returns the [`SourceUsage`] of each source and UTC day of `account_id` from `first_day` on,
    /// the oldest day first.
    ///
    /// A source without a call on a day has no entry for that day.
    ///
    /// # Errors
    ///
    /// Returns a [`ReadError`] if the counts cannot be read.
    async fn list_since(
        &self,
        account_id: AccountId,
        first_day: Date,
    ) -> Result<Vec<SourceUsage>, ReadError>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::contracts::source_usage_store as contract;
    use crate::tests::fixtures::fake_source_usage_store::FakeSourceUsageStore;

    const fn implements_source_usage_store<T: SourceUsageStore>() {}
    #[test]
    const fn should_implement_source_usage_store_for_fake_source_usage_store() {
        implements_source_usage_store::<FakeSourceUsageStore>();
    }

    #[tokio::test]
    async fn should_count_allowed_and_rejected_calls_apart_when_a_source_has_both() {
        contract::should_count_allowed_and_rejected_calls_apart_when_a_source_has_both(
            FakeSourceUsageStore::default(),
        )
        .await;
    }

    #[tokio::test]
    async fn should_count_each_source_apart_when_an_account_has_more_than_one() {
        contract::should_count_each_source_apart_when_an_account_has_more_than_one(
            FakeSourceUsageStore::default(),
        )
        .await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn should_count_every_call_when_calls_run_at_the_same_time() {
        contract::should_count_every_call_when_calls_run_at_the_same_time(
            FakeSourceUsageStore::default(),
        )
        .await;
    }

    #[tokio::test]
    async fn should_list_only_the_account_from_the_first_day_on_when_others_have_calls() {
        contract::should_list_only_the_account_from_the_first_day_on_when_others_have_calls(
            FakeSourceUsageStore::default(),
        )
        .await;
    }
}

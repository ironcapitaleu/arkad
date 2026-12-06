//! # Quota
//!
//! Provides the types of one count of a [`QuotaStore`](crate::traits::quota_store::QuotaStore):
//! the [`QuotaRequest`] a caller sends, the [`QuotaDecision`] it gets back, and the [`QuotaState`]
//! that the decision holds.

use std::num::NonZeroU32;

use jiff::Timestamp;

use crate::shared::account_id::AccountId;
use crate::shared::channel::Channel;
use crate::shared::window::Window;

/// One call to count, with the limits that the call must stay within.
///
/// The caller reads the limits from the plan of the account, so the store holds no plan values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuotaRequest {
    /// The account that makes the call.
    pub account_id: AccountId,
    /// The channel of the call.
    pub channel: Channel,
    /// How much the call counts. A call of an old API version can count more than 1.
    pub weight: NonZeroU32,
    /// The most calls the account can make on the channel in one UTC day.
    pub daily_limit: u32,
    /// The most calls the account can make on the channel in one clock minute.
    pub minute_limit: u32,
}

/// The answer of a [`QuotaStore`](crate::traits::quota_store::QuotaStore) to one [`QuotaRequest`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuotaDecision {
    /// Both limits allow the call. The state holds the counts with the call.
    Allowed(QuotaState),
    /// A limit does not allow the call, so the store did not count it.
    Rejected {
        /// The window whose limit rejected the call.
        window: Window,
        /// The counts without the call.
        state: QuotaState,
    },
}

/// The counts of one account and channel at the time of a count.
///
/// The `RateLimit` headers of a response come from these values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuotaState {
    /// The sum of the weights of the calls that the store counted on the UTC day.
    pub day_calls: u32,
    /// The sum of the weights of the calls that the store counted in the clock minute.
    pub minute_calls: u32,
    /// The time of the count, by the clock of the store. The counts belong to the clock minute of
    /// this time.
    pub counted_at: Timestamp,
}

#[cfg(test)]
mod tests {
    use std::fmt::Debug;

    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    const fn implements_value_traits<T: Debug + Clone + Copy + PartialEq + Eq>() {}

    #[test]
    const fn should_implement_auto_traits_for_quota_request() {
        implements_auto_traits::<QuotaRequest>();
    }

    #[test]
    const fn should_implement_value_traits_for_quota_request() {
        implements_value_traits::<QuotaRequest>();
    }

    #[test]
    const fn should_implement_auto_traits_for_quota_decision() {
        implements_auto_traits::<QuotaDecision>();
    }

    #[test]
    const fn should_implement_value_traits_for_quota_decision() {
        implements_value_traits::<QuotaDecision>();
    }

    #[test]
    const fn should_implement_auto_traits_for_quota_state() {
        implements_auto_traits::<QuotaState>();
    }

    #[test]
    const fn should_implement_value_traits_for_quota_state() {
        implements_value_traits::<QuotaState>();
    }
}

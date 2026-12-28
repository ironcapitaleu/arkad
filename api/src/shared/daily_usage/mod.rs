//! # Daily Usage
//!
//! Provides [`DailyUsage`], the calls of one account on one channel on one UTC day.

use crate::shared::usage_key::UsageKey;

/// The calls of one account on one channel on one UTC day, for the account area.
///
/// A [`QuotaStore`](crate::traits::quota_store::QuotaStore) returns it for a [`UsageKey`], and a
/// [`UsageHistory`](crate::traits::usage_history::UsageHistory) lists it per day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DailyUsage {
    /// The account, the channel, and the UTC day of the count.
    pub key: UsageKey,
    /// The sum of the weights of the calls that the store counted on the day.
    pub calls: u32,
}

#[cfg(test)]
mod tests {
    use std::fmt::Debug;
    use std::hash::Hash;

    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_daily_usage() {
        implements_auto_traits::<DailyUsage>();
    }

    const fn implements_value_traits<T: Debug + Clone + Copy + PartialEq + Eq + Hash>() {}
    #[test]
    const fn should_implement_value_traits_for_daily_usage() {
        implements_value_traits::<DailyUsage>();
    }
}

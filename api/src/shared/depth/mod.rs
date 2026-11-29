//! # Depth
//!
//! Provides the [`Depth`] of data that a plan gives one channel on `/v1`.

use std::num::NonZeroU16;

/// How much data a call to `/v1` can read: the most recent fiscal years only, or everything.
///
/// The plan of the account sets the depth, separately for each channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Depth {
    /// The most recent fiscal years only, without segments and without the lineage of a fact.
    Recent {
        /// How many fiscal years, counted back from the latest one.
        fiscal_years: NonZeroU16,
    },
    /// Every fiscal year in the store, with segments and with the lineage of a fact.
    Full,
}

#[cfg(test)]
mod tests {
    use std::fmt::Debug;
    use std::hash::Hash;

    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_depth() {
        implements_auto_traits::<Depth>();
    }

    const fn implements_value_traits<T: Debug + Clone + Copy + PartialEq + Eq + Hash>() {}
    #[test]
    const fn should_implement_value_traits_for_depth() {
        implements_value_traits::<Depth>();
    }
}

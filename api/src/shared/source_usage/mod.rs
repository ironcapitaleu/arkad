//! # Source Usage
//!
//! Provides [`SourceUsage`], the calls of one account from one source on one UTC day.

use jiff::civil::Date;

use crate::shared::call_source::CallSource;

/// The calls of one account from one source on one UTC day, for the account area.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SourceUsage {
    /// What the calls came from.
    pub source: CallSource,
    /// The UTC day of the counts.
    pub day: Date,
    /// The sum of the weights of the calls that the limits allowed.
    pub calls: u32,
    /// The number of calls that the daily limit rejected.
    pub day_rejected: u32,
    /// The number of calls that the per-minute limit rejected.
    pub minute_rejected: u32,
}

#[cfg(test)]
mod tests {
    use std::fmt::Debug;

    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_source_usage() {
        implements_auto_traits::<SourceUsage>();
    }

    const fn implements_value_traits<T: Debug + Copy + Eq>() {}
    #[test]
    const fn should_implement_value_traits_for_source_usage() {
        implements_value_traits::<SourceUsage>();
    }
}

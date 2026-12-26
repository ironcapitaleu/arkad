//! # Plausibility Checks
//!
//! Provides the [`PlausibilityCheck`]s that find suspect values in a company file, and the
//! [`PlausibilityReport`] that holds the companies with a hit.
//!
//! A [`FileCheck`](crate::contract::FileCheck) tests the form of a file and stops the release. A
//! plausibility check tests if the values contradict each other. It only reports: a hit is a
//! suspect, not a proven fault, and stops no release.
//!
//! To add a check, write its rule in a module of its own, and add a variant to
//! [`PlausibilityCheck`]. The compiler names each `match` that needs the variant. Then add the
//! variant to [`PlausibilityCheck::ALL`], which the compiler does not check.
//!
//! ## Modules
//!
//! - `issued_shown_as_outstanding`: The rule on issued shares that stand as shares outstanding.
//! - `missing_buyback`: The rule on a year without a buyback in which the treasury shares rise.
//! - [`plausibility_report`]: The [`PlausibilityReport`] and its comparison with the last release.
//! - `share_counts`: The counts of issued shares and of treasury shares.
//! - `values`: The readers of the arrays of a company file.

use std::fmt::{self, Display, Formatter};

use serde_json::Value;

mod issued_shown_as_outstanding;
mod missing_buyback;
pub mod plausibility_report;
mod share_counts;
mod values;

pub use plausibility_report::{CheckHits, CountRise, PlausibilityReport};

/// A check that finds suspect values in a company file.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PlausibilityCheck {
    /// The shares outstanding of a date are within 0.5% of the issued shares, and the treasury
    /// shares are at least 2% of the issued shares.
    IssuedShownAsOutstanding,
    /// A fiscal year has no `ShareRepurchases`, and its treasury shares rise by at least 2%, and
    /// by at least 1% of the issued shares.
    MissingBuyback,
}

impl PlausibilityCheck {
    /// Every check, in the order of the variants.
    pub const ALL: [Self; 2] = [Self::IssuedShownAsOutstanding, Self::MissingBuyback];

    /// Returns the version of the rule. Raise it with each change of the rule or of a threshold,
    /// so that no build compares the counts of two rules.
    #[must_use]
    pub const fn version(self) -> u32 {
        match self {
            Self::IssuedShownAsOutstanding | Self::MissingBuyback => 1,
        }
    }

    /// Returns the latest period end of the company file that the check hits, or `None` if the
    /// check hits none.
    ///
    /// Run it on a body that passed its schema and the check of the table lengths.
    #[must_use]
    pub fn latest_hit(self, body: &Value) -> Option<&str> {
        match self {
            Self::IssuedShownAsOutstanding => issued_shown_as_outstanding::latest_hit(body),
            Self::MissingBuyback => missing_buyback::latest_hit(body),
        }
    }
}

impl Display for PlausibilityCheck {
    /// Writes the name of the check in `snake_case`, such as `missing_buyback`.
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::IssuedShownAsOutstanding => "issued_shown_as_outstanding",
            Self::MissingBuyback => "missing_buyback",
        })
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn should_write_the_name_in_snake_case_when_displaying_a_check() {
        let check = PlausibilityCheck::MissingBuyback;

        let expected_result = "missing_buyback";

        let result = check.to_string();

        assert_eq!(result, expected_result);
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_plausibility_check() {
        implements_auto_traits::<PlausibilityCheck>();
    }
}

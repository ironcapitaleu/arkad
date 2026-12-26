//! # Assay
//!
//! Provides the [`PlausibilityCheck`]s that find suspect values in the company data of arkad. An
//! assay is the test of how pure a metal is, and this crate tests the company files.
//!
//! A plausibility check tests if the values of a company file contradict each other. A **hit** is a
//! date of the file with such a value. It is a suspect, not a proven fault, and the check only
//! reports it.
//!
//! [`PlausibilityReport`] collects the companies with a hit of all company files.
//!
//! ## Modules
//!
//! - `issued_shown_as_outstanding`: The rule on issued shares that stand as shares outstanding.
//! - `missing_buyback`: The rule on a year without a buyback in which the treasury shares rise.
//! - [`plausibility_report`]: The [`PlausibilityReport`] of a release.
//! - `share_counts`: The counts of issued shares and of treasury shares.
//! - `values`: The readers of the arrays of a company file.

use std::fmt::{self, Display, Formatter};

use serde_json::Value;

mod issued_shown_as_outstanding;
mod missing_buyback;
pub mod plausibility_report;
mod share_counts;
mod values;

pub use plausibility_report::{CheckHits, PlausibilityReport};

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
    /// Every check, in the order of the variants. The compiler does not check that the list is
    /// complete, so add each new variant here.
    pub const ALL: [Self; 2] = [Self::IssuedShownAsOutstanding, Self::MissingBuyback];

    /// Returns the version of the rule. Two counts are comparable only if their versions are equal.
    /// Raise it with each change of the rule or of a threshold.
    #[must_use]
    pub const fn version(self) -> u32 {
        match self {
            Self::IssuedShownAsOutstanding | Self::MissingBuyback => 1,
        }
    }

    /// Returns the latest period end of the company file that the check hits, or `None` if the
    /// check hits none.
    ///
    /// The body is a company file, as the export job writes it. A file of another form can give no
    /// hit or a wrong one.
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

    use serde_json::json;

    use super::*;

    /// Returns a company file that only the check `IssuedShownAsOutstanding` hits.
    fn company_with_issued_shares_as_outstanding() -> Value {
        let entry = |concept: &str, value: i64| {
            json!({
                "concept": concept,
                "place": "company",
                "period_ends": ["2025-12-31"],
                "values": [value],
                "filed": ["2026-02-19"],
            })
        };
        json!({
            "shares": {"period_ends": ["2025-12-31"], "shares_outstanding": [1_000]},
            "share_counts": {
                "counts": [
                    entry("CommonSharesIssued", 1_000),
                    entry("CommonTreasurySharesHeld", 100),
                ],
                "splits": [],
            },
        })
    }

    #[test]
    fn should_return_the_hits_of_each_check_when_only_the_first_check_hits_the_file() {
        let body = company_with_issued_shares_as_outstanding();

        let expected_result = [Some("2025-12-31"), None];

        let result = PlausibilityCheck::ALL.map(|check| check.latest_hit(&body));

        assert_eq!(result, expected_result);
    }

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

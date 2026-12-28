//! # Data Quality
//!
//! Provides the [`PlausibilityCheck`]s that find suspect values in the company data of arkad.
//!
//! A plausibility check tests if the values of a company file contradict each other. A **hit** is a
//! date of the file with such a value. It is a suspect, not a proven fault, and the check only
//! reports it.
//!
//! [`PlausibilityReport`] holds the companies with a hit, by check.
//!
//! ## Modules
//!
//! - `balance_mismatch`: The rule on assets that differ from the liabilities and the equity.
//! - [`benchmark`]: The scores of a few companies against the figures of their reports.
//! - `cash_flow_mismatch`: The rule on cash flows whose sum differs from the change in cash.
//! - `comprehensive_income_mismatch`: The rule on a comprehensive income that differs from its parts.
//! - `gross_profit_mismatch`: The rule on a gross profit that differs from the revenue less its cost.
//! - `issued_shown_as_outstanding`: The rule on issued shares that stand as shares outstanding.
//! - `missing_buyback`: The rule on a year without a buyback in which the treasury shares rise.
//! - `missing_newest_period`: The rule on a report that is newer than the figures of its company.
//! - `operating_income_above_revenue`: The rule on an operating income that is above the revenue.
//! - [`plausibility_report`]: The [`PlausibilityReport`] of a release.
//! - `share_counts`: The counts of issued shares and of treasury shares.
//! - `statements`: The statement lines of a period, and the tolerance of the checks that test
//!   if they add up.
//! - `values`: The readers of the arrays of a company file.

use std::fmt::{self, Display, Formatter};

use serde_json::Value;

mod balance_mismatch;
pub mod benchmark;
mod cash_flow_mismatch;
mod comprehensive_income_mismatch;
mod gross_profit_mismatch;
mod issued_shown_as_outstanding;
mod missing_buyback;
mod missing_newest_period;
mod operating_income_above_revenue;
pub mod plausibility_report;
mod share_counts;
mod statements;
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
    /// The newest annual or quarterly report ends more than 20 days after the last period of the figures, or the
    /// company has no figures.
    MissingNewestPeriod,
    /// The operating income of a period is above its revenue, and at least 1 million.
    OperatingIncomeAboveRevenue,
    /// The assets of a period differ from the liabilities and the equity by more than 0.5% of the
    /// larger total, and by more than 1 million.
    BalanceMismatch,
    /// The revenue of a period less its cost differs from the gross profit by more than 0.5% of the
    /// revenue, and by more than 1 million.
    GrossProfitMismatch,
    /// The sum of the three cash flows of a period differs from the change in cash by more than 0.5% of
    /// the largest of the four, and by more than 1 million. It fits neither with the exchange rate effect
    /// nor without it.
    CashFlowMismatch,
    /// The sum of the net income and the other comprehensive income of a period differs from the
    /// comprehensive income by more than 0.5% of the largest of the three, and by more than 1 million. A
    /// period with a noncontrolling interest is not tested.
    ComprehensiveIncomeMismatch,
}

impl PlausibilityCheck {
    /// Every check, in the order of the variants. The compiler does not check that the list is
    /// complete, so add each new variant here.
    pub const ALL: [Self; 8] = [
        Self::IssuedShownAsOutstanding,
        Self::MissingBuyback,
        Self::MissingNewestPeriod,
        Self::OperatingIncomeAboveRevenue,
        Self::BalanceMismatch,
        Self::GrossProfitMismatch,
        Self::CashFlowMismatch,
        Self::ComprehensiveIncomeMismatch,
    ];

    /// Returns the version of the rule. Two counts are comparable only if their versions are equal.
    /// Raise it with each change of the rule or of a threshold.
    #[must_use]
    pub const fn version(self) -> u32 {
        match self {
            Self::IssuedShownAsOutstanding
            | Self::MissingBuyback
            | Self::MissingNewestPeriod
            | Self::OperatingIncomeAboveRevenue
            | Self::BalanceMismatch
            | Self::GrossProfitMismatch
            | Self::CashFlowMismatch
            | Self::ComprehensiveIncomeMismatch => 1,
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
            Self::MissingNewestPeriod => missing_newest_period::latest_hit(body),
            Self::OperatingIncomeAboveRevenue => operating_income_above_revenue::latest_hit(body),
            Self::BalanceMismatch => balance_mismatch::latest_hit(body),
            Self::GrossProfitMismatch => gross_profit_mismatch::latest_hit(body),
            Self::CashFlowMismatch => cash_flow_mismatch::latest_hit(body),
            Self::ComprehensiveIncomeMismatch => comprehensive_income_mismatch::latest_hit(body),
        }
    }
}

impl Display for PlausibilityCheck {
    /// Writes the name of the check in `snake_case`, such as `missing_buyback`.
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::IssuedShownAsOutstanding => "issued_shown_as_outstanding",
            Self::MissingBuyback => "missing_buyback",
            Self::MissingNewestPeriod => "missing_newest_period",
            Self::OperatingIncomeAboveRevenue => "operating_income_above_revenue",
            Self::BalanceMismatch => "balance_mismatch",
            Self::GrossProfitMismatch => "gross_profit_mismatch",
            Self::CashFlowMismatch => "cash_flow_mismatch",
            Self::ComprehensiveIncomeMismatch => "comprehensive_income_mismatch",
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

        let expected_result = [Some("2025-12-31"), None, None, None, None, None, None, None];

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

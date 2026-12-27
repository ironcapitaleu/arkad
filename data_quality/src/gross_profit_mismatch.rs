//! # Gross Profit Mismatch
//!
//! Provides [`latest_hit`] of the check
//! [`GrossProfitMismatch`](crate::PlausibilityCheck::GrossProfitMismatch).

use serde_json::Value;

use crate::statements::{Period, differ, latest_period};

/// Returns the latest period end at which the revenue less its cost differs from the gross profit.
pub fn latest_hit(body: &Value) -> Option<&str> {
    latest_period(body, |period| is_hit(period).unwrap_or(false))
}

/// Returns `None` if the period lacks one of the three lines.
fn is_hit(period: Period) -> Option<bool> {
    let revenue = period.line("Revenue")?;
    let cost = period.line("CostOfRevenue")?;
    let gross_profit = period.line("GrossProfit")?;
    Some(differ(revenue - cost, gross_profit, revenue))
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use serde_json::json;

    use super::*;

    /// Returns a company file with the three lines of the fiscal year that ends on 2026-06-30.
    fn company(revenue: i64, cost: Option<i64>, gross_profit: i64) -> Value {
        json!({"financials": {"annual": {
            "period_ends": ["2026-06-30"],
            "lines": {
                "Revenue": [revenue],
                "CostOfRevenue": [cost],
                "GrossProfit": [gross_profit],
            },
        }}})
    }

    #[test]
    fn should_return_the_year_when_the_cost_of_lantronix_comes_from_another_filing() {
        // Release of 2026-12-26. The cost comes from 0001683168-26-008447, and the other lines from
        // 0001683168-26-006754.
        let body = company(120_899_000, Some(255_000), 52_923_000);

        let expected_result = Some("2026-06-30");

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_lines_add_up() {
        let body = company(120_899_000, Some(67_976_000), 52_923_000);

        let expected_result = None;

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_gap_is_half_a_percent_of_the_revenue() {
        let body = company(1_000_000_000, Some(600_000_000), 395_000_000);

        let expected_result = None;

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_year_has_no_cost() {
        let body = company(120_899_000, None, 52_923_000);

        let expected_result = None;

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }
}

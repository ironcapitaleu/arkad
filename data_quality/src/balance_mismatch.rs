//! # Balance Mismatch
//!
//! Provides [`latest_hit`] of the check
//! [`BalanceMismatch`](crate::PlausibilityCheck::BalanceMismatch).

use serde_json::Value;

use crate::statements::{Period, differ, largest, latest_period};

/// Returns the latest period end at which the assets differ from the liabilities and the equity.
pub fn latest_hit(body: &Value) -> Option<&str> {
    latest_period(body, |period| is_hit(period).unwrap_or(false))
}

/// Returns `None` if the period lacks one of the two totals.
fn is_hit(period: Period) -> Option<bool> {
    let assets = period.line("Assets")?;
    let claims = period.line("LiabilitiesAndEquity")?;
    Some(differ(assets, claims, largest(&[assets, claims])))
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use serde_json::json;

    use super::*;

    /// Returns a company file with the two totals of the quarter that ends on 2025-06-29.
    fn company(assets: Option<i64>, claims: Option<i64>) -> Value {
        json!({"financials": {"quarterly": {
            "period_ends": ["2025-06-29"],
            "lines": {"Assets": [assets], "LiabilitiesAndEquity": [claims]},
        }}})
    }

    #[test]
    fn should_return_the_quarter_when_general_dynamics_has_totals_of_two_filings() {
        // Release of 2026-12-26. The assets come from 0000040533-26-000032, and the other total from
        // 0000040533-25-000035.
        let body = company(Some(57_249_000_000), Some(56_888_000_000));

        let expected_result = Some("2025-06-29");

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_totals_are_equal() {
        let body = company(Some(56_888_000_000), Some(56_888_000_000));

        let expected_result = None;

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_gap_is_half_a_percent_of_the_larger_total() {
        let body = company(Some(995_000_000), Some(1_000_000_000));

        let expected_result = None;

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_gap_is_half_a_percent_of_the_larger_assets() {
        let body = company(Some(1_000_000_000), Some(995_000_000));

        let expected_result = None;

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_period_has_no_assets() {
        let body = company(None, Some(56_888_000_000));

        let expected_result = None;

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }
}

//! # Comprehensive Income Mismatch
//!
//! Provides [`latest_hit`] of the check
//! [`ComprehensiveIncomeMismatch`](crate::PlausibilityCheck::ComprehensiveIncomeMismatch).

use serde_json::Value;

use crate::statements::{Period, differ, largest, latest_period};

/// The lines that show a noncontrolling interest.
const NONCONTROLLING_INTEREST_LINES: [&str; 2] = [
    "NetIncomeAttributableToNoncontrollingInterest",
    "NoncontrollingInterest",
];

/// Returns the latest period end at which the sum of the net income and the other comprehensive income
/// differs from the comprehensive income.
pub fn latest_hit(body: &Value) -> Option<&str> {
    latest_period(body, |period| is_hit(period).unwrap_or(false))
}

/// Returns `None` if the period lacks one of the three lines, or if the company has a noncontrolling
/// interest.
///
/// With such an interest, one line can hold the share of the parent and another one the whole group. The
/// file does not tell which.
fn is_hit(period: Period) -> Option<bool> {
    let has_noncontrolling_interest = NONCONTROLLING_INTEREST_LINES
        .into_iter()
        .filter_map(|concept| period.line(concept))
        .any(|value| value.abs() > 0.0);
    if has_noncontrolling_interest {
        return None;
    }
    let net_income = period.line("NetIncome")?;
    let other = period.line("OtherComprehensiveIncome")?;
    let comprehensive_income = period.line("ComprehensiveIncome")?;
    let base = largest(&[net_income, other, comprehensive_income]);
    Some(differ(net_income + other, comprehensive_income, base))
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use serde_json::json;

    use super::*;

    /// Returns a company file with the comprehensive income of Colony Bankcorp for 2025 and the given
    /// net income.
    fn company(net_income: Option<i64>) -> Value {
        json!({"financials": {"annual": {
            "period_ends": ["2025-12-31"],
            "lines": {
                "NetIncome": [net_income],
                "OtherComprehensiveIncome": [13_074_000],
                "ComprehensiveIncome": [41_327_000],
            },
        }}})
    }

    #[test]
    fn should_return_the_year_when_the_net_income_of_colony_bankcorp_comes_from_another_filing() {
        // Release of 2026-12-26. The net income comes from 0001104659-26-057671, and the other lines from
        // 0000711669-26-000007.
        let body = company(Some(6_613_000));

        let expected_result = Some("2025-12-31");

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_lines_add_up() {
        let body = company(Some(28_253_000));

        let expected_result = None;

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_gap_is_1_million() {
        let body = company(Some(27_253_000));

        let expected_result = None;

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_gap_is_half_a_percent_of_the_comprehensive_income() {
        // The parts give 995 million.
        let mut body = company(Some(981_926_000));
        body["financials"]["annual"]["lines"]["ComprehensiveIncome"] = json!([1_000_000_000]);

        let expected_result = None;

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_only_the_balance_sheet_has_a_noncontrolling_interest() {
        let mut body = company(Some(6_613_000));
        body["financials"]["annual"]["lines"]["NoncontrollingInterest"] = json!([500_000]);

        let expected_result = None;

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_a_part_of_the_income_belongs_to_a_noncontrolling_interest() {
        let mut body = company(Some(6_613_000));
        body["financials"]["annual"]["lines"]["NetIncomeAttributableToNoncontrollingInterest"] =
            json!([500_000]);

        let expected_result = None;

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_year_when_the_noncontrolling_interest_is_0() {
        let mut body = company(Some(6_613_000));
        body["financials"]["annual"]["lines"]["NoncontrollingInterest"] = json!([0]);

        let expected_result = Some("2025-12-31");

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_year_has_no_net_income() {
        let body = company(None);

        let expected_result = None;

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }
}

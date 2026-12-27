//! # Operating Income Above Revenue
//!
//! Provides [`latest_hit`] of the check
//! [`OperatingIncomeAboveRevenue`](crate::PlausibilityCheck::OperatingIncomeAboveRevenue).

use serde_json::Value;

use crate::values::numbers_by_date;

/// The smallest operating income of a hit, in full currency units.
const MIN_OPERATING_INCOME: f64 = 1_000_000.0;

/// Returns the latest period end at which `OperatingIncome` is above `Revenue`.
///
/// Skips a period without one of the two lines, and one with an operating income below [`MIN_OPERATING_INCOME`]. A
/// revenue below zero can be a hit.
pub fn latest_hit(body: &Value) -> Option<&str> {
    ["annual", "quarterly"]
        .into_iter()
        .flat_map(|frequency| {
            let figures = &body["financials"][frequency];
            let numbers_of =
                |line: &str| numbers_by_date(&figures["period_ends"], &figures["lines"][line]);
            numbers_of("Revenue").zip(numbers_of("OperatingIncome"))
        })
        .filter_map(|((date, revenue), (_, income))| is_hit(income?, revenue?).then_some(date))
        .max()
}

/// Returns `true` if the operating income is a hit next to the revenue.
fn is_hit(income: f64, revenue: f64) -> bool {
    income > revenue && income >= MIN_OPERATING_INCOME
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use serde_json::json;

    use super::*;

    /// Returns a company file with the revenue and the operating income of the year 2025.
    fn company(revenue: Option<i64>, income: Option<i64>) -> Value {
        json!({"financials": {"annual": {
            "period_ends": ["2025-12-31"],
            "lines": {"Revenue": [revenue], "OperatingIncome": [income]},
        }}})
    }

    #[test]
    fn should_return_the_year_when_burlington_northern_santa_fe_shows_a_side_amount_as_revenue() {
        let body = company(Some(105_000_000), Some(8_055_000_000));

        let expected_result = Some("2025-12-31");

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_burlington_northern_santa_fe_shows_its_revenue() {
        let body = company(Some(23_421_000_000), Some(8_055_000_000));

        let expected_result = None;

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_year_when_the_revenue_is_zero() {
        let body = company(Some(0), Some(154_606_000));

        let expected_result = Some("2025-12-31");

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_both_lines_are_equal() {
        let body = company(Some(5_000_000), Some(5_000_000));

        let expected_result = None;

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_year_when_the_operating_income_is_at_the_threshold() {
        let body = company(Some(0), Some(1_000_000));

        let expected_result = Some("2025-12-31");

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_operating_income_is_below_the_threshold() {
        let body = company(Some(0), Some(999_999));

        let expected_result = None;

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_year_when_the_revenue_is_below_zero() {
        let body = company(Some(-5_000_000), Some(2_000_000));

        let expected_result = Some("2025-12-31");

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_revenue_is_absent() {
        let body = company(None, Some(2_000_000));

        let expected_result = None;

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_file_has_no_operating_income() {
        let body = json!({"financials": {"annual": {
            "period_ends": ["2025-12-31"],
            "lines": {"Revenue": [5_000_000]},
        }}});

        let expected_result = None;

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_year_when_the_quarter_with_a_hit_ends_before_it() {
        let mut body = company(Some(1_000_000), Some(2_000_000));
        body["financials"]["quarterly"] = json!({
            "period_ends": ["2025-03-31"],
            "lines": {"Revenue": [1_000_000], "OperatingIncome": [2_000_000]},
        });

        let expected_result = Some("2025-12-31");

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_latest_period_when_a_year_and_a_quarter_have_a_hit() {
        let mut body = company(Some(1_000_000), Some(2_000_000));
        body["financials"]["quarterly"] = json!({
            "period_ends": ["2026-03-31", "2026-06-30"],
            "lines": {
                "Revenue": [1_000_000, 9_000_000],
                "OperatingIncome": [2_000_000, 2_000_000],
            },
        });

        let expected_result = Some("2026-03-31");

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }
}

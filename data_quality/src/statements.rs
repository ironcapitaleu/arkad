//! # Statements
//!
//! Provides the reader of the statement lines of a company file, and the tolerance of the checks that
//! test if they add up.

use serde_json::Value;

use crate::values::items;

/// The largest gap that is no hit, in the currency of the file. A company rounds its figures, so a small
/// gap is no fault.
const TOLERATED_GAP: f64 = 1_000_000.0;

/// The base of a comparison, divided by this number, is the largest gap that is no hit. 200 stands for
/// 0.5%.
const TOLERANCE_DIVISOR: f64 = 200.0;

/// The statement lines of one fiscal year or of one quarter.
#[derive(Debug, Clone, Copy)]
pub struct Period<'a> {
    lines: &'a Value,
    index: usize,
}

impl Period<'_> {
    /// Returns the value of the line, or `None` if the file has none for this period.
    pub fn line(&self, concept: &str) -> Option<f64> {
        self.lines[concept][self.index].as_f64()
    }
}

/// Returns the latest end of a year or of a quarter that the rule hits, or `None` if it hits none.
pub fn latest_period(body: &Value, is_hit: impl Fn(Period) -> bool) -> Option<&str> {
    ["annual", "quarterly"]
        .into_iter()
        .flat_map(|duration| {
            let block = &body["financials"][duration];
            items(&block["period_ends"])
                .enumerate()
                .map(move |(index, end)| {
                    (
                        Period {
                            lines: &block["lines"],
                            index,
                        },
                        end,
                    )
                })
        })
        .filter(|(period, _)| is_hit(*period))
        .filter_map(|(_, end)| end.as_str())
        .max()
}

/// Returns the largest absolute value of the lines, the base of a comparison.
pub fn largest(lines: &[f64]) -> f64 {
    lines
        .iter()
        .fold(0.0, |largest, line| line.abs().max(largest))
}

/// Returns `true` if two figures differ by more than 1 million and by more than 0.5% of the base.
pub fn differ(left: f64, right: f64, base: f64) -> bool {
    let gap = (left - right).abs();
    gap > TOLERATED_GAP && gap * TOLERANCE_DIVISOR > base.abs()
}

#[cfg(test)]
mod tests {
    use std::cmp::Ordering;

    use pretty_assertions::assert_eq;
    use serde_json::json;

    use super::*;

    /// Returns a company file with a line `Assets` for two years and two quarters.
    fn company(years: [Option<i64>; 2], quarters: [Option<i64>; 2]) -> Value {
        json!({"financials": {
            "annual": {"period_ends": ["2024-12-31", "2025-12-31"], "lines": {"Assets": years}},
            "quarterly": {"period_ends": ["2025-09-30", "2026-03-31"], "lines": {"Assets": quarters}},
        }})
    }

    fn has_assets(period: Period) -> bool {
        period.line("Assets").is_some()
    }

    #[test]
    fn should_return_the_quarter_when_it_ends_after_the_year() {
        let body = company([Some(1), Some(1)], [None, Some(1)]);

        let expected_result = Some("2026-03-31");

        let result = latest_period(&body, has_assets);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_year_when_only_an_earlier_quarter_is_a_hit() {
        let body = company([Some(1), Some(1)], [Some(1), None]);

        let expected_result = Some("2025-12-31");

        let result = latest_period(&body, has_assets);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_no_period_has_the_line() {
        let body = company([None, None], [None, None]);

        let expected_result = None;

        let result = latest_period(&body, has_assets);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_absolute_value_when_the_largest_line_is_below_zero() {
        let lines = [2.0, -3.0, 1.0];

        let expected_result = Ordering::Equal;

        let result = largest(&lines).total_cmp(&3.0);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_false_when_the_gap_is_1_million() {
        let (left, right, base) = (11_000_000.0, 10_000_000.0, 11_000_000.0);

        let expected_result = false;

        let result = differ(left, right, base);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_true_when_the_gap_is_above_1_million() {
        let (left, right, base) = (11_000_001.0, 10_000_000.0, 11_000_001.0);

        let expected_result = true;

        let result = differ(left, right, base);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_false_when_the_gap_is_half_a_percent_of_the_base() {
        let (left, right, base) = (1_000_000_000.0, 995_000_000.0, 1_000_000_000.0);

        let expected_result = false;

        let result = differ(left, right, base);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_true_when_the_gap_is_above_half_a_percent_of_the_base() {
        let (left, right, base) = (1_000_000_000.0, 994_999_999.0, 1_000_000_000.0);

        let expected_result = true;

        let result = differ(left, right, base);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_false_when_the_gap_is_small_next_to_a_base_below_zero() {
        let (left, right, base) = (-1_000_000_000.0, -998_000_000.0, -1_000_000_000.0);

        let expected_result = false;

        let result = differ(left, right, base);

        assert_eq!(result, expected_result);
    }
}

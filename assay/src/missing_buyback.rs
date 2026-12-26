//! # Missing Buyback
//!
//! Provides [`latest_hit`] of the check
//! [`MissingBuyback`](crate::PlausibilityCheck::MissingBuyback).

use jiff::civil::Date;
use serde_json::Value;

use crate::share_counts::{issued_shares, treasury_shares};
use crate::values::numbers_by_date;

/// The smallest rise of the treasury shares, in percent of the treasury shares a year before.
const MIN_RISE_PERCENT: f64 = 2.0;

/// The smallest rise of the treasury shares, in percent of the issued shares.
const MIN_RISE_PERCENT_OF_ISSUED: f64 = 1.0;

/// The most days between two neighboring fiscal year ends. A year of 53 weeks has 371 days.
const MAX_DAYS_BETWEEN_YEARS: i32 = 380;

/// Returns the latest fiscal year end without `ShareRepurchases`, although the treasury shares
/// rose since the fiscal year end before it.
///
/// The company file can leave out a year. The check skips the year after such a gap, because the
/// rise can belong to the absent year.
pub fn latest_hit(body: &Value) -> Option<&str> {
    let issued = issued_shares(body);
    let treasury = treasury_shares(body);
    let annual = &body["financials"]["annual"];
    let years: Vec<_> =
        numbers_by_date(&annual["period_ends"], &annual["lines"]["ShareRepurchases"]).collect();
    years
        .windows(2)
        .filter_map(|pair| {
            let [(year_before, _), (year, None)] = pair else {
                return None;
            };
            if !are_neighbors(year_before, year) {
                return None;
            }
            let before = treasury.get(year_before)?;
            let issued = issued.get(year)?;
            let rise = treasury.get(year)? - before;
            let is_hit = rise > 0.0
                && *issued > 0.0
                && rise * 100.0 >= before * MIN_RISE_PERCENT
                && rise * 100.0 >= issued * MIN_RISE_PERCENT_OF_ISSUED;
            is_hit.then_some(*year)
        })
        .max()
}

/// Returns `true` if no fiscal year end can lie between the two dates.
fn are_neighbors(year_before: &str, year: &str) -> bool {
    let (Ok(year_before), Ok(year)) = (year_before.parse::<Date>(), year.parse::<Date>()) else {
        return false;
    };
    (year - year_before).get_days() <= MAX_DAYS_BETWEEN_YEARS
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use serde_json::json;

    use super::*;

    /// Returns a company file with the buybacks of 2025, the issued shares, and the treasury
    /// shares at the end of 2024 and 2025.
    fn company(buybacks: Option<i64>, issued: i64, treasury: [i64; 2]) -> Value {
        let entry = |concept: &str, values: [i64; 2]| {
            json!({
                "concept": concept,
                "place": "company",
                "period_ends": ["2024-12-31", "2025-12-31"],
                "values": values,
                "filed": ["2025-02-20", "2026-02-19"],
            })
        };
        json!({
            "financials": {"annual": {
                "period_ends": ["2024-12-31", "2025-12-31"],
                "lines": {"ShareRepurchases": [1, buybacks]},
            }},
            "share_counts": {
                "counts": [
                    entry("CommonSharesIssued", [issued, issued]),
                    entry("CommonTreasurySharesHeld", treasury),
                ],
                "splits": [],
            },
        })
    }

    #[test]
    fn should_return_the_year_when_fiserv_has_no_buyback() {
        let body = company(None, 784_000_000, [220_000_000, 250_000_000]);

        let expected_result = Some("2025-12-31");

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_fiserv_has_a_buyback() {
        let body = company(Some(5_601_000_000), 784_000_000, [220_000_000, 250_000_000]);

        let expected_result = None;

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_year_when_the_year_has_53_weeks() {
        let mut body = company(None, 1_000, [100, 200]);
        let dates = json!(["2019-12-28", "2021-01-02"]);
        body["financials"]["annual"]["period_ends"] = dates.clone();
        for index in 0..2 {
            body["share_counts"]["counts"][index]["period_ends"] = dates.clone();
        }

        let expected_result = Some("2021-01-02");

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_year_before_is_absent() {
        let mut body = company(None, 1_000, [100, 200]);
        let dates = json!(["2023-12-31", "2025-12-31"]);
        body["financials"]["annual"]["period_ends"] = dates.clone();
        body["share_counts"]["counts"][1]["period_ends"] = dates;

        let expected_result = None;

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_company_has_no_issued_shares() {
        let body = company(None, 0, [100, 200]);

        let expected_result = None;

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_treasury_shares_fall_and_have_a_minus_sign() {
        let body = company(None, 1_000, [-250, -220]);

        let expected_result = None;

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_latest_year_when_two_years_have_a_hit() {
        let dates = json!(["2023-12-31", "2024-12-31", "2025-12-31"]);
        let mut body = company(None, 1_000, [100, 200]);
        body["financials"]["annual"] = json!({"period_ends": dates, "lines": {}});
        for (index, counts) in [[1_000, 1_000, 1_000], [100, 200, 300]].iter().enumerate() {
            let entry = &mut body["share_counts"]["counts"][index];
            entry["period_ends"] = dates.clone();
            entry["values"] = json!(counts);
            entry["filed"] = json!(["2024-02-20", "2025-02-20", "2026-02-19"]);
        }

        let expected_result = Some("2025-12-31");

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_year_when_the_file_has_no_line_of_buybacks() {
        let mut body = company(None, 1_000, [100, 200]);
        body["financials"]["annual"]["lines"] = json!({});

        let expected_result = Some("2025-12-31");

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_year_when_the_rise_is_at_both_thresholds() {
        let body = company(None, 1_000, [500, 510]);

        let expected_result = Some("2025-12-31");

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_rise_is_below_the_share_of_the_treasury_shares() {
        let body = company(None, 1_000, [501, 511]);

        let expected_result = None;

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_rise_is_below_the_share_of_the_issued_shares() {
        let body = company(None, 1_001, [100, 110]);

        let expected_result = None;

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }
}

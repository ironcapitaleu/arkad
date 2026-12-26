//! # Missing Buyback
//!
//! Provides [`latest_hit`] of the check
//! [`MissingBuyback`](super::PlausibilityCheck::MissingBuyback).

use serde_json::Value;

use super::share_counts::{issued_shares, treasury_shares};
use super::values::numbers_by_date;

/// The smallest rise of the treasury shares, in percent of the treasury shares a year before.
const MIN_RISE_PERCENT: f64 = 2.0;

/// The smallest rise of the treasury shares, in percent of the issued shares.
const MIN_RISE_PERCENT_OF_ISSUED: f64 = 1.0;

/// Returns the latest fiscal year end without `ShareRepurchases`, although the treasury shares
/// rose since the annual period end before it.
pub(super) fn latest_hit(body: &Value) -> Option<&str> {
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
            let before = treasury.get(year_before)?;
            let issued = issued.get(year)?;
            let rise = treasury.get(year)? - before;
            let is_hit = rise > 0.0
                && rise * 100.0 >= before * MIN_RISE_PERCENT
                && rise * 100.0 >= issued * MIN_RISE_PERCENT_OF_ISSUED;
            is_hit.then_some(*year)
        })
        .max()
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

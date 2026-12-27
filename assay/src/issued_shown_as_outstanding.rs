//! # Issued Shares Shown as Outstanding
//!
//! Provides [`latest_hit`] of the check
//! [`IssuedShownAsOutstanding`](crate::PlausibilityCheck::IssuedShownAsOutstanding).

use serde_json::Value;

use crate::share_counts::{issued_shares, treasury_shares};
use crate::values::numbers_by_date;

/// The largest difference between the two counts, in percent of the issued shares.
const MAX_DIFFERENCE_PERCENT: f64 = 0.5;

/// The smallest count of treasury shares, in percent of the issued shares.
const MIN_TREASURY_PERCENT: f64 = 2.0;

/// Returns the latest date with shares outstanding that equal the issued shares, although the
/// company holds treasury shares.
pub fn latest_hit(body: &Value) -> Option<&str> {
    let issued = issued_shares(body);
    let treasury = treasury_shares(body);
    let shares = &body["shares"];
    numbers_by_date(&shares["period_ends"], &shares["shares_outstanding"])
        .filter(|(date, outstanding)| {
            let (Some(outstanding), Some(issued), Some(treasury)) =
                (outstanding, issued.get(date), treasury.get(date))
            else {
                return false;
            };
            *issued > 0.0
                && (outstanding - issued).abs() * 100.0 <= issued * MAX_DIFFERENCE_PERCENT
                && treasury * 100.0 >= issued * MIN_TREASURY_PERCENT
        })
        .map(|(date, _)| date)
        .max()
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use serde_json::json;

    use super::*;

    /// Returns a company file with the three counts for 2025-12-31.
    fn company(outstanding: i64, issued: i64, treasury: i64) -> Value {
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
            "shares": {"period_ends": ["2025-12-31"], "shares_outstanding": [outstanding]},
            "share_counts": {
                "counts": [
                    entry("CommonSharesIssued", issued),
                    entry("CommonTreasurySharesHeld", treasury),
                ],
                "splits": [],
            },
        })
    }

    #[test]
    fn should_return_the_date_when_fiserv_shows_its_issued_shares() {
        let body = company(784_000_000, 784_000_000, 250_000_000);

        let expected_result = Some("2025-12-31");

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_latest_date_when_two_dates_have_a_hit() {
        let dates = json!(["2024-12-31", "2025-12-31"]);
        let mut body = company(1_000, 1_000, 100);
        body["shares"] = json!({"period_ends": dates, "shares_outstanding": [1_000, 1_000]});
        for (index, count) in [1_000, 100].into_iter().enumerate() {
            let entry = &mut body["share_counts"]["counts"][index];
            entry["period_ends"] = dates.clone();
            entry["values"] = json!([count, count]);
            entry["filed"] = json!(["2025-02-20", "2026-02-19"]);
        }

        let expected_result = Some("2025-12-31");

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_fiserv_shows_its_shares_without_the_treasury_shares() {
        let body = company(534_000_000, 784_000_000, 250_000_000);

        let expected_result = None;

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_date_when_both_counts_are_at_their_threshold() {
        let body = company(995, 1_000, 20);

        let expected_result = Some("2025-12-31");

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_difference_is_above_the_threshold() {
        let body = company(994, 1_000, 20);

        let expected_result = None;

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_treasury_shares_are_below_the_threshold() {
        let body = company(1_000, 1_000, 19);

        let expected_result = None;

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }
}

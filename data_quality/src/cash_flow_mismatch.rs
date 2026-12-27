//! # Cash Flow Mismatch
//!
//! Provides [`latest_hit`] of the check
//! [`CashFlowMismatch`](crate::PlausibilityCheck::CashFlowMismatch).

use serde_json::Value;

use crate::statements::{Period, differ, largest, latest_period};

/// Returns the latest period end at which the sum of the three cash flows differs from the change in
/// cash.
pub fn latest_hit(body: &Value) -> Option<&str> {
    latest_period(body, |period| is_hit(period).unwrap_or(false))
}

/// Returns `None` if the period lacks one of the three cash flows or the change in cash.
///
/// Some companies file a change in cash without the exchange rate effect, and the file does not tell
/// which. So the period is a hit only if the flows fit neither with the effect nor without it.
fn is_hit(period: Period) -> Option<bool> {
    let operating = period.line("OperatingCashFlow")?;
    let investing = period.line("InvestingCashFlow")?;
    let financing = period.line("FinancingCashFlow")?;
    let change = period.line("NetChangeInCash")?;
    let exchange_rate_effect = period.line("ExchangeRateEffect").unwrap_or(0.0);
    let flows = operating + investing + financing;
    let base = largest(&[operating, investing, financing, change]);
    Some(differ(flows, change, base) && differ(flows + exchange_rate_effect, change, base))
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use serde_json::json;

    use super::*;

    /// Returns a company file with the cash flows of Johnson Controls for the fiscal year that ends on
    /// 2025-09-30, in the release of 2026-12-26, but with the given change in cash.
    fn company(exchange_rate_effect: Option<i64>, change: Option<i64>) -> Value {
        json!({"financials": {"annual": {
            "period_ends": ["2025-09-30"],
            "lines": {
                "OperatingCashFlow": [1_399_000_000],
                "InvestingCashFlow": [6_134_000_000_i64],
                "FinancingCashFlow": [-7_388_000_000_i64],
                "ExchangeRateEffect": [exchange_rate_effect],
                "NetChangeInCash": [change],
            },
        }}})
    }

    #[test]
    fn should_return_the_year_when_the_change_in_cash_of_johnson_controls_fits_no_sum() {
        // The cause of the gap is not traced. All lines come from one filing, 0000833444-26-000108.
        let body = company(Some(-259_000_000), Some(-369_000_000));

        let expected_result = Some("2025-09-30");

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_flows_fit_with_the_exchange_rate_effect() {
        let body = company(Some(-259_000_000), Some(-114_000_000));

        let expected_result = None;

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_flows_fit_without_the_exchange_rate_effect() {
        let body = company(Some(-259_000_000), Some(145_000_000));

        let expected_result = None;

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_year_when_the_absent_exchange_rate_effect_leaves_a_gap() {
        let body = company(None, Some(-114_000_000));

        let expected_result = Some("2025-09-30");

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_gap_is_half_a_percent_of_the_largest_flow() {
        // The largest flow is 7,388 million, and 0.5% of it is 36.94 million.
        let body = company(None, Some(145_000_000 - 36_940_000));

        let expected_result = None;

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_year_has_no_change_in_cash() {
        let body = company(Some(-259_000_000), None);

        let expected_result = None;

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }
}

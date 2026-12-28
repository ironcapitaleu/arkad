//! # Missing Newest Period
//!
//! Provides [`latest_hit`] of the check
//! [`MissingNewestPeriod`](crate::PlausibilityCheck::MissingNewestPeriod).

use jiff::civil::Date;
use serde_json::Value;

use crate::values::items;

/// The most days from the last period end of the figures to the period end of a report for the same period.
/// For a filing from the financial statement data sets, the period end of the report is the nearest month end.
/// So it differs from the exact end of a year of 52 or 53 weeks.
const MAX_DAYS_IN_ONE_PERIOD: i32 = 20;

/// Returns the period end of the newest annual or quarterly report if the figures of the company end before it,
/// or if the company has no figures.
///
/// The list of filings also holds amendments. An amendment covers the period of the report it amends.
pub fn latest_hit(body: &Value) -> Option<&str> {
    let newest_report = items(&body["filings"]["period_of_report"])
        .filter_map(Value::as_str)
        .max()?;
    let last_figures = ["annual", "quarterly"]
        .into_iter()
        .flat_map(|duration| items(&body["financials"][duration]["period_ends"]))
        .filter_map(Value::as_str)
        .max();
    let is_covered = last_figures.is_some_and(|last| covers(last, newest_report));
    (!is_covered).then_some(newest_report)
}

/// Returns `true` if figures that end on `last_figures` hold the period that ends on `newest_report`. A text
/// that is no date gives `true`, because the check cannot compare it.
fn covers(last_figures: &str, newest_report: &str) -> bool {
    let (Ok(last_figures), Ok(newest_report)) =
        (last_figures.parse::<Date>(), newest_report.parse::<Date>())
    else {
        return true;
    };
    (newest_report - last_figures).get_days() <= MAX_DAYS_IN_ONE_PERIOD
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use serde_json::json;

    use super::*;

    /// Returns a company file with the period ends of its reports, its fiscal years, and its quarters.
    fn company(reports: &[&str], years: &[&str], quarters: &[&str]) -> Value {
        json!({
            "filings": {"period_of_report": reports},
            "financials": {
                "annual": {"period_ends": years},
                "quarterly": {"period_ends": quarters},
            },
        })
    }

    #[test]
    fn should_return_the_newest_report_when_the_quarters_of_nextera_end_a_year_before() {
        // Release of 2026-12-26. The newest report is 0000753308-26-000081.
        let body = company(
            &["2026-09-30", "2026-06-30", "2025-12-31"],
            &["2024-12-31"],
            &["2025-06-30", "2025-09-30"],
        );

        let expected_result = Some("2026-09-30");

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_last_quarter_is_the_period_of_the_newest_report() {
        let body = company(
            &["2026-09-30", "2026-06-30"],
            &["2025-12-31"],
            &["2026-06-30", "2026-09-30"],
        );

        let expected_result = None;

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_only_the_fiscal_year_holds_the_period_of_the_newest_report() {
        let body = company(&["2025-12-31"], &["2025-12-31"], &["2025-09-30"]);

        let expected_result = None;

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_report_states_the_end_20_days_later() {
        let body = company(&["2026-09-30"], &[], &["2026-09-10"]);

        let expected_result = None;

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_newest_report_when_the_figures_end_21_days_before() {
        let body = company(&["2026-09-30"], &[], &["2026-09-09"]);

        let expected_result = Some("2026-09-30");

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_newest_report_when_the_company_has_no_figures() {
        let body = company(&["2026-06-30", "2026-09-30"], &[], &[]);

        let expected_result = Some("2026-09-30");

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_company_has_no_report() {
        let body = company(&[], &["2025-12-31"], &[]);

        let expected_result = None;

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_period_of_the_newest_report_is_no_date() {
        let body = company(&["unknown"], &["2025-12-31"], &[]);

        let expected_result = None;

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_newest_known_period_when_a_report_names_no_period() {
        let mut body = company(&[], &["2025-12-31"], &[]);
        body["filings"]["period_of_report"] = json!([null, "2026-06-30"]);

        let expected_result = Some("2026-06-30");

        let result = latest_hit(&body);

        assert_eq!(result, expected_result);
    }
}

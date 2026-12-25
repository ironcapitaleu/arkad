//! # Segment Excess
//!
//! Provides [`axes_with_excess`], which tells for each segment axis of a company file if the
//! segments add up to more than the revenue of the company.

use std::collections::BTreeMap;

use serde_json::Value;

/// The share of the company revenue, in percent, above which the segments have an excess.
const EXCESS_LIMIT_PERCENT: f64 = 105.0;

/// Returns each segment axis of the company file, with `true` if its segments have an excess.
///
/// The segments of an axis have an **excess** if their revenues add up to more than 105 % of the
/// line `Revenue` of the company. The latest fiscal year with a segment revenue on the axis
/// decides. A segment with a `parent_member` does not count, because its parent holds its revenue.
/// A negative revenue, such as an elimination, lowers the sum.
///
/// An axis is absent if no such segment has a revenue, or if the company has no positive `Revenue` for
/// that year. Then no comparison is possible.
///
/// Run it on a body that passed its schema and the check of the table lengths.
pub fn axes_with_excess(body: &Value) -> BTreeMap<String, bool> {
    let mut revenues_by_axis: BTreeMap<&str, BTreeMap<&str, f64>> = BTreeMap::new();
    let table = &body["segments"];
    let segments = items(&table["segments"]).filter(|segment| segment["parent_member"].is_null());
    for segment in segments {
        let Some(axis) = segment["axis"].as_str() else {
            continue;
        };
        for (year, revenue) in amounts_by_date(&table["fiscal_year_ends"], &segment["revenue"]) {
            *revenues_by_axis
                .entry(axis)
                .or_default()
                .entry(year)
                .or_default() += revenue;
        }
    }
    let annual = &body["financials"]["annual"];
    let company_revenues: BTreeMap<&str, f64> =
        amounts_by_date(&annual["period_ends"], &annual["lines"]["Revenue"]).collect();
    revenues_by_axis
        .into_iter()
        .filter_map(|(axis, revenues)| {
            let (year, total) = revenues.last_key_value()?;
            let company_revenue = company_revenues
                .get(year)
                .filter(|revenue| **revenue > 0.0)?;
            let has_excess = total * 100.0 > company_revenue * EXCESS_LIMIT_PERCENT;
            Some((axis.to_owned(), has_excess))
        })
        .collect()
}

/// Returns the entries of an array, or nothing for another value.
fn items(array: &Value) -> impl Iterator<Item = &Value> {
    array.as_array().into_iter().flatten()
}

/// Returns each date with its amount, without the dates that have no amount.
fn amounts_by_date<'a>(
    dates: &'a Value,
    amounts: &'a Value,
) -> impl Iterator<Item = (&'a str, f64)> {
    items(dates)
        .zip(items(amounts))
        .filter_map(|(date, amount)| Some((date.as_str()?, amount.as_f64()?)))
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use serde_json::json;

    use super::*;

    /// Returns a company file with a revenue of 100 in 2024 and in 2025, and the segments.
    fn company(segments: &Value) -> Value {
        json!({
            "financials": {"annual": {
                "period_ends": ["2024-12-31", "2025-12-31"],
                "lines": {"Revenue": [100, 100]},
            }},
            "segments": {"fiscal_year_ends": ["2024-12-31", "2025-12-31"], "segments": segments},
        })
    }

    fn segment(axis: &str, parent: Option<&str>, revenue: [Option<i64>; 2]) -> Value {
        json!({"axis": axis, "parent_member": parent, "revenue": revenue})
    }

    #[test]
    fn should_return_true_when_the_segments_exceed_the_revenue() {
        let body = company(&json!([
            segment("business", None, [None, Some(60)]),
            segment("business", None, [None, Some(46)]),
        ]));

        let expected_result = BTreeMap::from([("business".to_owned(), true)]);

        let result = axes_with_excess(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_false_when_the_segments_add_up_to_the_limit() {
        let body = company(&json!([segment("business", None, [None, Some(105)])]));

        let expected_result = BTreeMap::from([("business".to_owned(), false)]);

        let result = axes_with_excess(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_a_result_per_axis_when_the_company_files_two_axes() {
        let body = company(&json!([
            segment("business", None, [None, Some(100)]),
            segment("geographic", None, [None, Some(200)]),
        ]));

        let expected_result = BTreeMap::from([
            ("business".to_owned(), false),
            ("geographic".to_owned(), true),
        ]);

        let result = axes_with_excess(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_ignore_an_older_year_when_the_latest_year_has_no_excess() {
        let body = company(&json!([segment("business", None, [Some(200), Some(100)])]));

        let expected_result = BTreeMap::from([("business".to_owned(), false)]);

        let result = axes_with_excess(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_use_an_older_year_when_the_latest_year_has_no_segment_revenue() {
        let body = company(&json!([segment("business", None, [Some(200), None])]));

        let expected_result = BTreeMap::from([("business".to_owned(), true)]);

        let result = axes_with_excess(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_ignore_a_segment_when_it_has_a_parent() {
        let body = company(&json!([
            segment("product", None, [None, Some(100)]),
            segment("product", Some("Devices"), [None, Some(100)]),
        ]));

        let expected_result = BTreeMap::from([("product".to_owned(), false)]);

        let result = axes_with_excess(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_false_when_an_elimination_lowers_the_sum_to_the_revenue() {
        let body = company(&json!([
            segment("business", None, [None, Some(120)]),
            segment("business", None, [None, Some(-20)]),
        ]));

        let expected_result = BTreeMap::from([("business".to_owned(), false)]);

        let result = axes_with_excess(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_out_the_axis_when_the_revenue_is_zero() {
        let mut body = company(&json!([segment("business", None, [None, Some(100)])]));
        body["financials"]["annual"]["lines"]["Revenue"] = json!([100, 0]);

        let expected_result = BTreeMap::new();

        let result = axes_with_excess(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_out_the_axis_when_the_company_has_no_revenue() {
        let mut body = company(&json!([segment("business", None, [None, Some(100)])]));
        body["financials"]["annual"]["lines"] = json!({});

        let expected_result = BTreeMap::new();

        let result = axes_with_excess(&body);

        assert_eq!(result, expected_result);
    }
}

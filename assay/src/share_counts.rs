//! # Share Counts of a Company File
//!
//! Provides the counts of issued shares and of treasury shares that the plausibility checks
//! compare.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::values::{items, numbers_by_date};

/// The concept of the issued common shares.
const ISSUED_CONCEPTS: [&str; 1] = ["CommonSharesIssued"];

/// The concepts of the treasury shares. The first concept with a count for a date decides.
/// Filings use the second one before the first one exists.
const TREASURY_CONCEPTS: [&str; 2] = ["CommonTreasurySharesHeld", "TreasurySharesHeld"];

/// Returns the issued common shares of the whole company by date, on the basis of the latest split.
pub fn issued_shares(body: &Value) -> BTreeMap<&str, f64> {
    company_counts(body, &ISSUED_CONCEPTS)
}

/// Returns the treasury shares of the whole company by date, on the basis of the latest split.
///
/// Some companies file the count with a minus sign, so each count is the absolute value.
pub fn treasury_shares(body: &Value) -> BTreeMap<&str, f64> {
    let mut counts = company_counts(body, &TREASURY_CONCEPTS);
    for count in counts.values_mut() {
        *count = count.abs();
    }
    counts
}

/// Returns the counts of the place `company` by date. Each count is multiplied by the ratio of
/// each split with a later filing date than the count.
fn company_counts<'a>(body: &'a Value, concepts: &[&str]) -> BTreeMap<&'a str, f64> {
    let share_counts = &body["share_counts"];
    let mut counts = BTreeMap::new();
    for concept in concepts {
        let entries = items(&share_counts["counts"])
            .filter(|entry| entry["concept"] == *concept && entry["place"] == "company");
        for entry in entries {
            let filing_dates = items(&entry["filed"]).filter_map(Value::as_str);
            let values = numbers_by_date(&entry["period_ends"], &entry["values"]);
            for ((date, value), filed) in values.zip(filing_dates) {
                let Some(value) = value else { continue };
                counts
                    .entry(date)
                    .or_insert_with(|| value * later_split_ratio(&share_counts["splits"], filed));
            }
        }
    }
    counts
}

/// Returns the product of the ratios of the splits that a filing after the date shows.
fn later_split_ratio(splits: &Value, filed: &str) -> f64 {
    items(splits)
        .filter(|split| split["filed"].as_str().is_some_and(|date| date > filed))
        .filter_map(|split| split["ratio"].as_f64())
        .product()
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use serde_json::json;

    use super::*;

    fn entry(concept: &str, place: &str, value: i64) -> Value {
        json!({
            "concept": concept,
            "place": place,
            "period_ends": ["2024-12-31"],
            "values": [value],
            "filed": ["2025-02-20"],
        })
    }

    #[test]
    fn should_multiply_the_count_by_the_ratio_when_a_later_filing_shows_a_split() {
        let body = json!({"share_counts": {
            "counts": [entry("CommonSharesIssued", "company", 100)],
            "splits": [
                {"filed": "2024-05-01", "ratio": 3},
                {"filed": "2025-05-01", "ratio": 2},
            ],
        }});

        let expected_result = BTreeMap::from([("2024-12-31", 200.0)]);

        let result = issued_shares(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_count_when_its_own_filing_shows_the_split() {
        let body = json!({"share_counts": {
            "counts": [entry("CommonSharesIssued", "company", 100)],
            "splits": [{"filed": "2025-02-20", "ratio": 2}],
        }});

        let expected_result = BTreeMap::from([("2024-12-31", 100.0)]);

        let result = issued_shares(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_a_positive_count_when_the_treasury_shares_have_a_minus_sign() {
        let body = json!({"share_counts": {
            "counts": [entry("CommonTreasurySharesHeld", "company", -20)],
            "splits": [],
        }});

        let expected_result = BTreeMap::from([("2024-12-31", 20.0)]);

        let result = treasury_shares(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_treasury_shares_when_the_common_treasury_shares_are_absent() {
        let body = json!({"share_counts": {
            "counts": [entry("TreasurySharesHeld", "company", 30)],
            "splits": [],
        }});

        let expected_result = BTreeMap::from([("2024-12-31", 30.0)]);

        let result = treasury_shares(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_ignore_the_count_when_it_belongs_to_a_class() {
        let body = json!({"share_counts": {
            "counts": [entry("CommonSharesIssued", "class", 100)],
            "splits": [],
        }});

        let expected_result = BTreeMap::new();

        let result = issued_shares(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_common_treasury_shares_when_both_concepts_have_a_count() {
        let body = json!({"share_counts": {
            "counts": [
                entry("TreasurySharesHeld", "company", 30),
                entry("CommonTreasurySharesHeld", "company", 20),
            ],
            "splits": [],
        }});

        let expected_result = BTreeMap::from([("2024-12-31", 20.0)]);

        let result = treasury_shares(&body);

        assert_eq!(result, expected_result);
    }
}

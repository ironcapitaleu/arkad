//! # Provenance
//!
//! Provides [`check_provenance`], which recalculates each value of a company file from the filed
//! facts that its provenance names.
//!
//! A user checks a value against the filings with these facts, so a wrong list of facts must never
//! reach a release.

use std::collections::BTreeSet;

use serde_json::Value;
use xbrl::us_gaap::mappings::CAPITAL_EXPENDITURES_NONE_REPORTED_RULE;

use super::{CheckFailure, FileCheck};

/// The largest difference between a value and the sum of its facts. The sum of whole amounts is exact
/// in `f64`. The sum of amounts with decimals can differ in the last bits. Above about 8.8 * 10^12, such
/// a difference can exceed the limit, and the check then fails.
const MAX_DIFFERENCE: f64 = 0.001;

/// Checks that the facts of each entry of `provenance.values` give the value of its line.
///
/// Run it on a body that passed its schema. A body without the key `provenance` passes.
///
/// # Errors
///
/// Returns a [`CheckFailure`] of [`FileCheck::Provenance`] that names the first entry whose facts do
/// not add up to the value, whose line has no value, or that names a fact or a rule that the
/// section does not hold. It also fails if an entry names one fact twice, if a value has two entries, or if a rule
/// has two texts. An entry without a fact fails too, unless it names the rule
/// [`CAPITAL_EXPENDITURES_NONE_REPORTED_RULE`] and its value is zero.
pub fn check_provenance(body: &Value) -> Result<(), CheckFailure> {
    let provenance = &body["provenance"];
    let mut seen_rules = BTreeSet::new();
    let repeated_rule = array(&provenance["rules"])
        .iter()
        .filter_map(|entry| entry["rule"].as_str())
        .find(|rule| !seen_rules.insert(*rule));
    if let Some(rule) = repeated_rule {
        return Err(CheckFailure::new(
            FileCheck::Provenance,
            format!("The rule '{rule}' has more than one text"),
        ));
    }
    let mut seen_keys = BTreeSet::new();
    array(&provenance["values"]).iter().try_for_each(|entry| {
        let key = ["concept", "block", "period_end"].map(|part| entry[part].as_str());
        if !seen_keys.insert(key) {
            return Err(failure(entry, "has more than one entry"));
        }
        check_entry(entry, body, provenance)
    })
}

/// Returns the failure of an entry of `provenance.values`.
fn failure(entry: &Value, reason: &str) -> CheckFailure {
    let name = |key: &str| entry[key].as_str().unwrap_or_default();
    CheckFailure::new(
        FileCheck::Provenance,
        format!(
            "The {} value of '{}' at '{}' {reason}",
            name("block"),
            name("concept"),
            name("period_end")
        ),
    )
}

/// Checks one entry of `provenance.values`.
fn check_entry(entry: &Value, body: &Value, provenance: &Value) -> Result<(), CheckFailure> {
    let has_rule = |rule: &Value| {
        array(&provenance["rules"])
            .iter()
            .any(|entry| entry["rule"] == *rule)
    };
    if !array(&entry["rules"]).iter().all(has_rule) {
        return Err(failure(
            entry,
            "names a rule that the file does not explain",
        ));
    }
    let amount = |position: &Value| fact_value(provenance, position);
    let positions: Vec<&Value> = array(&entry["add"])
        .iter()
        .chain(array(&entry["subtract"]))
        .chain(array(&entry["left_out"]).iter().map(|fact| &fact["fact"]))
        .collect();
    let none_reported = array(&entry["rules"])
        .iter()
        .any(|rule| *rule == CAPITAL_EXPENDITURES_NONE_REPORTED_RULE);
    if positions.is_empty() && !none_reported {
        return Err(failure(entry, "names no fact"));
    }
    if positions.iter().any(|position| amount(position).is_none()) {
        return Err(failure(entry, "names a fact that the file does not hold"));
    }
    let different: BTreeSet<Option<u64>> = positions.iter().map(|fact| fact.as_u64()).collect();
    if different.len() < positions.len() {
        return Err(failure(entry, "names one fact more than once"));
    }
    let sum = |key: &str| -> f64 { array(&entry[key]).iter().filter_map(amount).sum() };
    let (added, subtracted) = (sum("add"), sum("subtract"));
    let Some(value) = line_value(entry, body) else {
        return Err(failure(entry, "has an entry, but the line has no value"));
    };
    if (added - subtracted - value).abs() > MAX_DIFFERENCE {
        return Err(failure(
            entry,
            &format!("is {value}, but its facts give {}", added - subtracted),
        ));
    }
    Ok(())
}

/// Returns the amount of the fact at the position, or `None` if the file holds no such fact.
fn fact_value(provenance: &Value, position: &Value) -> Option<f64> {
    let position = usize::try_from(position.as_u64()?).ok()?;
    provenance["facts"]["value"].get(position)?.as_f64()
}

/// Returns the value of the line that the entry names, or `None` if the line has none.
fn line_value(entry: &Value, body: &Value) -> Option<f64> {
    let block = &body["financials"][entry["block"].as_str()?];
    let position = array(&block["period_ends"])
        .iter()
        .position(|period_end| *period_end == entry["period_end"])?;
    block["lines"][entry["concept"].as_str()?]
        .get(position)?
        .as_f64()
}

/// Returns the entries of an array, or none for a value that is not an array.
fn array(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use serde_json::json;

    use super::*;

    /// Returns a body with capital expenditures of 101.628 million USD from two filed facts, and one
    /// fact that does not count.
    fn body() -> Value {
        json!({
            "financials": {"annual": {
                "period_ends": ["2025-01-31", "2026-01-31"],
                "lines": {"CapitalExpenditures": [null, 101_628_000]}
            }},
            "provenance": {
                "rules": [{"rule": "us-gaap/total/capital-expenditures@1"}],
                "facts": {"value": [72_128_000, 29_500_000, 3_100_000]},
                "values": [{
                    "concept": "CapitalExpenditures",
                    "block": "annual",
                    "period_end": "2026-01-31",
                    "rules": ["us-gaap/total/capital-expenditures@1"],
                    "add": [0, 1],
                    "subtract": [],
                    "left_out": [{"fact": 2, "reason": "not_capital_expenditure"}]
                }]
            }
        })
    }

    fn failed(reason: &str) -> Result<(), CheckFailure> {
        Err(CheckFailure::new(
            FileCheck::Provenance,
            format!("The annual value of 'CapitalExpenditures' at '2026-01-31' {reason}"),
        ))
    }

    #[test]
    fn should_pass_when_the_facts_add_up_to_the_value() {
        let body = body();

        let expected_result = Ok(());

        let result = check_provenance(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_pass_when_a_value_subtracts_a_fact() {
        let mut body = body();
        body["financials"]["annual"]["lines"]["CapitalExpenditures"][1] = json!(42_628_000);
        body["provenance"]["values"][0]["add"] = json!([0]);
        body["provenance"]["values"][0]["subtract"] = json!([1]);

        let expected_result = Ok(());

        let result = check_provenance(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_pass_when_the_file_has_no_provenance() {
        let body = json!({"financials": {}});

        let expected_result = Ok(());

        let result = check_provenance(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_facts_give_another_value() {
        let mut body = body();
        body["provenance"]["values"][0]["add"] = json!([0, 1, 2]);
        body["provenance"]["values"][0]["left_out"] = json!([]);

        let expected_result = failed("is 101628000, but its facts give 104728000");

        let result = check_provenance(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_line_has_no_value() {
        let mut body = body();
        body["financials"]["annual"]["lines"]["CapitalExpenditures"][1] = Value::Null;

        let expected_result = failed("has an entry, but the line has no value");

        let result = check_provenance(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_a_position_has_no_fact() {
        let mut body = body();
        body["provenance"]["values"][0]["left_out"][0]["fact"] = json!(3);

        let expected_result = failed("names a fact that the file does not hold");

        let result = check_provenance(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_file_does_not_explain_the_rule() {
        let mut body = body();
        body["provenance"]["rules"] = json!([]);

        let expected_result = failed("names a rule that the file does not explain");

        let result = check_provenance(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_an_added_position_has_no_fact() {
        let mut body = body();
        body["provenance"]["values"][0]["add"] = json!([0, 1, 3]);

        let expected_result = failed("names a fact that the file does not hold");

        let result = check_provenance(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_a_subtracted_position_has_no_fact() {
        let mut body = body();
        body["provenance"]["values"][0]["subtract"] = json!([3]);

        let expected_result = failed("names a fact that the file does not hold");

        let result = check_provenance(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_a_fact_counts_and_is_left_out() {
        let mut body = body();
        body["provenance"]["values"][0]["left_out"][0]["fact"] = json!(1);

        let expected_result = failed("names one fact more than once");

        let result = check_provenance(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_an_entry_names_no_fact() {
        let mut body = body();
        body["provenance"]["values"][0]["add"] = json!([]);
        body["provenance"]["values"][0]["left_out"] = json!([]);

        let expected_result = failed("names no fact");

        let result = check_provenance(&body);

        assert_eq!(result, expected_result);
    }

    /// Returns [`body`] with an entry that names the rule of a value with none reported, and no fact.
    fn body_with_none_reported() -> Value {
        let mut body = body();
        let rule = CAPITAL_EXPENDITURES_NONE_REPORTED_RULE;
        body["financials"]["annual"]["lines"]["CapitalExpenditures"][1] = json!(0);
        body["provenance"]["rules"] = json!([{"rule": rule}]);
        body["provenance"]["values"][0]["rules"] = json!([rule]);
        body["provenance"]["values"][0]["add"] = json!([]);
        body["provenance"]["values"][0]["left_out"] = json!([]);
        body
    }

    #[test]
    fn should_pass_when_a_zero_with_none_reported_names_no_fact() {
        let body = body_with_none_reported();

        let expected_result = Ok(());

        let result = check_provenance(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_a_value_with_none_reported_is_not_zero() {
        let mut body = body_with_none_reported();
        body["financials"]["annual"]["lines"]["CapitalExpenditures"][1] = json!(5);

        let expected_result = failed("is 5, but its facts give 0");

        let result = check_provenance(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_a_value_has_two_entries() {
        let mut body = body();
        let entry = body["provenance"]["values"][0].clone();
        body["provenance"]["values"] = json!([entry, entry]);

        let expected_result = failed("has more than one entry");

        let result = check_provenance(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_a_rule_has_two_texts() {
        let mut body = body();
        let rule = body["provenance"]["rules"][0].clone();
        body["provenance"]["rules"] = json!([rule, rule]);

        let expected_result = Err(CheckFailure::new(
            FileCheck::Provenance,
            "The rule 'us-gaap/total/capital-expenditures@1' has more than one text",
        ));

        let result = check_provenance(&body);

        assert_eq!(result, expected_result);
    }
}

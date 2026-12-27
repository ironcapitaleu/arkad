//! # Provenance
//!
//! Provides [`check_provenance`], which recalculates each value of a company file from the filed
//! facts that its provenance names.
//!
//! A user checks a value against the filings with these facts, so a wrong list of facts must never
//! reach a release.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;
use xbrl::us_gaap::mappings::CAPITAL_EXPENDITURES_NONE_REPORTED_RULE;

use super::{CheckFailure, FileCheck};

/// The largest difference between a value and the sum of its facts. The sum of whole amounts is exact
/// in `f64`. The sum of amounts with decimals can differ in the last bits. Above about 8.8 * 10^12, such
/// a difference can exceed the limit, and the check then fails.
const MAX_DIFFERENCE: f64 = 0.001;

/// The largest difference between a count of shares and its fact times the later splits. Gold rounds the
/// count to a whole share.
const MAX_SHARE_DIFFERENCE: f64 = 0.51;

/// The largest difference that the product in `f64` adds, as a part of the count. Gold holds counts above
/// 500 trillion, where the last bits of the product can be a tenth of a share.
const MAX_PRODUCT_ERROR: f64 = 1e-15;

/// Checks that the facts of each entry of `provenance.values` give the value of its line.
///
/// Each fact of `provenance.segments` must be the value of its segment. Each fact of `provenance.shares`
/// times its later splits must give the count. Each period of `provenance.share_counts` must be a period
/// of the same count in `share_counts`.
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
///
/// It also fails if a fact of a segment differs from the value of the segment, names no value of
/// `segments`, names a rule that the section does not explain, or if two facts name one value. A fact of
/// the shares fails for the same reasons, but its value times the later splits must give the count.
///
/// It also fails if an entry of `provenance.share_counts` names a period without a count in
/// `share_counts`, or if two entries name one period of a count.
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
    })?;
    check_segments(body, provenance)?;
    check_shares(body, provenance)?;
    check_share_counts(body, provenance)
}

/// The columns of `provenance.segments` that name one value of `segments`.
const SEGMENT_KEY: [&str; 5] = [
    "axis",
    "parent_member",
    "member",
    "measure",
    "fiscal_year_end",
];

/// Checks each row of `provenance.segments`, a table with one filed fact per value of `segments`.
fn check_segments(body: &Value, provenance: &Value) -> Result<(), CheckFailure> {
    let rules = rule_ids(provenance);
    let years = array(&body["segments"]["fiscal_year_ends"]);
    let entries: BTreeMap<_, &Value> = array(&body["segments"]["segments"])
        .iter()
        .map(|entry| {
            let key = ["axis", "parent_member", "member"].map(|part| entry[part].as_str());
            (key, entry)
        })
        .collect();
    let facts = &provenance["segments"];
    let mut seen_keys = BTreeSet::new();
    (0..array(&facts["axis"]).len()).try_for_each(|row| {
        let key = SEGMENT_KEY.map(|column| facts[column][row].as_str());
        let [axis, parent_member, member, measure, fiscal_year_end] = key;
        let failure = |reason: &str| {
            Err(CheckFailure::new(
                FileCheck::Provenance,
                format!(
                    "The {} of the segment '{}' at '{}' {reason}",
                    measure.unwrap_or_default(),
                    member.unwrap_or_default(),
                    fiscal_year_end.unwrap_or_default()
                ),
            ))
        };
        if !seen_keys.insert(key) {
            return failure("has more than one fact");
        }
        if !rules.contains(&facts["rule"][row].as_str()) {
            return failure("names a rule that the file does not explain");
        }
        let value = years
            .iter()
            .position(|year| year.as_str() == fiscal_year_end)
            .and_then(|year| entries.get(&[axis, parent_member, member])?[measure?][year].as_f64());
        match (value, facts["value"][row].as_f64()) {
            (None, _) => failure("has a fact, but the segment has no value"),
            (Some(value), Some(fact)) if (value - fact).abs() <= MAX_DIFFERENCE => Ok(()),
            (Some(value), _) => failure(&format!(
                "is {value}, but its fact is {}",
                facts["value"][row]
            )),
        }
    })
}

/// Checks each row of `provenance.shares`, a table with one filed fact per count of `shares`.
fn check_shares(body: &Value, provenance: &Value) -> Result<(), CheckFailure> {
    let rules = rule_ids(provenance);
    let shares = &body["shares"];
    let dates = array(&shares["period_ends"]);
    let facts = &provenance["shares"];
    let mut seen_keys = BTreeSet::new();
    (0..array(&facts["period_end"]).len()).try_for_each(|row| {
        let period_end = facts["period_end"][row].as_str();
        let member = facts["member"][row].as_str();
        let failure = |reason: &str| {
            Err(CheckFailure::new(
                FileCheck::Provenance,
                format!(
                    "The shares of '{}' at '{}' {reason}",
                    member.unwrap_or("all classes"),
                    period_end.unwrap_or_default()
                ),
            ))
        };
        if !seen_keys.insert((member, period_end)) {
            return failure("have more than one fact");
        }
        if !rules.contains(&facts["rule"][row].as_str()) {
            return failure("name a rule that the file does not explain");
        }
        let counts = member.map_or(Some(shares), |member| {
            array(&shares["classes"])
                .iter()
                .find(|class| class["member"].as_str() == Some(member))
        });
        let count = dates
            .iter()
            .position(|date| date.as_str() == period_end)
            .and_then(|date| counts?["shares_outstanding"][date].as_f64());
        let Some(count) = count else {
            return failure("have a fact, but no count");
        };
        let fact = facts["value"][row]
            .as_f64()
            .zip(facts["later_splits"][row].as_f64())
            .map(|(value, later_splits)| value * later_splits);
        match fact {
            Some(fact)
                if (count - fact).abs()
                    <= MAX_PRODUCT_ERROR.mul_add(fact.abs(), MAX_SHARE_DIFFERENCE) =>
            {
                Ok(())
            }
            _ => failure(&format!(
                "are {count}, but the fact gives {}",
                fact.unwrap_or_default()
            )),
        }
    })
}

/// Checks that each period of `provenance.share_counts` is a period of its entry of
/// `share_counts.counts`, and that no two entries name one period.
fn check_share_counts(body: &Value, provenance: &Value) -> Result<(), CheckFailure> {
    let counts: BTreeSet<_> = array(&body["share_counts"]["counts"])
        .iter()
        .flat_map(periods)
        .collect();
    let mut seen_keys = BTreeSet::new();
    array(&provenance["share_counts"])
        .iter()
        .flat_map(periods)
        .try_for_each(|key| {
            let reason = if !counts.contains(&key) {
                "has a filing, but no count"
            } else if !seen_keys.insert(key) {
                "has more than one filing"
            } else {
                return Ok(());
            };
            Err(CheckFailure::new(
                FileCheck::Provenance,
                format!(
                    "The share count '{}' at '{}' {reason}",
                    key.0[0].unwrap_or_default(),
                    key.2.unwrap_or_default()
                ),
            ))
        })
}

/// The concept, the place, and the member of a share count, then the first and the last day of one period.
type CountPeriod<'a> = ([Option<&'a str>; 3], Option<&'a str>, Option<&'a str>);

/// Returns each period of an entry with share counts.
fn periods(entry: &Value) -> impl Iterator<Item = CountPeriod<'_>> {
    let key = ["concept", "place", "member"].map(|part| entry[part].as_str());
    array(&entry["period_ends"])
        .iter()
        .enumerate()
        .map(move |(row, period_end)| {
            (
                key,
                entry["period_starts"][row].as_str(),
                period_end.as_str(),
            )
        })
}

/// Returns the ID of each rule that the section explains.
fn rule_ids(provenance: &Value) -> BTreeSet<Option<&str>> {
    array(&provenance["rules"])
        .iter()
        .map(|entry| entry["rule"].as_str())
        .collect()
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

    /// Returns a body with the segment `Cloud`, its product `Search`, and the filed fact of each revenue.
    fn body_with_segments() -> Value {
        let rule = "us-gaap/alias/revenue@1";
        json!({
            "segments": {
                "fiscal_year_ends": ["2024-12-31", "2025-12-31"],
                "segments": [
                    {"axis": "business", "parent_member": null, "member": "Cloud",
                     "revenue": [null, 90], "operating_income": [null, null]},
                    {"axis": "product", "parent_member": "Cloud", "member": "Search",
                     "revenue": [null, 40], "operating_income": [null, null]}
                ]
            },
            "provenance": {
                "rules": [{"rule": rule}],
                "values": [],
                "segments": {
                    "axis": ["business", "product"],
                    "parent_member": [null, "Cloud"],
                    "member": ["Cloud", "Search"],
                    "measure": ["revenue", "revenue"],
                    "fiscal_year_end": ["2025-12-31", "2025-12-31"],
                    "rule": [rule, rule],
                    "value": [90, 40]
                }
            }
        })
    }

    fn failed_segment(reason: &str) -> Result<(), CheckFailure> {
        Err(CheckFailure::new(
            FileCheck::Provenance,
            format!("The revenue of the segment 'Search' at '2025-12-31' {reason}"),
        ))
    }

    #[test]
    fn should_pass_when_each_fact_is_the_value_of_its_segment() {
        let body = body_with_segments();

        let expected_result = Ok(());

        let result = check_provenance(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_fact_differs_from_the_value_of_the_segment() {
        let mut body = body_with_segments();
        body["provenance"]["segments"]["value"][1] = json!(41);

        let expected_result = failed_segment("is 40, but its fact is 41");

        let result = check_provenance(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_segment_of_a_fact_has_no_value() {
        let mut body = body_with_segments();
        body["segments"]["segments"][1]["revenue"][1] = Value::Null;

        let expected_result = failed_segment("has a fact, but the segment has no value");

        let result = check_provenance(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_file_has_no_segment_with_the_parent_of_the_fact() {
        let mut body = body_with_segments();
        body["provenance"]["segments"]["parent_member"][1] = Value::Null;

        let expected_result = failed_segment("has a fact, but the segment has no value");

        let result = check_provenance(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_file_does_not_explain_the_rule_of_a_segment() {
        let mut body = body_with_segments();
        body["provenance"]["segments"]["rule"][1] = json!("us-gaap/part/revenue@2");

        let expected_result = failed_segment("names a rule that the file does not explain");

        let result = check_provenance(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_a_value_of_a_segment_has_two_facts() {
        let mut body = body_with_segments();
        body["provenance"]["segments"]["axis"][0] = json!("product");
        body["provenance"]["segments"]["parent_member"][0] = json!("Cloud");
        body["provenance"]["segments"]["member"][0] = json!("Search");
        body["provenance"]["segments"]["value"][0] = json!(40);

        let expected_result = failed_segment("has more than one fact");

        let result = check_provenance(&body);

        assert_eq!(result, expected_result);
    }

    /// Returns a body with a count of the company, a count of a class, and the filed fact of each. A split of
    /// 20 for 1 came after both facts.
    ///
    /// `share_counts` holds two buybacks with one last day, two classes, and a component with the member of a class.
    fn body_with_shares() -> Value {
        let rule = "us-gaap/alias/shares-outstanding@1";
        json!({
            "shares": {
                "period_ends": ["2021-12-31"],
                "shares_outstanding": [13_240_000_000_i64],
                "classes": [{"member": "CommonClassA", "shares_outstanding": [6_020_000_000_i64]}]
            },
            "share_counts": {"counts": [{
                "concept": "SharesBoughtBack", "place": "company", "member": null,
                "period_starts": ["2021-01-01", "2021-10-01"],
                "period_ends": ["2021-12-31", "2021-12-31"]
            }, {
                "concept": "SharesOutstanding", "place": "class", "member": "CommonClassA",
                "period_starts": null, "period_ends": ["2021-12-31"]
            }, {
                "concept": "SharesOutstanding", "place": "class", "member": "CommonClassB",
                "period_starts": null, "period_ends": ["2021-12-31"]
            }, {
                "concept": "SharesOutstanding", "place": "component", "member": "CommonClassA",
                "period_starts": null, "period_ends": ["2021-12-31"]
            }]},
            "provenance": {
                "rules": [{"rule": rule}],
                "shares": {
                    "period_end": ["2021-12-31", "2021-12-31"],
                    "member": [null, "CommonClassA"],
                    "rule": [rule, rule],
                    "value": [662_000_000, 301_000_000],
                    "later_splits": [20, 20]
                },
                "share_counts": [{
                    "concept": "SharesBoughtBack", "place": "company", "member": null,
                    "period_starts": ["2021-01-01", "2021-10-01"],
                    "period_ends": ["2021-12-31", "2021-12-31"]
                }, {
                    "concept": "SharesOutstanding", "place": "class", "member": "CommonClassA",
                    "period_starts": [null], "period_ends": ["2021-12-31"]
                }, {
                    "concept": "SharesOutstanding", "place": "class", "member": "CommonClassB",
                    "period_starts": [null], "period_ends": ["2021-12-31"]
                }, {
                    "concept": "SharesOutstanding", "place": "component", "member": "CommonClassA",
                    "period_starts": [null], "period_ends": ["2021-12-31"]
                }]
            }
        })
    }

    fn failed_provenance(details: &str) -> Result<(), CheckFailure> {
        Err(CheckFailure::new(FileCheck::Provenance, details))
    }

    #[test]
    fn should_pass_when_each_fact_times_the_later_splits_gives_the_shares() {
        let body = body_with_shares();

        let expected_result = Ok(());

        let result = check_provenance(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_fact_of_the_shares_misses_a_split() {
        let mut body = body_with_shares();
        body["provenance"]["shares"]["later_splits"][0] = json!(1);

        let expected_result = failed_provenance(
            "The shares of 'all classes' at '2021-12-31' are 13240000000, but the fact gives 662000000",
        );

        let result = check_provenance(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_pass_when_gold_rounds_the_product_to_a_whole_share() {
        let mut body = body_with_shares();
        body["shares"]["shares_outstanding"][0] = json!(51);
        body["provenance"]["shares"]["value"][0] = json!(101);
        body["provenance"]["shares"]["later_splits"][0] = json!(0.5);

        let expected_result = Ok(());

        let result = check_provenance(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_product_is_one_share_off() {
        let mut body = body_with_shares();
        body["shares"]["shares_outstanding"][0] = json!(13_240_000_001_i64);

        let expected_result = failed_provenance(
            "The shares of 'all classes' at '2021-12-31' are 13240000001, but the fact gives 13240000000",
        );

        let result = check_provenance(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_pass_when_a_large_count_differs_in_the_last_bits_of_the_product() {
        let mut body = body_with_shares();
        body["shares"]["shares_outstanding"][0] = json!(6_000_000_000_000_001_i64);
        body["provenance"]["shares"]["value"][0] = json!(6_000_000_000_000_000_i64);
        body["provenance"]["shares"]["later_splits"][0] = json!(1);

        let expected_result = Ok(());

        let result = check_provenance(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_class_of_a_fact_has_no_count() {
        let mut body = body_with_shares();
        body["shares"]["classes"][0]["shares_outstanding"][0] = Value::Null;

        let expected_result = failed_provenance(
            "The shares of 'CommonClassA' at '2021-12-31' have a fact, but no count",
        );

        let result = check_provenance(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_shares_have_two_facts() {
        let mut body = body_with_shares();
        body["provenance"]["shares"]["member"][1] = Value::Null;

        let expected_result = failed_provenance(
            "The shares of 'all classes' at '2021-12-31' have more than one fact",
        );

        let result = check_provenance(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_file_does_not_explain_the_rule_of_the_shares() {
        let mut body = body_with_shares();
        body["provenance"]["shares"]["rule"][1] = json!("core/share-total/class@3");

        let expected_result = failed_provenance(
            "The shares of 'CommonClassA' at '2021-12-31' name a rule that the file does not explain",
        );

        let result = check_provenance(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_file_has_no_share_count_with_the_first_day_of_the_filing() {
        let mut body = body_with_shares();
        body["provenance"]["share_counts"][0]["period_starts"][0] = json!("2021-07-01");

        let expected_result = failed_provenance(
            "The share count 'SharesBoughtBack' at '2021-12-31' has a filing, but no count",
        );

        let result = check_provenance(&body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_a_share_count_has_two_filings() {
        let mut body = body_with_shares();
        body["provenance"]["share_counts"][0]["period_starts"][0] = json!("2021-10-01");

        let expected_result = failed_provenance(
            "The share count 'SharesBoughtBack' at '2021-12-31' has more than one filing",
        );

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

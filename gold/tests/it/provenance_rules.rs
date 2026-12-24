//! # Provenance Rules
//!
//! Compares the rules that `gold/sql/files.sql` explains with the rules of the crate `xbrl`. A rule
//! without a text leaves its values without provenance. The test needs no service.

use std::collections::BTreeSet;

use pretty_assertions::assert_eq;
use xbrl::core::closed_group::roll_up_rule;
use xbrl::core::elements::CashFlowConcept;
use xbrl::core::elements::statement::cash_flow::CashFlowGroup;
use xbrl::core::period_identity::Q4_FROM_FY;
use xbrl::core::taxonomy::Taxonomy;
use xbrl::us_gaap::UsGaap;

const FILES: &str = include_str!("../../sql/files.sql");

/// The rule that `gold/sql/statement_lines.sql` applies to two year-to-date values.
const YEAR_TO_DATE_RULE: &str = "gold/period/year-to-date-difference@1";

/// Returns the first text of each entry of `rule_texts`, the ID of its rule, in sorted order. A rule with
/// two entries is in the list twice.
fn explained_rules() -> Vec<String> {
    let (_, after_start) = FILES
        .split_once("rule_texts AS (")
        .expect("Given the script explains the rules, the list should always be in the text");
    let (list, _) = after_start
        .split_once("\n),")
        .expect("Given the script is valid SQL, a parenthesis should always close the list");
    let mut rules: Vec<String> = list
        .split("STRUCT(")
        .skip(1)
        .filter_map(|entry| entry.split('\'').nth(1))
        .map(str::to_owned)
        .collect();
    rules.sort();
    rules
}

/// Returns each pair of an element and a rule in the list that gives a fourth quarter its other rules.
fn rules_of_elements() -> BTreeSet<(String, String)> {
    FILES
        .lines()
        .filter_map(|line| line.trim().strip_prefix("WHEN '"))
        .filter_map(|line| line.split_once("' THEN 'us-gaap/"))
        .map(|(element, rule)| {
            let rule = rule.trim_end_matches('\'');
            (element.to_owned(), format!("us-gaap/{rule}"))
        })
        .collect()
}

#[test]
fn should_map_each_filed_total_to_its_rule_for_fourth_quarters() {
    let expected_result = BTreeSet::from(
        [
            (
                "NetCashProvidedByUsedInOperatingActivities",
                "us-gaap/alias/operating-cash-flow@1",
            ),
            (
                "NetCashProvidedByUsedInOperatingActivitiesContinuingOperations",
                "us-gaap/part/operating-cash-flow@1",
            ),
            (
                "PaymentsToAcquireProductiveAssets",
                "us-gaap/alias/capital-expenditures@1",
            ),
        ]
        .map(|(element, rule)| (element.to_owned(), rule.to_owned())),
    );

    let result = rules_of_elements();

    assert_eq!(result, expected_result);
}

#[test]
fn should_explain_every_rule_of_the_two_cash_flow_lines_for_files() {
    let lines = [
        CashFlowConcept::OperatingCashFlow.element(),
        CashFlowConcept::CapitalExpenditures.element(),
    ];
    let taxonomy = UsGaap::new();
    let aliases = taxonomy
        .aliases()
        .iter()
        .filter(|aliases| lines.contains(&aliases.element));

    let rules: BTreeSet<String> = aliases
        .flat_map(|aliases| {
            let alias = (!aliases.concepts.is_empty()).then(|| aliases.rule.to_string());
            let part = aliases.parts.as_ref().map(|parts| parts.rule.to_string());
            let total = aliases
                .line_total
                .as_ref()
                .map(|total| total.rule.to_string());
            [alias, part, total]
        })
        .flatten()
        .chain([Q4_FROM_FY, YEAR_TO_DATE_RULE].map(str::to_owned))
        .chain([roll_up_rule(CashFlowGroup::NetChangeInCash.name()).to_string()])
        .collect();
    let expected_result: Vec<String> = rules.into_iter().collect();

    let result = explained_rules();

    assert_eq!(result, expected_result);
}

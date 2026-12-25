//! # Provenance Rules
//!
//! Compares the rules that `gold/sql/files.sql` explains with the rules of the crate `xbrl`. A rule
//! without a text leaves its values without provenance. The test needs no service.

use std::collections::BTreeSet;

use pretty_assertions::assert_eq;
use xbrl::core::closed_group::roll_up_rule;
use xbrl::core::concept::ConceptName;
use xbrl::core::elements::CashFlowConcept;
use xbrl::core::elements::statement::cash_flow::CashFlowGroup;
use xbrl::core::period_identity::Q4_FROM_FY;
use xbrl::core::taxonomy::Taxonomy;
use xbrl::core::taxonomy::reference::{ConceptAliases, NeededLines};
use xbrl::us_gaap::UsGaap;
use xbrl::us_gaap::mappings::CAPITAL_EXPENDITURES_NONE_REPORTED_RULE;

const FILES: &str = include_str!("../../sql/files.sql");

/// The lines with a section `provenance`.
const LINES: [CashFlowConcept; 2] = [
    CashFlowConcept::OperatingCashFlow,
    CashFlowConcept::CapitalExpenditures,
];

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

/// Returns the elements of the list that follows the text `start`.
fn elements_after(start: &str) -> Vec<&'static str> {
    let (_, after_start) = FILES
        .split_once(start)
        .expect("Given the script names the elements, the list should always be in the text");
    let (list, _) = after_start
        .split_once(']')
        .expect("Given the script is valid SQL, a bracket should always close the list");
    list.lines()
        .map(|line| line.trim().trim_end_matches(',').trim_matches('\''))
        .filter(|line| !line.is_empty())
        .collect()
}

#[test]
fn should_map_each_filed_total_to_its_rule_for_fourth_quarters() {
    let taxonomy = UsGaap::new();

    let expected_result: BTreeSet<(String, String)> = taxonomy
        .aliases()
        .iter()
        .filter(|aliases| {
            LINES
                .map(CashFlowConcept::element)
                .contains(&aliases.element)
        })
        .flat_map(|aliases| {
            let totals = aliases
                .concepts
                .iter()
                .map(|concept| (concept, &aliases.rule));
            let parts = aliases
                .parts
                .iter()
                .flat_map(|parts| parts.parts.iter().map(|concept| (concept, &parts.rule)));
            totals.chain(parts)
        })
        .map(|(concept, rule)| (concept.local_name().to_owned(), rule.to_string()))
        .collect();

    let result = rules_of_elements();

    assert_eq!(result, expected_result);
}

#[test]
fn should_name_the_needed_parts_of_the_parts_total_for_fourth_quarters() {
    let taxonomy = UsGaap::new();
    let parts_total = taxonomy
        .aliases()
        .iter()
        .find(|aliases| aliases.element == CashFlowConcept::CapitalExpenditures.element())
        .and_then(|aliases| aliases.parts_total.as_ref())
        .expect("Given the mappings of US GAAP, the capital expenditures should always have a parts total");
    let NeededLines::OneOfTheFirst(count) = parts_total.needed_lines else {
        panic!(
            "Given the parts total needs one of its first lines, the form should always hold their number"
        );
    };

    let expected_result: Vec<&str> = parts_total
        .lines
        .iter()
        .take(count)
        .map(ConceptName::local_name)
        .collect();

    let result = elements_after("WHEN COUNTIF(element IN UNNEST([");

    assert_eq!(result, expected_result);
}

#[test]
fn should_name_the_needed_line_of_the_line_total_for_fourth_quarters() {
    let taxonomy = UsGaap::new();
    let line_total = taxonomy
        .aliases()
        .iter()
        .find(|aliases| aliases.element == CashFlowConcept::CapitalExpenditures.element())
        .and_then(|aliases| aliases.line_total.as_ref())
        .filter(|total| total.needed_lines == NeededLines::First)
        .expect("Given the mappings of US GAAP, the line total should always need its first line");

    let expected_result: BTreeSet<&str> = line_total
        .lines
        .iter()
        .take(1)
        .map(ConceptName::local_name)
        .collect();

    let result: BTreeSet<&str> = FILES
        .split("COUNTIF(element = '")
        .skip(1)
        .filter_map(|text| text.split('\'').next())
        .collect();

    assert_eq!(result, expected_result);
}

#[test]
fn should_name_the_blocking_line_of_the_line_total_for_fourth_quarters() {
    let taxonomy = UsGaap::new();
    let line_total = taxonomy
        .aliases()
        .iter()
        .find(|aliases| aliases.element == CashFlowConcept::CapitalExpenditures.element())
        .and_then(|aliases| aliases.line_total.as_ref())
        .expect("Given the mappings of US GAAP, the capital expenditures should always have a line total");

    let expected_result: Vec<&str> = line_total
        .blocking_lines
        .iter()
        .map(ConceptName::local_name)
        .collect();

    let result: Vec<&str> = FILES
        .split("COUNTIF(reason = 'part_of_counted_fact' AND element = '")
        .skip(1)
        .filter_map(|text| text.split('\'').next())
        .collect();

    assert_eq!(result, expected_result);
}

#[test]
fn should_name_each_line_of_the_two_sums_for_fourth_quarters() {
    let taxonomy = UsGaap::new();

    let expected_result: BTreeSet<&str> = taxonomy
        .aliases()
        .iter()
        .filter(|aliases| aliases.element == CashFlowConcept::CapitalExpenditures.element())
        .flat_map(ConceptAliases::totals)
        .flat_map(|total| total.lines.iter().map(ConceptName::local_name))
        .collect();

    let result: BTreeSet<&str> = elements_after("OR element NOT IN UNNEST([")
        .into_iter()
        .collect();

    assert_eq!(result, expected_result);
}

#[test]
fn should_explain_every_rule_of_the_two_cash_flow_lines_for_files() {
    let taxonomy = UsGaap::new();
    let aliases = taxonomy.aliases().iter().filter(|aliases| {
        LINES
            .map(CashFlowConcept::element)
            .contains(&aliases.element)
    });

    let rules: BTreeSet<String> = aliases
        .flat_map(|aliases| {
            let alias = (!aliases.concepts.is_empty()).then(|| aliases.rule.to_string());
            let part = aliases.parts.as_ref().map(|parts| parts.rule.to_string());
            let totals = aliases.totals().map(|total| total.rule.to_string());
            alias
                .into_iter()
                .chain(part)
                .chain(totals)
                .collect::<Vec<_>>()
        })
        .chain(
            [
                Q4_FROM_FY,
                YEAR_TO_DATE_RULE,
                CAPITAL_EXPENDITURES_NONE_REPORTED_RULE,
            ]
            .map(str::to_owned),
        )
        .chain([roll_up_rule(CashFlowGroup::NetChangeInCash.name()).to_string()])
        .collect();
    let expected_result: Vec<String> = rules.into_iter().collect();

    let result = explained_rules();

    assert_eq!(result, expected_result);
}

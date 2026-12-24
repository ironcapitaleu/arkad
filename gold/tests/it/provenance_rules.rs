//! # Provenance Rules
//!
//! Compares the rules that `gold/sql/files.sql` explains with the rules of the crate `xbrl`. A rule
//! without a text leaves its values without provenance. The test needs no service.

use std::collections::BTreeSet;

use pretty_assertions::assert_eq;
use xbrl::core::elements::CashFlowConcept;
use xbrl::core::period_identity::Q4_FROM_FY;
use xbrl::core::taxonomy::Taxonomy;
use xbrl::us_gaap::UsGaap;

const FILES: &str = include_str!("../../sql/files.sql");

/// The rule that derives the operating cash flow from the change in cash. `xbrl` builds the ID from the
/// name of the closed group.
const ROLL_UP_RULE: &str = "core/roll-up/net-change-in-cash@1";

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
        .chain([Q4_FROM_FY, ROLL_UP_RULE, YEAR_TO_DATE_RULE].map(str::to_owned))
        .collect();
    let expected_result: Vec<String> = rules.into_iter().collect();

    let result = explained_rules();

    assert_eq!(result, expected_result);
}

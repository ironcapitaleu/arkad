//! # Filed Amount List
//!
//! Compares the list of elements in `gold/sql/refresh_mirror.sql` with the mappings of the crate
//! `xbrl`. The test needs no service.

use std::collections::BTreeSet;

use pretty_assertions::assert_eq;
use xbrl::core::concept::ConceptName;
use xbrl::core::elements::CashFlowConcept;
use xbrl::core::taxonomy::Taxonomy;
use xbrl::core::taxonomy::reference::ConceptAliases;
use xbrl::us_gaap::UsGaap;

const REFRESH_MIRROR: &str = include_str!("../../sql/refresh_mirror.sql");

/// The text before the first entry of the list in the script.
const LIST_START: &str = "amount_elements ARRAY<STRING> DEFAULT [";

/// The free cash flow reads the operating cash flow and the capital expenditures. Silver can derive
/// the operating cash flow from the other four flows.
const FLOWS: [CashFlowConcept; 6] = [
    CashFlowConcept::OperatingCashFlow,
    CashFlowConcept::CapitalExpenditures,
    CashFlowConcept::InvestingCashFlow,
    CashFlowConcept::FinancingCashFlow,
    CashFlowConcept::ExchangeRateEffect,
    CashFlowConcept::NetChangeInCash,
];

/// The filed total whose children the list holds, so gold can show each child that does not count.
const CAPITAL_EXPENDITURES_TOTAL: &str = "PaymentsToAcquireProductiveAssets";

/// Returns the entries of the list in the script, in their order.
fn listed_elements() -> Vec<&'static str> {
    let (_, after_start) = REFRESH_MIRROR
        .split_once(LIST_START)
        .expect("Given the script declares the list, its start should always be in the text");
    let (list, _) = after_start
        .split_once("];")
        .expect("Given the script is valid SQL, a bracket should always close the list");
    list.lines()
        .map(|line| line.trim().trim_end_matches(',').trim_matches('\''))
        .filter(|line| !line.is_empty())
        .collect()
}

/// Returns each element that can give or stop a value of the standard concept.
fn elements_of(aliases: &ConceptAliases) -> impl Iterator<Item = &ConceptName> {
    let parts = aliases.parts.iter().flat_map(|parts| {
        parts
            .parts
            .iter()
            .chain(&parts.other_parts)
            .chain(parts.own_other_parts.iter().flat_map(|(_, others)| others))
            .chain(&parts.other_part_totals)
            .chain(parts.parts_only_without.iter().flat_map(|(_, stops)| stops))
    });
    let lines = aliases.line_total.iter().flat_map(|total| {
        total
            .added_and_subtracted_lines()
            .chain(&total.blocking_lines)
    });
    aliases.concepts.iter().chain(parts).chain(lines)
}

#[test]
fn should_list_every_element_of_the_free_cash_flow_for_refresh_mirror() {
    let taxonomy = UsGaap::new();
    let of_flows = taxonomy
        .aliases()
        .iter()
        .filter(|aliases| FLOWS.iter().any(|flow| flow.element() == aliases.element))
        .flat_map(elements_of);
    let children = taxonomy
        .calculation_tree()
        .arcs
        .iter()
        .filter(|arc| arc.parent.local_name() == CAPITAL_EXPENDITURES_TOTAL)
        .map(|arc| &arc.child);

    let expected_result: BTreeSet<&str> = of_flows
        .chain(children)
        .map(ConceptName::local_name)
        .collect();
    let expected_result: Vec<&str> = expected_result.into_iter().collect();

    let result = listed_elements();

    assert_eq!(result, expected_result);
}

//! # Filed Amount List
//!
//! Compares the lists of elements in `gold/sql/refresh_mirror.sql` and `gold/sql/line_facts.sql` with
//! the mappings of the crate `xbrl`. The tests need no service.

use std::collections::BTreeSet;

use pretty_assertions::assert_eq;
use xbrl::core::concept::ConceptName;
use xbrl::core::elements::{
    BalanceSheetConcept, CanonicalElementKind, CashFlowConcept, DebtMaturityConcept,
    IncomeStatementConcept,
};
use xbrl::core::taxonomy::Taxonomy;
use xbrl::core::taxonomy::balance_line::BalanceLineRules;
use xbrl::core::taxonomy::reference::{ConceptAliases, LineTotal};
use xbrl::us_gaap::UsGaap;
use xbrl::us_gaap::mappings::CAPITAL_EXPENDITURES_WORDS;

const LINE_FACTS: &str = include_str!("../../sql/line_facts.sql");
const REFRESH_MIRROR: &str = include_str!("../../sql/refresh_mirror.sql");

/// The text before the first entry of the list in the script.
const LIST_START: &str = "amount_elements ARRAY<STRING> DEFAULT [";

/// The text before the first word of a filed sum in the script.
const WORDS_START: &str = "filed_sum_words ARRAY<STRING> DEFAULT [";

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

/// The lines that more than one element can give. A value of such a line can leave one of them out.
const LINES_WITH_LEFT_OUT_ELEMENTS: [CanonicalElementKind; 18] = [
    IncomeStatementConcept::Revenue.element(),
    IncomeStatementConcept::CostOfRevenue.element(),
    IncomeStatementConcept::ResearchDevelopment.element(),
    IncomeStatementConcept::PretaxIncome.element(),
    IncomeStatementConcept::NetIncome.element(),
    BalanceSheetConcept::CashAndEquivalents.element(),
    BalanceSheetConcept::ShortTermInvestments.element(),
    BalanceSheetConcept::Equity.element(),
    CashFlowConcept::DividendsPaid.element(),
    CashFlowConcept::ShareRepurchases.element(),
    IncomeStatementConcept::InterestExpense.element(),
    DebtMaturityConcept::LongTermDebtIncludingCurrentMaturities.element(),
    DebtMaturityConcept::DebtDueInYearOne.element(),
    DebtMaturityConcept::DebtDueInYearTwo.element(),
    DebtMaturityConcept::DebtDueInYearThree.element(),
    DebtMaturityConcept::DebtDueInYearFour.element(),
    DebtMaturityConcept::DebtDueInYearFive.element(),
    DebtMaturityConcept::DebtDueAfterYearFive.element(),
];

/// The lines that only one element can give.
const LINES_WITH_ONE_ELEMENT: [CanonicalElementKind; 6] = [
    IncomeStatementConcept::GrossProfit.element(),
    IncomeStatementConcept::OperatingIncome.element(),
    BalanceSheetConcept::Assets.element(),
    BalanceSheetConcept::Liabilities.element(),
    BalanceSheetConcept::LongTermDebt.element(),
    CashFlowConcept::ShareBasedCompensation.element(),
];

/// The concepts that are no line with facts, but count in a roll-up. The net income can be the sum of
/// `NetIncomeLoss` and the first one. The liabilities or the equity can be the last one less the other lines.
const ROLL_UP_CONCEPTS: [CanonicalElementKind; 3] = [
    IncomeStatementConcept::NetIncomeAttributableToNoncontrollingInterest.element(),
    BalanceSheetConcept::TemporaryEquity.element(),
    BalanceSheetConcept::LiabilitiesAndEquity.element(),
];

/// The filed total whose children the list holds, so gold can show each child that does not count.
const CAPITAL_EXPENDITURES_TOTAL: &str = "PaymentsToAcquireProductiveAssets";

/// The filed total of the operating cash flow.
const OPERATING_CASH_FLOW_TOTAL: &str = "NetCashProvidedByUsedInOperatingActivities";

/// The text before the first entry of each list of left-out elements in `line_facts.sql`.
const LEFT_OUT_OPERATING_CASH_FLOW: &str =
    "SELECT 'OperatingCashFlow' AS concept, element\n    FROM UNNEST([";
const LEFT_OUT_CAPITAL_EXPENDITURES: &str =
    "SELECT 'CapitalExpenditures' AS concept, element\n    FROM UNNEST([";

/// The text before the first child of the filed total that is no capital expenditure.
const NOT_CAPITAL_EXPENDITURES: &str = "WHEN amounts.element IN UNNEST([";

/// The text before the first line of software that the payments for software already hold.
const PARTS_OF_SOFTWARE: &str =
    "WHEN 'PaymentsForSoftware' IN UNNEST(period.elements) AND amounts.element IN UNNEST([";

/// Returns the entries of the list that starts after `start` in the script, in their order.
fn listed_elements(script: &'static str, start: &str) -> Vec<&'static str> {
    let (_, after_start) = script
        .split_once(start)
        .expect("Given the script holds the list, its start should always be in the text");
    let (list, _) = after_start
        .split_once(']')
        .expect("Given the script is valid SQL, a bracket should always close the list");
    list.lines()
        .map(|line| line.trim().trim_end_matches(',').trim_matches('\''))
        .filter(|line| !line.is_empty())
        .collect()
}

/// Returns each element that can give or stop a value of the standard concept, except those of its parts
/// total. `line_facts.sql` cannot say why a value leaves out such a part, because a filing can report it
/// next to property and equipment or inside it.
fn elements_of(aliases: &ConceptAliases) -> impl Iterator<Item = &ConceptName> {
    let parts = aliases.parts.iter().flat_map(|parts| {
        parts
            .parts
            .iter()
            .chain(&parts.parts_only_proven)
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

/// Returns each element of the flows and each child of `total`, except the element `without`, in
/// alphabetical order.
fn mapped_elements(
    taxonomy: &UsGaap,
    flows: &[CashFlowConcept],
    total: Option<&str>,
    without: Option<&str>,
) -> Vec<String> {
    let of_flows = taxonomy
        .aliases()
        .iter()
        .filter(|aliases| flows.iter().any(|flow| flow.element() == aliases.element))
        .flat_map(elements_of);
    let children = taxonomy
        .calculation_tree()
        .arcs
        .iter()
        .filter(|arc| Some(arc.parent.local_name()) == total)
        .map(|arc| &arc.child);
    let elements: BTreeSet<&str> = of_flows
        .chain(children)
        .map(ConceptName::local_name)
        .filter(|element| Some(*element) != without)
        .collect();
    elements.into_iter().map(str::to_owned).collect()
}

/// Returns each element that can give a value of the line: its aliases, its parts, and the lines of its totals,
/// in alphabetical order.
fn counting_elements(taxonomy: &UsGaap, line: CanonicalElementKind) -> Vec<String> {
    let elements: BTreeSet<&str> = taxonomy
        .aliases()
        .iter()
        .filter(|aliases| aliases.element == line)
        .flat_map(|aliases| {
            let parts = aliases
                .parts
                .iter()
                .flat_map(|parts| parts.parts.iter().chain(&parts.parts_only_proven));
            let lines = aliases
                .totals()
                .flat_map(LineTotal::added_and_subtracted_lines);
            aliases.concepts.iter().chain(parts).chain(lines)
        })
        .map(ConceptName::local_name)
        .collect();
    elements.into_iter().map(str::to_owned).collect()
}

/// Returns each wider element and each closing balance that a balance line rule can take. Such an element is no left-out element, because most
/// filers use it only in the cash flow statement.
fn balance_line_elements(taxonomy: &UsGaap) -> impl Iterator<Item = String> {
    taxonomy
        .balance_line_rules()
        .iter()
        .flat_map(|rule| {
            let closings = rule.closing.iter().flat_map(|closing| &closing.closings);
            rule.lines.iter().chain(closings)
        })
        .map(|line| line.local_name().to_owned())
}

/// Returns `elements` and each line that a parts total adds, in alphabetical order. Such a line can count,
/// so gold needs its amount.
fn with_parts_total_lines(taxonomy: &UsGaap, elements: Vec<String>) -> Vec<String> {
    let lines = taxonomy
        .aliases()
        .iter()
        .filter_map(|aliases| aliases.parts_total.as_ref())
        .flat_map(LineTotal::added_and_subtracted_lines)
        .map(|line| line.local_name().to_owned());
    let all: BTreeSet<String> = elements.into_iter().chain(lines).collect();
    all.into_iter().collect()
}

#[test]
fn should_list_every_counted_word_of_the_filed_sum_for_refresh_mirror() {
    let expected_result = CAPITAL_EXPENDITURES_WORDS.counted.to_vec();

    let result = listed_elements(REFRESH_MIRROR, WORDS_START);

    assert_eq!(result, expected_result);
}

#[test]
fn should_list_every_element_of_the_lines_with_facts_for_refresh_mirror() {
    let taxonomy = UsGaap::new();

    let elements: BTreeSet<String> = with_parts_total_lines(
        &taxonomy,
        mapped_elements(&taxonomy, &FLOWS, Some(CAPITAL_EXPENDITURES_TOTAL), None),
    )
    .into_iter()
    .chain(
        LINES_WITH_LEFT_OUT_ELEMENTS
            .into_iter()
            .chain(LINES_WITH_ONE_ELEMENT)
            .chain(ROLL_UP_CONCEPTS)
            .flat_map(|line| counting_elements(&taxonomy, line)),
    )
    .chain(balance_line_elements(&taxonomy))
    .collect();
    let expected_result: Vec<String> = elements.into_iter().collect();

    let result = listed_elements(REFRESH_MIRROR, LIST_START);

    assert_eq!(result, expected_result);
}

#[test]
fn should_list_every_element_but_the_filed_total_for_left_out_capital_expenditures() {
    let taxonomy = UsGaap::new();

    let expected_result = mapped_elements(
        &taxonomy,
        &[CashFlowConcept::CapitalExpenditures],
        Some(CAPITAL_EXPENDITURES_TOTAL),
        Some(CAPITAL_EXPENDITURES_TOTAL),
    );

    let result = listed_elements(LINE_FACTS, LEFT_OUT_CAPITAL_EXPENDITURES);

    assert_eq!(result, expected_result);
}

#[test]
fn should_list_every_element_but_the_filed_total_for_left_out_operating_cash_flow() {
    let taxonomy = UsGaap::new();

    let expected_result = mapped_elements(
        &taxonomy,
        &[CashFlowConcept::OperatingCashFlow],
        None,
        Some(OPERATING_CASH_FLOW_TOTAL),
    );

    let result = listed_elements(LINE_FACTS, LEFT_OUT_OPERATING_CASH_FLOW);

    assert_eq!(result, expected_result);
}

#[test]
fn should_list_every_counting_element_for_the_lines_with_left_out_elements() {
    let taxonomy = UsGaap::new();

    let expected_result =
        LINES_WITH_LEFT_OUT_ELEMENTS.map(|line| (line, counting_elements(&taxonomy, line)));

    let result = LINES_WITH_LEFT_OUT_ELEMENTS.map(|line| {
        let start = format!(
            "SELECT '{}' AS concept, element\n    FROM UNNEST([",
            line.name()
        );
        let elements = listed_elements(LINE_FACTS, &start);
        (line, elements.into_iter().map(str::to_owned).collect())
    });

    assert_eq!(result, expected_result);
}

#[test]
fn should_give_one_element_for_the_lines_without_a_list() {
    let taxonomy = UsGaap::new();

    let expected_result = vec![
        "GrossProfit",
        "OperatingIncomeLoss",
        "Assets",
        "Liabilities",
        "LongTermDebtNoncurrent",
        "ShareBasedCompensation",
    ];

    let result = LINES_WITH_ONE_ELEMENT
        .map(|line| counting_elements(&taxonomy, line))
        .concat();

    assert_eq!(result, expected_result);
}

#[test]
fn should_list_every_child_without_a_mapping_for_not_capital_expenditure() {
    let taxonomy = UsGaap::new();
    let mapped = mapped_elements(
        &taxonomy,
        &[CashFlowConcept::CapitalExpenditures],
        None,
        None,
    );
    let children = mapped_elements(&taxonomy, &[], Some(CAPITAL_EXPENDITURES_TOTAL), None);

    let expected_result: Vec<String> = children
        .into_iter()
        .filter(|child| !mapped.contains(child))
        .collect();

    let result = listed_elements(LINE_FACTS, NOT_CAPITAL_EXPENDITURES);

    assert_eq!(result, expected_result);
}

#[test]
fn should_list_the_replaced_parts_of_each_total_for_the_parts_of_software() {
    let taxonomy = UsGaap::new();

    let expected_result: Vec<(&str, Vec<&str>)> = taxonomy
        .aliases()
        .iter()
        .filter(|aliases| aliases.element == CashFlowConcept::CapitalExpenditures.element())
        .flat_map(ConceptAliases::totals)
        .flat_map(|total| &total.replaced_parts)
        .map(|(upper, parts)| {
            let parts = parts.iter().map(ConceptName::local_name).collect();
            (upper.local_name(), parts)
        })
        .collect();

    // The line total and the parts total each replace the same parts.
    let parts = listed_elements(LINE_FACTS, PARTS_OF_SOFTWARE);
    let result = vec![("PaymentsForSoftware", parts); 2];

    assert_eq!(result, expected_result);
}

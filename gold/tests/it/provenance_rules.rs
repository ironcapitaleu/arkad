//! # Provenance Rules
//!
//! Compares the rules that `gold/sql/files.sql` explains with the rules of the crate `xbrl`. A rule
//! without a text leaves its values without provenance. It also compares the lines with facts with the
//! concepts whose inputs `gold/sql/mirror_standardized_facts.sql` keeps, and the rules of none reported
//! and of fourth quarters in `files.sql` and `gold/sql/statement_lines.sql` with the crate. The tests
//! need no service.

use std::collections::BTreeSet;

use pretty_assertions::assert_eq;
use xbrl::core::closed_group::roll_up_rule;
use xbrl::core::concept::ConceptName;
use xbrl::core::elements::statement::balance_sheet::BalanceSheetGroup;
use xbrl::core::elements::statement::cash_flow::CashFlowGroup;
use xbrl::core::elements::statement::income_statement::IncomeStatementGroup;
use xbrl::core::elements::{
    BalanceSheetConcept, CanonicalElementKind, CashFlowConcept, DebtMaturityConcept,
    DisclosureConcept, IncomeStatementConcept, StatementConcept,
};
use xbrl::core::period_identity::Q4_FROM_FY;
use xbrl::core::share_place::CLASS;
use xbrl::core::share_total::COMMON_STOCK;
use xbrl::core::taxonomy::Taxonomy;
use xbrl::core::taxonomy::balance_line::BalanceLineRules;
use xbrl::core::taxonomy::flow_part::{FlowPartRule, FlowPartRules};
use xbrl::core::taxonomy::reference::{ConceptAliases, NeededLines};
use xbrl::us_gaap::UsGaap;
use xbrl::us_gaap::mappings::{
    CAPITAL_EXPENDITURES_FILED_SUM_RULE, CAPITAL_EXPENDITURES_NONE_REPORTED_RULE,
    SHARES_OUTSTANDING_RULE,
};

const FILES: &str = include_str!("../../sql/files.sql");
const MIRROR_STANDARDIZED_FACTS: &str = include_str!("../../sql/mirror_standardized_facts.sql");
const STATEMENT_LINES: &str = include_str!("../../sql/statement_lines.sql");

/// The rules of a pretax income whose sign the crate reverses. The first one stands for a filed total, and the second one for a
/// part.
const REVERSED_SIGN_RULES: [&str; 2] = [
    "us-gaap/reversed-sign/pretax-income@1",
    "us-gaap/reversed-sign/pretax-income@2",
];

/// The lines with a section `provenance`.
const LINES: [CanonicalElementKind; 26] = [
    CashFlowConcept::OperatingCashFlow.element(),
    CashFlowConcept::CapitalExpenditures.element(),
    IncomeStatementConcept::Revenue.element(),
    IncomeStatementConcept::CostOfRevenue.element(),
    IncomeStatementConcept::GrossProfit.element(),
    IncomeStatementConcept::ResearchDevelopment.element(),
    IncomeStatementConcept::OperatingIncome.element(),
    IncomeStatementConcept::PretaxIncome.element(),
    IncomeStatementConcept::NetIncome.element(),
    CashFlowConcept::ShareRepurchases.element(),
    CashFlowConcept::DividendsPaid.element(),
    BalanceSheetConcept::CashAndEquivalents.element(),
    BalanceSheetConcept::ShortTermInvestments.element(),
    BalanceSheetConcept::Assets.element(),
    BalanceSheetConcept::Liabilities.element(),
    BalanceSheetConcept::Equity.element(),
    BalanceSheetConcept::LongTermDebt.element(),
    CashFlowConcept::ShareBasedCompensation.element(),
    IncomeStatementConcept::InterestExpense.element(),
    DebtMaturityConcept::LongTermDebtIncludingCurrentMaturities.element(),
    DebtMaturityConcept::DebtDueInYearOne.element(),
    DebtMaturityConcept::DebtDueInYearTwo.element(),
    DebtMaturityConcept::DebtDueInYearThree.element(),
    DebtMaturityConcept::DebtDueInYearFour.element(),
    DebtMaturityConcept::DebtDueInYearFive.element(),
    DebtMaturityConcept::DebtDueAfterYearFive.element(),
];

/// The element that the part rule and the sum of the dividends share. The script picks one of the two rules.
const ELEMENT_OF_TWO_RULES: &str = "PaymentsOfDividendsCommonStock";

/// The total of the operating cash flow. The script picks its alias, or the sum if the discontinued flow counts too.
const OPERATING_CASH_FLOW_TOTAL: &str = "NetCashProvidedByUsedInOperatingActivities";

/// The elements of the operating cash flow. The script picks the rule of a fourth quarter from all of them.
const OPERATING_CASH_FLOW_ELEMENTS: [&str; 3] = [
    OPERATING_CASH_FLOW_TOTAL,
    "CashProvidedByUsedInOperatingActivitiesDiscontinuedOperations",
    "NetCashProvidedByUsedInOperatingActivitiesContinuingOperations",
];

/// The rules of an earlier version that silver still holds values of.
const EARLIER_RULES: [&str; 4] = [
    "us-gaap/balance-line/cash-and-equivalents@1",
    "us-gaap/balance-line/cash-and-equivalents@2",
    "us-gaap/part/share-repurchases@2",
    "us-gaap/narrow-part/share-repurchases@2",
];

/// The rule that `gold/sql/statement_lines.sql` applies to two year-to-date values.
const YEAR_TO_DATE_RULE: &str = "gold/period/year-to-date-difference@1";

/// The rule that `gold/sql/statement_lines.sql` applies to a revenue and its cost.
const GROSS_PROFIT_RULE: &str = "gold/roll-up/gross-profit@1";

/// Returns each text in single quotes of `script` that starts with `start`.
fn quoted_texts<'a>(script: &'a str, start: &str) -> BTreeSet<&'a str> {
    script
        .split('\'')
        .filter(|text| text.starts_with(start))
        .collect()
}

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

/// Returns `true` for a line of the balance sheet or of the debt note.
///
/// A balance has no fourth quarter from a year and nine months.
const fn is_balance(line: CanonicalElementKind) -> bool {
    matches!(
        line,
        CanonicalElementKind::Statement(StatementConcept::BalanceSheet(_))
            | CanonicalElementKind::Disclosure(DisclosureConcept::DebtMaturities(_))
    )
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

/// Returns the two rules that the script can give `element` in a fourth quarter, in the order of its branch.
fn rules_of_the_choice(element: &str) -> Vec<&'static str> {
    let start = format!("WHEN '{element}' THEN IF(");
    let (_, after_start) = FILES
        .split_once(&start)
        .expect("Given the script maps the element, the branch should always be in the text");
    let (branch, _) = after_start
        .split_once("\n      )")
        .expect("Given the script is valid SQL, a parenthesis should always close the branch");
    branch
        .lines()
        .map(|line| line.trim().trim_end_matches(',').trim_matches('\''))
        .filter(|line| line.starts_with("us-gaap/"))
        .collect()
}

/// Returns the aliases of the capital expenditures.
fn capital_expenditures(taxonomy: &UsGaap) -> &ConceptAliases {
    taxonomy
        .aliases()
        .iter()
        .find(|aliases| aliases.element == CashFlowConcept::CapitalExpenditures.element())
        .expect(
            "Given the mappings of US GAAP, the capital expenditures should always have aliases",
        )
}

/// Returns the flow part rule of the operating cash flow.
fn operating_cash_flow_parts(taxonomy: &UsGaap) -> &FlowPartRule {
    taxonomy
        .flow_part_rules()
        .iter()
        .find(|rule| rule.total == CashFlowConcept::OperatingCashFlow.element())
        .expect(
            "Given the mappings of US GAAP, the operating cash flow should always have two parts",
        )
}

/// Returns the rules that the script can give the continuing flow in a fourth quarter, in the order of its
/// branches.
fn rules_of_the_continuing_flow() -> Vec<&'static str> {
    let (_, after_start) = FILES
        .split_once("ContinuingOperations' THEN CASE")
        .expect("Given the script maps the element, the branch should always be in the text");
    let (branch, _) = after_start
        .split_once("\n      END")
        .expect("Given the script is valid SQL, the branch should always end");
    branch
        .split('\'')
        .filter(|text| text.starts_with("us-gaap/"))
        .collect()
}

/// Returns the rules of the capital expenditures whose value a filed sum confirms.
fn confirmed_rules(taxonomy: &UsGaap) -> Vec<String> {
    let aliases = capital_expenditures(taxonomy);
    let totals = aliases.totals().map(|total| &total.rule);
    std::iter::once(&aliases.rule)
        .chain(totals)
        .map(|rule| rule.confirmed().to_string())
        .collect()
}

/// Returns the standard concepts whose inputs `mirror_standardized_facts.sql` keeps, in sorted order.
fn concepts_with_inputs() -> Vec<&'static str> {
    let (_, after_start) = MIRROR_STANDARDIZED_FACTS
        .split_once("    IF(\n      concept IN (")
        .expect("Given the script keeps the inputs, the list should always be in the text");
    let (list, _) = after_start
        .split_once(')')
        .expect("Given the script is valid SQL, a parenthesis should always close the list");
    let mut concepts: Vec<&str> = list
        .split(',')
        .map(|concept| concept.trim().trim_matches('\''))
        .collect();
    concepts.sort_unstable();
    concepts
}

#[test]
fn should_keep_the_inputs_of_every_line_with_facts_for_the_mirror() {
    let lines: BTreeSet<&str> = LINES.into_iter().map(CanonicalElementKind::name).collect();

    let expected_result: Vec<&str> = lines.into_iter().collect();

    let result = concepts_with_inputs();

    assert_eq!(result, expected_result);
}

#[test]
fn should_map_each_counting_element_to_its_rule_for_fourth_quarters() {
    let taxonomy = UsGaap::new();

    let expected_result: BTreeSet<(String, String)> = taxonomy
        .aliases()
        .iter()
        .filter(|aliases| LINES.contains(&aliases.element) && !is_balance(aliases.element))
        .flat_map(|aliases| {
            let totals = aliases
                .concepts
                .iter()
                .map(|concept| (concept, aliases.rule.clone()));
            let parts = aliases.parts.iter().flat_map(|parts| {
                parts
                    .parts
                    .iter()
                    .map(|concept| (concept, parts.rule_of(concept)))
                    .chain(
                        parts
                            .parts_only_proven
                            .iter()
                            .map(|concept| (concept, parts.proven_rule())),
                    )
            });
            // A list of parts gives the rules of the two sums of the capital expenditures.
            let lines = aliases
                .line_total
                .iter()
                .filter(|_| aliases.element != CashFlowConcept::CapitalExpenditures.element())
                .flat_map(|total| {
                    total
                        .added_and_subtracted_lines()
                        .map(|concept| (concept, total.rule.clone()))
                });
            totals.chain(parts).chain(lines)
        })
        .filter(|(concept, _)| {
            concept.local_name() != ELEMENT_OF_TWO_RULES
                && !OPERATING_CASH_FLOW_ELEMENTS.contains(&concept.local_name())
        })
        .map(|(concept, rule)| (concept.local_name().to_owned(), rule.to_string()))
        .chain([(
            operating_cash_flow_parts(&taxonomy)
                .discontinued
                .local_name()
                .to_owned(),
            operating_cash_flow_parts(&taxonomy).sum_rule.to_string(),
        )])
        .collect();

    let result = rules_of_elements();

    assert_eq!(result, expected_result);
}

#[test]
fn should_name_the_sum_and_the_part_for_dividends_on_common_stock() {
    let taxonomy = UsGaap::new();
    let dividends = taxonomy
        .aliases()
        .iter()
        .find(|aliases| aliases.element == CashFlowConcept::DividendsPaid.element())
        .expect("Given the mappings of US GAAP, the dividends should always have aliases");
    let total = dividends
        .line_total
        .iter()
        .map(|total| total.rule.to_string());
    let part = dividends.parts.iter().flat_map(|parts| {
        parts
            .parts
            .iter()
            .filter(|concept| concept.local_name() == ELEMENT_OF_TWO_RULES)
            .map(|concept| parts.rule_of(concept).to_string())
    });

    let expected_result: Vec<String> = total.chain(part).collect();

    let result = rules_of_the_choice(ELEMENT_OF_TWO_RULES);

    assert_eq!(result, expected_result);
}

#[test]
fn should_name_the_sum_and_the_alias_for_the_total_operating_cash_flow() {
    let taxonomy = UsGaap::new();
    let flows = operating_cash_flow_parts(&taxonomy);
    let alias = taxonomy
        .aliases()
        .iter()
        .find(|aliases| aliases.element == flows.total)
        .map(|aliases| aliases.rule.to_string())
        .expect(
            "Given the mappings of US GAAP, the operating cash flow should always have aliases",
        );

    let expected_result = vec![flows.sum_rule.to_string(), alias];

    let result = rules_of_the_choice(OPERATING_CASH_FLOW_TOTAL);

    assert_eq!(result, expected_result);
}

#[test]
fn should_name_the_sum_the_proven_part_and_the_part_for_the_continuing_flow() {
    let taxonomy = UsGaap::new();
    let flows = operating_cash_flow_parts(&taxonomy);
    let part = taxonomy
        .aliases()
        .iter()
        .find(|aliases| aliases.element == flows.total)
        .and_then(|aliases| aliases.parts.as_ref())
        .expect(
            "Given the mappings of US GAAP, the operating cash flow should always have a part rule",
        )
        .rule_of(&flows.continuing);

    let expected_result = vec![
        flows.sum_rule.to_string(),
        flows.part_rule.to_string(),
        part.to_string(),
    ];

    let result = rules_of_the_continuing_flow();

    assert_eq!(result, expected_result);
}

#[test]
fn should_name_the_needed_parts_of_the_parts_total_for_fourth_quarters() {
    let taxonomy = UsGaap::new();
    let parts_total = capital_expenditures(&taxonomy).parts_total.as_ref().expect(
        "Given the mappings of US GAAP, the capital expenditures should always have a parts total",
    );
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
    let line_total = capital_expenditures(&taxonomy)
        .line_total
        .as_ref()
        .filter(|total| total.needed_lines == NeededLines::First)
        .expect("Given the mappings of US GAAP, the line total should always need its first line");

    let expected_result: BTreeSet<&str> = line_total
        .lines
        .iter()
        .take(1)
        .map(ConceptName::local_name)
        .collect();

    let (_, branch) = FILES
        .split_once("WHEN concept != 'CapitalExpenditures'")
        .expect("Given the script maps the capital expenditures, the branch should always be in the text");
    let (branch, _) = branch
        .split_once("END AS rule")
        .expect("Given the script is valid SQL, the branch should always end");
    let result: BTreeSet<&str> = branch
        .split("COUNTIF(element = '")
        .skip(1)
        .filter_map(|text| text.split('\'').next())
        .collect();

    assert_eq!(result, expected_result);
}

#[test]
fn should_name_each_line_of_the_two_sums_for_fourth_quarters() {
    let taxonomy = UsGaap::new();

    let expected_result: BTreeSet<&str> = capital_expenditures(&taxonomy)
        .totals()
        .flat_map(|total| total.lines.iter().map(ConceptName::local_name))
        .collect();

    let result: BTreeSet<&str> = elements_after("WHEN COUNTIF(element NOT IN UNNEST([")
        .into_iter()
        .collect();

    assert_eq!(result, expected_result);
}

#[test]
fn should_name_the_rule_of_none_reported_for_each_script() {
    let scripts = [FILES, STATEMENT_LINES];

    let expected_result = [
        BTreeSet::from([CAPITAL_EXPENDITURES_NONE_REPORTED_RULE]),
        BTreeSet::from([CAPITAL_EXPENDITURES_NONE_REPORTED_RULE]),
    ];

    let result = scripts.map(|script| quoted_texts(script, "us-gaap/none-reported/"));

    assert_eq!(result, expected_result);
}

#[test]
fn should_name_only_the_rule_of_the_crate_for_the_classes_in_files() {
    let script = FILES;

    let expected_result = BTreeSet::from([CLASS]);

    let result = quoted_texts(script, "core/share-total/class@");

    assert_eq!(result, expected_result);
}

#[test]
fn should_name_the_rule_of_fourth_quarters_for_each_script() {
    let scripts = [FILES, STATEMENT_LINES];

    let expected_result = [BTreeSet::from([Q4_FROM_FY]), BTreeSet::from([Q4_FROM_FY])];

    let result = scripts.map(|script| quoted_texts(script, "core/period/q4-from-fy@"));

    assert_eq!(result, expected_result);
}

#[test]
fn should_explain_every_rule_of_the_lines_with_facts_for_files() {
    let taxonomy = UsGaap::new();
    let aliases = taxonomy
        .aliases()
        .iter()
        .filter(|aliases| LINES.contains(&aliases.element));

    let rules: BTreeSet<String> = aliases
        .flat_map(|aliases| {
            let alias = (!aliases.concepts.is_empty()).then(|| aliases.rule.to_string());
            let parts = aliases.parts.iter().flat_map(|parts| {
                parts
                    .parts
                    .iter()
                    .map(|concept| parts.rule_of(concept).to_string())
            });
            let totals = aliases.totals().map(|total| total.rule.to_string());
            let proven = aliases
                .parts
                .iter()
                .filter(|_| {
                    [
                        IncomeStatementConcept::Revenue.element(),
                        IncomeStatementConcept::PretaxIncome.element(),
                        IncomeStatementConcept::NetIncome.element(),
                    ]
                    .contains(&aliases.element)
                })
                .map(|parts| parts.proven_rule().to_string());
            alias
                .into_iter()
                .chain(parts)
                .chain(proven)
                .chain(totals)
                .collect::<Vec<_>>()
        })
        .chain(
            [
                Q4_FROM_FY,
                YEAR_TO_DATE_RULE,
                GROSS_PROFIT_RULE,
                CAPITAL_EXPENDITURES_FILED_SUM_RULE,
                CAPITAL_EXPENDITURES_NONE_REPORTED_RULE,
            ]
            .map(str::to_owned),
        )
        .chain(confirmed_rules(&taxonomy))
        .chain(REVERSED_SIGN_RULES.map(str::to_owned))
        // The rule of `BalanceLineRule::split` has no text. Its input has a dimension, and `line_facts` joins only
        // amounts without dimensions, so its values have no provenance. `BalanceLineRule::net_rule` has none either,
        // because `mirror_filed_amounts` holds no restricted cash.
        .chain(taxonomy.balance_line_rules().iter().flat_map(|rule| {
            let closing = rule
                .closing
                .as_ref()
                .map(|closing| closing.rule.to_string());
            std::iter::once(rule.rule.to_string()).chain(closing)
        }))
        .chain([
            operating_cash_flow_parts(&taxonomy).sum_rule.to_string(),
            operating_cash_flow_parts(&taxonomy).part_rule.to_string(),
        ])
        .chain(EARLIER_RULES.map(str::to_owned))
        .chain([SHARES_OUTSTANDING_RULE, COMMON_STOCK, CLASS].map(str::to_owned))
        .chain(
            [
                CashFlowGroup::NetChangeInCash.name(),
                IncomeStatementGroup::GrossProfit.name(),
                IncomeStatementGroup::NetIncomeAttribution.name(),
                BalanceSheetGroup::LiabilitiesAndEquity.name(),
            ]
            .map(|group| roll_up_rule(group).to_string()),
        )
        .collect();
    let expected_result: Vec<String> = rules.into_iter().collect();

    let result = explained_rules();

    assert_eq!(result, expected_result);
}

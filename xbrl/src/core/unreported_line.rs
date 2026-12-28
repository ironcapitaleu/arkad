//! # Unreported Line
//!
//! Provides [`find_unreported_lines`], which proves from the filing that its income statement has no line for the
//! operating income.
//!
//! Many filers subtract all costs from the revenue in one step, so their income statement goes straight to the pretax
//! income. The empty operating income is then right, and no gap in the data. The calculation linkbase of the filer
//! shows this case, because each subtotal between the revenue and the pretax income is a sum in it.

use std::collections::BTreeSet;

use bigdecimal::Signed;

use super::concept::ConceptName;
use super::elements::{CanonicalElementKind, IncomeStatementConcept};
use super::fact::AsIsFact;
use super::filed_sum::{FiledSums, SumsOfRole};
use super::filing::FilingId;
use super::finding::Finding;
use super::line_labels::LineLabels;
use super::proven_part::aliases_of;
use super::taxonomy::Taxonomy;
use super::taxonomy::reference::CalculationArc;
use super::taxonomy::registry::Registry;

/// The words of a label that name a result, in lowercase.
const RESULT_WORDS: [&str; 5] = ["income", "profit", "loss", "losses", "earnings"];

/// Returns a [`Finding::NotReported`] for the operating income if `filing` proves that it reports none.
///
/// `sums` is the calculation linkbase of the filer, and `labels` holds the labels of its lines. A sum is a result if a
/// revenue adds to it and another line lowers it, directly or through subtotals. The proof has four parts:
///
/// 1. `facts` holds no operating income, for any period and in any dimensions. A filer can report the value only in a
///    note.
/// 2. At least one result is the pretax income or a result after it. A sum comes after the pretax income if the pretax
///    income, the income tax, or the net income is below it. A line is also the pretax income if a sum holds only this
///    line and the income tax.
/// 3. No role has another result. Such a result can be the operating income under an element of the filer. The gross profit
///    and a revenue less some costs are no such result.
/// 4. No label of a sum names an operating result, such as `Income from operations`. Some filers use a
///    wrong element for the line.
///
/// A filing without a calculation linkbase proves nothing.
#[must_use]
pub fn find_unreported_lines(
    filing: &FilingId,
    facts: &[AsIsFact],
    sums: &[CalculationArc],
    labels: &LineLabels,
    registry: &Registry<'_>,
) -> Vec<Finding> {
    let element = IncomeStatementConcept::OperatingIncome.element();
    let families: BTreeSet<_> = sums.iter().map(|arc| arc.child.family()).collect();
    let is_proven = families
        .into_iter()
        .filter_map(|family| registry.resolver(family))
        .any(|plugin| {
            let operating_incomes = concepts_of(plugin, element);
            !operating_incomes.is_empty()
                && !facts
                    .iter()
                    .any(|fact| operating_incomes.contains(&fact.concept))
                && has_no_operating_result(plugin, sums, labels)
        });
    is_proven
        .then(|| Finding::NotReported {
            filing: filing.clone(),
            concept: element,
        })
        .into_iter()
        .collect()
}

/// Returns `true` if parts 2 to 4 of the proof hold.
fn has_no_operating_result(
    plugin: &dyn Taxonomy,
    arcs: &[CalculationArc],
    labels: &LineLabels,
) -> bool {
    let sums = FiledSums::new(arcs);
    let lines = IncomeLines::new(plugin, &sums);
    let mut reaches_pretax_income = false;
    for sums in sums.by_role.values() {
        for &sum in sums.keys() {
            if labels.of(sum).any(names_operating_result) {
                return false;
            }
            let below = lines_below(sum, sums);
            if !lines.is_result(&below) {
                continue;
            }
            if lines.is_pretax_or_after(sum, &below) {
                reaches_pretax_income = true;
            } else if !lines.before_operating_income.contains(sum) {
                return false;
            }
        }
    }
    reaches_pretax_income
}

/// The concepts of the lines around the operating income.
struct IncomeLines<'a> {
    revenues: BTreeSet<&'a ConceptName>,
    /// The revenues and the gross profit.
    before_operating_income: BTreeSet<&'a ConceptName>,
    /// The pretax income, the income tax, and the net income.
    after_operating_income: BTreeSet<&'a ConceptName>,
}

impl<'a> IncomeLines<'a> {
    /// Reads the concepts from `plugin`, and the pretax income under an element of the filer from `sums`.
    fn new(plugin: &'a dyn Taxonomy, sums: &FiledSums<'a>) -> Self {
        let concepts = |concept: IncomeStatementConcept| concepts_of(plugin, concept.element());
        let revenues = concepts(IncomeStatementConcept::Revenue);
        let mut before_operating_income = concepts(IncomeStatementConcept::GrossProfit);
        before_operating_income.extend(&revenues);
        let taxes = concepts(IncomeStatementConcept::IncomeTaxExpense);
        let mut after_operating_income = lines_with_only_the_tax(&taxes, sums);
        after_operating_income.extend(taxes);
        for concept in [
            IncomeStatementConcept::PretaxIncome,
            IncomeStatementConcept::NetIncome,
            IncomeStatementConcept::NetIncomeAttributableToParent,
        ] {
            after_operating_income.extend(concepts(concept));
        }
        Self {
            revenues,
            before_operating_income,
            after_operating_income,
        }
    }

    /// Returns `true` if a revenue adds to the lines `below` a sum, and another line lowers the sum.
    fn is_result(&self, below: &BTreeSet<(&ConceptName, bool)>) -> bool {
        below
            .iter()
            .any(|(line, adds)| *adds && self.revenues.contains(line))
            && below.iter().any(|(_, adds)| !adds)
    }

    /// Returns `true` if `sum` with the lines `below` it is the pretax income or comes after it.
    fn is_pretax_or_after(
        &self,
        sum: &ConceptName,
        below: &BTreeSet<(&ConceptName, bool)>,
    ) -> bool {
        self.after_operating_income.contains(sum)
            || below
                .iter()
                .any(|(line, _)| self.after_operating_income.contains(line))
    }
}

/// Returns each line that stands alone with one of `taxes` in a sum and adds to it.
fn lines_with_only_the_tax<'a>(
    taxes: &BTreeSet<&ConceptName>,
    sums: &FiledSums<'a>,
) -> BTreeSet<&'a ConceptName> {
    sums.by_role
        .values()
        .flat_map(SumsOfRole::values)
        .filter_map(|arcs| match arcs.as_slice() {
            [line, tax] | [tax, line]
                if taxes.contains(&tax.child)
                    && !taxes.contains(&line.child)
                    && line.weight.is_positive() =>
            {
                Some(&line.child)
            }
            _ => None,
        })
        .collect()
}

/// Returns each line below `sum` in one role, with `true` if the line adds to the sum.
fn lines_below<'a>(
    sum: &'a ConceptName,
    sums: &SumsOfRole<'a>,
) -> BTreeSet<(&'a ConceptName, bool)> {
    let mut below = BTreeSet::new();
    let mut open = vec![(sum, true)];
    while let Some((parent, adds)) = open.pop() {
        for arc in sums.get(parent).into_iter().flatten() {
            let line = (&arc.child, adds == arc.weight.is_positive());
            if below.insert(line) {
                open.push(line);
            }
        }
    }
    below
}

/// Returns the concepts of the alias list of `element` and its parts, also the parts that need a proof.
fn concepts_of(plugin: &dyn Taxonomy, element: CanonicalElementKind) -> BTreeSet<&ConceptName> {
    aliases_of(plugin, element)
        .into_iter()
        .flat_map(|aliases| {
            let parts = aliases
                .parts
                .iter()
                .flat_map(|parts| parts.parts.iter().chain(&parts.parts_only_proven));
            aliases.concepts.iter().chain(parts)
        })
        .collect()
}

/// Returns `true` if `label` names an operating result, such as `Operating (loss) income` or `Income from operations`.
///
/// Text in parentheses does not count. A label with `before` names a line further down, such as
/// `Income from operations before income taxes`.
fn names_operating_result(label: &str) -> bool {
    let words = words_outside_parentheses(label);
    let words: Vec<&str> = words.split_whitespace().collect();
    let is_non = |place: usize| place > 0 && words[place - 1] == "non";
    !words.contains(&"before")
        && words.windows(2).enumerate().any(|(place, pair)| {
            (pair[0] == "operating" && RESULT_WORDS.contains(&pair[1]) && !is_non(place))
                || (pair[0] == "from" && ["operation", "operations"].contains(&pair[1]))
        })
}

/// Returns the words of `label` in lowercase, separated by spaces, without the text in parentheses.
fn words_outside_parentheses(label: &str) -> String {
    let mut depth = 0_u32;
    label
        .chars()
        .map(|character| {
            match character {
                '(' => depth += 1,
                ')' => depth = depth.saturating_sub(1),
                _ if depth == 0 && character.is_alphabetic() => {
                    return character.to_ascii_lowercase();
                }
                _ => {}
            }
            ' '
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use bigdecimal::BigDecimal;
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::concept::NamespaceFamily;
    use crate::core::fact::Dimensions;
    use crate::core::taxonomy::registry::Plugin;
    use crate::tests::fixtures::sample_fact::{date, fact, source};
    use crate::us_gaap::UsGaap;

    const REVENUE: &str = "Revenues";
    const COSTS: &str = "CostsAndExpenses";
    const GROSS_PROFIT: &str = "GrossProfit";
    const PRETAX_INCOME: &str = "IncomeLossFromContinuingOperationsBeforeIncomeTaxesExtraordinaryItemsNoncontrollingInterest";
    const TAX: &str = "IncomeTaxExpenseBenefit";
    const NET_INCOME: &str = "ProfitLoss";
    const INCOME_WITH_OTHERS: &str =
        "IncomeLossIncludingPortionAttributableToNoncontrollingInterest";
    const EARNINGS_BEFORE_INTEREST: &str = "IncomeLossFromContinuingOperationsBeforeInterestExpenseInterestIncomeIncomeTaxesExtraordinaryItemsNoncontrollingInterestsNet";

    /// One line of a sum: the sum, the line, and the weight.
    type Arc = (&'static str, &'static str, i64);

    /// The shape of the income statement of Johnson & Johnson: no line between the gross profit and the pretax income.
    const ONE_STEP: [Arc; 6] = [
        (GROSS_PROFIT, REVENUE, 1),
        (GROSS_PROFIT, "CostOfRevenue", -1),
        (PRETAX_INCOME, GROSS_PROFIT, 1),
        (PRETAX_INCOME, "SellingGeneralAndAdministrativeExpense", -1),
        (NET_INCOME, PRETAX_INCOME, 1),
        (NET_INCOME, TAX, -1),
    ];

    /// The shape of the income statement of Eastman Chemical: earnings before interest and tax above the pretax income.
    const WITH_SUBTOTAL: [Arc; 4] = [
        (EARNINGS_BEFORE_INTEREST, REVENUE, 1),
        (EARNINGS_BEFORE_INTEREST, COSTS, -1),
        (PRETAX_INCOME, EARNINGS_BEFORE_INTEREST, 1),
        (PRETAX_INCOME, "InterestExpense", -1),
    ];

    /// The shape of the income statement of Phillips 66: another element for the income before the income tax.
    const OTHER_PRETAX_ELEMENT: [Arc; 4] = [
        (INCOME_WITH_OTHERS, REVENUE, 1),
        (INCOME_WITH_OTHERS, COSTS, -1),
        (NET_INCOME, INCOME_WITH_OTHERS, 1),
        (NET_INCOME, TAX, -1),
    ];

    fn concept(name: &str) -> ConceptName {
        let family = NamespaceFamily::new("us-gaap")
            .expect("Given a hardcoded prefix, the creation should always succeed");
        ConceptName::new(family, name)
            .expect("Given a hardcoded local name, the creation should always succeed")
    }

    /// Returns one fact of 1 USD with `dimensions` for `name`.
    fn fact_of(name: &str, dimensions: Dimensions) -> AsIsFact {
        let mut fact = fact(
            &source("0000200406-24-000013", date(2024, 2, 16)),
            name,
            "1",
        );
        fact.context.dimensions = dimensions;
        fact
    }

    /// Returns the number of findings with the sums of each role.
    fn findings(facts: &[AsIsFact], roles: &[&[Arc]], labels: &[(&str, &str)]) -> usize {
        let sums: Vec<CalculationArc> = roles
            .iter()
            .enumerate()
            .flat_map(|(role, sums)| sums.iter().map(move |sum| (role, sum)))
            .map(|(role, (parent, child, weight))| CalculationArc {
                role: role.to_string(),
                parent: concept(parent),
                child: concept(child),
                weight: BigDecimal::from(*weight),
            })
            .collect();
        let labels = labels
            .iter()
            .map(|(line, label)| (concept(line), (*label).to_owned()))
            .collect();
        let us_gaap = UsGaap::new();
        let registry = Registry::with_plugins(vec![Plugin::Taxonomy(&us_gaap)])
            .expect("Given one plug-in, the creation should always succeed");
        let filing = FilingId::new("sec", "0000200406-24-000013")
            .expect("Given a hardcoded accession number, the creation should always succeed");
        find_unreported_lines(&filing, facts, &sums, &labels, &registry).len()
    }

    #[test]
    fn should_prove_no_line_when_the_statement_goes_from_the_gross_profit_to_the_pretax_income() {
        let expected_result = 1;

        let result = findings(&[], &[&ONE_STEP], &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_prove_no_line_when_only_the_income_tax_stands_next_to_another_pretax_element() {
        let expected_result = 1;

        let result = findings(&[], &[&OTHER_PRETAX_ELEMENT], &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_prove_nothing_when_the_filing_has_no_sums() {
        let expected_result = 0;

        let result = findings(&[], &[], &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_prove_nothing_when_no_revenue_leads_to_the_pretax_income() {
        let expected_result = 0;

        let result = findings(&[], &[&[(PRETAX_INCOME, COSTS, -1)]], &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_prove_nothing_when_a_subtotal_stands_above_the_pretax_income() {
        let expected_result = 0;

        let result = findings(&[], &[&WITH_SUBTOTAL], &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_prove_nothing_when_only_another_role_has_the_subtotal() {
        let expected_result = 0;

        let result = findings(&[], &[&ONE_STEP, &WITH_SUBTOTAL], &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_prove_nothing_when_a_segment_reports_an_operating_income() {
        let segment = Dimensions::new([("BusinessSegments", "Pharmaceutical")])
            .expect("Given one hardcoded pair, the creation should always succeed");
        let facts = [fact_of("OperatingIncomeLoss", segment)];

        let expected_result = 0;

        let result = findings(&facts, &[&ONE_STEP], &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_prove_nothing_when_a_label_of_a_sum_names_the_income_from_operations() {
        let labels = [(PRETAX_INCOME, "Income (loss) from operations")];

        let expected_result = 0;

        let result = findings(&[], &[&ONE_STEP], &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_an_operating_result_when_parentheses_split_the_words() {
        let expected_result = true;

        let result = names_operating_result("Operating (loss) income");

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_no_operating_result_when_the_label_says_before_income_taxes() {
        let expected_result = false;

        let result = names_operating_result("Income from operations before income taxes");

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_no_operating_result_when_the_label_says_non_operating() {
        let expected_result = false;

        let result = names_operating_result("Non-operating income");

        assert_eq!(result, expected_result);
    }
}

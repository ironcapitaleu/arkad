//! # Zero Revenue
//!
//! Provides [`replace_zero_revenues`], which replaces a filed revenue of zero with the revenue of the income statement.
//!
//! Some filers report `Revenues` of zero next to the revenue of their income statement. The alias rule takes
//! `Revenues` first. The calculation linkbase of the filer shows which line the income statement uses.

use std::collections::BTreeSet;

use bigdecimal::{Signed, Zero};

use super::alias::{FilingCandidates, plugins};
use super::candidate::{Candidate, CandidateValue};
use super::concept::ConceptName;
use super::dedup::Copies;
use super::elements::IncomeStatementConcept;
use super::filed_sum::{FiledSums, PeriodKey, SumsOfRole, Values, is_not_zero, values_by_period};
use super::proven_part::{
    aliases_of, candidate, has_whole_value, incomes_of, is_only_addition,
    is_only_revenue_apart_from_gains,
};
use super::taxonomy::Taxonomy;
use super::taxonomy::reference::{CalculationArc, ConceptAliases};
use super::taxonomy::registry::Registry;

/// Replaces each revenue of zero with the revenue that the calculation of the filer uses.
///
/// `sums` is the calculation linkbase of the filer. Only durations without dimensions count. The new value is the first
/// concept of the alias list, or then the first part, that passes these tests:
///
/// 1. It has a value other than zero in the same filing, period, and unit.
/// 2. One role of the linkbase adds it to the gross profit, the operating income, or the pretax income with the weight 1,
///    directly or through subtotals.
/// 3. No other concept of the revenue is a sum on the way. The line is then only one line of that revenue. For example,
///    Core Laboratories adds `SalesRevenueGoodsNet` to `SalesRevenueNet`.
/// 4. That role adds no other revenue with a value, neither on the way nor in the sums above the gross profit. A gross
///    profit or an income next to the line counts as another revenue, because it already holds one.
/// 5. A part is also the only addition in each sum on the way. The last sum can add gains after a cost.
///
/// If a role adds the element of the zero to such a result without the line, the zero stays. The line can then belong to
/// a table of a note. Tupperware adds both elements to its gross profit, so its net sales take the place of the zero.
///
/// The sums do not have to add up, because an older period often has no value for each line. If the first line that passes
/// is below zero or has a conflict, the zero stays. The zero also stays if no line passes. For example, Logiq shows a
/// revenue of zero in its income statement, and the revenue of the business that it sold only in a note.
///
/// The candidate has the value of the line and the confidence [`Confidence::Synonym`](super::confidence::Confidence::Synonym).
/// Its rule is the alias rule or the part rule.
#[must_use]
pub fn replace_zero_revenues(
    resolved: FilingCandidates,
    copies: &Copies<'_>,
    sums: &[CalculationArc],
    registry: &Registry<'_>,
) -> FilingCandidates {
    let FilingCandidates {
        mut candidates,
        findings,
    } = resolved;
    let element = IncomeStatementConcept::Revenue.element();
    let mut zeros = candidates
        .iter_mut()
        .filter(|candidate| candidate.concept == element && is_filed_zero(candidate))
        .peekable();
    if !sums.is_empty() && zeros.peek().is_some() {
        let sums = FiledSums::new(sums);
        let periods = values_by_period(copies);
        let plugins = plugins(copies, registry);
        for zero in zeros {
            let key = PeriodKey::of_candidate(zero);
            let revenue = periods.get(&key).and_then(|values| {
                plugins.iter().find_map(|plugin| {
                    let whole = aliases_of(*plugin, element)?;
                    used_revenue(*plugin, whole, &key, &sums, values, zero)
                })
            });
            if let Some(revenue) = revenue {
                *zero = revenue;
            }
        }
    }
    FilingCandidates {
        candidates,
        findings,
    }
}

/// Returns `true` if `candidate` has the value zero and no dimensions.
fn is_filed_zero(candidate: &Candidate) -> bool {
    candidate.dimensions.is_empty()
        && matches!(&candidate.value, CandidateValue::Reported { value, .. } if value.is_zero())
}

/// Returns the candidate of the first line of `whole` that the calculation uses as the revenue in place of `zero`, if its
/// value is above zero.
fn used_revenue(
    plugin: &dyn Taxonomy,
    whole: &ConceptAliases,
    key: &PeriodKey,
    sums: &FiledSums<'_>,
    values: &Values<'_>,
    zero: &Candidate,
) -> Option<Candidate> {
    let parts = whole.parts.as_ref()?;
    let incomes = incomes_of(plugin);
    let gross_profit = aliases_of(plugin, IncomeStatementConcept::GrossProfit.element());
    let calculation = Calculation {
        targets: gross_profit
            .iter()
            .flat_map(|aliases| &aliases.concepts)
            .chain(&incomes)
            .cloned()
            .collect(),
        incomes,
        revenues: whole
            .concepts
            .iter()
            .chain(&parts.parts)
            .chain(&parts.parts_only_proven)
            .collect(),
        values,
    };
    let is_used = |line: &ConceptName, is_part: bool| {
        is_not_zero(line, values)
            && sums
                .by_role
                .values()
                .any(|role| calculation.is_revenue_of(line, is_part, role))
            && !sums.by_role.values().any(|role| {
                !calculation.adds_to_target(line, false, role, &mut BTreeSet::new())
                    && zero.inputs.iter().any(|input| {
                        calculation.adds_to_target(
                            &input.concept,
                            false,
                            role,
                            &mut BTreeSet::new(),
                        )
                    })
            })
    };
    let totals = whole
        .concepts
        .iter()
        .filter(|total| is_used(total, false))
        .map(|total| (total, whole.rule.clone()));
    let used_parts = parts
        .parts
        .iter()
        .filter(|part| is_used(part, true))
        .map(|part| (part, parts.rule_of(part)));
    let (line, rule) = totals.chain(used_parts).next()?;
    let reported = (*values.get(line)?).filter(|reported| reported.value.is_positive())?;
    Some(Candidate {
        rule,
        ..candidate(plugin, whole, key, line, reported)?
    })
}

/// The concepts and values that decide which line the calculation of one period uses as the revenue.
struct Calculation<'a> {
    /// The gross profit and the incomes, where a chain of sums ends.
    targets: BTreeSet<ConceptName>,
    incomes: Vec<ConceptName>,
    revenues: BTreeSet<&'a ConceptName>,
    values: &'a Values<'a>,
}

impl Calculation<'_> {
    /// Returns `true` if `role` adds `line` to one of the targets and adds no other revenue.
    fn is_revenue_of<'r>(
        &self,
        line: &'r ConceptName,
        is_part: bool,
        role: &SumsOfRole<'r>,
    ) -> bool {
        self.adds_to_target(line, is_part, role, &mut BTreeSet::new())
            && !self.adds_other_revenue(line, role, &mut BTreeSet::new())
    }

    /// Returns `true` if sums of `role` add `line` to one of the targets. If `is_part` is `true`, `line` must be the only
    /// addition of each sum. `seen` holds the lines of the chain, so a circle in the linkbase ends.
    fn adds_to_target<'r>(
        &self,
        line: &'r ConceptName,
        is_part: bool,
        role: &SumsOfRole<'r>,
        seen: &mut BTreeSet<&'r ConceptName>,
    ) -> bool {
        seen.insert(line)
            && role
                .iter()
                .filter(|(sum, arcs)| !self.revenues.contains(*sum) && has_whole_value(line, arcs))
                .any(|(sum, arcs)| {
                    if self.targets.contains(*sum) {
                        !is_part || is_only_revenue_apart_from_gains(line, arcs, self.values)
                    } else {
                        (!is_part || is_only_addition(line, arcs, self.values))
                            && self.adds_to_target(sum, is_part, role, seen)
                    }
                })
    }

    /// Returns `true` if a sum above `line`, up to the incomes, adds another revenue with a value, or a target. A target
    /// already holds a revenue. `seen` holds the lines of the chain, so a circle in the linkbase ends.
    fn adds_other_revenue<'r>(
        &self,
        line: &'r ConceptName,
        role: &SumsOfRole<'r>,
        seen: &mut BTreeSet<&'r ConceptName>,
    ) -> bool {
        seen.insert(line)
            && role
                .iter()
                .filter(|(sum, arcs)| !self.revenues.contains(*sum) && has_whole_value(line, arcs))
                .any(|(sum, arcs)| {
                    arcs.iter().any(|arc| {
                        arc.child != *line
                            && arc.weight.is_positive()
                            && (self.targets.contains(&arc.child)
                                || self.revenues.contains(&arc.child)
                                    && is_not_zero(&arc.child, self.values))
                    }) || (!self.incomes.contains(sum) && self.adds_other_revenue(sum, role, seen))
                })
    }
}

#[cfg(test)]
mod tests {
    use bigdecimal::BigDecimal;
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::alias::resolve_aliases;
    use crate::core::concept::NamespaceFamily;
    use crate::core::dedup::more_precise;
    use crate::core::fact::{AsIsFact, Dimensions};
    use crate::core::taxonomy::registry::Plugin;
    use crate::tests::fixtures::sample_fact::{date, fact, source};
    use crate::us_gaap::UsGaap;

    const CONTRACT: &str = "RevenueFromContractWithCustomerExcludingAssessedTax";
    const NET_SALES: &str = "SalesRevenueNet";
    const GOODS: &str = "SalesRevenueGoodsNet";
    const COST: &str = "CostOfRevenue";
    const GROSS_PROFIT: &str = "GrossProfit";
    const INCOME: &str = "OperatingIncomeLoss";
    const PRETAX_INCOME: &str = "IncomeLossFromContinuingOperationsBeforeIncomeTaxesExtraordinaryItemsNoncontrollingInterest";
    const SERVICES: &str = "SalesRevenueServicesNet";

    /// One line of a sum: the sum, the line, and the weight.
    type Arc = (&'static str, &'static str, i64);

    /// The calculation of Flowserve: the contract revenue leads to the gross profit.
    const FLOWSERVE: [Arc; 5] = [
        (GROSS_PROFIT, CONTRACT, 1),
        (GROSS_PROFIT, COST, -1),
        (INCOME, GROSS_PROFIT, 1),
        (INCOME, "SellingGeneralAndAdministrativeExpense", -1),
        (INCOME, "IncomeLossFromEquityMethodInvestments", 1),
    ];

    fn concept(name: &str) -> ConceptName {
        let family = NamespaceFamily::new("us-gaap")
            .expect("Given a hardcoded prefix, the creation should always succeed");
        ConceptName::new(family, name)
            .expect("Given a hardcoded local name, the creation should always succeed")
    }

    /// Returns the dimensions of the segment member `member` on the business segments axis.
    fn segment(member: &str) -> Dimensions {
        Dimensions::new([("BusinessSegments", member)])
            .expect("Given one hardcoded pair, the creation should always succeed")
    }

    /// Returns one fact without dimensions per pair of a concept and a value in million USD, all for one period.
    fn facts_of(rows: &[(&str, i64)]) -> Vec<AsIsFact> {
        let filing = source("0000030625-26-000003", date(2026, 2, 17));
        rows.iter()
            .map(|(name, value)| fact(&filing, name, &format!("{value}000000")))
            .collect()
    }

    /// Returns the value in million USD and the rule of each revenue, with all `sums` in one role. A blocked candidate
    /// has the value -1.
    fn revenue(facts: &[AsIsFact], sums: &[Arc]) -> Vec<(BigDecimal, String)> {
        revenue_with_roles(facts, &[("IncomeStatement", sums)])
    }

    /// Returns the same as [`revenue`], with the sums of each role.
    fn revenue_with_roles(
        facts: &[AsIsFact],
        roles: &[(&str, &[Arc])],
    ) -> Vec<(BigDecimal, String)> {
        let sums: Vec<CalculationArc> = roles
            .iter()
            .flat_map(|(role, sums)| sums.iter().map(move |sum| (role, sum)))
            .map(|(role, (parent, child, weight))| CalculationArc {
                role: (*role).to_string(),
                parent: concept(parent),
                child: concept(child),
                weight: BigDecimal::from(*weight),
            })
            .collect();
        let us_gaap = UsGaap::new();
        let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&us_gaap)])
            .expect("Given one plug-in, the creation should always succeed");
        let copies = more_precise(facts);
        let resolved = resolve_aliases(&copies, &registry);
        replace_zero_revenues(resolved, &copies, &sums, &registry)
            .candidates
            .into_iter()
            .filter(|candidate| {
                candidate.concept == IncomeStatementConcept::Revenue.element()
                    && candidate.dimensions == Dimensions::default()
            })
            .map(|candidate| match candidate.value {
                CandidateValue::Reported { value, .. } => {
                    (value / 1_000_000, candidate.rule.to_string())
                }
                CandidateValue::Blocked => (BigDecimal::from(-1), "blocked".to_string()),
            })
            .collect()
    }

    fn from_list(value: i64) -> Vec<(BigDecimal, String)> {
        vec![(
            BigDecimal::from(value),
            "us-gaap/alias/revenue@1".to_string(),
        )]
    }

    fn from_part(value: i64) -> Vec<(BigDecimal, String)> {
        vec![(
            BigDecimal::from(value),
            "us-gaap/part/revenue@2".to_string(),
        )]
    }

    #[test]
    fn should_take_the_net_sales_when_the_calculation_adds_them_to_the_income() {
        // Eaton, year 2015, 0001551182-16-000041.
        let facts = facts_of(&[("Revenues", 0), (NET_SALES, 20855)]);
        let sums = [(INCOME, NET_SALES, 1), (INCOME, COST, -1)];

        let expected_result = from_list(20855);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_net_sales_when_they_lead_to_the_income_through_a_subtotal() {
        let facts = facts_of(&[("Revenues", 0), (NET_SALES, 829)]);
        let sums = [("Subtotal", NET_SALES, 1), (INCOME, "Subtotal", 1)];

        let expected_result = from_list(829);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_contract_revenue_when_the_calculation_adds_it_to_the_gross_profit() {
        // Flowserve, year 2025, 0000030625-26-000003.
        let facts = facts_of(&[
            ("Revenues", 0),
            (CONTRACT, 4729),
            (COST, 3100),
            (GROSS_PROFIT, 1629),
            ("IncomeLossFromEquityMethodInvestments", 20),
        ]);
        let sums = FLOWSERVE;

        let expected_result = from_part(4729);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_zero_when_no_sum_holds_the_other_revenue() {
        // Logiq, year 2022, 0001575872-24-000488. The other revenue belongs to a business that it sold.
        let facts = facts_of(&[("Revenues", 0), (CONTRACT, 26)]);
        let sums = [(GROSS_PROFIT, "Revenues", 1), (GROSS_PROFIT, COST, -1)];

        let expected_result = from_list(0);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_zero_when_the_other_revenue_is_one_line_of_a_larger_revenue() {
        // The sums of Core Laboratories, 0001000229-17-000025, without a value for the net sales.
        let facts = facts_of(&[("Revenues", 0), (GOODS, 304)]);
        let sums = [
            (NET_SALES, GOODS, 1),
            (NET_SALES, SERVICES, 1),
            (INCOME, NET_SALES, 1),
        ];

        let expected_result = from_list(0);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_zero_when_a_sum_adds_another_line_to_the_part() {
        let facts = facts_of(&[("Revenues", 0), (GOODS, 304), ("OtherIncome", 20)]);
        let sums = [
            (INCOME, GOODS, 1),
            (INCOME, "OtherIncome", 1),
            (INCOME, COST, -1),
        ];

        let expected_result = from_list(0);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_zero_when_the_income_adds_two_revenues() {
        let facts = facts_of(&[("Revenues", 0), (NET_SALES, 500), (CONTRACT, 300)]);
        let sums = [
            (INCOME, NET_SALES, 1),
            (INCOME, CONTRACT, 1),
            (INCOME, COST, -1),
        ];

        let expected_result = from_list(0);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_zero_when_the_income_adds_another_revenue_next_to_the_gross_profit() {
        let facts = facts_of(&[("Revenues", 0), (GOODS, 300), (SERVICES, 100)]);
        let sums = [
            (GROSS_PROFIT, GOODS, 1),
            (GROSS_PROFIT, COST, -1),
            (INCOME, GROSS_PROFIT, 1),
            (INCOME, SERVICES, 1),
        ];

        let expected_result = from_list(0);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_zero_when_the_other_revenue_stands_next_to_the_operating_income() {
        let facts = facts_of(&[("Revenues", 0), (NET_SALES, 5)]);
        let sums = [(PRETAX_INCOME, INCOME, 1), (PRETAX_INCOME, NET_SALES, 1)];

        let expected_result = from_list(0);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_net_sales_when_the_gross_profit_adds_them_and_the_zero() {
        // Tupperware, year 2014, 0001008654-17-000010.
        let facts = facts_of(&[("Revenues", 0), (NET_SALES, 2606)]);
        let sums = [
            (GROSS_PROFIT, NET_SALES, 1),
            (GROSS_PROFIT, "Revenues", 1),
            (GROSS_PROFIT, COST, -1),
        ];

        let expected_result = from_list(2606);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_zero_when_only_the_role_of_a_note_adds_the_other_revenue() {
        let facts = facts_of(&[("Revenues", 0), (CONTRACT, 26)]);
        let roles = [
            (
                "IncomeStatement",
                &[(GROSS_PROFIT, "Revenues", 1), (GROSS_PROFIT, COST, -1)][..],
            ),
            (
                "SoldBusiness",
                &[(GROSS_PROFIT, CONTRACT, 1), (GROSS_PROFIT, COST, -1)][..],
            ),
        ];

        let expected_result = from_list(0);

        let result = revenue_with_roles(&facts, &roles);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_zero_when_the_filing_has_no_calculation() {
        let facts = facts_of(&[("Revenues", 0), (NET_SALES, 20855)]);
        let sums = [];

        let expected_result = from_list(0);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_zero_when_the_revenue_that_the_calculation_uses_is_below_zero() {
        let facts = facts_of(&[("Revenues", 0), (NET_SALES, -5)]);
        let sums = [(INCOME, NET_SALES, 1), (INCOME, COST, -1)];

        let expected_result = from_list(0);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_zero_when_the_revenue_that_the_calculation_uses_has_a_conflict() {
        let mut facts = facts_of(&[
            ("Revenues", 0),
            (NET_SALES, 57080),
            (NET_SALES, 57500),
            (CONTRACT, 5),
        ]);
        facts[2].copy_rank = 1;
        let sums = [
            (INCOME, NET_SALES, 1),
            (INCOME, COST, -1),
            (GROSS_PROFIT, CONTRACT, 1),
        ];

        let expected_result = from_list(0);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_zero_when_a_circle_in_the_calculation_reaches_no_target() {
        let facts = facts_of(&[("Revenues", 0), (NET_SALES, 20855)]);
        let sums = [
            ("First", NET_SALES, 1),
            ("Second", "First", 1),
            ("First", "Second", 1),
        ];

        let expected_result = from_list(0);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_total_when_it_is_above_zero() {
        let facts = facts_of(&[("Revenues", 105), (NET_SALES, 20855)]);
        let sums = [(INCOME, NET_SALES, 1), (INCOME, COST, -1)];

        let expected_result = from_list(105);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_replace_no_zero_when_only_a_segment_has_it() {
        let mut facts = facts_of(&[("Revenues", 0), (CONTRACT, 4729)]);
        facts[0].context.dimensions = segment("Vehicle");
        let sums = FLOWSERVE;

        let expected_result = from_part(4729);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }
}

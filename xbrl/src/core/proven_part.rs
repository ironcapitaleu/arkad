//! # Proven Part
//!
//! Provides [`add_proven_parts`], which finds a part that is the whole of its standard concept in the
//! calculation linkbase of the filer.
//!
//! The part rule of [`resolve_aliases`](super::alias::resolve_aliases) stops at each other part, also if the
//! filing reports that other part only as a detail inside the first one. The calculation of the filer tells the
//! two cases apart.

use std::collections::BTreeSet;

use bigdecimal::{One, Signed};

use super::alias::{FilingCandidates, plugins};
use super::candidate::{Candidate, CandidateValue, SeriesKey};
use super::concept::ConceptName;
use super::confidence::Confidence;
use super::dedup::Copies;
use super::elements::{CanonicalElementKind, IncomeStatementConcept};
use super::fact::Dimensions;
use super::filed_sum::{
    FiledSums, PeriodKey, Reported, SumsOfRole, Values, adds_up, is_not_zero, values_by_period,
};

use super::taxonomy::Taxonomy;
use super::taxonomy::reference::{CalculationArc, ConceptAliases};
use super::taxonomy::registry::Registry;

/// Each standard concept whose part a calculation can prove, with the income that the part must lead to.
const PROVEN_BY_INCOME: [(CanonicalElementKind, CanonicalElementKind); 1] = [(
    IncomeStatementConcept::Revenue.element(),
    IncomeStatementConcept::OperatingIncome.element(),
)];

/// Adds one candidate for each period in which `sums`, the calculation linkbase of the filer, proves that a
/// part is the whole revenue.
///
/// Only durations without dimensions count. A period with a candidate of the revenue, blocked or not, stays as
/// it is. The parts of the revenue are tried in their order. A part is proven if one role of the linkbase holds a
/// chain of sums from the part to the operating income, and each sum of the chain passes three tests:
///
/// 1. The weight of the part, or of the sum below, is 1.
/// 2. No other line with a weight above zero has a value other than zero or a conflict. The rule does
///    not see a second revenue that a cost line nets, or that a cost line holds as a negative value.
/// 3. The lines give the filed value of the sum, within the rounding of the values. A line without a value counts
///    as zero.
///
/// The candidate has the value of the part and the confidence [`Confidence::Synonym`]. Its rule is the part rule with
/// the kind [`RuleId::PROVEN_PART_KIND`](super::rule::RuleId::PROVEN_PART_KIND).
#[must_use]
pub fn add_proven_parts(
    resolved: FilingCandidates,
    copies: &Copies<'_>,
    sums: &[CalculationArc],
    registry: &Registry<'_>,
) -> FilingCandidates {
    let FilingCandidates {
        mut candidates,
        findings,
    } = resolved;
    if !sums.is_empty() {
        let mut taken: BTreeSet<SeriesKey> = candidates.iter().map(Candidate::series_key).collect();
        let sums = FiledSums::new(sums);
        let periods = values_by_period(copies);
        for plugin in plugins(copies, registry) {
            for (whole, income) in PROVEN_BY_INCOME {
                let (Some(whole), Some(income)) =
                    (aliases_of(plugin, whole), aliases_of(plugin, income))
                else {
                    continue;
                };
                let proven = periods.iter().filter_map(|(key, values)| {
                    proven_part(plugin, whole, &income.concepts, &sums, key, values)
                });
                candidates.extend(proven.filter(|candidate| taken.insert(candidate.series_key())));
            }
        }
    }
    FilingCandidates {
        candidates,
        findings,
    }
}

fn aliases_of(plugin: &dyn Taxonomy, element: CanonicalElementKind) -> Option<&ConceptAliases> {
    plugin
        .aliases()
        .iter()
        .find(|aliases| aliases.element == element)
}

/// Returns the candidate of the first part of `whole` that leads to one of `incomes` in one role.
fn proven_part(
    plugin: &dyn Taxonomy,
    whole: &ConceptAliases,
    incomes: &[ConceptName],
    sums: &FiledSums<'_>,
    key: &PeriodKey,
    values: &Values<'_>,
) -> Option<Candidate> {
    let parts = whole.parts.as_ref()?;
    let (part, reported) = parts
        .parts
        .iter()
        .filter_map(|part| Some((part, (*values.get(part)?)?)))
        .find(|(part, _)| {
            sums.by_role
                .values()
                .any(|role| leads_to(part, incomes, role, values, &mut BTreeSet::new()))
        })?;
    let Reported { fact, value } = reported;
    Some(Candidate {
        source: fact.source.clone(),
        entity: key.entity.clone(),
        concept: whole.element,
        period: key.period,
        unit: key.unit.clone(),
        dimensions: Dimensions::default(),
        value: CandidateValue::Reported {
            value: value.clone(),
            decimals: fact.decimals,
            confidence: Confidence::Synonym,
        },
        rule: parts.proven_rule(),
        release: plugin.release().clone(),
        inputs: vec![fact.key()],
        scope: whole.scope_of(part),
    })
}

/// Returns `true` if a chain of sums of `role` leads from `line` to one of `incomes`, and `line` is the only
/// line that adds to each of them. `seen` holds the lines of the chain, so a circle in the linkbase ends.
fn leads_to<'a>(
    line: &'a ConceptName,
    incomes: &[ConceptName],
    role: &SumsOfRole<'a>,
    values: &Values<'_>,
    seen: &mut BTreeSet<&'a ConceptName>,
) -> bool {
    if !seen.insert(line) {
        return false;
    }
    role.iter()
        .filter(|(sum, arcs)| is_only_addition(line, arcs, values) && adds_up(sum, arcs, values))
        .any(|(sum, _)| incomes.contains(sum) || leads_to(sum, incomes, role, values, seen))
}

/// Returns `true` if `line` counts with the weight 1 in `arcs`, and no other line with a weight above zero has a
/// value other than zero or a conflict.
fn is_only_addition(line: &ConceptName, arcs: &[&CalculationArc], values: &Values<'_>) -> bool {
    arcs.iter()
        .any(|arc| arc.child == *line && arc.weight.is_one())
        && !arcs.iter().any(|arc| {
            arc.child != *line && arc.weight.is_positive() && is_not_zero(&arc.child, values)
        })
}

#[cfg(test)]
mod tests {
    use bigdecimal::BigDecimal;
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::alias::resolve_aliases;
    use crate::core::concept::NamespaceFamily;
    use crate::core::dedup::more_precise;
    use crate::core::fact::AsIsFact;
    use crate::tests::fixtures::sample_fact::{date, fact, source};
    use crate::us_gaap::UsGaap;

    const CONTRACT: &str = "RevenueFromContractWithCustomerExcludingAssessedTax";
    const OTHER_REVENUE: &str = "RevenueNotFromContractWithCustomer";
    const COSTS: &str = "CostsAndExpenses";
    const INCOME: &str = "OperatingIncomeLoss";
    const NET_REVENUE: &str = "ice:RevenuesLessTransactionBasedExpenses";
    const TRANSACTION_COSTS: &str = "ice:TransactionBasedExpenses";

    /// The parent, the child, and the weight of one arc. A concept with a prefix is an element of the filer.
    type Arc<'a> = (&'a str, &'a str, i64);

    /// The calculation of Fiserv: the contract revenue less the costs is the operating income.
    const FISERV: [Arc<'_>; 2] = [(INCOME, CONTRACT, 1), (INCOME, COSTS, -1)];

    /// The calculation of Intercontinental Exchange, with a net revenue between the two.
    const EXCHANGE: [Arc<'_>; 4] = [
        (NET_REVENUE, CONTRACT, 1),
        (NET_REVENUE, TRANSACTION_COSTS, -1),
        (INCOME, NET_REVENUE, 1),
        (INCOME, "OperatingExpenses", -1),
    ];

    fn concept(name: &str) -> ConceptName {
        let (prefix, name) = name.split_once(':').unwrap_or(("us-gaap", name));
        let family = NamespaceFamily::new(prefix)
            .expect("Given a hardcoded prefix, the creation should always succeed");
        ConceptName::new(family, name)
            .expect("Given a hardcoded local name, the creation should always succeed")
    }

    fn arcs(rows: &[Arc<'_>]) -> Vec<CalculationArc> {
        rows.iter()
            .map(|(parent, child, weight)| CalculationArc {
                role: "IncomeStatement".to_string(),
                parent: concept(parent),
                child: concept(child),
                weight: BigDecimal::from(*weight),
            })
            .collect()
    }

    /// Returns the value in million USD and the rule of each candidate of the revenue, with all `sums` in one role.
    fn revenue(facts: &[(&str, i64)], sums: &[Arc<'_>]) -> Vec<(BigDecimal, String)> {
        revenue_from(facts, &arcs(sums))
    }

    /// Returns the value in million USD and the rule of each candidate of the revenue. The facts are pairs of a
    /// concept and a value in million USD, all for one period. A blocked candidate has the value -1.
    fn revenue_from(facts: &[(&str, i64)], sums: &[CalculationArc]) -> Vec<(BigDecimal, String)> {
        let filing = source("0000798354-26-000018", date(2026, 5, 5));
        let facts: Vec<AsIsFact> = facts
            .iter()
            .map(|(name, value)| {
                let mut row = fact(&filing, "Revenues", &format!("{value}000000"));
                row.concept = concept(name);
                row
            })
            .collect();
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in, the creation should always succeed");
        let copies = more_precise(&facts);
        let resolved = resolve_aliases(&copies, &registry);
        add_proven_parts(resolved, &copies, sums, &registry)
            .candidates
            .into_iter()
            .filter(|candidate| candidate.concept == IncomeStatementConcept::Revenue.element())
            .map(|candidate| match candidate.value {
                CandidateValue::Reported { value, .. } => {
                    (value / 1_000_000, candidate.rule.to_string())
                }
                CandidateValue::Blocked => (BigDecimal::from(-1), "blocked".to_string()),
            })
            .collect()
    }

    fn proven(value: i64) -> Vec<(BigDecimal, String)> {
        vec![(
            BigDecimal::from(value),
            "us-gaap/proven-part/revenue@2".to_string(),
        )]
    }

    #[test]
    fn should_take_the_contract_revenue_when_only_costs_stand_between_it_and_the_operating_income()
    {
        // Fiserv, third quarter of 2026: the note names 310 million USD of other revenue inside the total.
        let facts = [
            (CONTRACT, 5196),
            (OTHER_REVENUE, 310),
            (COSTS, 10690),
            (INCOME, -5494),
        ];

        let expected_result = proven(5196);

        let result = revenue(&facts, &FISERV);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_contract_revenue_when_a_net_revenue_of_the_filer_stands_between() {
        // Intercontinental Exchange, third quarter of 2026. The filing gives the other revenue as 38 and 28
        // million USD for two segments. The test gives their sum without dimensions.
        let facts = [
            (CONTRACT, 3630),
            (OTHER_REVENUE, 66),
            (TRANSACTION_COSTS, 865),
            (NET_REVENUE, 2765),
            ("OperatingExpenses", 1355),
            (INCOME, 1410),
        ];

        let expected_result = proven(3630);

        let result = revenue(&facts, &EXCHANGE);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_another_revenue_adds_to_the_same_sum() {
        let facts = [
            (CONTRACT, 900),
            (OTHER_REVENUE, 100),
            (COSTS, 700),
            (INCOME, 300),
        ];
        let sums = [
            (INCOME, CONTRACT, 1),
            (INCOME, OTHER_REVENUE, 1),
            (INCOME, COSTS, -1),
        ];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_part_adds_to_a_total_of_the_filer() {
        let facts = [
            (CONTRACT, 900),
            (OTHER_REVENUE, 100),
            ("abc:TotalNetRevenue", 1000),
            (COSTS, 700),
            (INCOME, 300),
        ];
        let sums = [
            ("abc:TotalNetRevenue", CONTRACT, 1),
            ("abc:TotalNetRevenue", OTHER_REVENUE, 1),
            (INCOME, "abc:TotalNetRevenue", 1),
            (INCOME, COSTS, -1),
        ];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_lines_do_not_give_the_operating_income() {
        let facts = [
            (CONTRACT, 900),
            (OTHER_REVENUE, 100),
            (COSTS, 700),
            (INCOME, 300),
        ];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = revenue(&facts, &FISERV);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_chain_ends_below_the_operating_income() {
        let facts = [
            (CONTRACT, 900),
            (OTHER_REVENUE, 100),
            ("CostOfRevenue", 700),
            ("GrossProfit", 200),
        ];
        let sums = [
            ("GrossProfit", CONTRACT, 1),
            ("GrossProfit", "CostOfRevenue", -1),
        ];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_linkbase_holds_a_circle() {
        let facts = [(CONTRACT, 900), (OTHER_REVENUE, 100), ("abc:First", 900)];
        let sums = [("abc:First", CONTRACT, 1), (CONTRACT, "abc:First", 1)];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_chain_needs_two_roles() {
        let facts = [
            (CONTRACT, 3630),
            (OTHER_REVENUE, 66),
            (TRANSACTION_COSTS, 865),
            (NET_REVENUE, 2765),
            ("OperatingExpenses", 1355),
            (INCOME, 1410),
        ];
        let mut sums = arcs(&EXCHANGE);
        for arc in sums.iter_mut().take(2) {
            arc.role = "Note".to_string();
        }

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = revenue_from(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_total_when_the_calculation_also_proves_the_part() {
        let facts = [
            ("Revenues", 1000),
            (CONTRACT, 900),
            (COSTS, 700),
            (INCOME, 200),
        ];

        let expected_result = vec![(
            BigDecimal::from(1000),
            "us-gaap/alias/revenue@1".to_string(),
        )];

        let result = revenue(&facts, &FISERV);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_filing_has_no_linkbase() {
        let facts = [
            (CONTRACT, 5196),
            (OTHER_REVENUE, 310),
            (COSTS, 10690),
            (INCOME, -5494),
        ];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = revenue(&facts, &[]);

        assert_eq!(result, expected_result);
    }
}

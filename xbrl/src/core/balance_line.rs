//! # Balance Line
//!
//! Provides [`add_balance_lines`], which takes a line of the balance sheet as a standard concept, although the filer
//! reports it with a wider element.
//!
//! The rules come from [`BalanceLineRules::balance_line_rules`], so this module names no concept of a taxonomy.

use std::collections::BTreeSet;

use bigdecimal::{One, Zero};

use super::alias::FilingCandidates;
use super::candidate::{Candidate, CandidateValue, SeriesKey};
use super::concept::ConceptName;
use super::confidence::Confidence;
use super::dedup::Copies;
use super::fact::{Dimensions, FactValue};
use super::filed_sum::{
    FiledSums, PeriodKey, Reported, SumsOfRole, Values, adds_up, instant_values, is_not_zero,
};
use super::filing::EntityId;
use super::period::Period;
use super::taxonomy::balance_line::{BalanceLineRule, BalanceLineRules};
use super::taxonomy::reference::CalculationArc;
use super::taxonomy::registry::Registry;

/// Adds one candidate for each instant in which `sums`, the calculation linkbase of the filer, has a wider element as
/// a line of the balance sheet.
///
/// Only instants without dimensions count. An instant with a candidate of the standard concept, blocked or not, stays
/// as it is. The first line of [`BalanceLineRule::lines`] counts that passes these tests:
///
/// 1. One sum gives one of [`BalanceLineRule::totals`]. It adds the line with the weight 1, and its lines give the
///    filed value of the total, within the rounding of the values.
/// 2. No other line of this sum is one of [`BalanceLineRule::lines`] or [`BalanceLineRule::shares`] and has a value
///    other than zero or a conflict.
/// 3. The filing reports no extra amount other than zero at any instant and in any dimensions. So the
///    filer gives no sign that the line holds more than the standard concept.
///
/// The candidate has the confidence [`Confidence::Synonym`], the rule [`BalanceLineRule::rule`], and the scope
/// [`BalanceLineRule::scope`]. So [`newest_filing`](super::dedup::newest_filing) prefers a value without a scope of an
/// older filing.
#[must_use]
pub fn add_balance_lines(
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
        let instants = instant_values(copies);
        for plugin in registry.attached_balance_line_rules() {
            for rule in plugin.balance_line_rules() {
                let holders = holders_of_extra(copies, rule);
                let found = instants
                    .iter()
                    .filter(|(key, _)| !holders.contains(&key.entity))
                    .filter_map(|(key, values)| balance_line(plugin, rule, &sums, key, values));
                candidates.extend(found.filter(|candidate| taken.insert(candidate.series_key())));
            }
        }
    }
    FilingCandidates {
        candidates,
        findings,
    }
}

/// Returns each entity that reports an extra amount of `rule` other than zero, or one with a conflict, at any instant.
fn holders_of_extra<'a>(copies: &Copies<'a>, rule: &BalanceLineRule) -> BTreeSet<&'a EntityId> {
    let reports_extra = |concept: &ConceptName| {
        let name = concept.local_name();
        name.to_lowercase().contains(rule.extra_word)
            && !rule
                .ignored_starts
                .iter()
                .any(|start| name.starts_with(start))
    };
    let single = copies
        .facts
        .iter()
        .copied()
        .filter(|fact| matches!(&fact.value, FactValue::Numeric(value) if !value.is_zero()));
    let conflicts = copies.conflicts.iter().map(|ranks| ranks[0]);
    single
        .chain(conflicts)
        .filter(|fact| matches!(fact.context.period, Period::Instant { .. }))
        .filter(|fact| reports_extra(&fact.concept))
        .map(|fact| &fact.context.entity)
        .collect()
}

/// Returns the candidate of the first line of `rule` that a sum of the balance sheet holds.
fn balance_line(
    plugin: &dyn BalanceLineRules,
    rule: &BalanceLineRule,
    sums: &FiledSums<'_>,
    key: &PeriodKey,
    values: &Values<'_>,
) -> Option<Candidate> {
    let Reported { fact, value } = rule
        .lines
        .iter()
        .filter_map(|line| Some((line, (*values.get(line)?)?)))
        .find(|(line, _)| {
            sums.by_role
                .values()
                .any(|role| is_line_of_a_total(line, rule, role, values))
        })
        .map(|(_, reported)| reported)?;
    Some(Candidate {
        source: fact.source.clone(),
        entity: key.entity.clone(),
        concept: rule.element,
        period: key.period,
        unit: key.unit.clone(),
        dimensions: Dimensions::default(),
        value: CandidateValue::Reported {
            value: value.clone(),
            decimals: fact.decimals,
            confidence: Confidence::Synonym,
        },
        rule: rule.rule.clone(),
        release: plugin.release().clone(),
        inputs: vec![fact.key()],
        scope: Some(rule.scope),
    })
}

/// Returns `true` if a sum of `sums`, one role of the linkbase, passes tests 1 and 2 of [`add_balance_lines`] for `line`.
fn is_line_of_a_total(
    line: &ConceptName,
    rule: &BalanceLineRule,
    sums: &SumsOfRole<'_>,
    values: &Values<'_>,
) -> bool {
    sums.iter()
        .filter(|(total, _)| rule.totals.contains(total))
        .any(|(total, arcs)| {
            arcs.iter()
                .any(|arc| arc.child == *line && arc.weight.is_one())
                && !arcs.iter().any(|arc| {
                    arc.child != *line
                        && (rule.lines.contains(&arc.child) || rule.shares.contains(&arc.child))
                        && is_not_zero(&arc.child, values)
                })
                && adds_up(total, arcs, values)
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
    use crate::core::elements::BalanceSheetConcept;
    use crate::core::fact::AsIsFact;
    use crate::tests::fixtures::sample_fact::{date, fact, source};
    use crate::us_gaap::UsGaap;

    const WIDER_CASH: &str = "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents";
    const RECEIVABLES: &str = "AccountsReceivableNetCurrent";
    const TOTAL: &str = "AssetsCurrent";

    /// The current assets of a filer whose cash line has the wider element.
    const SUMS: [(&str, &str); 2] = [(TOTAL, WIDER_CASH), (TOTAL, RECEIVABLES)];

    fn concept(name: &str) -> ConceptName {
        let family = NamespaceFamily::new("us-gaap")
            .expect("Given a hardcoded prefix, the creation should always succeed");
        ConceptName::new(family, name)
            .expect("Given a hardcoded local name, the creation should always succeed")
    }

    fn arcs(rows: &[(&str, &str)]) -> Vec<CalculationArc> {
        rows.iter()
            .map(|(parent, child)| CalculationArc {
                role: "BalanceSheet".to_string(),
                parent: concept(parent),
                child: concept(child),
                weight: BigDecimal::one(),
            })
            .collect()
    }

    /// Returns the value in million USD and the rule of each candidate of the cash. The facts are pairs of a concept
    /// and a value in million USD, all at one instant.
    fn cash(facts: &[(&str, i64)], sums: &[(&str, &str)]) -> Vec<(BigDecimal, String)> {
        let filing = source("0001306830-26-000031", date(2026, 2, 20));
        let facts: Vec<AsIsFact> = facts
            .iter()
            .map(|(name, value)| {
                let mut row = fact(&filing, "Assets", &format!("{value}000000"));
                row.concept = concept(name);
                row.context.period = Period::Instant {
                    end: date(2025, 12, 31),
                };
                row
            })
            .collect();
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in, the creation should always succeed")
            .with_balance_line_rules(&us_gaap)
            .expect("Given the rules of the one plug-in, the registry should always take them");
        let copies = more_precise(&facts);
        let resolved = resolve_aliases(&copies, &registry);
        add_balance_lines(resolved, &copies, &arcs(sums), &registry)
            .candidates
            .into_iter()
            .filter(|candidate| {
                candidate.concept == BalanceSheetConcept::CashAndEquivalents.element()
            })
            .filter_map(|candidate| match candidate.value {
                CandidateValue::Reported { value, .. } => {
                    Some((value / 1_000_000, candidate.rule.to_string()))
                }
                CandidateValue::Blocked => None,
            })
            .collect()
    }

    #[test]
    fn should_take_the_wider_element_when_it_is_a_line_of_the_current_assets() {
        // Celanese, 2025, 0001306830-26-000031. The receivables of the test stand for the other current assets.
        let facts = [(WIDER_CASH, 1263), (RECEIVABLES, 1000), (TOTAL, 2263)];

        let expected_result = vec![(
            BigDecimal::from(1263),
            "us-gaap/balance-line/cash-and-equivalents@1".to_string(),
        )];

        let result = cash(&facts, &SUMS);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_filing_reports_restricted_cash() {
        let facts = [
            (WIDER_CASH, 1263),
            (RECEIVABLES, 1000),
            (TOTAL, 2263),
            ("RestrictedCashCurrent", 63),
        ];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = cash(&facts, &SUMS);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_no_total_of_the_balance_sheet_has_the_line() {
        // The wider element is then only the end of the cash flow statement.
        let facts = [(WIDER_CASH, 1263), (RECEIVABLES, 1000), (TOTAL, 2263)];
        let sums = [(TOTAL, RECEIVABLES)];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = cash(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_lines_do_not_give_the_total() {
        let facts = [(WIDER_CASH, 1263), (RECEIVABLES, 1000), (TOTAL, 3000)];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = cash(&facts, &SUMS);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_total_has_another_line_of_cash() {
        let facts = [
            (WIDER_CASH, 1263),
            ("InterestBearingDepositsInBanks", 1000),
            ("Assets", 2263),
        ];
        let sums = [
            ("Assets", WIDER_CASH),
            ("Assets", "InterestBearingDepositsInBanks"),
        ];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = cash(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_cash_when_the_filing_reports_it() {
        let facts = [
            ("CashAndCashEquivalentsAtCarryingValue", 1200),
            (WIDER_CASH, 1263),
            (RECEIVABLES, 1000),
            (TOTAL, 2263),
        ];

        let expected_result = vec![(
            BigDecimal::from(1200),
            "us-gaap/alias/cash-and-equivalents@1".to_string(),
        )];

        let result = cash(&facts, &SUMS);

        assert_eq!(result, expected_result);
    }
}

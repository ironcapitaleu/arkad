//! # Balance Line
//!
//! Provides [`add_balance_lines`], which takes a line of the balance sheet as a standard concept, although the filer
//! reports it with another element.
//!
//! The rules come from [`BalanceLineRules::balance_line_rules`], so this module names no concept of a taxonomy.

use std::collections::BTreeSet;

use bigdecimal::{BigDecimal, One, Zero};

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

/// Adds one candidate for each instant in which `sums`, the calculation linkbase of the filer, shows that another element
/// is the line of the balance sheet for the standard concept.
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
/// If no such line exists, a line with another element can count. Tests 1 and 3 stay, and these three tests replace test 2:
///
/// - The sum has no other cash line with a value other than zero or a conflict. A cash line has [`BalanceLineRule::word`] in
///   its name, or is one of [`BalanceLineRule::shares`].
/// - The line itself has this word in its name.
/// - Its value equals the one of a wider element. Most filers end the cash flow statement with this element. For example,
///   Target reports both with 5,411 million USD, and the element of its cash line can also hold short-term investments.
///
/// The candidate has the confidence [`Confidence::Synonym`], the rule [`BalanceLineRule::rule`], and the scope
/// [`BalanceLineRule::scope`]. So [`newest_filing`](super::dedup::newest_filing) prefers a filed total without a scope
/// of an older filing. A narrow part or a line total of an older filing gives way to the candidate.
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

/// Returns the candidate of the first line of `rule` that a sum of the balance sheet holds, or of the only cash line,
/// if it equals a wider element.
fn balance_line(
    plugin: &dyn BalanceLineRules,
    rule: &BalanceLineRule,
    sums: &FiledSums<'_>,
    key: &PeriodKey,
    values: &Values<'_>,
) -> Option<Candidate> {
    let wider = || {
        rule.lines
            .iter()
            .filter_map(|line| Some((line, (*values.get(line)?)?)))
    };
    let Reported { fact, value, .. } = wider()
        .find(|(line, _)| {
            sums.by_role
                .values()
                .any(|role| is_line_of_a_total(line, rule, role, values))
        })
        .map(|(_, reported)| reported)
        .or_else(|| {
            wider().find_map(|(_, closing)| {
                sums.by_role
                    .values()
                    .find_map(|role| only_line_of_a_total(rule, role, closing.value, values))
            })
        })?;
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

/// Returns the only cash line of a total of `rule` if its value is `closing` and its name has [`BalanceLineRule::word`].
/// A cash line has a value other than zero. It has this word in its name, or is one of [`BalanceLineRule::shares`].
/// The lines must give the filed value of the total.
fn only_line_of_a_total<'a>(
    rule: &BalanceLineRule,
    sums: &SumsOfRole<'_>,
    closing: &BigDecimal,
    values: &Values<'a>,
) -> Option<Reported<'a>> {
    let has_word = |concept: &ConceptName| concept.local_name().to_lowercase().contains(rule.word);
    sums.iter()
        .filter(|(total, arcs)| rule.totals.contains(total) && adds_up(total, arcs, values))
        .find_map(|(_, arcs)| {
            let mut lines = arcs.iter().filter(|arc| {
                (has_word(&arc.child) || rule.shares.contains(&arc.child))
                    && is_not_zero(&arc.child, values)
            });
            let line = lines
                .next()
                .filter(|arc| arc.weight.is_one() && has_word(&arc.child))?;
            if lines.next().is_some() {
                return None;
            }
            (*values.get(&line.child)?).filter(|reported| reported.value == closing)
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
    use crate::core::scope::Scope;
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

    /// A cash value in million USD, its rule, and its scope.
    type Cash = (BigDecimal, String, Option<Scope>);

    /// Returns one fact for each pair of a concept and a value in million USD, all at the end of 2025.
    fn rows(facts: &[(&str, i64)]) -> Vec<AsIsFact> {
        let filing = source("0001306830-26-000031", date(2026, 2, 20));
        facts
            .iter()
            .map(|(name, value)| {
                let mut row = fact(&filing, "Assets", &format!("{value}000000"));
                row.concept = concept(name);
                row.context.period = Period::Instant {
                    end: date(2025, 12, 31),
                };
                row
            })
            .collect()
    }

    /// Returns each candidate of the cash that `facts` and `sums` give.
    fn cash(facts: &[AsIsFact], sums: &[(&str, &str)]) -> Vec<Cash> {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in, the creation should always succeed")
            .with_balance_line_rules(&us_gaap)
            .expect("Given the rules of the one plug-in, the registry should always take them");
        let copies = more_precise(facts);
        let resolved = resolve_aliases(&copies, &registry);
        add_balance_lines(resolved, &copies, &arcs(sums), &registry)
            .candidates
            .into_iter()
            .filter(|candidate| {
                candidate.concept == BalanceSheetConcept::CashAndEquivalents.element()
            })
            .filter_map(|candidate| match candidate.value {
                CandidateValue::Reported { value, .. } => Some((
                    value / 1_000_000,
                    candidate.rule.to_string(),
                    candidate.scope,
                )),
                CandidateValue::Blocked => None,
            })
            .collect()
    }

    #[test]
    fn should_take_the_wider_element_when_it_is_a_line_of_the_current_assets() {
        // Celanese, 2025, 0001306830-26-000031. The receivables of the test stand for the other current assets.
        let facts = rows(&[(WIDER_CASH, 1263), (RECEIVABLES, 1000), (TOTAL, 2263)]);

        let expected_result = vec![(
            BigDecimal::from(1263),
            "us-gaap/balance-line/cash-and-equivalents@1".to_string(),
            Some(Scope::CanIncludeRestrictedCash),
        )];

        let result = cash(&facts, &SUMS);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_filing_reports_restricted_cash() {
        let facts = rows(&[
            (WIDER_CASH, 1263),
            (RECEIVABLES, 1000),
            (TOTAL, 2263),
            ("RestrictedCashCurrent", 63),
        ]);

        let expected_result: Vec<Cash> = vec![];

        let result = cash(&facts, &SUMS);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_filing_reports_restricted_cash_at_another_instant() {
        let mut facts = rows(&[
            (WIDER_CASH, 1263),
            (RECEIVABLES, 1000),
            (TOTAL, 2263),
            ("RestrictedCashCurrent", 63),
        ]);
        facts[3].context.period = Period::Instant {
            end: date(2024, 12, 31),
        };

        let expected_result: Vec<Cash> = vec![];

        let result = cash(&facts, &SUMS);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_a_member_reports_restricted_cash() {
        let mut facts = rows(&[
            (WIDER_CASH, 1263),
            (RECEIVABLES, 1000),
            (TOTAL, 2263),
            ("RestrictedCashCurrent", 63),
        ]);
        facts[3].context.dimensions = Dimensions::new([("BusinessSegments", "Cloud")])
            .expect("Given one hardcoded axis and member, the creation should always succeed");

        let expected_result: Vec<Cash> = vec![];

        let result = cash(&facts, &SUMS);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_an_element_of_the_filer_reports_restricted_cash() {
        let mut facts = rows(&[
            (WIDER_CASH, 1263),
            (RECEIVABLES, 1000),
            (TOTAL, 2263),
            ("RestrictedCashHeldInEscrow", 63),
        ]);
        let filer = NamespaceFamily::new("celanese")
            .expect("Given a hardcoded prefix, the creation should always succeed");
        facts[3].concept = ConceptName::new(filer, "RestrictedCashHeldInEscrow")
            .expect("Given a hardcoded local name, the creation should always succeed");

        let expected_result: Vec<Cash> = vec![];

        let result = cash(&facts, &SUMS);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_line_when_the_element_with_disposal_groups_also_has_a_value() {
        let facts = rows(&[
            (WIDER_CASH, 1263),
            (RECEIVABLES, 1000),
            (TOTAL, 2263),
            (
                "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsIncludingDisposalGroupAndDiscontinuedOperations",
                1300,
            ),
        ]);

        let expected_result = vec![(
            BigDecimal::from(1263),
            "us-gaap/balance-line/cash-and-equivalents@1".to_string(),
            Some(Scope::CanIncludeRestrictedCash),
        )];

        let result = cash(&facts, &SUMS);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_line_when_an_element_of_the_filer_also_holds_cash_with_restricted_cash() {
        let facts = rows(&[
            (WIDER_CASH, 1263),
            (RECEIVABLES, 1000),
            (TOTAL, 2263),
            (
                "CashAndCashEquivalentsRestrictedCashAndRestrictedCashEquivalents",
                1300,
            ),
        ]);

        let expected_result = vec![(
            BigDecimal::from(1263),
            "us-gaap/balance-line/cash-and-equivalents@1".to_string(),
            Some(Scope::CanIncludeRestrictedCash),
        )];

        let result = cash(&facts, &SUMS);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_no_total_of_the_balance_sheet_has_the_line() {
        // The wider element is then only the end of the cash flow statement, and the other lines give the total.
        let facts = rows(&[(WIDER_CASH, 1263), (RECEIVABLES, 1000), (TOTAL, 1000)]);
        let sums = [(TOTAL, RECEIVABLES)];

        let expected_result: Vec<Cash> = vec![];

        let result = cash(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_lines_do_not_give_the_total() {
        let facts = rows(&[(WIDER_CASH, 1263), (RECEIVABLES, 1000), (TOTAL, 3000)]);

        let expected_result: Vec<Cash> = vec![];

        let result = cash(&facts, &SUMS);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_total_has_another_line_of_cash() {
        let facts = rows(&[
            (WIDER_CASH, 1263),
            ("InterestBearingDepositsInBanks", 1000),
            ("Assets", 2263),
        ]);
        let sums = [
            ("Assets", WIDER_CASH),
            ("Assets", "InterestBearingDepositsInBanks"),
        ];

        let expected_result: Vec<Cash> = vec![];

        let result = cash(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    /// The element of the cash line of Target. It can also hold short-term investments.
    const TARGET_LINE: &str = "CashCashEquivalentsAndShortTermInvestments";

    /// The current assets of Target.
    const TARGET_SUMS: [(&str, &str); 2] = [(TOTAL, TARGET_LINE), (TOTAL, RECEIVABLES)];

    #[test]
    fn should_take_the_only_cash_line_when_it_equals_the_wider_element() {
        // Target, 2026, 0000027419-26-000042. The receivables of the test stand for the other current assets.
        let facts = rows(&[
            (TARGET_LINE, 5411),
            (WIDER_CASH, 5411),
            (RECEIVABLES, 1000),
            (TOTAL, 6411),
        ]);

        let expected_result = vec![(
            BigDecimal::from(5411),
            "us-gaap/balance-line/cash-and-equivalents@1".to_string(),
            Some(Scope::CanIncludeRestrictedCash),
        )];

        let result = cash(&facts, &TARGET_SUMS);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_only_cash_line_differs_from_the_wider_element() {
        let facts = rows(&[
            (TARGET_LINE, 5411),
            (WIDER_CASH, 5000),
            (RECEIVABLES, 1000),
            (TOTAL, 6411),
        ]);

        let expected_result: Vec<Cash> = vec![];

        let result = cash(&facts, &TARGET_SUMS);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_total_has_a_second_cash_line_next_to_the_equal_one() {
        let facts = rows(&[
            (TARGET_LINE, 5411),
            ("CashAndSecuritiesSegregatedAtCost", 1000),
            (WIDER_CASH, 5411),
            (TOTAL, 6411),
        ]);
        let sums = [
            (TOTAL, TARGET_LINE),
            (TOTAL, "CashAndSecuritiesSegregatedAtCost"),
        ];

        let expected_result: Vec<Cash> = vec![];

        let result = cash(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_a_deposit_in_a_bank_is_next_to_the_equal_line() {
        let deposits = "InterestBearingDepositsInBanks";
        let facts = rows(&[
            (TARGET_LINE, 5411),
            (deposits, 1000),
            (WIDER_CASH, 5411),
            (TOTAL, 6411),
        ]);
        let sums = [(TOTAL, TARGET_LINE), (TOTAL, deposits)];

        let expected_result: Vec<Cash> = vec![];

        let result = cash(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_equal_line_is_a_deposit_in_a_bank() {
        let deposits = "InterestBearingDepositsInBanks";
        let facts = rows(&[
            (deposits, 500),
            (RECEIVABLES, 9500),
            (WIDER_CASH, 500),
            (TOTAL, 10000),
        ]);
        let sums = [(TOTAL, deposits), (TOTAL, RECEIVABLES)];

        let expected_result: Vec<Cash> = vec![];

        let result = cash(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_only_cash_line_of_the_current_assets_when_all_assets_have_another_one() {
        let insurance = "CashSurrenderValueOfLifeInsurance";
        let facts = rows(&[
            (TARGET_LINE, 5411),
            (WIDER_CASH, 5411),
            (RECEIVABLES, 1000),
            (TOTAL, 6411),
            (insurance, 50),
            ("Assets", 6461),
        ]);
        let sums = [
            (TOTAL, TARGET_LINE),
            (TOTAL, RECEIVABLES),
            ("Assets", TOTAL),
            ("Assets", insurance),
        ];

        let expected_result = vec![(
            BigDecimal::from(5411),
            "us-gaap/balance-line/cash-and-equivalents@1".to_string(),
            Some(Scope::CanIncludeRestrictedCash),
        )];

        let result = cash(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_equal_line_is_in_a_total_that_does_not_add_up() {
        let facts = rows(&[
            (TARGET_LINE, 5411),
            (WIDER_CASH, 5411),
            (RECEIVABLES, 1000),
            (TOTAL, 9000),
        ]);

        let expected_result: Vec<Cash> = vec![];

        let result = cash(&facts, &TARGET_SUMS);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_equal_line_holds_restricted_cash() {
        // Antero Resources, 2025, 0001104659-26-013386. Its only cash line is restricted.
        let line = "RestrictedCashCurrent";
        let facts = rows(&[
            (line, 210),
            (WIDER_CASH, 210),
            (RECEIVABLES, 1000),
            (TOTAL, 1210),
        ]);
        let sums = [(TOTAL, line), (TOTAL, RECEIVABLES)];

        let expected_result: Vec<Cash> = vec![];

        let result = cash(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_equal_line_is_zero() {
        let facts = rows(&[
            (TARGET_LINE, 0),
            (WIDER_CASH, 0),
            (RECEIVABLES, 1000),
            (TOTAL, 1000),
        ]);

        let expected_result: Vec<Cash> = vec![];

        let result = cash(&facts, &TARGET_SUMS);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_cash_when_the_filing_reports_it() {
        let facts = rows(&[
            ("CashAndCashEquivalentsAtCarryingValue", 1200),
            (WIDER_CASH, 1263),
            (RECEIVABLES, 1000),
            (TOTAL, 2263),
        ]);

        let expected_result = vec![(
            BigDecimal::from(1200),
            "us-gaap/alias/cash-and-equivalents@1".to_string(),
            None,
        )];

        let result = cash(&facts, &SUMS);

        assert_eq!(result, expected_result);
    }
}

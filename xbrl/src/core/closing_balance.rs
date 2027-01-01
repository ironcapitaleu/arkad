//! # Closing Balance
//!
//! Provides [`add_closing_balances`], which takes the closing balance of the cash flow statement as a line of the balance
//! sheet, if the filer reports only the parts of this line there.
//!
//! The rules come from [`BalanceLineRule::closing`], so this module names no concept of a taxonomy.

use std::collections::BTreeMap;

use bigdecimal::BigDecimal;

use super::alias::FilingCandidates;
use super::candidate::{Candidate, CandidateValue, SeriesKey};
use super::confidence::Confidence;
use super::dedup::Copies;
use super::fact::Dimensions;
use super::filed_sum::{PeriodKey, Reported, Values, instant_values};
use super::rule::RuleId;
use super::taxonomy::balance_line::{BalanceLineRule, BalanceLineRules, ClosingBalance};
use super::taxonomy::registry::Registry;

/// Takes the closing balance of the cash flow statement as the standard concept, if the lines of the balance sheet prove it.
///
/// For example, M&T Bank reports cash and due from banks of 2,128 million USD and deposits in banks of 19,297 million.
/// Its cash flow statement ends with 2,128 million, so the deposits are no cash. Another bank also counts the deposits.
///
/// Only instants without dimensions count. The closing balance is the first of [`ClosingBalance::closings`] that the filing
/// reports at the instant. It counts if it equals [`ClosingBalance::line`], alone or with some of
/// [`ClosingBalance::others`]. The amounts must be equal without a tolerance. So the balance holds nothing from another
/// line of the balance sheet, such as restricted cash.
///
/// The new candidate fills a gap, or replaces a narrow part or a line total with another value. Every other candidate
/// stays, also a blocked one. The candidate has the confidence [`Confidence::Synonym`], the rule [`ClosingBalance::rule`], and
/// no scope. So it counts as a filed total.
#[must_use]
pub fn add_closing_balances(
    resolved: FilingCandidates,
    copies: &Copies<'_>,
    registry: &Registry<'_>,
) -> FilingCandidates {
    let FilingCandidates {
        mut candidates,
        findings,
    } = resolved;
    for plugin in registry.attached_balance_line_rules() {
        for rule in plugin.balance_line_rules() {
            let Some(closing) = &rule.closing else {
                continue;
            };
            let places: BTreeMap<SeriesKey, usize> = candidates
                .iter()
                .enumerate()
                .filter(|(_, candidate)| candidate.concept == rule.element)
                .map(|(place, candidate)| (candidate.series_key(), place))
                .collect();
            for (key, values) in &instant_values(copies) {
                let Some(balance) = proven_balance(closing, values) else {
                    continue;
                };
                let new = candidate(plugin, rule, closing, key, balance);
                match places.get(&new.series_key()) {
                    None => candidates.push(new),
                    Some(&place) if gives_way(&candidates[place], balance.value) => {
                        candidates[place] = new;
                    }
                    Some(_) => {}
                }
            }
        }
    }
    FilingCandidates {
        candidates,
        findings,
    }
}

/// Returns `true` if `present` is a narrow part or a line total, and its value is not `balance`.
fn gives_way(present: &Candidate, balance: &BigDecimal) -> bool {
    let is_part_or_lines = matches!(
        present.rule.kind(),
        RuleId::NARROW_PART_KIND | RuleId::LINE_TOTAL_KIND
    );
    is_part_or_lines
        && matches!(&present.value, CandidateValue::Reported { value, .. } if value != balance)
}

/// Returns the closing balance if the line of `closing`, alone or with some of the other lines, equals it.
fn proven_balance<'a>(closing: &ClosingBalance, values: &Values<'a>) -> Option<Reported<'a>> {
    let balance = (*closing
        .closings
        .iter()
        .find_map(|concept| values.get(concept))?)?;
    let line = (*values.get(&closing.line)?)?;
    let others: Vec<&BigDecimal> = closing
        .others
        .iter()
        .filter_map(|other| (*values.get(other)?).map(|reported| reported.value))
        .collect();
    adds_some(line.value.clone(), &others, balance.value).then_some(balance)
}

/// Returns `true` if `sum`, alone or with some of `others`, equals `total`.
fn adds_some(sum: BigDecimal, others: &[&BigDecimal], total: &BigDecimal) -> bool {
    match others.split_first() {
        None => sum == *total,
        Some((first, rest)) => adds_some(&sum + *first, rest, total) || adds_some(sum, rest, total),
    }
}

fn candidate(
    plugin: &dyn BalanceLineRules,
    rule: &BalanceLineRule,
    closing: &ClosingBalance,
    key: &PeriodKey,
    balance: Reported<'_>,
) -> Candidate {
    Candidate {
        source: balance.fact.source.clone(),
        entity: key.entity.clone(),
        concept: rule.element,
        period: key.period,
        unit: key.unit.clone(),
        dimensions: Dimensions::default(),
        value: CandidateValue::Reported {
            value: balance.value.clone(),
            decimals: balance.fact.decimals,
            confidence: Confidence::Synonym,
        },
        rule: closing.rule.clone(),
        release: plugin.release().clone(),
        inputs: vec![balance.fact.key()],
        scope: None,
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::alias::resolve_aliases;
    use crate::core::concept::{ConceptName, NamespaceFamily};
    use crate::core::dedup::more_precise;
    use crate::core::elements::BalanceSheetConcept;
    use crate::core::fact::AsIsFact;
    use crate::core::period::Period;
    use crate::tests::fixtures::sample_fact::{date, fact, source};
    use crate::us_gaap::UsGaap;

    const CASH: &str = "CashAndCashEquivalentsAtCarryingValue";
    const DUE_FROM_BANKS: &str = "CashAndDueFromBanks";
    const DEPOSITS: &str = "InterestBearingDepositsInBanks";
    const FEDERAL_FUNDS: &str = "FederalFundsSold";
    const RESELL_AGREEMENTS: &str = "SecuritiesPurchasedUnderAgreementsToResell";
    const CLOSING_CASH: &str = "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents";
    const OTHER_CLOSING_CASH: &str = "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsIncludingDisposalGroupAndDiscontinuedOperations";
    const CLOSING_RULE: &str = "us-gaap/closing-balance/cash-and-equivalents@1";

    /// Returns one fact for each concept and value in million USD, all at the end of 2025. A second value of a concept is
    /// another copy of the fact.
    fn facts(rows: &[(&str, i64)]) -> Vec<AsIsFact> {
        let filing = source("0000000001-26-000001", date(2026, 2, 25));
        let family = NamespaceFamily::new("us-gaap")
            .expect("Given a hardcoded prefix, the creation should always succeed");
        rows.iter()
            .enumerate()
            .map(|(place, (name, value))| {
                let copies = rows[..place].iter().filter(|(other, _)| other == name);
                let mut row = fact(&filing, "Assets", &format!("{value}000000"));
                row.concept = ConceptName::new(family.clone(), *name)
                    .expect("Given a hardcoded local name, the creation should always succeed");
                row.copy_rank = u16::try_from(copies.count())
                    .expect("Given a few rows, the count should always fit");
                row.context.period = Period::Instant {
                    end: date(2025, 12, 31),
                };
                row
            })
            .collect()
    }

    /// Returns the value in million USD and the rule of each candidate of the cash that a filing with `rows` gives.
    fn cash(rows: &[(&str, i64)]) -> Vec<(BigDecimal, String)> {
        let facts = facts(rows);
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in, the creation should always succeed")
            .with_balance_line_rules(&us_gaap)
            .expect("Given the rules of the one plug-in, the registry should always take them");
        let copies = more_precise(&facts);
        let resolved = resolve_aliases(&copies, &registry);
        add_closing_balances(resolved, &copies, &registry)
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
    fn should_leave_the_deposits_out_when_the_closing_cash_equals_the_cash_line() {
        let rows = [(DUE_FROM_BANKS, 40), (DEPOSITS, 900), (CLOSING_CASH, 40)];

        let expected_result = vec![(BigDecimal::from(40), CLOSING_RULE.to_string())];

        let result = cash(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_closing_cash_when_the_lines_with_the_federal_funds_add_up_to_it() {
        let rows = [
            (DUE_FROM_BANKS, 40),
            (DEPOSITS, 900),
            (FEDERAL_FUNDS, 5),
            (CLOSING_CASH, 945),
        ];

        let expected_result = vec![(BigDecimal::from(945), CLOSING_RULE.to_string())];

        let result = cash(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_the_resell_agreements_when_only_the_sum_with_them_is_the_closing_cash() {
        let rows = [
            (DUE_FROM_BANKS, 40),
            (DEPOSITS, 900),
            (RESELL_AGREEMENTS, 10),
            (CLOSING_CASH, 950),
        ];

        let expected_result = vec![(BigDecimal::from(950), CLOSING_RULE.to_string())];

        let result = cash(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_replace_the_narrow_part_when_the_sum_with_the_resell_agreements_is_the_closing_cash()
    {
        let rows = [
            (DUE_FROM_BANKS, 40),
            (RESELL_AGREEMENTS, 10),
            (CLOSING_CASH, 50),
        ];

        let expected_result = vec![(BigDecimal::from(50), CLOSING_RULE.to_string())];

        let result = cash(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_other_closing_cash_when_the_filing_does_not_report_the_first_one() {
        let rows = [
            (DUE_FROM_BANKS, 40),
            (DEPOSITS, 900),
            (OTHER_CLOSING_CASH, 40),
        ];

        let expected_result = vec![(BigDecimal::from(40), CLOSING_RULE.to_string())];

        let result = cash(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_line_total_when_the_closing_cash_has_a_conflict() {
        let rows = [
            (DUE_FROM_BANKS, 40),
            (DEPOSITS, 900),
            (CLOSING_CASH, 40),
            (CLOSING_CASH, 60),
        ];

        let expected_result = vec![(
            BigDecimal::from(940),
            "us-gaap/total/cash-and-equivalents@1".to_string(),
        )];

        let result = cash(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cash_when_the_filed_total_has_a_conflict() {
        let rows = [
            (CASH, 940),
            (CASH, 950),
            (DUE_FROM_BANKS, 40),
            (CLOSING_CASH, 40),
        ];

        let expected_result = Vec::new();

        let result = cash(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_line_total_when_it_equals_the_closing_cash() {
        let rows = [(DUE_FROM_BANKS, 40), (DEPOSITS, 900), (CLOSING_CASH, 940)];

        let expected_result = vec![(
            BigDecimal::from(940),
            "us-gaap/total/cash-and-equivalents@1".to_string(),
        )];

        let result = cash(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_line_total_when_no_lines_add_up_to_the_closing_cash() {
        let rows = [(DUE_FROM_BANKS, 40), (DEPOSITS, 900), (CLOSING_CASH, 947)];

        let expected_result = vec![(
            BigDecimal::from(940),
            "us-gaap/total/cash-and-equivalents@1".to_string(),
        )];

        let result = cash(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_total_when_the_closing_cash_equals_the_cash_line() {
        let rows = [
            (CASH, 940),
            (DUE_FROM_BANKS, 40),
            (DEPOSITS, 900),
            (CLOSING_CASH, 40),
        ];

        let expected_result = vec![(
            BigDecimal::from(940),
            "us-gaap/alias/cash-and-equivalents@1".to_string(),
        )];

        let result = cash(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cash_when_the_filing_reports_no_cash_line_of_a_bank() {
        let rows = [(DEPOSITS, 900), (CLOSING_CASH, 900)];

        let expected_result = Vec::new();

        let result = cash(&rows);

        assert_eq!(result, expected_result);
    }
}

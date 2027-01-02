//! # Unreported Cash
//!
//! Provides [`find_unreported_cash`], which proves from the filing that the company has no cash other than restricted cash.
//!
//! Some companies hold only cash that a contract ties to a purpose, such as the payments on the bonds of a project. Sabine Pass
//! Liquefaction is an example. Its balance sheet has a line for restricted cash and none for free cash. The empty cash is then
//! right, and no gap in the data.

use std::collections::BTreeSet;

use bigdecimal::{BigDecimal, One, Zero};

use super::concept::ConceptName;
use super::dedup::Copies;
use super::filed_sum::{Values, half_unit, instant_values, is_not_zero};
use super::filing::FilingId;
use super::finding::Finding;
use super::period::Period;
use super::taxonomy::balance_line::{BalanceLineRule, BalanceLineRules};
use super::taxonomy::reference::CalculationArc;
use super::taxonomy::registry::Registry;

/// Returns a [`Finding::NotReported`] for the concept of each balance line rule, the cash, if `filing` proves that all its cash is
/// restricted.
///
/// `sums` is the calculation linkbase of the filer. The proof has two parts:
///
/// 1. The filing names no other cash. `copies` holds no fact at an instant for an element that starts with
///    [`BalanceLineRule::word`] or is one of [`BalanceLineRule::shares`], in any dimensions and with any value. `sums` adds no other
///    line with this word to one of [`BalanceLineRule::totals`]. Restricted cash does not count. A fact with one of
///    [`BalanceLineRule::lines`], the wider elements, does not count either, because part 2 compares it.
/// 2. At each date of the balance sheet, the restricted cash equals the wider element, within the rounding. A date belongs to the
///    balance sheet if one of [`BalanceLineRule::totals`] has a value. The restricted cash is the sum of the lines that `sums` adds
///    to these totals. At least one date has a wider element other than zero.
///
/// A filing without a calculation linkbase proves nothing.
#[must_use]
pub fn find_unreported_cash(
    filing: &FilingId,
    copies: &Copies<'_>,
    sums: &[CalculationArc],
    registry: &Registry<'_>,
) -> Vec<Finding> {
    registry
        .attached_balance_line_rules()
        .flat_map(BalanceLineRules::balance_line_rules)
        .filter(|rule| {
            !holds_other_cash(rule, copies, sums)
                && is_all_restricted_at_each_date(rule, copies, sums)
        })
        .map(|rule| Finding::NotReported {
            filing: filing.clone(),
            concept: rule.element,
        })
        .collect()
}

/// Returns `true` if a fact at an instant, or a line of `sums` in one of the totals, can be cash that is not restricted.
fn holds_other_cash(rule: &BalanceLineRule, copies: &Copies<'_>, sums: &[CalculationArc]) -> bool {
    let name_of = |concept: &ConceptName| concept.local_name().to_lowercase();
    let has_fact = copies
        .facts
        .iter()
        .copied()
        .chain(copies.conflicts.iter().map(|ranks| ranks[0]))
        .filter(|fact| matches!(fact.context.period, Period::Instant { .. }))
        .map(|fact| &fact.concept)
        .any(|concept| {
            rule.shares.contains(concept)
                || (name_of(concept).starts_with(rule.word) && !rule.lines.contains(concept))
        });
    has_fact
        || lines_of_totals(rule, sums)
            .any(|line| name_of(line).contains(rule.word) && !is_restricted(line, rule))
}

/// Returns each line that `sums` adds to one of the totals of `rule`.
fn lines_of_totals<'a>(
    rule: &BalanceLineRule,
    sums: &'a [CalculationArc],
) -> impl Iterator<Item = &'a ConceptName> {
    sums.iter()
        .filter(|arc| rule.totals.contains(&arc.parent) && arc.weight.is_one())
        .map(|arc| &arc.child)
}

/// Returns `true` if the restricted cash on the balance sheet equals the wider element at each date with both a total and a wider
/// element other than zero, and if there is such a date.
fn is_all_restricted_at_each_date(
    rule: &BalanceLineRule,
    copies: &Copies<'_>,
    sums: &[CalculationArc],
) -> bool {
    let lines: BTreeSet<&ConceptName> = lines_of_totals(rule, sums)
        .filter(|line| is_restricted(line, rule))
        .collect();
    let instants = instant_values(copies);
    let mut dates = instants
        .values()
        .filter(|values| {
            let has_total = rule.totals.iter().any(|total| values.contains_key(total));
            has_total && rule.lines.iter().any(|wider| is_not_zero(wider, values))
        })
        .peekable();
    dates.peek().is_some() && dates.all(|values| is_all_restricted(rule, &lines, values))
}

/// Returns `true` if `lines` add up to the first wider element of `rule` with a value, within the rounding. A conflict on one of
/// these values proves nothing.
fn is_all_restricted(
    rule: &BalanceLineRule,
    lines: &BTreeSet<&ConceptName>,
    values: &Values<'_>,
) -> bool {
    let Some(Some(wider)) = rule.lines.iter().find_map(|line| values.get(line)) else {
        return false;
    };
    let Some(restricted) = lines
        .iter()
        .filter_map(|line| values.get(line))
        .copied()
        .collect::<Option<Vec<_>>>()
    else {
        return false;
    };
    let sum: BigDecimal = restricted.iter().map(|line| line.value).sum();
    let rounding: BigDecimal = restricted
        .iter()
        .chain([wider])
        .map(|reported| half_unit(reported.fact.decimals))
        .sum();
    !sum.is_zero() && (wider.value - sum).abs() <= rounding
}

/// Returns `true` if the name of `concept` starts with [`BalanceLineRule::extra_word`]. Another start, as in
/// `CashAndRestrictedCash`, can name free cash too.
fn is_restricted(concept: &ConceptName, rule: &BalanceLineRule) -> bool {
    concept
        .local_name()
        .to_lowercase()
        .starts_with(rule.extra_word)
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::concept::NamespaceFamily;
    use crate::core::dedup::more_precise;
    use crate::core::elements::BalanceSheetConcept;
    use crate::core::fact::{AsIsFact, Dimensions, FactValue};
    use crate::tests::fixtures::sample_fact::{date, fact, source};
    use crate::us_gaap::UsGaap;

    const ASSETS: &str = "Assets";
    const CASH: &str = "CashAndCashEquivalentsAtCarryingValue";
    const RESTRICTED_CASH: &str = "RestrictedCashAndCashEquivalentsAtCarryingValue";
    const NONCURRENT: &str = "RestrictedCashNoncurrent";
    const WIDER_CASH: &str = "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents";

    /// A concept, the year of its value, and its value in million USD.
    type Row = (&'static str, i16, i64);

    /// The 10-K of Sabine Pass Liquefaction for 2025.
    fn filing() -> FilingId {
        FilingId::new("sec", "0001499200-26-000002")
            .expect("Given a hardcoded accession number, the creation should always succeed")
    }

    fn concept(name: &str) -> ConceptName {
        let family = NamespaceFamily::new("us-gaap")
            .expect("Given a hardcoded prefix, the creation should always succeed");
        ConceptName::new(family, name)
            .expect("Given a hardcoded local name, the creation should always succeed")
    }

    /// Returns one fact for each row, at the end of its year.
    fn facts(rows: &[Row]) -> Vec<AsIsFact> {
        let filing = source("0001499200-26-000002", date(2026, 2, 26));
        rows.iter()
            .map(|(name, year, value)| {
                let mut row = fact(&filing, "Assets", &format!("{value}000000"));
                row.concept = concept(name);
                row.context.period = Period::Instant {
                    end: date(*year, 12, 31),
                };
                row
            })
            .collect()
    }

    /// Returns the sum that adds each of `lines` to `total`.
    fn sums(total: &str, lines: &[&str]) -> Vec<CalculationArc> {
        lines
            .iter()
            .map(|line| CalculationArc {
                role: "BalanceSheet".to_owned(),
                parent: concept(total),
                child: concept(line),
                weight: BigDecimal::from(1),
            })
            .collect()
    }

    fn findings(facts: &[AsIsFact], sums: &[CalculationArc]) -> Vec<Finding> {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in, the creation should always succeed")
            .with_balance_line_rules(&us_gaap)
            .expect("Given the rules of the one plug-in, the registry should always take them");
        find_unreported_cash(&filing(), &more_precise(facts), sums, &registry)
    }

    /// Returns the finding that the filing reports no cash.
    fn no_cash() -> Vec<Finding> {
        vec![Finding::NotReported {
            filing: filing(),
            concept: BalanceSheetConcept::CashAndEquivalents.element(),
        }]
    }

    #[test]
    fn should_prove_no_cash_when_the_restricted_cash_equals_the_closing_cash() {
        let facts = facts(&[
            (ASSETS, 2025, 13_759),
            (RESTRICTED_CASH, 2025, 19),
            (WIDER_CASH, 2025, 19),
        ]);
        let sums = sums(ASSETS, &[RESTRICTED_CASH]);

        let expected_result = no_cash();

        let result = findings(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_prove_no_cash_when_two_lines_of_restricted_cash_add_up_to_the_closing_cash() {
        let facts = facts(&[
            (ASSETS, 2025, 13_759),
            (RESTRICTED_CASH, 2025, 19),
            (NONCURRENT, 2025, 6),
            (WIDER_CASH, 2025, 25),
        ]);
        let sums = sums(ASSETS, &[RESTRICTED_CASH, NONCURRENT]);

        let expected_result = no_cash();

        let result = findings(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_prove_no_cash_when_an_older_closing_cash_has_no_balance_sheet() {
        let facts = facts(&[
            (ASSETS, 2025, 13_759),
            (RESTRICTED_CASH, 2025, 19),
            (WIDER_CASH, 2025, 19),
            (WIDER_CASH, 2023, 56),
        ]);
        let sums = sums(ASSETS, &[RESTRICTED_CASH]);

        let expected_result = no_cash();

        let result = findings(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    /// Antero Resources, 10-K for 2025, 0001104659-26-013386.
    #[test]
    fn should_prove_no_cash_when_the_filing_had_no_cash_at_all_a_year_earlier() {
        let facts = facts(&[
            (ASSETS, 2025, 13_759),
            (RESTRICTED_CASH, 2025, 19),
            (WIDER_CASH, 2025, 19),
            (ASSETS, 2024, 13_010),
            (WIDER_CASH, 2024, 0),
        ]);
        let sums = sums(ASSETS, &[RESTRICTED_CASH]);

        let expected_result = no_cash();

        let result = findings(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_prove_no_cash_when_another_element_only_has_the_word_cash_inside_its_name() {
        let facts = facts(&[
            (ASSETS, 2025, 13_759),
            (RESTRICTED_CASH, 2025, 19),
            (WIDER_CASH, 2025, 19),
            ("DerivativeCollateralRightToReclaimCash", 2025, 11),
        ]);
        let sums = sums(ASSETS, &[RESTRICTED_CASH]);

        let expected_result = no_cash();

        let result = findings(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_prove_nothing_when_the_closing_cash_is_larger_than_the_restricted_cash() {
        let facts = facts(&[
            (ASSETS, 2025, 13_759),
            (RESTRICTED_CASH, 2025, 19),
            (WIDER_CASH, 2025, 22),
        ]);
        let sums = sums(ASSETS, &[RESTRICTED_CASH]);

        let expected_result: Vec<Finding> = Vec::new();

        let result = findings(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_prove_nothing_when_the_closing_cash_of_an_earlier_balance_sheet_is_larger() {
        let facts = facts(&[
            (ASSETS, 2025, 13_759),
            (RESTRICTED_CASH, 2025, 19),
            (WIDER_CASH, 2025, 19),
            (ASSETS, 2024, 14_163),
            (RESTRICTED_CASH, 2024, 109),
            (WIDER_CASH, 2024, 112),
        ]);
        let sums = sums(ASSETS, &[RESTRICTED_CASH]);

        let expected_result: Vec<Finding> = Vec::new();

        let result = findings(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_prove_nothing_when_the_filing_reports_cash_of_zero() {
        let facts = facts(&[
            (ASSETS, 2025, 13_759),
            (RESTRICTED_CASH, 2025, 19),
            (WIDER_CASH, 2025, 19),
            (CASH, 2025, 0),
        ]);
        let sums = sums(ASSETS, &[RESTRICTED_CASH]);

        let expected_result: Vec<Finding> = Vec::new();

        let result = findings(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_prove_nothing_when_the_filing_reports_cash_only_for_the_parent_company() {
        let mut facts = facts(&[
            (ASSETS, 2025, 13_759),
            (RESTRICTED_CASH, 2025, 19),
            (WIDER_CASH, 2025, 19),
            (CASH, 2025, 4),
        ]);
        let sums = sums(ASSETS, &[RESTRICTED_CASH]);
        facts[3].context.dimensions = Dimensions::new([("ConsolidatedEntities", "ParentCompany")])
            .expect("Given one pair, the creation should always succeed");

        let expected_result: Vec<Finding> = Vec::new();

        let result = findings(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_prove_nothing_when_the_filing_reports_two_amounts_of_cash() {
        let facts = facts(&[
            (ASSETS, 2025, 13_759),
            (RESTRICTED_CASH, 2025, 19),
            (WIDER_CASH, 2025, 19),
            (CASH, 2025, 4),
            (CASH, 2025, 9),
        ]);
        let sums = sums(ASSETS, &[RESTRICTED_CASH]);

        let expected_result: Vec<Finding> = Vec::new();

        let result = findings(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_prove_nothing_when_the_filing_reports_a_part_of_the_cash() {
        let facts = facts(&[
            (ASSETS, 2025, 13_759),
            (RESTRICTED_CASH, 2025, 19),
            (WIDER_CASH, 2025, 19),
            ("InterestBearingDepositsInBanks", 2025, 4),
        ]);
        let sums = sums(ASSETS, &[RESTRICTED_CASH]);

        let expected_result: Vec<Finding> = Vec::new();

        let result = findings(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_prove_nothing_when_the_total_has_a_line_for_other_cash() {
        let facts = facts(&[
            (ASSETS, 2025, 13_759),
            (RESTRICTED_CASH, 2025, 19),
            (WIDER_CASH, 2025, 19),
        ]);
        let sums = sums(ASSETS, &[RESTRICTED_CASH, "UnrestrictedCash"]);

        let expected_result: Vec<Finding> = Vec::new();

        let result = findings(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_prove_nothing_when_the_element_of_the_line_also_names_free_cash() {
        let facts = facts(&[
            (ASSETS, 2025, 13_759),
            ("UnrestrictedAndRestrictedCash", 2025, 19),
            (WIDER_CASH, 2025, 19),
        ]);
        let sums = sums(ASSETS, &["UnrestrictedAndRestrictedCash"]);

        let expected_result: Vec<Finding> = Vec::new();

        let result = findings(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_prove_nothing_when_the_restricted_cash_is_no_line_of_the_assets() {
        let facts = facts(&[
            (ASSETS, 2025, 13_759),
            (RESTRICTED_CASH, 2025, 19),
            (WIDER_CASH, 2025, 19),
        ]);
        let sums = sums("OtherAssets", &[RESTRICTED_CASH]);

        let expected_result: Vec<Finding> = Vec::new();

        let result = findings(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_prove_nothing_when_the_total_subtracts_the_restricted_cash() {
        let facts = facts(&[
            (ASSETS, 2025, 13_759),
            (RESTRICTED_CASH, 2025, 19),
            (WIDER_CASH, 2025, 19),
        ]);
        let mut sums = sums(ASSETS, &[RESTRICTED_CASH]);
        sums[0].weight = BigDecimal::from(-1);

        let expected_result: Vec<Finding> = Vec::new();

        let result = findings(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_prove_nothing_when_the_filing_has_no_closing_cash() {
        let facts = facts(&[(ASSETS, 2025, 13_759), (RESTRICTED_CASH, 2025, 19)]);
        let sums = sums(ASSETS, &[RESTRICTED_CASH]);

        let expected_result: Vec<Finding> = Vec::new();

        let result = findings(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_prove_nothing_when_no_total_has_a_value() {
        let facts = facts(&[(RESTRICTED_CASH, 2025, 19), (WIDER_CASH, 2025, 19)]);
        let sums = sums(ASSETS, &[RESTRICTED_CASH]);

        let expected_result: Vec<Finding> = Vec::new();

        let result = findings(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_prove_nothing_when_all_cash_is_zero() {
        let facts = facts(&[
            (ASSETS, 2025, 13_759),
            (RESTRICTED_CASH, 2025, 0),
            (WIDER_CASH, 2025, 0),
        ]);
        let sums = sums(ASSETS, &[RESTRICTED_CASH]);

        let expected_result: Vec<Finding> = Vec::new();

        let result = findings(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_prove_nothing_when_the_filing_reports_two_amounts_of_restricted_cash() {
        let facts = facts(&[
            (ASSETS, 2025, 13_759),
            (RESTRICTED_CASH, 2025, 19),
            (RESTRICTED_CASH, 2025, 24),
            (WIDER_CASH, 2025, 19),
        ]);
        let sums = sums(ASSETS, &[RESTRICTED_CASH]);

        let expected_result: Vec<Finding> = Vec::new();

        let result = findings(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_prove_nothing_when_the_filing_has_no_linkbase() {
        let facts = facts(&[
            (ASSETS, 2025, 13_759),
            (RESTRICTED_CASH, 2025, 19),
            (WIDER_CASH, 2025, 19),
        ]);
        let sums = sums(ASSETS, &[]);

        let expected_result: Vec<Finding> = Vec::new();

        let result = findings(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_prove_no_cash_when_a_flow_has_an_element_that_starts_with_cash() {
        let mut facts = facts(&[
            (ASSETS, 2025, 13_759),
            (RESTRICTED_CASH, 2025, 19),
            (WIDER_CASH, 2025, 19),
        ]);
        let mut flow = fact(
            &source("0001499200-26-000002", date(2026, 2, 26)),
            "Revenues",
            "4000000",
        );
        flow.concept = concept("CashPaidForCapitalizedInterest");
        facts.push(flow);
        let sums = sums(ASSETS, &[RESTRICTED_CASH]);

        let expected_result = no_cash();

        let result = findings(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_prove_nothing_when_the_closing_cash_only_equals_zero_within_the_rounding() {
        let mut facts = facts(&[(ASSETS, 2025, 13_759), (WIDER_CASH, 2025, 0)]);
        facts[1].value = FactValue::Numeric(BigDecimal::from(400_000));
        let sums = sums(ASSETS, &[RESTRICTED_CASH]);

        let expected_result: Vec<Finding> = Vec::new();

        let result = findings(&facts, &sums);

        assert_eq!(result, expected_result);
    }
}

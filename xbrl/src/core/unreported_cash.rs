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
use super::filed_sum::{Reported, Values, half_unit, instant_values};
use super::filing::FilingId;
use super::finding::Finding;
use super::line_labels::LineLabels;
use super::period::Period;
use super::taxonomy::balance_line::{BalanceLineRule, BalanceLineRules};
use super::taxonomy::reference::CalculationArc;
use super::taxonomy::registry::Registry;

/// Returns a [`Finding::NotReported`] for the cash if `filing` proves that all its cash is restricted. The concept comes from the
/// balance line rule.
///
/// `sums` is the calculation linkbase of the filer, and `labels` holds the labels of its lines. The proof has two parts:
///
/// 1. The filing names no other cash. `copies` holds no fact at an instant for an element that starts with
///    [`BalanceLineRule::word`] or is one of [`BalanceLineRule::shares`], in any dimensions and with any value. A fact with one of
///    [`BalanceLineRule::lines`], the wider elements, does not count, because part 2 compares it. Apart from restricted cash, `sums`
///    adds no line with this word to one of [`BalanceLineRule::totals`].
/// 2. At each date of the balance sheet, the restricted cash equals the wider element, within the rounding. A date belongs to the
///    balance sheet if one of [`BalanceLineRule::totals`] has a value. The restricted cash is the sum of the lines that `sums` adds
///    to these totals. If one of these dates has no wider element, the filing proves nothing. At least one date has a wider element other than zero.
///
/// The name of a line with restricted cash starts with [`BalanceLineRule::extra_word`]. A name or a label ends the proof if it has the
/// word for cash before [`BalanceLineRule::extra_label_word`] or without it. It also ends the proof if it negates this word, as in
/// `unrestricted`. So `Cash, restricted` also ends the proof, although it names no free cash.
///
/// A filing without a calculation linkbase proves nothing.
#[must_use]
pub fn find_unreported_cash(
    filing: &FilingId,
    copies: &Copies<'_>,
    sums: &[CalculationArc],
    labels: &LineLabels,
    registry: &Registry<'_>,
) -> Vec<Finding> {
    registry
        .attached_balance_line_rules()
        .flat_map(BalanceLineRules::balance_line_rules)
        .filter(|rule| {
            !holds_other_cash(rule, copies, sums, labels)
                && is_all_restricted_at_each_date(rule, copies, sums, labels)
        })
        .map(|rule| Finding::NotReported {
            filing: filing.clone(),
            concept: rule.element,
        })
        .collect()
}

/// Returns `true` if a fact at an instant, or a line of `sums` in one of the totals, can be cash that is not restricted.
fn holds_other_cash(
    rule: &BalanceLineRule,
    copies: &Copies<'_>,
    sums: &[CalculationArc],
    labels: &LineLabels,
) -> bool {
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
            .any(|line| name_of(line).contains(rule.word) && !is_restricted(line, rule, labels))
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

/// Returns `true` if the restricted cash on the balance sheet equals the wider element at each date with a total, and if one of these
/// dates has a wider element other than zero.
fn is_all_restricted_at_each_date(
    rule: &BalanceLineRule,
    copies: &Copies<'_>,
    sums: &[CalculationArc],
    labels: &LineLabels,
) -> bool {
    let lines: BTreeSet<&ConceptName> = lines_of_totals(rule, sums)
        .filter(|line| is_restricted(line, rule, labels))
        .collect();
    let instants = instant_values(copies);
    let dates: Vec<&Values<'_>> = instants
        .values()
        .filter(|values| rule.totals.iter().any(|total| values.contains_key(total)))
        .collect();
    let has_cash =
        |values: &&Values<'_>| wider_of(rule, values).is_some_and(|wider| !wider.value.is_zero());
    dates.iter().any(has_cash)
        && dates
            .iter()
            .all(|values| is_all_restricted(rule, &lines, values))
}

/// Returns the first wider element of `rule` with a value, or `None` if there is none or if its values are in conflict.
fn wider_of<'a>(rule: &BalanceLineRule, values: &Values<'a>) -> Option<Reported<'a>> {
    rule.lines
        .iter()
        .find_map(|line| values.get(line))
        .copied()
        .flatten()
}

/// Returns `true` if `lines` add up to the first wider element of `rule` with a value, within the rounding. Without a line with
/// a value, only a wider element of zero fits. A conflict on one of these values proves nothing.
fn is_all_restricted(
    rule: &BalanceLineRule,
    lines: &BTreeSet<&ConceptName>,
    values: &Values<'_>,
) -> bool {
    let Some(wider) = wider_of(rule, values) else {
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
        .chain([&wider])
        .map(|reported| half_unit(reported.fact.decimals))
        .sum();
    (wider.value.is_zero() || !sum.is_zero()) && (wider.value - sum).abs() <= rounding
}

/// Returns `true` if `line` holds only restricted cash. Its name starts with [`BalanceLineRule::extra_word`], because another start, as
/// in `DepositsAndRestrictedCash`, can name free cash too. Neither the name nor a label of the line names free cash.
fn is_restricted(line: &ConceptName, rule: &BalanceLineRule, labels: &LineLabels) -> bool {
    line.local_name()
        .to_lowercase()
        .starts_with(rule.extra_word)
        && !names_free_cash(line.local_name(), rule)
        && !labels.of(line).any(|label| names_free_cash(label, rule))
}

/// Returns `true` if `text` can name cash that is not restricted. It names cash before the word for the restriction or without it, or
/// it negates this word.
fn names_free_cash(text: &str, rule: &BalanceLineRule) -> bool {
    let text = text.to_lowercase();
    let is_named_first = text.find(rule.word).is_some_and(|cash| {
        text.find(rule.extra_label_word)
            .is_none_or(|restricted| cash < restricted)
    });
    let is_negated = ["un", "non", "non-", "non ", "not "]
        .iter()
        .any(|negation| text.contains(&format!("{negation}{}", rule.extra_label_word)));
    is_named_first || is_negated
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

    const WIDER_CASH_CONTINUING: &str =
        "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsContinuingOperations";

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
        findings_with_labels(facts, sums, &[])
    }

    /// Returns the findings, if the line with [`RESTRICTED_CASH`] has `labels`.
    fn findings_with_labels(
        facts: &[AsIsFact],
        sums: &[CalculationArc],
        labels: &[&str],
    ) -> Vec<Finding> {
        let labels = labels
            .iter()
            .map(|label| (concept(RESTRICTED_CASH), (*label).to_owned()))
            .collect();
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in, the creation should always succeed")
            .with_balance_line_rules(&us_gaap)
            .expect("Given the rules of the one plug-in, the registry should always take them");
        find_unreported_cash(&filing(), &more_precise(facts), sums, &labels, &registry)
    }

    #[test]
    fn should_prove_no_cash_when_the_restricted_cash_equals_the_closing_cash() {
        let facts = facts(&[
            (ASSETS, 2025, 13_759),
            (RESTRICTED_CASH, 2025, 19),
            (WIDER_CASH, 2025, 19),
        ]);
        let sums = sums(ASSETS, &[RESTRICTED_CASH]);

        let expected_result = vec![Finding::NotReported {
            filing: filing(),
            concept: BalanceSheetConcept::CashAndEquivalents.element(),
        }];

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

        let expected_result = vec![Finding::NotReported {
            filing: filing(),
            concept: BalanceSheetConcept::CashAndEquivalents.element(),
        }];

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

        let expected_result = vec![Finding::NotReported {
            filing: filing(),
            concept: BalanceSheetConcept::CashAndEquivalents.element(),
        }];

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

        let expected_result = vec![Finding::NotReported {
            filing: filing(),
            concept: BalanceSheetConcept::CashAndEquivalents.element(),
        }];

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

        let expected_result = vec![Finding::NotReported {
            filing: filing(),
            concept: BalanceSheetConcept::CashAndEquivalents.element(),
        }];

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

        let expected_result = vec![Finding::NotReported {
            filing: filing(),
            concept: BalanceSheetConcept::CashAndEquivalents.element(),
        }];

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

    #[test]
    fn should_prove_nothing_when_the_latest_balance_sheet_has_no_closing_cash() {
        let facts = facts(&[
            (ASSETS, 2025, 13_759),
            (RESTRICTED_CASH, 2025, 30),
            (ASSETS, 2024, 13_010),
            (RESTRICTED_CASH, 2024, 19),
            (WIDER_CASH, 2024, 19),
        ]);
        let sums = sums(ASSETS, &[RESTRICTED_CASH]);

        let expected_result: Vec<Finding> = Vec::new();

        let result = findings(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_prove_nothing_when_the_closing_cash_is_zero_next_to_restricted_cash() {
        let facts = facts(&[
            (ASSETS, 2025, 13_759),
            (RESTRICTED_CASH, 2025, 19),
            (WIDER_CASH, 2025, 0),
            (ASSETS, 2024, 13_010),
            (RESTRICTED_CASH, 2024, 19),
            (WIDER_CASH, 2024, 19),
        ]);
        let sums = sums(ASSETS, &[RESTRICTED_CASH]);

        let expected_result: Vec<Finding> = Vec::new();

        let result = findings(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_prove_nothing_when_an_element_of_the_filer_names_restricted_and_unrestricted_cash() {
        let facts = facts(&[
            (ASSETS, 2025, 13_759),
            ("RestrictedCashAndUnrestrictedCash", 2025, 19),
            (WIDER_CASH, 2025, 19),
        ]);
        let sums = sums(ASSETS, &["RestrictedCashAndUnrestrictedCash"]);

        let expected_result: Vec<Finding> = Vec::new();

        let result = findings(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_prove_nothing_when_the_name_of_the_line_starts_with_another_amount() {
        let facts = facts(&[
            (ASSETS, 2025, 13_759),
            ("DepositsAndRestrictedCash", 2025, 19),
            (WIDER_CASH, 2025, 19),
        ]);
        let sums = sums(ASSETS, &["DepositsAndRestrictedCash"]);

        let expected_result: Vec<Finding> = Vec::new();

        let result = findings(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_prove_nothing_when_a_label_of_the_line_also_names_cash_that_is_not_restricted() {
        let facts = facts(&[
            (ASSETS, 2025, 13_759),
            (RESTRICTED_CASH, 2025, 19),
            (WIDER_CASH, 2025, 19),
        ]);
        let sums = sums(ASSETS, &[RESTRICTED_CASH]);
        let labels = ["Restricted and non-restricted cash"];

        let expected_result: Vec<Finding> = Vec::new();

        let result = findings_with_labels(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_prove_nothing_when_only_the_second_closing_cash_is_not_zero() {
        let facts = facts(&[
            (ASSETS, 2025, 13_759),
            (WIDER_CASH, 2025, 0),
            (WIDER_CASH_CONTINUING, 2025, 50),
        ]);
        let sums = sums(ASSETS, &[RESTRICTED_CASH]);

        let expected_result: Vec<Finding> = Vec::new();

        let result = findings(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_prove_nothing_when_a_label_negates_the_restriction_in_another_spelling() {
        let facts = facts(&[
            (ASSETS, 2025, 13_759),
            (RESTRICTED_CASH, 2025, 19),
            (WIDER_CASH, 2025, 19),
        ]);
        let sums = sums(ASSETS, &[RESTRICTED_CASH]);
        let labels = [
            "Restricted and nonrestricted cash",
            "Restricted and non restricted cash",
            "Restricted cash and cash not restricted",
        ];

        let expected_result: [Vec<Finding>; 3] = [Vec::new(), Vec::new(), Vec::new()];

        let result = labels.map(|label| findings_with_labels(&facts, &sums, &[label]));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_prove_nothing_when_a_label_of_the_line_names_free_cash() {
        let facts = facts(&[
            (ASSETS, 2025, 13_759),
            (RESTRICTED_CASH, 2025, 19),
            (WIDER_CASH, 2025, 19),
        ]);
        let sums = sums(ASSETS, &[RESTRICTED_CASH]);
        let labels = ["Cash and restricted cash", "Restricted cash"];

        let expected_result: Vec<Finding> = Vec::new();

        let result = findings_with_labels(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_prove_nothing_when_a_label_of_the_line_names_no_restriction() {
        let facts = facts(&[
            (ASSETS, 2025, 13_759),
            (RESTRICTED_CASH, 2025, 19),
            (WIDER_CASH, 2025, 19),
        ]);
        let sums = sums(ASSETS, &[RESTRICTED_CASH]);
        let labels = ["Cash held in trust"];

        let expected_result: Vec<Finding> = Vec::new();

        let result = findings_with_labels(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_prove_no_cash_when_each_label_names_restricted_cash_first() {
        let facts = facts(&[
            (ASSETS, 2025, 13_759),
            (RESTRICTED_CASH, 2025, 19),
            (WIDER_CASH, 2025, 19),
        ]);
        let sums = sums(ASSETS, &[RESTRICTED_CASH]);
        let labels = [
            "Restricted cash and cash equivalents",
            "Restricted cash, current",
        ];

        let expected_result = vec![Finding::NotReported {
            filing: filing(),
            concept: BalanceSheetConcept::CashAndEquivalents.element(),
        }];

        let result = findings_with_labels(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }
}

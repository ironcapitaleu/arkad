//! # Parent Equity
//!
//! Provides [`add_parent_equity`], which takes a line that the filer named itself as the equity of the parent.
//!
//! Some filers report no US GAAP element for this equity. The calculation linkbase of the filer shows which line it is.

use std::collections::BTreeSet;

use bigdecimal::One;

use super::alias::{FilingCandidates, plugins};
use super::candidate::{Candidate, SeriesKey};
use super::concept::ConceptName;
use super::dedup::Copies;
use super::elements::{BalanceSheetConcept, CanonicalElementKind};
use super::filed_sum::{FiledSums, SumsOfRole, Values, adds_up, instant_values, is_not_zero};
use super::line_labels::LineLabels;
use super::proven_part::{
    aliases_of, belongs_to_other_owners, candidate, names_noncontrolling_owners,
    names_other_owners, own_line,
};
use super::taxonomy::Taxonomy;
use super::taxonomy::reference::CalculationArc;
use super::taxonomy::registry::Registry;

/// The liabilities that can stand next to the equity of the parent in the sum of the balance sheet.
const LIABILITIES: [CanonicalElementKind; 3] = [
    BalanceSheetConcept::Liabilities.element(),
    BalanceSheetConcept::CurrentLiabilities.element(),
    BalanceSheetConcept::NonCurrentLiabilities.element(),
];

/// The texts in the name of a line that is no equity of the parent, in lowercase.
const NO_EQUITY: [&str; 3] = ["debt", "liabilit", "temporary"];

/// Adds one candidate of the equity of the parent for each instant in which `sums`, the calculation linkbase of the
/// filer, proves a line that the filer named itself.
///
/// `labels` holds the labels of the totals and lines of `sums`. Only instants without dimensions count. An instant with a candidate of the equity of the parent, blocked or not,
/// stays as it is. The line passes if one role of the linkbase holds both of these sums, and the lines of each sum give
/// its filed value:
///
/// 1. A sum of the line adds the retained earnings with the weight 1. None of its lines with a value
///    names other owners, by its name or a label. None has a name of a debt, a liability, or temporary equity.
/// 2. A sum adds the line with the weight 1. Each other line with a value is a total of the liabilities or belongs to
///    other owners, such as "Preferred stock of subsidiary". So treasury stock or preferred stock of the parent next to
///    the line stops the rule, because the line is then only a part of the equity.
///
/// A line whose name or label holds a stop word of the net income, such as "redemption", also stops test 2. So a
/// redeemable interest "at redemption value" next to the line gives no value.
///
/// A filer can report its common stock only per class of shares. Then a line of the first sum has no value without dimensions, and
/// the lines cannot give the filed value. In that case, only the second sum must give its filed value, and these conditions hold:
///
/// - Each other line of the first sum has one value, and the retained earnings are one of them.
/// - The checks for other owners, a debt, a liability, and temporary equity also cover each line without a value.
/// - The second sum adds a noncontrolling interest with the weight 1 and a value other than zero. Its name or a label says
///   noncontrolling or minority, and it is no debt, liability, or temporary equity. So the line does not hold this interest.
///
/// For example, Full Truck Alliance has such a line.
///
/// If two lines pass, neither counts. The candidate has the confidence
/// [`Confidence::Synonym`](super::confidence::Confidence::Synonym). Its rule is the part rule with the kind
/// [`RuleId::PROVEN_PART_KIND`](super::rule::RuleId::PROVEN_PART_KIND).
#[must_use]
pub fn add_parent_equity(
    resolved: FilingCandidates,
    copies: &Copies<'_>,
    sums: &[CalculationArc],
    labels: &LineLabels,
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
        for plugin in plugins(copies, registry) {
            let (Some(whole), Some(retained)) = (
                aliases_of(
                    plugin,
                    BalanceSheetConcept::EquityAttributableToParent.element(),
                ),
                aliases_of(plugin, BalanceSheetConcept::RetainedEarnings.element()),
            ) else {
                continue;
            };
            let lines = Lines {
                retained_earnings: &retained.concepts,
                liabilities: liabilities_of(plugin),
                labels,
            };
            let found = instants.iter().filter_map(|(key, values)| {
                let (line, reported) = own_line(registry, values, |line| {
                    sums.by_role
                        .values()
                        .any(|role| lines.prove_parent_equity(line, role, values))
                })?;
                candidate(plugin, whole, key, line, reported)
            });
            candidates.extend(found.filter(|candidate| taken.insert(candidate.series_key())));
        }
    }
    FilingCandidates {
        candidates,
        findings,
    }
}

/// Returns the concepts of [`LIABILITIES`].
fn liabilities_of(plugin: &dyn Taxonomy) -> Vec<&ConceptName> {
    LIABILITIES
        .into_iter()
        .filter_map(|element| aliases_of(plugin, element))
        .flat_map(|aliases| &aliases.concepts)
        .collect()
}

/// The lines of the balance sheet that tell the equity of the parent from other sums.
struct Lines<'a> {
    retained_earnings: &'a [ConceptName],
    liabilities: Vec<&'a ConceptName>,
    labels: &'a LineLabels,
}

impl Lines<'_> {
    /// Returns `true` if `line` passes both tests of [`add_parent_equity`] in `role`.
    fn prove_parent_equity(
        &self,
        line: &ConceptName,
        role: &SumsOfRole<'_>,
        values: &Values<'_>,
    ) -> bool {
        let Some(inside) = role.get(line) else {
            return false;
        };
        let is_equity = inside
            .iter()
            .any(|arc| self.retained_earnings.contains(&arc.child) && arc.weight.is_one())
            && !inside.iter().any(|arc| {
                is_not_zero(&arc.child, values)
                    && (names_other_owners(&arc.child, self.labels) || is_no_equity(&arc.child))
            });
        let gives_its_value = adds_up(line, inside, values);
        is_equity
            && (gives_its_value || self.lacks_only_values_of_the_parent(inside, values))
            && role.iter().any(|(total, arcs)| {
                self.has_only_others_next_to(line, total, arcs, values)
                    && (gives_its_value
                        || self.has_noncontrolling_interest_next_to(line, arcs, values))
            })
    }

    /// Returns `true` if at least one line of `arcs` has no value, and each other line, the retained earnings included, has one. A line
    /// without a value must not name other owners, a debt, a liability, or temporary equity.
    fn lacks_only_values_of_the_parent(
        &self,
        arcs: &[&CalculationArc],
        values: &Values<'_>,
    ) -> bool {
        let (filed, missing): (Vec<_>, Vec<_>) = arcs
            .iter()
            .map(|arc| &arc.child)
            .partition(|child| values.contains_key(child));
        !missing.is_empty()
            && filed
                .iter()
                .any(|child| self.retained_earnings.contains(child))
            && filed
                .iter()
                .all(|child| values.get(child).is_some_and(Option::is_some))
            && !missing
                .iter()
                .any(|child| names_other_owners(child, self.labels) || is_no_equity(child))
    }

    /// Returns `true` if `arcs` add a noncontrolling interest next to `line`, with the weight 1 and a value other than zero. A name or a
    /// label of the interest must say so. A debt, a liability, or temporary equity does not count. If the sum subtracts the interest,
    /// `line` holds it.
    fn has_noncontrolling_interest_next_to(
        &self,
        line: &ConceptName,
        arcs: &[&CalculationArc],
        values: &Values<'_>,
    ) -> bool {
        arcs.iter()
            .filter(|arc| arc.child != *line && arc.weight.is_one())
            .map(|arc| &arc.child)
            .any(|other| {
                is_not_zero(other, values)
                    && names_noncontrolling_owners(other, self.labels)
                    && !is_no_equity(other)
            })
    }

    /// Returns `true` if `arcs`, the lines of `total`, pass test 2 of [`add_parent_equity`] for `line`.
    fn has_only_others_next_to(
        &self,
        line: &ConceptName,
        total: &ConceptName,
        arcs: &[&CalculationArc],
        values: &Values<'_>,
    ) -> bool {
        arcs.iter()
            .any(|arc| arc.child == *line && arc.weight.is_one())
            && arcs
                .iter()
                .map(|arc| &arc.child)
                .filter(|other| *other != line && is_not_zero(other, values))
                .all(|other| {
                    self.liabilities.contains(&other) || belongs_to_other_owners(other, self.labels)
                })
            && adds_up(total, arcs, values)
    }
}

/// Returns `true` if the name of `line` holds a text of [`NO_EQUITY`].
fn is_no_equity(line: &ConceptName) -> bool {
    let name = line.local_name().to_lowercase();
    NO_EQUITY.iter().any(|text| name.contains(text))
}

#[cfg(test)]
mod tests {
    use bigdecimal::BigDecimal;
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::alias::resolve_aliases;
    use crate::core::candidate::CandidateValue;
    use crate::core::concept::NamespaceFamily;
    use crate::core::dedup::more_precise;
    use crate::core::fact::AsIsFact;
    use crate::core::period::Period;
    use crate::tests::fixtures::sample_fact::{date, fact, source};
    use crate::us_gaap::UsGaap;

    /// The line that the filer named itself.
    const OWN: &str = "wec:TotalCommonShareholdersEquity";
    const SECOND: &str = "wec:EquityBeforeCapital";
    const RETAINED: &str = "RetainedEarningsAccumulatedDeficit";
    const CAPITAL: &str = "AdditionalPaidInCapitalCommonStock";
    const STOCK: &str = "CommonStockValue";
    const TREASURY: &str = "TreasuryStockCommonValue";
    const PREFERRED: &str = "PreferredStockValue";
    const MINORITY: &str = "MinorityInterest";
    const LIABILITIES: &str = "Liabilities";
    const BALANCE: &str = "LiabilitiesAndStockholdersEquity";
    const TOTAL_EQUITY: &str =
        "StockholdersEquityIncludingPortionAttributableToNoncontrollingInterest";
    const PROVEN: &str = "us-gaap/proven-part/equity-attributable-to-parent@1";

    fn concept(name: &str) -> ConceptName {
        let (prefix, name) = name.split_once(':').unwrap_or(("us-gaap", name));
        let family = NamespaceFamily::new(prefix)
            .expect("Given a hardcoded prefix, the creation should always succeed");
        ConceptName::new(family, name)
            .expect("Given a hardcoded local name, the creation should always succeed")
    }

    /// Returns the value in million USD and the rule of each candidate of the equity of the parent. A fact is a concept
    /// and a value in million USD. A sum is a parent, a child, and a weight. A label is a concept and its text.
    fn parent_equity(
        facts: &[(&str, i64)],
        sums: &[(&str, &str, i64)],
        labels: &[(&str, &str)],
    ) -> Vec<(BigDecimal, String)> {
        let arcs: Vec<CalculationArc> = sums
            .iter()
            .map(|(parent, child, weight)| arc("BalanceSheet", parent, child, *weight))
            .collect();
        parent_equity_of(facts, &arcs, labels)
    }

    fn arc(role: &str, parent: &str, child: &str, weight: i64) -> CalculationArc {
        CalculationArc {
            role: role.to_string(),
            parent: concept(parent),
            child: concept(child),
            weight: BigDecimal::from(weight),
        }
    }

    /// Returns the same as [`parent_equity`] for the sums `arcs`.
    fn parent_equity_of(
        facts: &[(&str, i64)],
        arcs: &[CalculationArc],
        labels: &[(&str, &str)],
    ) -> Vec<(BigDecimal, String)> {
        let filing = source("0000783325-26-000018", date(2026, 2, 20));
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
        let labels: LineLabels = labels
            .iter()
            .map(|(line, label)| (concept(line), (*label).to_string()))
            .collect();
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in, the creation should always succeed");
        let copies = more_precise(&facts);
        let resolved = resolve_aliases(&copies, &registry);
        add_parent_equity(resolved, &copies, arcs, &labels, &registry)
            .candidates
            .into_iter()
            .filter(|candidate| {
                candidate.concept == BalanceSheetConcept::EquityAttributableToParent.element()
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
    fn should_give_the_line_of_the_filer_when_only_liabilities_and_other_owners_stand_next_to_it() {
        let facts = [
            (OWN, 13614),
            (RETAINED, 8490),
            (CAPITAL, 5124),
            (LIABILITIES, 37465),
            (PREFERRED, 30),
            (MINORITY, 409),
            (BALANCE, 51518),
        ];
        let sums = [
            (OWN, RETAINED, 1),
            (OWN, CAPITAL, 1),
            (BALANCE, LIABILITIES, 1),
            (BALANCE, OWN, 1),
            (BALANCE, PREFERRED, 1),
            (BALANCE, MINORITY, 1),
        ];
        let labels = [(PREFERRED, "Preferred stock of subsidiary")];

        let expected_result = vec![(BigDecimal::from(13614), PROVEN.to_string())];

        let result = parent_equity(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_line_of_the_filer_when_the_total_equity_adds_only_other_owners() {
        let facts = [
            (OWN, 100),
            (RETAINED, 60),
            (CAPITAL, 40),
            (MINORITY, 10),
            (TOTAL_EQUITY, 110),
        ];
        let sums = [
            (OWN, RETAINED, 1),
            (OWN, CAPITAL, 1),
            (TOTAL_EQUITY, OWN, 1),
            (TOTAL_EQUITY, MINORITY, 1),
        ];
        let labels = [];

        let expected_result = vec![(BigDecimal::from(100), PROVEN.to_string())];

        let result = parent_equity(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_line_of_the_filer_when_the_common_stock_has_no_value() {
        let facts = [
            (OWN, 100),
            (RETAINED, 60),
            (MINORITY, 10),
            (TOTAL_EQUITY, 110),
        ];
        let sums = [
            (OWN, RETAINED, 1),
            (OWN, STOCK, 1),
            (TOTAL_EQUITY, OWN, 1),
            (TOTAL_EQUITY, MINORITY, 1),
        ];
        let labels = [];

        let expected_result = vec![(BigDecimal::from(100), PROVEN.to_string())];

        let result = parent_equity(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_equity_when_a_line_without_a_value_belongs_to_other_owners() {
        let facts = [
            (OWN, 100),
            (RETAINED, 60),
            (MINORITY, 10),
            (TOTAL_EQUITY, 110),
        ];
        let sums = [
            (OWN, RETAINED, 1),
            (OWN, "NoncontrollingInterestInJointVentures", 1),
            (TOTAL_EQUITY, OWN, 1),
            (TOTAL_EQUITY, MINORITY, 1),
        ];
        let labels = [];

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_equity(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_equity_when_the_label_of_a_line_without_a_value_names_other_owners() {
        let facts = [
            (OWN, 100),
            (RETAINED, 60),
            (MINORITY, 10),
            (TOTAL_EQUITY, 110),
        ];
        let sums = [
            (OWN, RETAINED, 1),
            (OWN, PREFERRED, 1),
            (TOTAL_EQUITY, OWN, 1),
            (TOTAL_EQUITY, MINORITY, 1),
        ];
        let labels = [(PREFERRED, "Preferred stock of subsidiary")];

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_equity(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_equity_when_a_line_without_a_value_is_a_debt() {
        let facts = [
            (OWN, 100),
            (RETAINED, 60),
            (MINORITY, 10),
            (TOTAL_EQUITY, 110),
        ];
        let sums = [
            (OWN, RETAINED, 1),
            (OWN, "LongTermDebt", 1),
            (TOTAL_EQUITY, OWN, 1),
            (TOTAL_EQUITY, MINORITY, 1),
        ];
        let labels = [];

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_equity(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_equity_when_a_line_has_no_value_and_the_total_equity_has_another_value() {
        let facts = [
            (OWN, 100),
            (RETAINED, 60),
            (MINORITY, 10),
            (TOTAL_EQUITY, 120),
        ];
        let sums = [
            (OWN, RETAINED, 1),
            (OWN, STOCK, 1),
            (TOTAL_EQUITY, OWN, 1),
            (TOTAL_EQUITY, MINORITY, 1),
        ];
        let labels = [];

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_equity(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_equity_when_one_line_has_no_value_and_another_has_two_values() {
        let facts = [
            (OWN, 100),
            (RETAINED, 60),
            (MINORITY, 10),
            (TOTAL_EQUITY, 110),
            (CAPITAL, 30),
            (CAPITAL, 35),
        ];
        let sums = [
            (OWN, RETAINED, 1),
            (OWN, CAPITAL, 1),
            (OWN, STOCK, 1),
            (TOTAL_EQUITY, OWN, 1),
            (TOTAL_EQUITY, MINORITY, 1),
        ];
        let labels = [];

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_equity(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_equity_when_a_line_has_no_value_and_no_other_owners_stand_next_to_the_line() {
        let facts = [
            (OWN, 110),
            (RETAINED, 100),
            (MINORITY, 10),
            (LIABILITIES, 50),
            (BALANCE, 160),
        ];
        let sums = [
            (OWN, RETAINED, 1),
            (OWN, PREFERRED, 1),
            (BALANCE, LIABILITIES, 1),
            (BALANCE, OWN, 1),
        ];
        let labels = [];

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_equity(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_equity_when_a_line_has_no_value_and_only_the_label_of_the_line_names_noncontrolling_interests()
     {
        let facts = [
            (OWN, 110),
            (RETAINED, 100),
            (MINORITY, 10),
            (LIABILITIES, 50),
            (BALANCE, 160),
        ];
        let sums = [
            (OWN, RETAINED, 1),
            (OWN, PREFERRED, 1),
            (BALANCE, LIABILITIES, 1),
            (BALANCE, OWN, 1),
        ];
        let labels = [(OWN, "Total equity before noncontrolling interests")];

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_equity(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_equity_when_a_line_has_no_value_and_only_the_label_of_the_liabilities_names_noncontrolling_interests()
     {
        let facts = [
            (OWN, 110),
            (RETAINED, 100),
            (MINORITY, 10),
            (LIABILITIES, 50),
            (BALANCE, 160),
        ];
        let sums = [
            (OWN, RETAINED, 1),
            (OWN, PREFERRED, 1),
            (BALANCE, LIABILITIES, 1),
            (BALANCE, OWN, 1),
        ];
        let labels = [(
            LIABILITIES,
            "Total liabilities without noncontrolling interests",
        )];

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_equity(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_equity_when_a_line_has_no_value_and_only_a_debt_of_a_subsidiary_stands_next_to_the_line()
     {
        let notes = "abc:NotesPayableOfSubsidiary";
        let facts = [
            (OWN, 110),
            (RETAINED, 100),
            (MINORITY, 10),
            (notes, 50),
            (BALANCE, 160),
        ];
        let sums = [
            (OWN, RETAINED, 1),
            (OWN, PREFERRED, 1),
            (BALANCE, notes, 1),
            (BALANCE, OWN, 1),
        ];
        let labels = [];

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_equity(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_equity_when_the_retained_earnings_have_no_value() {
        let facts = [
            (OWN, 100),
            (CAPITAL, 60),
            (MINORITY, 10),
            (TOTAL_EQUITY, 110),
        ];
        let sums = [
            (OWN, RETAINED, 1),
            (OWN, CAPITAL, 1),
            (TOTAL_EQUITY, OWN, 1),
            (TOTAL_EQUITY, MINORITY, 1),
        ];
        let labels = [];

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_equity(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_line_of_the_filer_when_every_line_has_a_value_and_no_other_owners_exist() {
        let facts = [
            (OWN, 100),
            (RETAINED, 60),
            (CAPITAL, 40),
            (LIABILITIES, 50),
            (BALANCE, 150),
        ];
        let sums = [
            (OWN, RETAINED, 1),
            (OWN, CAPITAL, 1),
            (BALANCE, LIABILITIES, 1),
            (BALANCE, OWN, 1),
        ];
        let labels = [];

        let expected_result = vec![(BigDecimal::from(100), PROVEN.to_string())];

        let result = parent_equity(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_equity_when_a_line_has_no_value_and_the_other_owners_have_zero() {
        let facts = [
            (OWN, 110),
            (RETAINED, 100),
            (MINORITY, 0),
            (TOTAL_EQUITY, 110),
        ];
        let sums = [
            (OWN, RETAINED, 1),
            (OWN, STOCK, 1),
            (TOTAL_EQUITY, OWN, 1),
            (TOTAL_EQUITY, MINORITY, 1),
        ];
        let labels = [];

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_equity(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_equity_when_a_line_has_no_value_and_the_sum_subtracts_the_other_owners() {
        let facts = [(OWN, 110), (RETAINED, 100), (MINORITY, 10), (SECOND, 100)];
        let sums = [
            (OWN, RETAINED, 1),
            (OWN, PREFERRED, 1),
            (SECOND, OWN, 1),
            (SECOND, MINORITY, -1),
        ];
        let labels = [];

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_equity(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_equity_when_the_preferred_stock_belongs_to_the_parent() {
        let facts = [
            (OWN, 13614),
            (RETAINED, 8490),
            (CAPITAL, 5124),
            (LIABILITIES, 37465),
            (PREFERRED, 30),
            (MINORITY, 409),
            (BALANCE, 51518),
        ];
        let sums = [
            (OWN, RETAINED, 1),
            (OWN, CAPITAL, 1),
            (BALANCE, LIABILITIES, 1),
            (BALANCE, OWN, 1),
            (BALANCE, PREFERRED, 1),
            (BALANCE, MINORITY, 1),
        ];
        let labels = [(PREFERRED, "Preferred stock")];

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_equity(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_equity_when_treasury_stock_stands_next_to_the_line() {
        let facts = [
            (OWN, 100),
            (RETAINED, 60),
            (CAPITAL, 40),
            (TREASURY, 30),
            (TOTAL_EQUITY, 70),
        ];
        let sums = [
            (OWN, RETAINED, 1),
            (OWN, CAPITAL, 1),
            (TOTAL_EQUITY, OWN, 1),
            (TOTAL_EQUITY, TREASURY, -1),
        ];
        let labels = [];

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_equity(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_equity_when_the_line_holds_the_share_of_other_owners() {
        let facts = [
            (OWN, 110),
            (RETAINED, 100),
            (MINORITY, 10),
            (LIABILITIES, 50),
            (BALANCE, 160),
        ];
        let sums = [
            (OWN, RETAINED, 1),
            (OWN, MINORITY, 1),
            (BALANCE, LIABILITIES, 1),
            (BALANCE, OWN, 1),
        ];
        let labels = [];

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_equity(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_equity_when_the_line_holds_no_retained_earnings() {
        let facts = [(OWN, 40), (CAPITAL, 40), (LIABILITIES, 50), (BALANCE, 90)];
        let sums = [
            (OWN, CAPITAL, 1),
            (BALANCE, LIABILITIES, 1),
            (BALANCE, OWN, 1),
        ];
        let labels = [];

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_equity(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_equity_when_the_lines_do_not_give_the_value_of_the_line() {
        let facts = [
            (OWN, 13614),
            (RETAINED, 8000),
            (CAPITAL, 5124),
            (LIABILITIES, 37465),
            (PREFERRED, 30),
            (MINORITY, 409),
            (BALANCE, 51518),
        ];
        let sums = [
            (OWN, RETAINED, 1),
            (OWN, CAPITAL, 1),
            (BALANCE, LIABILITIES, 1),
            (BALANCE, OWN, 1),
            (BALANCE, PREFERRED, 1),
            (BALANCE, MINORITY, 1),
        ];
        let labels = [(PREFERRED, "Preferred stock of subsidiary")];

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_equity(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_equity_when_the_lines_do_not_give_the_total_of_the_balance_sheet() {
        let facts = [
            (OWN, 13614),
            (RETAINED, 8490),
            (CAPITAL, 5124),
            (LIABILITIES, 37465),
            (PREFERRED, 30),
            (MINORITY, 409),
            (BALANCE, 51000),
        ];
        let sums = [
            (OWN, RETAINED, 1),
            (OWN, CAPITAL, 1),
            (BALANCE, LIABILITIES, 1),
            (BALANCE, OWN, 1),
            (BALANCE, PREFERRED, 1),
            (BALANCE, MINORITY, 1),
        ];
        let labels = [(PREFERRED, "Preferred stock of subsidiary")];

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_equity(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_equity_when_no_sum_adds_the_line() {
        let facts = [(OWN, 100), (RETAINED, 60), (CAPITAL, 40)];
        let sums = [(OWN, RETAINED, 1), (OWN, CAPITAL, 1)];
        let labels = [];

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_equity(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_equity_when_two_lines_of_the_filer_pass() {
        let facts = [
            (OWN, 100),
            (RETAINED, 60),
            (CAPITAL, 40),
            (SECOND, 60),
            (LIABILITIES, 50),
            (BALANCE, 150),
            (TOTAL_EQUITY, 60),
        ];
        let sums = [
            (OWN, RETAINED, 1),
            (OWN, CAPITAL, 1),
            (BALANCE, LIABILITIES, 1),
            (BALANCE, OWN, 1),
            (SECOND, RETAINED, 1),
            (TOTAL_EQUITY, SECOND, 1),
        ];
        let labels = [];

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_equity(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_equity_when_the_line_is_an_element_of_us_gaap() {
        let facts = [
            ("MembersEquity", 100),
            (RETAINED, 60),
            (CAPITAL, 40),
            (LIABILITIES, 50),
            (BALANCE, 150),
        ];
        let sums = [
            ("MembersEquity", RETAINED, 1),
            ("MembersEquity", CAPITAL, 1),
            (BALANCE, LIABILITIES, 1),
            (BALANCE, "MembersEquity", 1),
        ];
        let labels = [];

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_equity(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_equity_when_the_filing_also_has_a_line_of_the_filer() {
        let facts = [
            (OWN, 13614),
            (RETAINED, 8490),
            (CAPITAL, 5124),
            (LIABILITIES, 37465),
            (PREFERRED, 30),
            (MINORITY, 409),
            (BALANCE, 51518),
            ("StockholdersEquity", 13000),
        ];
        let sums = [
            (OWN, RETAINED, 1),
            (OWN, CAPITAL, 1),
            (BALANCE, LIABILITIES, 1),
            (BALANCE, OWN, 1),
            (BALANCE, PREFERRED, 1),
            (BALANCE, MINORITY, 1),
        ];
        let labels = [(PREFERRED, "Preferred stock of subsidiary")];

        let expected_result = vec![(
            BigDecimal::from(13000),
            "us-gaap/alias/equity-attributable-to-parent@1".to_string(),
        )];

        let result = parent_equity(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_equity_when_the_line_holds_preferred_units_of_other_owners() {
        let facts = [
            (OWN, 110),
            (RETAINED, 100),
            ("MinorityInterestInPreferredUnitHolders", 10),
            (LIABILITIES, 50),
            (BALANCE, 160),
        ];
        let sums = [
            (OWN, RETAINED, 1),
            (OWN, "MinorityInterestInPreferredUnitHolders", 1),
            (BALANCE, LIABILITIES, 1),
            (BALANCE, OWN, 1),
        ];
        let labels = [];

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_equity(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_equity_when_the_line_holds_debt() {
        let facts = [
            (OWN, 110),
            (RETAINED, 100),
            ("LongTermDebtNoncurrent", 10),
            (LIABILITIES, 50),
            (BALANCE, 160),
        ];
        let sums = [
            (OWN, RETAINED, 1),
            (OWN, "LongTermDebtNoncurrent", 1),
            (BALANCE, LIABILITIES, 1),
            (BALANCE, OWN, 1),
        ];
        let labels = [];

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_equity(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_equity_when_the_line_holds_a_liability() {
        let facts = [
            (OWN, 110),
            (RETAINED, 100),
            ("OtherLiabilitiesNoncurrent", 10),
            (LIABILITIES, 50),
            (BALANCE, 160),
        ];
        let sums = [
            (OWN, RETAINED, 1),
            (OWN, "OtherLiabilitiesNoncurrent", 1),
            (BALANCE, LIABILITIES, 1),
            (BALANCE, OWN, 1),
        ];
        let labels = [];

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_equity(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_equity_when_the_line_holds_temporary_equity() {
        let facts = [
            (OWN, 110),
            (RETAINED, 100),
            ("TemporaryEquityCarryingAmount", 10),
            (LIABILITIES, 50),
            (BALANCE, 160),
        ];
        let sums = [
            (OWN, RETAINED, 1),
            (OWN, "TemporaryEquityCarryingAmount", 1),
            (BALANCE, LIABILITIES, 1),
            (BALANCE, OWN, 1),
        ];
        let labels = [];

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_equity(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_equity_when_the_label_of_a_line_inside_names_other_owners() {
        let facts = [
            (OWN, 110),
            (RETAINED, 100),
            ("abc:Units", 10),
            (LIABILITIES, 50),
            (BALANCE, 160),
        ];
        let sums = [
            (OWN, RETAINED, 1),
            (OWN, "abc:Units", 1),
            (BALANCE, LIABILITIES, 1),
            (BALANCE, OWN, 1),
        ];
        let labels = [(
            "abc:Units",
            "Redeemable noncontrolling interest, at redemption value",
        )];

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_equity(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_equity_when_the_filed_equity_has_two_values() {
        let facts = [
            (OWN, 100),
            (RETAINED, 60),
            (CAPITAL, 40),
            (LIABILITIES, 50),
            (BALANCE, 150),
            ("StockholdersEquity", 90),
            ("StockholdersEquity", 95),
        ];
        let sums = [
            (OWN, RETAINED, 1),
            (OWN, CAPITAL, 1),
            (BALANCE, LIABILITIES, 1),
            (BALANCE, OWN, 1),
        ];
        let labels = [];

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_equity(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_equity_when_the_two_sums_stand_in_two_roles() {
        let facts = [
            (OWN, 100),
            (RETAINED, 60),
            (CAPITAL, 40),
            (LIABILITIES, 50),
            (BALANCE, 150),
        ];
        let sums = [
            arc("BalanceSheet", BALANCE, LIABILITIES, 1),
            arc("BalanceSheet", BALANCE, OWN, 1),
            arc("Equity", OWN, RETAINED, 1),
            arc("Equity", OWN, CAPITAL, 1),
        ];
        let labels = [];

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_equity_of(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }
}

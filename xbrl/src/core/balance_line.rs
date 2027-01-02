//! # Balance Line
//!
//! Provides [`add_balance_lines`], which takes a line of the balance sheet as a standard concept, although the filer
//! reports it with another element.
//!
//! The rules come from [`BalanceLineRules::balance_line_rules`], so this module names no concept of a taxonomy.

use std::collections::BTreeSet;
use std::iter;

use bigdecimal::{BigDecimal, One, Signed, Zero};

use super::alias::FilingCandidates;
use super::candidate::{Candidate, CandidateValue, SeriesKey};
use super::concept::ConceptName;
use super::confidence::Confidence;
use super::dedup::Copies;
use super::fact::{AsIsFact, Dimensions, FactValue};
use super::filed_sum::{
    FiledSums, PeriodKey, Reported, SumsOfRole, Values, adds_up, half_unit, instant_values,
    is_not_zero,
};
use super::filing::EntityId;
use super::line_labels::LineLabels;
use super::line_sum::lowest_decimals;
use super::period::Period;
use super::proven_part::words_of;
use super::scope::Scope;
use super::taxonomy::balance_line::{BalanceLineRule, BalanceLineRules};
use super::taxonomy::reference::CalculationArc;
use super::taxonomy::registry::Registry;

/// The words of a label that names a period. Such a label belongs to the cash flow statement.
const PERIOD_WORDS: [&str; 13] = [
    "balance",
    "begin",
    "beginning",
    "closing",
    "end",
    "ending",
    "month",
    "months",
    "opening",
    "period",
    "quarter",
    "start",
    "year",
];

/// The words of a label that names a date. A label of the balance sheet names one only next to the extra amount.
const MONTHS: [&str; 24] = [
    "jan",
    "january",
    "feb",
    "february",
    "mar",
    "march",
    "apr",
    "april",
    "may",
    "jun",
    "june",
    "jul",
    "july",
    "aug",
    "august",
    "sep",
    "sept",
    "september",
    "oct",
    "october",
    "nov",
    "november",
    "dec",
    "december",
];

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
/// # Filings That Report an Extra Amount
///
/// If test 3 fails, the rule needs to know if the line holds the extra amount. One of these cases must hold:
///
/// 1. The line of tests 1 and 2 has a label in `labels` that names the standard concept without the extra amount, for example
///    `Cash and cash equivalents`. The line counts as it is, unless its value is one of the extra amounts. A label that names a
///    period, or a date without the extra amount, belongs to the cash flow statement and says nothing.
/// 2. Each of its labels names the extra amount, and the filing reports exactly one extra amount for the instant. The value is
///    the line less this amount. Each element that reports this amount must be one of [`BalanceLineRule::extras_of_line`].
///    If a sum adds the amount to a total other than a wider element or another extra amount, it is a line of its own, and the
///    instant gets no value.
/// 3. The only cash line has another element, and the line and the extra amount add up to a wider element, within the
///    rounding. The line must be smaller than the wider element, because an equal line can hold the extra amount. The extra amount is the sum of all filed ones. If the largest one is the sum of the others, it counts alone. For
///    example, Chevron reports 6,293 million USD of cash and two amounts of restricted cash, together 7,285. The line counts
///    as it is.
///
/// A value of case 2 has the confidence [`Confidence::Computed`] and the rule [`BalanceLineRule::net_rule`]. A value of case
/// 2 or 3 has no scope, because the filing shows that it leaves the extra amount out.
///
/// # Candidate
///
/// Any other candidate has the confidence [`Confidence::Synonym`], the rule [`BalanceLineRule::rule`], and the scope
/// [`BalanceLineRule::scope`]. So [`newest_filing`](super::dedup::newest_filing) prefers a filed total without a scope
/// of an older filing. A narrow part or a line total of an older filing gives way to the candidate.
#[must_use]
pub fn add_balance_lines(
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
        for plugin in registry.attached_balance_line_rules() {
            for rule in plugin.balance_line_rules() {
                let holders = holders_of_extra(copies, rule, |_| true);
                let found = instants.iter().filter_map(|(key, values)| {
                    let line = if holders.contains(&key.entity) {
                        line_next_to_extra(rule, &sums, values, labels)
                    } else {
                        balance_line(rule, &sums, values)
                    }?;
                    Some(candidate(plugin, rule, key, &line))
                });
                candidates.extend(found.filter(|candidate| taken.insert(candidate.series_key())));
            }
        }
    }
    FilingCandidates {
        candidates,
        findings,
    }
}

/// Returns each entity that reports an extra amount of `rule` other than zero, or one with a conflict, at any instant. Only the
/// facts for which `counts` is true can show it.
pub(super) fn holders_of_extra<'a>(
    copies: &Copies<'a>,
    rule: &BalanceLineRule,
    counts: impl Fn(&AsIsFact) -> bool,
) -> BTreeSet<&'a EntityId> {
    let single = copies
        .facts
        .iter()
        .copied()
        .filter(|fact| matches!(&fact.value, FactValue::Numeric(value) if !value.is_zero()));
    let conflicts = copies.conflicts.iter().map(|ranks| ranks[0]);
    single
        .chain(conflicts)
        .filter(|fact| matches!(fact.context.period, Period::Instant { .. }))
        .filter(|fact| is_extra(&fact.concept, rule) && counts(fact))
        .map(|fact| &fact.context.entity)
        .collect()
}

/// Returns `true` if the name of `concept` contains [`BalanceLineRule::extra_word`] and has none of the ignored starts. The element
/// can also hold another amount, so case 2 of [`add_balance_lines`] subtracts only [`BalanceLineRule::extras_of_line`].
pub(super) fn is_extra(concept: &ConceptName, rule: &BalanceLineRule) -> bool {
    let name = concept.local_name();
    name.to_lowercase().contains(rule.extra_word)
        && !rule
            .ignored_starts
            .iter()
            .any(|start| name.starts_with(start))
}

/// A line of the balance sheet that gives the standard concept.
struct FoundLine<'a> {
    line: Reported<'a>,
    /// The filed extra amount that the value leaves out, if the line holds it.
    without: Option<Reported<'a>>,
    scope: Option<Scope>,
}

/// Returns the first line of `rule` that a sum of the balance sheet holds, or the only cash line, if it equals a wider
/// element.
fn balance_line<'a>(
    rule: &BalanceLineRule,
    sums: &FiledSums<'_>,
    values: &Values<'a>,
) -> Option<FoundLine<'a>> {
    let line = wider_line(rule, sums, values)
        .map(|(_, reported)| reported)
        .or_else(|| {
            wider_elements(rule, values).find_map(|(_, closing)| {
                only_lines(rule, sums, values).find(|line| line.value == closing.value)
            })
        })?;
    Some(FoundLine {
        line,
        without: None,
        scope: Some(rule.scope),
    })
}

/// Returns the line of a filing with an extra amount, by the three cases of [`add_balance_lines`].
fn line_next_to_extra<'a>(
    rule: &BalanceLineRule,
    sums: &FiledSums<'_>,
    values: &Values<'a>,
    labels: &LineLabels,
) -> Option<FoundLine<'a>> {
    let extras: Vec<Reported<'a>> = values
        .iter()
        .filter(|(concept, _)| is_extra(concept, rule))
        .map(|(_, reported)| *reported)
        .collect::<Option<_>>()?;
    let amounts: BTreeSet<&BigDecimal> = extras
        .iter()
        .map(|extra| extra.value)
        .filter(|value| !value.is_zero())
        .collect();
    let Some((element, line)) = wider_line(rule, sums, values) else {
        let all: BigDecimal = extras.iter().map(|extra| extra.value).sum();
        let largest = (*amounts.last()?).clone();
        let extra = if &all - &largest == largest {
            largest
        } else {
            all
        };
        let line = only_lines(rule, sums, values)
            .find(|line| gives_wider_element(line, &extra, &extras, rule, values))?;
        return Some(FoundLine {
            line,
            without: None,
            scope: None,
        });
    };
    match label_of_line(element, rule, labels)? {
        LineLabel::WithoutExtra => (!amounts.contains(line.value)).then_some(FoundLine {
            line,
            without: None,
            scope: Some(rule.scope),
        }),
        LineLabel::WithExtra => {
            let filed: Vec<Reported<'a>> = extras
                .into_iter()
                .filter(|extra| !extra.value.is_zero())
                .collect();
            let extra = *filed.first()?;
            let is_part = extra.value.is_positive() && extra.value < line.value;
            let is_known = amounts.len() == 1
                && filed.iter().map(|extra| &extra.fact.concept).all(|name| {
                    rule.extras_of_line.contains(name) && !is_own_line(name, rule, sums)
                });
            (is_known && is_part).then_some(FoundLine {
                line,
                without: Some(extra),
                scope: None,
            })
        }
    }
}

/// Returns `true` if a sum adds `extra` to a total other than a wider element or another extra amount. The amount of `extra` is
/// then a line of its own, next to the cash line.
fn is_own_line(extra: &ConceptName, rule: &BalanceLineRule, sums: &FiledSums<'_>) -> bool {
    sums.by_role.values().flatten().any(|(total, arcs)| {
        !rule.lines.contains(total)
            && !is_extra(total, rule)
            && arcs.iter().any(|arc| arc.child == *extra)
    })
}

/// Returns `true` if `line` and the amount `extra` of `extras` add up to a wider element of `rule`, within the rounding.
/// The line must be smaller than this element.
fn gives_wider_element(
    line: &Reported<'_>,
    extra: &BigDecimal,
    extras: &[Reported<'_>],
    rule: &BalanceLineRule,
    values: &Values<'_>,
) -> bool {
    wider_elements(rule, values).any(|(_, closing)| {
        let open = closing.value - line.value - extra;
        let rounding: BigDecimal = extras
            .iter()
            .chain([&closing, line])
            .map(|reported| half_unit(reported.fact.decimals))
            .sum();
        // A line that equals the wider element can hold the extra amount.
        line.value < closing.value && open.abs() <= rounding
    })
}

/// What the labels of a line say about the extra amount.
enum LineLabel {
    /// A label names the standard concept, but not the extra amount.
    WithoutExtra,
    /// Each label names the extra amount.
    WithExtra,
}

/// Returns what the labels of `line` say, or `None` if no label names a line of the balance sheet.
///
/// A label with a month and without the extra amount says nothing, for example `Cash at December 31` of the cash flow
/// statement. Regency Centers shows why the extra amount matters here. The label of its balance sheet is `Cash, cash
/// equivalents, and restricted cash, including $16,004 and $5,601 of restricted cash at December 31, 2025 and 2024`.
fn label_of_line(
    line: &ConceptName,
    rule: &BalanceLineRule,
    labels: &LineLabels,
) -> Option<LineLabel> {
    let names: Vec<String> = labels
        .of(line)
        .map(str::to_lowercase)
        .filter(|label| {
            let words = words_of(label);
            let has_one_of = |names: &[&str]| words.iter().any(|word| names.contains(word));
            label.contains(rule.word)
                && !has_one_of(&PERIOD_WORDS)
                && (has_one_of(&[rule.extra_label_word]) || !has_one_of(&MONTHS))
        })
        .collect();
    if names.is_empty() {
        None
    } else if names
        .iter()
        .all(|label| words_of(label).contains(&rule.extra_label_word))
    {
        Some(LineLabel::WithExtra)
    } else {
        Some(LineLabel::WithoutExtra)
    }
}

/// Returns each wider element of `rule` with a value, in priority order.
fn wider_elements<'r, 'a>(
    rule: &'r BalanceLineRule,
    values: &Values<'a>,
) -> impl Iterator<Item = (&'r ConceptName, Reported<'a>)> {
    rule.lines
        .iter()
        .filter_map(|line| Some((line, (*values.get(line)?)?)))
}

/// Returns the first wider element of `rule` that passes tests 1 and 2 of [`add_balance_lines`].
fn wider_line<'r, 'a>(
    rule: &'r BalanceLineRule,
    sums: &FiledSums<'_>,
    values: &Values<'a>,
) -> Option<(&'r ConceptName, Reported<'a>)> {
    wider_elements(rule, values).find(|(line, _)| {
        sums.by_role
            .values()
            .any(|role| is_line_of_a_total(line, rule, role, values))
    })
}

/// Returns the candidate that `line` gives.
fn candidate(
    plugin: &dyn BalanceLineRules,
    rule: &BalanceLineRule,
    key: &PeriodKey,
    line: &FoundLine<'_>,
) -> Candidate {
    let FoundLine {
        line: Reported { fact, value, .. },
        without,
        scope,
    } = *line;
    Candidate {
        source: fact.source.clone(),
        entity: key.entity.clone(),
        concept: rule.element,
        period: key.period,
        unit: key.unit.clone(),
        dimensions: Dimensions::default(),
        value: CandidateValue::Reported {
            value: without.map_or_else(|| value.clone(), |extra| value - extra.value),
            decimals: without.map_or(fact.decimals, |extra| lowest_decimals(&[fact, extra.fact])),
            confidence: if without.is_some() {
                Confidence::Computed
            } else {
                Confidence::Synonym
            },
        },
        rule: if without.is_some() {
            rule.net_rule.clone()
        } else {
            rule.rule.clone()
        },
        release: plugin.release().clone(),
        inputs: iter::once(fact)
            .chain(without.map(|extra| extra.fact))
            .map(AsIsFact::key)
            .collect(),
        scope,
    }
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

/// Returns the only cash line of each total of `rule` in each role of the linkbase, if its name has [`BalanceLineRule::word`].
/// A cash line has a value other than zero. It has this word in its name, or is one of [`BalanceLineRule::shares`]. A line
/// with only the extra amount does not count. The lines must give the filed value of the total.
fn only_lines<'a>(
    rule: &BalanceLineRule,
    sums: &FiledSums<'_>,
    values: &Values<'a>,
) -> impl Iterator<Item = Reported<'a>> {
    let has_word = |concept: &ConceptName| concept.local_name().to_lowercase().contains(rule.word);
    let is_cash_line = move |concept: &ConceptName| {
        (has_word(concept) || rule.shares.contains(concept))
            && !is_extra(concept, rule)
            && is_not_zero(concept, values)
    };
    sums.by_role
        .values()
        .flatten()
        .filter(|(total, arcs)| rule.totals.contains(total) && adds_up(total, arcs, values))
        .filter_map(move |(_, arcs)| {
            let mut lines = arcs.iter().filter(|arc| is_cash_line(&arc.child));
            let line = lines
                .next()
                .filter(|arc| arc.weight.is_one() && has_word(&arc.child))?;
            if lines.next().is_some() {
                return None;
            }
            *values.get(&line.child)?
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
    use crate::core::fact::Decimals;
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
        cash_with_labels(facts, sums, &[])
    }

    /// Returns each candidate of the cash that `facts` and `sums` give, if the wider element has `labels`.
    fn cash_with_labels(facts: &[AsIsFact], sums: &[(&str, &str)], labels: &[&str]) -> Vec<Cash> {
        cash_candidates(facts, sums, labels)
            .into_iter()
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

    /// Returns the candidates for the cash, when the wider element has `labels`.
    fn cash_candidates(
        facts: &[AsIsFact],
        sums: &[(&str, &str)],
        labels: &[&str],
    ) -> Vec<Candidate> {
        let labels = labels
            .iter()
            .map(|label| (concept(WIDER_CASH), (*label).to_owned()))
            .collect();
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in, the creation should always succeed")
            .with_balance_line_rules(&us_gaap)
            .expect("Given the rules of the one plug-in, the registry should always take them");
        let copies = more_precise(facts);
        let resolved = resolve_aliases(&copies, &registry);
        add_balance_lines(resolved, &copies, &arcs(sums), &labels, &registry)
            .candidates
            .into_iter()
            .filter(|candidate| {
                candidate.concept == BalanceSheetConcept::CashAndEquivalents.element()
            })
            .collect()
    }

    #[test]
    fn should_take_the_wider_element_when_it_is_a_line_of_the_current_assets() {
        // Celanese, 2025, 0001306830-26-000031. The receivables of the test stand for the other current assets.
        let facts = rows(&[(WIDER_CASH, 1263), (RECEIVABLES, 1000), (TOTAL, 2263)]);

        let expected_result = vec![(
            BigDecimal::from(1263),
            "us-gaap/balance-line/cash-and-equivalents@2".to_string(),
            Some(Scope::CanIncludeRestrictedCash),
        )];

        let result = cash(&facts, &SUMS);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_filing_reports_restricted_cash_and_the_line_has_no_label() {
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
    fn should_give_nothing_when_the_filing_reports_restricted_cash_at_another_instant_and_the_line_has_no_label()
     {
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
    fn should_give_nothing_when_a_member_reports_restricted_cash_and_the_line_has_no_label() {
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
    fn should_give_nothing_when_an_element_of_the_filer_reports_restricted_cash_and_the_line_has_no_label()
     {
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
            "us-gaap/balance-line/cash-and-equivalents@2".to_string(),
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
            "us-gaap/balance-line/cash-and-equivalents@2".to_string(),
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
            "us-gaap/balance-line/cash-and-equivalents@2".to_string(),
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
            "us-gaap/balance-line/cash-and-equivalents@2".to_string(),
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

    const RULE: &str = "us-gaap/balance-line/cash-and-equivalents@2";

    fn one(value: i64, scope: Option<Scope>) -> Vec<Cash> {
        vec![(BigDecimal::from(value), RULE.to_string(), scope)]
    }

    /// The cash line of V2X at the end of 2025, 0001601548-26-000015.
    fn facts_with_restricted_cash() -> Vec<AsIsFact> {
        rows(&[
            (WIDER_CASH, 369),
            (RECEIVABLES, 1000),
            (TOTAL, 1369),
            ("RestrictedCash", 3),
        ])
    }

    #[test]
    fn should_leave_the_restricted_cash_out_when_the_label_of_the_line_names_it() {
        let facts = facts_with_restricted_cash();
        let labels = [
            "Cash, cash equivalents and restricted cash",
            "Cash and cash equivalents at end of year",
        ];

        let expected_result = vec![(
            BigDecimal::from(366),
            "us-gaap/net-balance-line/cash-and-equivalents@1".to_string(),
            None,
        )];

        let result = cash_with_labels(&facts, &SUMS, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_whole_line_when_its_label_names_no_restricted_cash() {
        let facts = facts_with_restricted_cash();
        // Arthur J. Gallagher has such labels, 0001628280-26-008662.
        let labels = [
            "Cash and cash equivalents",
            "Cash, cash equivalents and restricted cash at end of period",
        ];

        let expected_result = one(369, Some(Scope::CanIncludeRestrictedCash));

        let result = cash_with_labels(&facts, &SUMS, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_each_label_names_a_period() {
        let facts = facts_with_restricted_cash();
        let labels = ["Cash and cash equivalents at end of year"];

        let expected_result: Vec<Cash> = vec![];

        let result = cash_with_labels(&facts, &SUMS, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_filing_reports_two_amounts_of_restricted_cash() {
        let mut facts = facts_with_restricted_cash();
        facts.extend(rows(&[("RestrictedCashCurrent", 2)]));
        let labels = ["Cash and restricted cash"];

        let expected_result: Vec<Cash> = vec![];

        let result = cash_with_labels(&facts, &SUMS, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_whole_line_is_restricted_cash() {
        let facts = rows(&[
            (WIDER_CASH, 210),
            (RECEIVABLES, 1000),
            (TOTAL, 1210),
            ("RestrictedCash", 210),
        ]);
        let labels = ["Cash and restricted cash"];

        let expected_result: Vec<Cash> = vec![];

        let result = cash_with_labels(&facts, &SUMS, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_another_cash_line_when_it_and_all_restricted_cash_give_the_wider_element() {
        // Chevron, 2025, 0000093410-26-000078.
        let line = "CashAndCashEquivalentsExcludingTimeDeposits";
        let facts = rows(&[
            (line, 6293),
            (RECEIVABLES, 1000),
            (TOTAL, 7293),
            (WIDER_CASH, 7285),
            ("RestrictedCashCurrent", 174),
            ("RestrictedCashNoncurrent", 818),
        ]);
        let sums = [(TOTAL, line), (TOTAL, RECEIVABLES)];

        let expected_result = one(6293, None);

        let result = cash(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_another_cash_line_and_the_restricted_cash_miss_the_wider_element() {
        let line = "CashAndCashEquivalentsExcludingTimeDeposits";
        let facts = rows(&[
            (line, 6293),
            (RECEIVABLES, 1000),
            (TOTAL, 7293),
            (WIDER_CASH, 7285),
            ("RestrictedCashCurrent", 174),
        ]);
        let sums = [(TOTAL, line), (TOTAL, RECEIVABLES)];

        let expected_result: Vec<Cash> = vec![];

        let result = cash(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    /// Popular, the quarter to 2026-06-30, 0000763901-26-000019. The money market amount alone fits, but the line also holds
    /// other restricted cash.
    #[test]
    fn should_give_nothing_when_only_a_smaller_one_of_the_restricted_amounts_fits() {
        let line = "CashAndDueFromBanksOfTheFiler";
        let facts = rows(&[
            (line, 365),
            (RECEIVABLES, 1000),
            (TOTAL, 1365),
            (WIDER_CASH, 375),
            ("RestrictedCashMoneyMarket", 10),
            ("RestrictedCashAndCashEquivalents", 68),
        ]);
        let sums = [(TOTAL, line), (TOTAL, RECEIVABLES)];

        let expected_result: Vec<Cash> = vec![];

        let result = cash(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_restricted_cash_is_a_line_of_its_own() {
        let restricted = "RestrictedCashCurrent";
        let facts = rows(&[
            (WIDER_CASH, 369),
            (RECEIVABLES, 1000),
            (restricted, 50),
            (TOTAL, 1419),
        ]);
        let sums = [
            (TOTAL, WIDER_CASH),
            (TOTAL, RECEIVABLES),
            (TOTAL, restricted),
        ];
        let labels = ["Cash and restricted cash"];

        let expected_result: Vec<Cash> = vec![];

        let result = cash_with_labels(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_the_restricted_cash_out_when_the_other_label_names_a_date() {
        let facts = facts_with_restricted_cash();
        let labels = [
            "Cash, cash equivalents and restricted cash",
            "Cash and cash equivalents at December 31",
        ];

        let expected_result = Some(BigDecimal::from(366));

        let result = cash_with_labels(&facts, &SUMS, &labels)
            .pop()
            .map(|(value, ..)| value);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_the_restricted_cash_out_when_the_label_that_names_it_has_a_date() {
        let facts = facts_with_restricted_cash();
        // Regency Centers has such a label, 0001193125-26-051668.
        let labels =
            ["Cash and restricted cash, including $3 of restricted cash at December 31, 2025"];

        let expected_result = Some(BigDecimal::from(366));

        let result = cash_with_labels(&facts, &SUMS, &labels)
            .pop()
            .map(|(value, ..)| value);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_the_restricted_cash_out_when_the_other_label_names_the_closing_balance() {
        let facts = facts_with_restricted_cash();
        let labels = [
            "Cash, cash equivalents and restricted cash",
            "Cash and cash equivalents, closing balance",
        ];

        let expected_result = Some(BigDecimal::from(366));

        let result = cash_with_labels(&facts, &SUMS, &labels)
            .pop()
            .map(|(value, ..)| value);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_whole_line_when_the_restricted_cash_has_another_instant() {
        let mut facts = facts_with_restricted_cash();
        facts[3].context.period = Period::Instant {
            end: date(2024, 12, 31),
        };
        let labels = ["Cash and cash equivalents"];

        let expected_result = one(369, Some(Scope::CanIncludeRestrictedCash));

        let result = cash_with_labels(&facts, &SUMS, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_whole_line_with_a_plain_label_is_restricted_cash() {
        let facts = rows(&[
            (WIDER_CASH, 210),
            (RECEIVABLES, 1000),
            (TOTAL, 1210),
            ("RestrictedCash", 210),
        ]);
        let labels = ["Cash and cash equivalents"];

        let expected_result: Vec<Cash> = vec![];

        let result = cash_with_labels(&facts, &SUMS, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_another_cash_line_when_one_restricted_amount_is_the_total_of_the_others() {
        let line = "CashAndCashEquivalentsExcludingTimeDeposits";
        let facts = rows(&[
            (line, 6293),
            (RECEIVABLES, 1000),
            (TOTAL, 7293),
            (WIDER_CASH, 7285),
            ("RestrictedCash", 992),
            ("RestrictedCashCurrent", 174),
            ("RestrictedCashNoncurrent", 818),
        ]);
        let sums = [(TOTAL, line), (TOTAL, RECEIVABLES)];

        let expected_result = one(6293, None);

        let result = cash(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_only_the_largest_restricted_amount_fits() {
        let line = "CashAndCashEquivalentsExcludingTimeDeposits";
        let facts = rows(&[
            (line, 365),
            (RECEIVABLES, 1000),
            (TOTAL, 1365),
            (WIDER_CASH, 433),
            ("RestrictedCashCurrent", 10),
            ("RestrictedCashNoncurrent", 68),
        ]);
        let sums = [(TOTAL, line), (TOTAL, RECEIVABLES)];

        let expected_result: Vec<Cash> = vec![];

        let result = cash(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_another_cash_line_when_the_restricted_cash_stands_next_to_it() {
        let line = "CashAndCashEquivalentsExcludingTimeDeposits";
        let restricted = "RestrictedCashCurrent";
        let facts = rows(&[
            (line, 365),
            (restricted, 10),
            (RECEIVABLES, 1000),
            (TOTAL, 1375),
            (WIDER_CASH, 375),
        ]);
        let sums = [(TOTAL, line), (TOTAL, restricted), (TOTAL, RECEIVABLES)];

        let expected_result = one(365, None);

        let result = cash(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_the_restricted_cash_out_when_a_sum_adds_it_to_the_wider_element() {
        let facts = facts_with_restricted_cash();
        let sums = [
            (TOTAL, WIDER_CASH),
            (TOTAL, RECEIVABLES),
            (WIDER_CASH, "RestrictedCash"),
        ];
        let labels = ["Cash and restricted cash"];

        let expected_result = Some(BigDecimal::from(366));

        let result = cash_with_labels(&facts, &sums, &labels)
            .pop()
            .map(|(value, ..)| value);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_the_restricted_cash_out_when_a_sum_adds_it_to_another_restricted_total() {
        let facts = rows(&[
            (WIDER_CASH, 369),
            (RECEIVABLES, 1000),
            (TOTAL, 1369),
            ("RestrictedCashCurrent", 3),
        ]);
        let sums = [
            (TOTAL, WIDER_CASH),
            (TOTAL, RECEIVABLES),
            ("RestrictedCash", "RestrictedCashCurrent"),
        ];
        let labels = ["Cash and restricted cash"];

        let expected_result = Some(BigDecimal::from(366));

        let result = cash_with_labels(&facts, &sums, &labels)
            .pop()
            .map(|(value, ..)| value);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_a_second_element_reports_the_same_line_of_its_own() {
        let restricted = "RestrictedCashCurrent";
        let facts = rows(&[
            (WIDER_CASH, 369),
            (RECEIVABLES, 1000),
            (restricted, 50),
            (TOTAL, 1419),
            ("RestrictedCash", 50),
        ]);
        let sums = [
            (TOTAL, WIDER_CASH),
            (TOTAL, RECEIVABLES),
            (TOTAL, restricted),
        ];
        let labels = ["Cash and restricted cash"];

        let expected_result: Option<BigDecimal> = None;

        let result = cash_with_labels(&facts, &sums, &labels)
            .pop()
            .map(|(value, ..)| value);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_element_reports_unrestricted_cash() {
        let facts = rows(&[
            (WIDER_CASH, 369),
            (RECEIVABLES, 1000),
            (TOTAL, 1369),
            ("UnrestrictedCashAndCashEquivalents", 366),
        ]);
        let labels = ["Cash and restricted cash"];

        let expected_result: Option<BigDecimal> = None;

        let result = cash_with_labels(&facts, &SUMS, &labels)
            .pop()
            .map(|(value, ..)| value);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_element_also_holds_investments() {
        let facts = rows(&[
            (WIDER_CASH, 369),
            (RECEIVABLES, 1000),
            (TOTAL, 1369),
            ("RestrictedCashAndInvestments", 50),
        ]);
        let labels = ["Cash and restricted cash"];

        let expected_result: Option<BigDecimal> = None;

        let result = cash_with_labels(&facts, &SUMS, &labels)
            .pop()
            .map(|(value, ..)| value);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_whole_line_when_its_label_names_unrestricted_cash() {
        let facts = facts_with_restricted_cash();
        let labels = ["Unrestricted cash and cash equivalents"];

        let expected_result = Some(BigDecimal::from(369));

        let result = cash_with_labels(&facts, &SUMS, &labels)
            .pop()
            .map(|(value, ..)| value);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_restricted_cash_is_noncurrent() {
        let facts = rows(&[
            (WIDER_CASH, 369),
            (RECEIVABLES, 1000),
            (TOTAL, 1369),
            ("RestrictedCashNoncurrent", 50),
        ]);
        let labels = ["Cash and restricted cash"];

        let expected_result: Vec<Cash> = vec![];

        let result = cash_with_labels(&facts, &SUMS, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_restricted_cash_has_an_element_with_securities() {
        let facts = rows(&[
            (WIDER_CASH, 369),
            (RECEIVABLES, 1000),
            (TOTAL, 1369),
            ("RestrictedCashAndMarketableSecurities", 50),
        ]);
        let labels = ["Cash and restricted cash"];

        let expected_result: Vec<Cash> = vec![];

        let result = cash_with_labels(&facts, &SUMS, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_restricted_cash_has_an_element_with_the_cash_of_some_entities()
    {
        let facts = rows(&[
            (WIDER_CASH, 369),
            (RECEIVABLES, 1000),
            (TOTAL, 1369),
            (
                "CashCashEquivalentsAndRestrictedCashOfVariableInterestEntities",
                40,
            ),
        ]);
        let labels = ["Cash and restricted cash"];

        let expected_result: Vec<Cash> = vec![];

        let result = cash_with_labels(&facts, &SUMS, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_line_equals_the_wider_element_next_to_a_small_restricted_amount()
     {
        let facts = rows(&[
            (TARGET_LINE, 5411),
            (WIDER_CASH, 5411),
            (RECEIVABLES, 1000),
            (TOTAL, 6411),
            ("RestrictedCash", 1),
        ]);

        let expected_result: Vec<Cash> = vec![];

        let result = cash(&facts, &TARGET_SUMS);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_the_restricted_cash_out_when_two_elements_report_the_same_amount() {
        let facts = rows(&[
            (WIDER_CASH, 369),
            (RECEIVABLES, 1000),
            (TOTAL, 1369),
            ("RestrictedCashAndCashEquivalents", 3),
            ("RestrictedCashAndCashEquivalentsAtCarryingValue", 3),
        ]);
        let labels = ["Cash and restricted cash"];

        let expected_result = Some(BigDecimal::from(366));

        let result = cash_with_labels(&facts, &SUMS, &labels)
            .pop()
            .map(|(value, ..)| value);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_lowest_precision_when_the_restricted_cash_is_less_precise_than_the_line() {
        let mut facts = rows(&[
            (WIDER_CASH, 369),
            (RECEIVABLES, 1000),
            (TOTAL, 1369),
            ("RestrictedCash", 3),
        ]);
        facts[0].decimals = Some(Decimals::Finite(-3));
        facts[3].decimals = Some(Decimals::Finite(-6));
        let labels = ["Cash and restricted cash"];

        let expected_result = vec![CandidateValue::Reported {
            value: BigDecimal::from(366_000_000),
            decimals: Some(Decimals::Finite(-6)),
            confidence: Confidence::Computed,
        }];

        let result: Vec<CandidateValue> = cash_candidates(&facts, &SUMS, &labels)
            .into_iter()
            .map(|candidate| candidate.value)
            .collect();

        assert_eq!(result, expected_result);
    }
}

//! # Entity Split
//!
//! Provides [`add_split_lines`], which gives the amount of a filer that reports a line of its balance sheet for
//! groups of its entities, for example without some consolidated funds, and for these funds alone.
//!
//! The rules come from [`BalanceLineRule::split`], so this module names no concept of a taxonomy.

use std::collections::{BTreeMap, BTreeSet};

use bigdecimal::{BigDecimal, One, Zero};

use super::alias::FilingCandidates;
use super::balance_line::{holders_of_extra, is_extra};
use super::candidate::{Candidate, CandidateValue, SeriesKey};
use super::concept::ConceptName;
use super::confidence::Confidence;
use super::dedup::Copies;
use super::fact::{AsIsFact, Dimensions, FactValue};
use super::filed_sum::{
    FiledSums, PeriodKey, Reported, Values, half_unit, instant_values, is_not_zero,
};
use super::line_sum::lowest_decimals;
use super::period::Period;
use super::rule::RuleId;
use super::scope::Scope;
use super::taxonomy::balance_line::{BalanceLineRule, BalanceLineRules, EntitySplit};
use super::taxonomy::reference::CalculationArc;
use super::taxonomy::registry::Registry;

/// Adds the amount of a line that the filer reports only per group of entities, or next to the amount of the entities apart, if the
/// filing proves it.
///
/// For example, Artisan Partners reports the cash without its consolidated investment products as one member, and the
/// cash of these products as another. Every cash value has a dimension. CNO Financial has an element without a dimension for each
/// of the two amounts.
///
/// An instant with a candidate without dimensions, blocked or not, stays as it is. The members are the values of
/// [`EntitySplit::concept`] with [`EntitySplit::axis`] as the only axis. The wider element is the first of
/// [`BalanceLineRule::lines`] with a value.
///
/// # Cases
///
/// 1. **The members add up to the wider element**, within the rounding of the values. [`EntitySplit::alone_members`] do not
///    count, and at least two others must have a value. The name of at most one of them starts with [`EntitySplit::start`]. This
///    member is the filer without the entities, and the line is its value. A filer that shows the line of the entities apart on its
///    balance sheet has this amount as its own line. If no name starts so, the line is the sum of the members. For example, Textron
///    reports its cash for the manufacturing group and for the finance group. Each of them must be one of
///    [`EntitySplit::sum_members`], because another one can hold the cash of funds that the line leaves out.
/// 2. **A member of [`EntitySplit::alone_members`] has the value of the wider element**, and the filing reports no extra amount at any
///    instant and in any dimensions. The value is not zero. The line is this value. It is a part of the whole line, and the whole line is a part of the wider element. So all three are equal.
/// 3. **The filer has one cash line with another element, and the cash of the entities apart completes it** to the wider element,
///    within the rounding. The name of its element must have [`BalanceLineRule::word`]. `sums` must add the line to one of
///    [`BalanceLineRule::totals`], and no other cash line to any of them. One of [`BalanceLineRule::shares`] counts as another
///    cash line. A line of the entities apart, a line of only the extra amount, and one of [`EntitySplit::extras`] do not count
///    as another cash line. The cash of the entities apart is such a line, or the amount of one member. For example, CNO
///    Financial reports 956 million USD without its consolidated entities and 27 for them. The line is the value of this element.
///    The sum of the total does not need to give its filed value, because a filer can report its other lines only with
///    dimensions.
///
/// In case 1, the first extra amount of [`EntitySplit::extras`] other than zero can be a part of the sum or not. If the sum needs
/// it, the members leave it out. If the members add up without it, one of them can hold it. The value then has the scope
/// [`BalanceLineRule::scope`], also if the filing reports the extra amount with another element or with dimensions. An amount
/// without [`BalanceLineRule::extra_word`] in its name, such as segregated cash, can complete the sum next to such an extra amount.
/// The value then has the scope too.
/// An extra amount that the filing reports only for the entities apart gives the member without them no scope. For example, Acadian
/// Asset Management reports restricted cash only for its consolidated funds.
///
/// So a member that overlaps with another one gives no value. A conflict on an amount that a case reads gives no value by this case.
///
/// `sums` is the calculation linkbase of the filer. It must add [`EntitySplit::concept`] to one of
/// [`BalanceLineRule::totals`], and none of [`BalanceLineRule::lines`]. Otherwise the balance sheet can have one line for all
/// entities, and cases 1 and 2 give no value. Without a linkbase, these two cases decide alone, and case 3 gives no value.
///
/// # Candidate
///
/// The value of a member has the confidence [`Confidence::Synonym`] and the rule [`EntitySplit::rule`]. A sum has the
/// confidence [`Confidence::Computed`] and the rule [`EntitySplit::sum_rule`]. A line of case 3 has the confidence
/// [`Confidence::Synonym`] and the rule [`BalanceLineRule::rule`]. It has the scope in each of these cases:
///
/// - The name of its element has [`BalanceLineRule::extra_word`].
/// - The filing reports an extra amount with this word, at any instant and in any dimensions, except with a member for the entities
///   apart.
/// - The filing reports one of [`EntitySplit::extras`], such as segregated cash, at the same instant and without dimensions.
#[must_use]
pub fn add_split_lines(
    resolved: FilingCandidates,
    copies: &Copies<'_>,
    sums: &[CalculationArc],
    registry: &Registry<'_>,
) -> FilingCandidates {
    let FilingCandidates {
        mut candidates,
        findings,
    } = resolved;
    let mut taken: BTreeSet<SeriesKey> = candidates.iter().map(Candidate::series_key).collect();
    for plugin in registry.attached_balance_line_rules() {
        for rule in plugin.balance_line_rules() {
            let Some(split) = &rule.split else {
                continue;
            };
            let groups = members_by_instant(copies, split);
            if groups.is_empty() && sums.is_empty() {
                continue;
            }
            let has_line_of_groups =
                !groups.is_empty() && is_line_of_the_balance_sheet(rule, split, sums);
            let filed_sums = FiledSums::new(sums);
            let instants = instant_values(copies);
            let holders = holders_of_extra(copies, rule, |_| true);
            let holders_in_the_line =
                holders_of_extra(copies, rule, |fact| !is_of_entities_apart(split, fact));
            let found = instants.iter().filter_map(|(key, values)| {
                let members = groups.get(key).map_or(&[][..], Vec::as_slice);
                let filed_extras = FiledExtras {
                    anywhere: holders.contains(&key.entity),
                    in_the_line: holders_in_the_line.contains(&key.entity),
                };
                let line = if has_line_of_groups {
                    line_of_groups(rule, split, members, values, filed_extras)
                } else {
                    None
                };
                let found = line.or_else(|| {
                    line_next_to_entities_apart(
                        rule,
                        split,
                        &filed_sums,
                        members,
                        values,
                        filed_extras,
                    )
                })?;
                Some(candidate(plugin, rule, key, found))
            });
            candidates.extend(found.filter(|candidate| taken.insert(candidate.series_key())));
        }
    }
    FilingCandidates {
        candidates,
        findings,
    }
}

/// Returns `true` if `sums` adds the element of `split`, and no wider element, to the totals of the balance sheet. Without a
/// linkbase, it also returns `true`. It reads all roles together, because an arc does not say which role is the balance
/// sheet.
fn is_line_of_the_balance_sheet(
    rule: &BalanceLineRule,
    split: &EntitySplit,
    sums: &[CalculationArc],
) -> bool {
    let has_line = |is_wanted: &dyn Fn(&ConceptName) -> bool| {
        sums.iter()
            .any(|arc| rule.totals.contains(&arc.parent) && is_wanted(&arc.child))
    };
    sums.is_empty()
        || (has_line(&|line| *line == split.concept)
            && !has_line(&|line| rule.lines.contains(line)))
}

/// A value of one member of the axis. The value is `None` if a conflict blocks it.
struct Member<'a> {
    name: &'a str,
    fact: &'a AsIsFact,
    value: Option<&'a BigDecimal>,
}

/// Returns the members of `split` by instant.
fn members_by_instant<'a>(
    copies: &Copies<'a>,
    split: &EntitySplit,
) -> BTreeMap<PeriodKey, Vec<Member<'a>>> {
    let single = copies.facts.iter().filter_map(|&fact| match &fact.value {
        FactValue::Numeric(value) => Some((fact, Some(value))),
        _ => None,
    });
    let blocked = copies.conflicts.iter().map(|ranks| (ranks[0], None));
    let mut groups: BTreeMap<PeriodKey, Vec<Member<'a>>> = BTreeMap::new();
    for (fact, value) in single.chain(blocked) {
        let mut pairs = fact.context.dimensions.iter();
        let (Some((axis, name)), None) = (pairs.next(), pairs.next()) else {
            continue;
        };
        let is_member = fact.concept == split.concept
            && matches!(fact.context.period, Period::Instant { .. })
            && axis == split.axis;
        if let Some(key) = PeriodKey::whole_of(fact).filter(|_| is_member) {
            groups
                .entry(key)
                .or_default()
                .push(Member { name, fact, value });
        }
    }
    groups
}

/// Says where the filing reports an extra amount, with any element, at any instant, and in any dimensions.
#[derive(Clone, Copy)]
struct FiledExtras {
    /// The filing reports one.
    anywhere: bool,
    /// The filing reports one outside of the members that [`is_apart`] names, so the member without them can hold it.
    in_the_line: bool,
}

/// The line that the members of an instant prove.
struct FoundLine<'a> {
    /// The facts whose values add up to the line. In case 3 of [`add_split_lines`], this is the fact of the line.
    members: Vec<&'a AsIsFact>,
    value: BigDecimal,
    scope: Option<Scope>,
    /// The ID of the rule that gives the line.
    rule: RuleId,
}

/// Returns the line that `members` prove by case 1 or 2 of [`add_split_lines`]. `values` holds the values of the same
/// instant without dimensions.
fn line_of_groups<'a>(
    rule: &BalanceLineRule,
    split: &EntitySplit,
    members: &[Member<'a>],
    values: &Values<'_>,
    filed_extras: FiledExtras,
) -> Option<FoundLine<'a>> {
    let wider = (*rule.lines.iter().find_map(|line| values.get(line))?)?;
    let extra = split
        .extras
        .iter()
        .filter_map(|extra| values.get(extra))
        .find(|extra| extra.as_ref().is_none_or(|extra| !extra.value.is_zero()));
    let extra = match extra {
        Some(extra) => Some((*extra)?),
        None => None,
    };
    let (alone, groups): (Vec<&Member<'a>>, Vec<&Member<'a>>) = members
        .iter()
        .partition(|member| split.alone_members.contains(&member.name));
    sum_of_groups(rule, split, &groups, &wider, extra.as_ref(), filed_extras).or_else(|| {
        let member = alone
            .into_iter()
            .find(|member| member.value == Some(wider.value))?;
        (!filed_extras.anywhere && extra.is_none() && !wider.value.is_zero()).then(|| FoundLine {
            members: vec![member.fact],
            value: wider.value.clone(),
            scope: None,
            rule: split.rule.clone(),
        })
    })
}

/// Returns the line by case 1 of [`add_split_lines`], if `groups` add up to `wider` with or without `extra`.
fn sum_of_groups<'a>(
    rule: &BalanceLineRule,
    split: &EntitySplit,
    groups: &[&Member<'a>],
    wider: &Reported<'_>,
    extra: Option<&Reported<'_>>,
    filed_extras: FiledExtras,
) -> Option<FoundLine<'a>> {
    if groups.len() < 2 {
        return None;
    }
    let sum = groups
        .iter()
        .map(|member| member.value)
        .sum::<Option<BigDecimal>>()?;
    let rounding = groups
        .iter()
        .map(|member| half_unit(member.fact.decimals))
        .fold(half_unit(wider.fact.decimals), |all, half| all + half);
    let open = wider.value - &sum;
    let is_next_to_extra = extra.is_some_and(|extra| {
        (&open - extra.value).abs() <= &rounding + half_unit(extra.fact.decimals)
    });
    let fits_alone = open.abs() <= rounding;
    if !is_next_to_extra && !fits_alone {
        return None;
    }
    let has_extra_word = extra.is_some_and(|extra| is_extra(&extra.fact.concept, rule));
    let scope = |is_filed: bool| {
        let can_hold = if fits_alone {
            is_filed || extra.is_some()
        } else {
            is_filed && !has_extra_word
        };
        can_hold.then_some(rule.scope)
    };
    let mut filers = groups
        .iter()
        .filter(|member| member.name.starts_with(split.start));
    match (filers.next(), filers.next()) {
        (Some(filer), None) => Some(FoundLine {
            members: vec![filer.fact],
            value: filer.value?.clone(),
            scope: scope(filed_extras.in_the_line),
            rule: split.rule.clone(),
        }),
        (None, _)
            if !groups
                .iter()
                .all(|member| split.sum_members.contains(&member.name)) =>
        {
            None
        }
        (None, _) => Some(FoundLine {
            members: groups.iter().map(|member| member.fact).collect(),
            value: sum,
            scope: scope(filed_extras.anywhere),
            rule: split.sum_rule.clone(),
        }),
        (Some(_), Some(_)) => None,
    }
}

/// Returns the line by case 3 of [`add_split_lines`]: the only cash line of the filer in a total of `sums`, if the amount of the
/// entities apart completes it to the wider element.
fn line_next_to_entities_apart<'a>(
    rule: &BalanceLineRule,
    split: &EntitySplit,
    sums: &FiledSums<'_>,
    members: &[Member<'_>],
    values: &Values<'a>,
    filed_extras: FiledExtras,
) -> Option<FoundLine<'a>> {
    let wider = (*rule.lines.iter().find_map(|line| values.get(line))?)?;
    let has = |concept: &ConceptName, word| concept.local_name().to_lowercase().contains(word);
    let is_line = |concept: &ConceptName| {
        (has(concept, rule.word) || rule.shares.contains(concept))
            && !is_extra(concept, rule)
            && !split.extras.contains(concept)
            && is_not_zero(concept, values)
    };
    let lines: BTreeSet<&ConceptName> = sums
        .by_role
        .values()
        .flatten()
        .filter(|(total, _)| rule.totals.contains(total))
        .flat_map(|(_, arcs)| arcs)
        .filter(|arc| arc.weight.is_one() && is_line(&arc.child))
        .map(|arc| &arc.child)
        .collect();
    let (apart, own): (Vec<&ConceptName>, Vec<&ConceptName>) =
        lines.into_iter().partition(|line| {
            let name = line.local_name();
            is_apart(split, name) && !name.contains(split.without_word)
        });
    let [own] = own[..] else {
        return None;
    };
    // A share of the cash without the word, such as federal funds sold, is not the whole line.
    if !has(own, rule.word) {
        return None;
    }
    let line = (*values.get(own)?)?;
    let of_members = members
        .iter()
        .filter(|member| is_apart(split, member.name) && !member.name.starts_with(split.start))
        .map(|member| Some((member.value?, member.fact.decimals)));
    let of_lines = apart
        .into_iter()
        .map(|line| (*values.get(line)?).map(|found| (found.value, found.fact.decimals)));
    // A conflict on one of these amounts proves nothing.
    let amounts: Vec<_> = of_members.chain(of_lines).collect::<Option<_>>()?;
    let gap = wider.value - line.value;
    let completes = amounts.into_iter().any(|(amount, decimals)| {
        let rounding =
            half_unit(wider.fact.decimals) + half_unit(line.fact.decimals) + half_unit(decimals);
        *amount > rounding && (&gap - amount).abs() <= rounding
    });
    let can_hold = has(own, rule.extra_word)
        || filed_extras.in_the_line
        || split.extras.iter().any(|extra| is_not_zero(extra, values));
    completes.then(|| FoundLine {
        members: vec![line.fact],
        value: line.value.clone(),
        scope: can_hold.then_some(rule.scope),
        rule: rule.rule.clone(),
    })
}

/// Returns `true` if `fact` belongs to a member of the axis that [`is_apart`] names, other than the filer without the entities.
fn is_of_entities_apart(split: &EntitySplit, fact: &AsIsFact) -> bool {
    fact.context.dimensions.iter().any(|(axis, name)| {
        axis == split.axis && is_apart(split, name) && !name.starts_with(split.start)
    })
}

/// Returns `true` if `name` has one of [`EntitySplit::apart_words`], so the member can hold entities that the line leaves out.
fn is_apart(split: &EntitySplit, name: &str) -> bool {
    split.apart_words.iter().any(|word| name.contains(word))
}

fn candidate(
    plugin: &dyn BalanceLineRules,
    rule: &BalanceLineRule,
    key: &PeriodKey,
    found: FoundLine<'_>,
) -> Candidate {
    let first = found.members[0];
    let is_sum = found.members.len() > 1;
    Candidate {
        source: first.source.clone(),
        entity: key.entity.clone(),
        concept: rule.element,
        period: key.period,
        unit: key.unit.clone(),
        dimensions: Dimensions::default(),
        value: CandidateValue::Reported {
            value: found.value,
            decimals: lowest_decimals(&found.members),
            confidence: if is_sum {
                Confidence::Computed
            } else {
                Confidence::Synonym
            },
        },
        rule: found.rule,
        release: plugin.release().clone(),
        inputs: found.members.iter().map(|member| member.key()).collect(),
        scope: found.scope,
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::alias::resolve_aliases;
    use crate::core::concept::NamespaceFamily;
    use crate::core::dedup::more_precise;
    use crate::core::elements::BalanceSheetConcept;
    use crate::core::fact::Decimals;
    use crate::tests::fixtures::sample_fact::{date, fact, source};
    use crate::us_gaap::UsGaap;

    const CASH: &str = "CashAndCashEquivalentsAtCarryingValue";
    const SEGREGATED_CASH: &str = "CashAndSecuritiesSegregatedUnderFederalAndOtherRegulations";
    const RESTRICTED_CASH_CURRENT: &str = "RestrictedCashCurrent";
    const RESTRICTED_CASH: &str = "RestrictedCashAndCashEquivalentsAtCarryingValue";
    const WIDER_CASH: &str = "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents";
    const WIDER_CASH_OF_THE_CONTINUING_OPERATIONS: &str =
        "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsContinuingOperations";
    const WITHOUT_FUNDS: &str = "ConsolidatedEntityExcludingVie";
    const FUNDS: &str = "VariableInterestEntityPrimaryBeneficiary";
    const SPLIT_RULE: &str = "us-gaap/entity-split/cash-and-equivalents@2";
    const SUM_RULE: &str = "us-gaap/entity-sum/cash-and-equivalents@1";

    /// A concept, its member on the axis of the consolidated entities, and its value in million USD.
    type Row = (&'static str, Option<&'static str>, i64);

    /// Returns one fact for each row, all at the end of 2025.
    fn facts(rows: &[Row]) -> Vec<AsIsFact> {
        let filing = source("0001858681-26-000013", date(2026, 2, 25));
        let family = NamespaceFamily::new("us-gaap")
            .expect("Given a hardcoded prefix, the creation should always succeed");
        rows.iter()
            .map(|(name, member, value)| {
                let mut row = fact(&filing, "Assets", &format!("{value}000000"));
                row.concept = ConceptName::new(family.clone(), *name)
                    .expect("Given a hardcoded local name, the creation should always succeed");
                row.context.period = Period::Instant {
                    end: date(2025, 12, 31),
                };
                row.context.dimensions =
                    Dimensions::new(member.map(|member| ("ConsolidatedEntities", member)))
                        .expect("Given at most one pair, the creation should always succeed");
                row
            })
            .collect()
    }

    /// Returns the value in million USD and the rule of each candidate of the cash that `facts` give without a linkbase.
    fn cash(facts: &[AsIsFact]) -> Vec<(BigDecimal, String)> {
        cash_with_sums(facts, &[])
    }

    /// Returns the value in million USD and the rule of each candidate of the cash that `facts` and `sums` give.
    fn cash_with_sums(facts: &[AsIsFact], sums: &[CalculationArc]) -> Vec<(BigDecimal, String)> {
        cash_candidates(facts, sums)
            .into_iter()
            .filter_map(|candidate| match candidate.value {
                CandidateValue::Reported { value, .. } => {
                    Some((value / 1_000_000, candidate.rule.to_string()))
                }
                CandidateValue::Blocked => None,
            })
            .collect()
    }

    /// Returns each candidate of the cash without dimensions that `facts` and `sums` give.
    fn cash_candidates(facts: &[AsIsFact], sums: &[CalculationArc]) -> Vec<Candidate> {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in, the creation should always succeed")
            .with_balance_line_rules(&us_gaap)
            .expect("Given the rules of the one plug-in, the registry should always take them");
        let copies = more_precise(facts);
        let resolved = resolve_aliases(&copies, &registry);
        add_split_lines(resolved, &copies, sums, &registry)
            .candidates
            .into_iter()
            .filter(|candidate| {
                candidate.concept == BalanceSheetConcept::CashAndEquivalents.element()
                    && candidate.dimensions.is_empty()
            })
            .collect()
    }

    #[test]
    fn should_give_the_cash_without_the_funds_when_the_parts_and_the_restricted_cash_add_up() {
        let facts = facts(&[
            (CASH, Some(WITHOUT_FUNDS), 18_344),
            (CASH, Some(FUNDS), 896),
            (RESTRICTED_CASH, None, 1_351),
            (WIDER_CASH, None, 20_591),
        ]);

        let expected_result = vec![(BigDecimal::from(18_344), SPLIT_RULE.to_string())];

        let result = cash(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_cash_without_the_funds_when_the_filing_reports_no_restricted_cash() {
        let facts = facts(&[
            (CASH, Some(WITHOUT_FUNDS), 214),
            (CASH, Some(FUNDS), 41),
            (WIDER_CASH, None, 255),
        ]);

        let expected_result = vec![(BigDecimal::from(214), SPLIT_RULE.to_string())];

        let result = cash(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_the_parent_company_out_of_the_sum_when_the_filing_reports_it_too() {
        let facts = facts(&[
            (CASH, Some("ParentCompany"), 987),
            (CASH, Some(WITHOUT_FUNDS), 214),
            (CASH, Some(FUNDS), 41),
            (WIDER_CASH, None, 255),
        ]);

        let expected_result = vec![(BigDecimal::from(214), SPLIT_RULE.to_string())];

        let result = cash(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cash_when_the_parts_do_not_add_up_to_the_wider_element() {
        let facts = facts(&[
            (CASH, Some(WITHOUT_FUNDS), 399),
            (CASH, Some(FUNDS), 70),
            (WIDER_CASH, None, 399),
        ]);

        let expected_result = Vec::new();

        let result = cash(&facts);

        assert_eq!(result, expected_result);
    }

    /// The cash of Voya Financial, 2025, 0001535929-26-000043. One of the two members holds the restricted cash.
    fn facts_with_restricted_cash_in_a_member() -> Vec<AsIsFact> {
        facts(&[
            (CASH, Some(WITHOUT_FUNDS), 1_228),
            (CASH, Some(FUNDS), 120),
            (RESTRICTED_CASH, None, 25),
            (WIDER_CASH, None, 1_348),
        ])
    }

    #[test]
    fn should_give_the_cash_without_the_funds_when_a_member_holds_the_restricted_cash() {
        let facts = facts_with_restricted_cash_in_a_member();

        let expected_result = vec![(BigDecimal::from(1_228), SPLIT_RULE.to_string())];

        let result = cash(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_cash_a_scope_when_a_member_holds_the_restricted_cash() {
        let facts = facts_with_restricted_cash_in_a_member();

        let expected_result = vec![Some(Scope::CanIncludeRestrictedCash)];

        let result: Vec<Option<Scope>> = cash_candidates(&facts, &[])
            .into_iter()
            .map(|candidate| candidate.scope)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_cash_no_scope_when_the_members_leave_the_restricted_cash_out() {
        let facts = facts(&[
            (CASH, Some(WITHOUT_FUNDS), 18_344),
            (CASH, Some(FUNDS), 896),
            (RESTRICTED_CASH, None, 1_351),
            (WIDER_CASH, None, 20_591),
        ]);

        let expected_result = vec![None];

        let result: Vec<Option<Scope>> = cash_candidates(&facts, &[])
            .into_iter()
            .map(|candidate| candidate.scope)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_cash_without_the_funds_when_the_segregated_cash_completes_the_sum() {
        // Ameriprise Financial, 2025, 0000820027-26-000011, without its other restricted cash.
        let facts = facts(&[
            (CASH, Some(WITHOUT_FUNDS), 9_953),
            (CASH, Some(FUNDS), 150),
            (SEGREGATED_CASH, None, 1_055),
            (WIDER_CASH, None, 11_158),
        ]);

        let expected_result = vec![(BigDecimal::from(9_953), SPLIT_RULE.to_string())];

        let result = cash(&facts);

        assert_eq!(result, expected_result);
    }

    /// The cash of Textron 2025, 0000217346-26-000006.
    fn facts_of_two_groups() -> Vec<AsIsFact> {
        facts(&[
            (CASH, Some("ManufacturingGroup"), 1_940),
            (CASH, Some("FinanceGroup"), 85),
            (WIDER_CASH, None, 2_025),
        ])
    }

    #[test]
    fn should_add_the_groups_when_no_member_leaves_entities_out() {
        let facts = facts_of_two_groups();

        let expected_result = vec![(BigDecimal::from(2_025), SUM_RULE.to_string())];

        let result = cash(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cash_when_the_groups_miss_the_wider_element() {
        let facts = facts(&[
            (CASH, Some("ManufacturingGroup"), 1_940),
            (CASH, Some("FinanceGroup"), 85),
            (WIDER_CASH, None, 2_100),
        ]);

        let expected_result = Vec::new();

        let result = cash(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_cash_of_the_parent_company_when_it_is_the_wider_element() {
        // Ares Management, 2025, 0001628280-26-011413. The other member is the cash of the consolidated funds.
        let facts = facts(&[
            (CASH, Some("ParentCompany"), 489),
            (CASH, Some(WITHOUT_FUNDS), 959),
            (WIDER_CASH, None, 489),
        ]);

        let expected_result = vec![(BigDecimal::from(489), SPLIT_RULE.to_string())];

        let result = cash(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cash_when_the_parent_company_has_less_than_the_wider_element() {
        let facts = facts(&[(CASH, Some("ParentCompany"), 488), (WIDER_CASH, None, 489)]);

        let expected_result = Vec::new();

        let result = cash(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cash_when_the_equal_cash_of_the_parent_company_stands_next_to_restricted_cash()
     {
        let facts = facts(&[
            (CASH, Some("ParentCompany"), 489),
            (RESTRICTED_CASH, None, 5),
            (WIDER_CASH, None, 489),
        ]);

        let expected_result = Vec::new();

        let result = cash(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cash_when_the_equal_cash_belongs_to_another_member_alone() {
        let facts = facts(&[(CASH, Some(FUNDS), 489), (WIDER_CASH, None, 489)]);

        let expected_result = Vec::new();

        let result = cash(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cash_when_the_filing_reports_no_wider_element() {
        let facts = facts(&[(CASH, Some(WITHOUT_FUNDS), 214), (CASH, Some(FUNDS), 41)]);

        let expected_result = Vec::new();

        let result = cash(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cash_when_no_other_member_has_a_value() {
        let facts = facts(&[(CASH, Some(WITHOUT_FUNDS), 214), (WIDER_CASH, None, 214)]);

        let expected_result = Vec::new();

        let result = cash(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cash_when_two_members_leave_entities_out() {
        let facts = facts(&[
            (CASH, Some(WITHOUT_FUNDS), 214),
            (
                CASH,
                Some("ConsolidatedEntityExcludingConsolidatedFunds"),
                41,
            ),
            (WIDER_CASH, None, 255),
        ]);

        let expected_result = Vec::new();

        let result = cash(&facts);

        assert_eq!(result, expected_result);
    }

    /// Returns the sum of a balance sheet that adds `line` to the total assets.
    fn assets_with(line: &AsIsFact) -> Vec<CalculationArc> {
        let assets = &facts(&[("Assets", None, 0)])[0];
        vec![CalculationArc {
            role: "BalanceSheet".to_string(),
            parent: assets.concept.clone(),
            child: line.concept.clone(),
            weight: BigDecimal::from(1),
        }]
    }

    #[test]
    fn should_give_no_cash_when_the_balance_sheet_adds_the_wider_element() {
        let facts = facts(&[
            (WIDER_CASH, None, 255),
            (CASH, Some(WITHOUT_FUNDS), 214),
            (CASH, Some(FUNDS), 41),
        ]);
        let sums = [assets_with(&facts[0]), assets_with(&facts[1])].concat();

        let expected_result = Vec::new();

        let result = cash_with_sums(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cash_when_the_balance_sheet_adds_only_another_cash_line() {
        let facts = facts(&[
            ("OtherCash", None, 255),
            (CASH, Some(WITHOUT_FUNDS), 214),
            (CASH, Some(FUNDS), 41),
            (WIDER_CASH, None, 255),
        ]);
        let sums = assets_with(&facts[0]);

        let expected_result = Vec::new();

        let result = cash_with_sums(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_cash_without_the_funds_when_the_balance_sheet_adds_the_cash() {
        let facts = facts(&[
            (CASH, Some(WITHOUT_FUNDS), 214),
            (CASH, Some(FUNDS), 41),
            (WIDER_CASH, None, 255),
        ]);
        let sums = assets_with(&facts[0]);

        let expected_result = vec![(BigDecimal::from(214), SPLIT_RULE.to_string())];

        let result = cash_with_sums(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_cash_without_the_funds_when_the_sum_differs_within_the_rounding() {
        // Each of the three values has a rounding of half a million USD.
        let facts = facts(&[
            (CASH, Some(WITHOUT_FUNDS), 214),
            (CASH, Some(FUNDS), 41),
            (WIDER_CASH, None, 256),
        ]);

        let expected_result = vec![(BigDecimal::from(214), SPLIT_RULE.to_string())];

        let result = cash(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cash_when_the_sum_differs_by_more_than_the_rounding() {
        let facts = facts(&[
            (CASH, Some(WITHOUT_FUNDS), 214),
            (CASH, Some(FUNDS), 41),
            (WIDER_CASH, None, 257),
        ]);

        let expected_result = Vec::new();

        let result = cash(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cash_when_the_wider_element_has_two_values() {
        let facts = facts(&[
            (CASH, Some(WITHOUT_FUNDS), 214),
            (CASH, Some(FUNDS), 41),
            (WIDER_CASH, None, 255),
            (WIDER_CASH, None, 266),
            (WIDER_CASH_OF_THE_CONTINUING_OPERATIONS, None, 255),
        ]);

        let expected_result = Vec::new();

        let result = cash(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cash_when_the_restricted_cash_has_two_values() {
        let facts = facts(&[
            (CASH, Some(WITHOUT_FUNDS), 214),
            (CASH, Some(FUNDS), 41),
            (RESTRICTED_CASH, None, 7),
            (RESTRICTED_CASH, None, 9),
            (WIDER_CASH, None, 255),
        ]);

        let expected_result = Vec::new();

        let result = cash(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cash_when_a_member_has_two_values() {
        // Without the member in conflict, the other two add up.
        let facts = facts(&[
            (CASH, Some(WITHOUT_FUNDS), 214),
            (CASH, Some("OtherFunds"), 41),
            (CASH, Some(FUNDS), 41),
            (CASH, Some(FUNDS), 52),
            (WIDER_CASH, None, 255),
        ]);

        let expected_result = Vec::new();

        let result = cash(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cash_when_a_manager_with_another_name_stands_next_to_its_funds() {
        let facts = facts(&[
            (CASH, Some("AssetManager"), 214),
            (CASH, Some(FUNDS), 41),
            (WIDER_CASH, None, 255),
        ]);

        let expected_result = Vec::new();

        let result = cash(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cash_when_an_unknown_group_stands_next_to_an_accepted_one() {
        let facts = facts(&[
            (CASH, Some("ManufacturingGroup"), 214),
            (CASH, Some("ConsolidatedSponsoredInvestmentProducts"), 41),
            (WIDER_CASH, None, 255),
        ]);

        let expected_result = Vec::new();

        let result = cash(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cash_when_the_parent_company_stands_next_to_segregated_cash() {
        let facts = facts(&[
            (CASH, Some("ParentCompany"), 489),
            (SEGREGATED_CASH, None, 5),
            (WIDER_CASH, None, 489),
        ]);

        let expected_result = Vec::new();

        let result = cash(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_cash_a_scope_when_the_sum_fits_without_the_segregated_cash() {
        let facts = facts(&[
            (CASH, Some(WITHOUT_FUNDS), 1_228),
            (CASH, Some(FUNDS), 120),
            (SEGREGATED_CASH, None, 25),
            (WIDER_CASH, None, 1_348),
        ]);

        let expected_result = vec![Some(Scope::CanIncludeRestrictedCash)];

        let result: Vec<Option<Scope>> = cash_candidates(&facts, &[])
            .into_iter()
            .map(|candidate| candidate.scope)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cash_when_the_parent_company_stands_next_to_current_restricted_cash() {
        let facts = facts(&[
            (CASH, Some("ParentCompany"), 489),
            (RESTRICTED_CASH_CURRENT, None, 5),
            (WIDER_CASH, None, 489),
        ]);

        let expected_result = Vec::new();

        let result = cash(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cash_when_the_parent_company_stands_next_to_restricted_cash_of_a_member() {
        let facts = facts(&[
            (CASH, Some("ParentCompany"), 489),
            (RESTRICTED_CASH, Some(FUNDS), 5),
            (WIDER_CASH, None, 489),
        ]);

        let expected_result = Vec::new();

        let result = cash(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_cash_a_scope_when_the_restricted_cash_is_only_a_current_amount() {
        let facts = facts(&[
            (CASH, Some(WITHOUT_FUNDS), 1_228),
            (CASH, Some(FUNDS), 120),
            (RESTRICTED_CASH_CURRENT, None, 25),
            (WIDER_CASH, None, 1_348),
        ]);

        let expected_result = vec![Some(Scope::CanIncludeRestrictedCash)];

        let result: Vec<Option<Scope>> = cash_candidates(&facts, &[])
            .into_iter()
            .map(|candidate| candidate.scope)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_cash_no_scope_when_only_the_funds_hold_restricted_cash() {
        // Acadian Asset Management, 2025, 0001628280-26-012856, rounded.
        let facts = facts(&[
            (CASH, Some(WITHOUT_FUNDS), 101),
            (CASH, Some(FUNDS), 23),
            (RESTRICTED_CASH, Some("ConsolidatedFunds"), 23),
            (WIDER_CASH, None, 124),
        ]);

        let expected_result = vec![None];

        let result: Vec<Option<Scope>> = cash_candidates(&facts, &[])
            .into_iter()
            .map(|candidate| candidate.scope)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_cash_a_scope_when_the_member_without_the_funds_holds_restricted_cash() {
        let facts = facts(&[
            (CASH, Some(WITHOUT_FUNDS), 1_228),
            (CASH, Some(FUNDS), 120),
            (RESTRICTED_CASH, Some(WITHOUT_FUNDS), 25),
            (WIDER_CASH, None, 1_348),
        ]);

        let expected_result = vec![Some(Scope::CanIncludeRestrictedCash)];

        let result: Vec<Option<Scope>> = cash_candidates(&facts, &[])
            .into_iter()
            .map(|candidate| candidate.scope)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_cash_no_scope_when_the_segregated_cash_completes_the_sum() {
        let facts = facts(&[
            (CASH, Some(WITHOUT_FUNDS), 9_953),
            (CASH, Some(FUNDS), 150),
            (SEGREGATED_CASH, None, 1_055),
            (WIDER_CASH, None, 11_158),
        ]);

        let expected_result = vec![None];

        let result: Vec<Option<Scope>> = cash_candidates(&facts, &[])
            .into_iter()
            .map(|candidate| candidate.scope)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_cash_a_scope_when_restricted_cash_stands_next_to_the_segregated_cash() {
        let facts = facts(&[
            (CASH, Some(WITHOUT_FUNDS), 9_953),
            (CASH, Some(FUNDS), 150),
            (SEGREGATED_CASH, None, 1_055),
            (RESTRICTED_CASH_CURRENT, None, 25),
            (WIDER_CASH, None, 11_158),
        ]);

        let expected_result = vec![Some(Scope::CanIncludeRestrictedCash)];

        let result: Vec<Option<Scope>> = cash_candidates(&facts, &[])
            .into_iter()
            .map(|candidate| candidate.scope)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_cash_no_scope_when_only_an_entity_of_variable_interest_holds_restricted_cash()
     {
        let facts = facts(&[
            (CASH, Some(WITHOUT_FUNDS), 101),
            (CASH, Some(FUNDS), 23),
            (RESTRICTED_CASH, Some(FUNDS), 23),
            (WIDER_CASH, None, 124),
        ]);

        let expected_result = vec![None];

        let result: Vec<Option<Scope>> = cash_candidates(&facts, &[])
            .into_iter()
            .map(|candidate| candidate.scope)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_sum_a_scope_when_the_filing_reports_restricted_cash() {
        let facts = facts(&[
            (CASH, Some("ManufacturingGroup"), 1_940),
            (CASH, Some("FinanceGroup"), 85),
            (RESTRICTED_CASH_CURRENT, None, 25),
            (WIDER_CASH, None, 2_025),
        ]);

        let expected_result = vec![Some(Scope::CanIncludeRestrictedCash)];

        let result: Vec<Option<Scope>> = cash_candidates(&facts, &[])
            .into_iter()
            .map(|candidate| candidate.scope)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_cash_a_scope_when_the_sum_fits_with_and_without_the_restricted_cash() {
        let facts = facts(&[
            (CASH, Some(WITHOUT_FUNDS), 1_228),
            (CASH, Some(FUNDS), 120),
            (RESTRICTED_CASH, None, 2),
            (WIDER_CASH, None, 1_348),
        ]);

        let expected_result = vec![Some(Scope::CanIncludeRestrictedCash)];

        let result: Vec<Option<Scope>> = cash_candidates(&facts, &[])
            .into_iter()
            .map(|candidate| candidate.scope)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_read_the_segregated_cash_when_the_restricted_cash_is_zero() {
        let facts = facts(&[
            (CASH, Some(WITHOUT_FUNDS), 9_953),
            (CASH, Some(FUNDS), 150),
            (RESTRICTED_CASH, None, 0),
            (SEGREGATED_CASH, None, 1_055),
            (WIDER_CASH, None, 11_158),
        ]);

        let expected_result = vec![(BigDecimal::from(9_953), SPLIT_RULE.to_string())];

        let result = cash(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cash_when_the_parent_company_and_the_wider_element_are_zero() {
        let facts = facts(&[(CASH, Some("ParentCompany"), 0), (WIDER_CASH, None, 0)]);

        let expected_result = Vec::new();

        let result = cash(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_cash_of_the_parent_company_when_another_member_has_two_values() {
        let facts = facts(&[
            (CASH, Some("ParentCompany"), 489),
            (CASH, Some(FUNDS), 41),
            (CASH, Some(FUNDS), 42),
            (WIDER_CASH, None, 489),
        ]);

        let expected_result = vec![(BigDecimal::from(489), SPLIT_RULE.to_string())];

        let result = cash(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_a_computed_cash_when_it_adds_the_groups() {
        let facts = facts_of_two_groups();

        let expected_result = vec![Some(Confidence::Computed)];

        let result: Vec<Option<Confidence>> = cash_candidates(&facts, &[])
            .into_iter()
            .map(|candidate| match candidate.value {
                CandidateValue::Reported { confidence, .. } => Some(confidence),
                CandidateValue::Blocked => None,
            })
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_lowest_precision_when_the_groups_have_different_ones() {
        let mut facts = facts_of_two_groups();
        facts[0].decimals = Some(Decimals::Finite(-6));
        facts[1].decimals = Some(Decimals::Finite(-3));
        facts[2].decimals = Some(Decimals::Finite(-3));

        let expected_result = vec![Some(Decimals::Finite(-6))];

        let result: Vec<Option<Decimals>> = cash_candidates(&facts, &[])
            .into_iter()
            .filter_map(|candidate| match candidate.value {
                CandidateValue::Reported { decimals, .. } => Some(decimals),
                CandidateValue::Blocked => None,
            })
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_each_group_as_an_input_when_it_adds_the_groups() {
        let facts = facts_of_two_groups();

        let expected_result = BTreeSet::from([facts[0].key(), facts[1].key()]);

        let result: BTreeSet<_> = cash_candidates(&facts, &[])
            .into_iter()
            .flat_map(|candidate| candidate.inputs)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_cash_when_the_filing_reports_it_without_dimensions() {
        let facts = facts(&[
            (CASH, None, 255),
            (CASH, Some(WITHOUT_FUNDS), 214),
            (CASH, Some(FUNDS), 41),
            (WIDER_CASH, None, 255),
        ]);

        let expected_result = vec![(
            BigDecimal::from(255),
            "us-gaap/alias/cash-and-equivalents@1".to_string(),
        )];

        let result = cash(&facts);

        assert_eq!(result, expected_result);
    }

    const CASH_WITHOUT_FUNDS: &str =
        "CashAndCashEquivalentsAtCarryingValueExcludingVariableInterestEntities";
    const CASH_OF_FUNDS: &str = "CashAndCashEquivalentsHeldByVariableInterestEntities";
    const LINE_RULE: &str = "us-gaap/balance-line/cash-and-equivalents@3";

    /// Returns the sum of a balance sheet that adds each fact of `lines` to the total assets.
    fn assets_with_each(lines: &[AsIsFact]) -> Vec<CalculationArc> {
        lines.iter().flat_map(assets_with).collect()
    }

    #[test]
    fn should_give_the_line_without_the_funds_when_a_line_of_the_funds_completes_it() {
        let facts = facts(&[
            (CASH_WITHOUT_FUNDS, None, 956),
            (CASH_OF_FUNDS, None, 27),
            (WIDER_CASH, None, 983),
        ]);
        let sums = assets_with_each(&facts[..2]);

        let expected_result = vec![(BigDecimal::from(956), LINE_RULE.to_string())];

        let result = cash_with_sums(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_line_without_the_funds_when_the_member_of_the_funds_completes_it() {
        let facts = facts(&[
            (CASH_WITHOUT_FUNDS, None, 956),
            (CASH, Some(FUNDS), 27),
            (WIDER_CASH, None, 983),
        ]);
        let sums = assets_with_each(&facts[..1]);

        let expected_result = vec![(BigDecimal::from(956), LINE_RULE.to_string())];

        let result = cash_with_sums(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cash_when_the_cash_of_the_funds_does_not_complete_the_line() {
        let facts = facts(&[
            (CASH_WITHOUT_FUNDS, None, 956),
            (CASH_OF_FUNDS, None, 27),
            (WIDER_CASH, None, 993),
        ]);
        let sums = assets_with_each(&facts[..2]);

        let expected_result = Vec::new();

        let result = cash_with_sums(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cash_when_only_the_member_without_the_funds_completes_the_line() {
        let facts = facts(&[
            (CASH_WITHOUT_FUNDS, None, 956),
            (CASH, Some(WITHOUT_FUNDS), 27),
            (WIDER_CASH, None, 983),
        ]);
        let sums = assets_with_each(&facts[..1]);

        let expected_result = Vec::new();

        let result = cash_with_sums(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cash_when_a_group_other_than_the_funds_completes_the_line() {
        let facts = facts(&[
            (CASH_WITHOUT_FUNDS, None, 956),
            (CASH, Some("FinanceGroup"), 27),
            (WIDER_CASH, None, 983),
        ]);
        let sums = assets_with_each(&facts[..1]);

        let expected_result = Vec::new();

        let result = cash_with_sums(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cash_when_the_funds_have_no_cash() {
        let facts = facts(&[
            (CASH_WITHOUT_FUNDS, None, 956),
            (CASH, Some(FUNDS), 0),
            (WIDER_CASH, None, 956),
        ]);
        let sums = assets_with_each(&facts[..1]);

        let expected_result = Vec::new();

        let result = cash_with_sums(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cash_when_the_total_has_another_cash_line() {
        let facts = facts(&[
            (CASH_WITHOUT_FUNDS, None, 956),
            (CASH_OF_FUNDS, None, 27),
            ("OtherCash", None, 5),
            (WIDER_CASH, None, 983),
        ]);
        let sums = assets_with_each(&facts[..3]);

        let expected_result = Vec::new();

        let result = cash_with_sums(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cash_when_the_total_has_another_line_that_can_hold_cash() {
        let facts = facts(&[
            (CASH_WITHOUT_FUNDS, None, 956),
            (CASH_OF_FUNDS, None, 27),
            ("FederalFundsSold", None, 5),
            (WIDER_CASH, None, 983),
        ]);
        let sums = assets_with_each(&facts[..3]);

        let expected_result = Vec::new();

        let result = cash_with_sums(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_line_without_the_funds_when_the_total_also_has_segregated_cash() {
        let facts = facts(&[
            (CASH_WITHOUT_FUNDS, None, 956),
            (CASH_OF_FUNDS, None, 27),
            (SEGREGATED_CASH, None, 499),
            (WIDER_CASH, None, 983),
        ]);
        let sums = assets_with_each(&facts[..3]);

        let expected_result = vec![(BigDecimal::from(956), LINE_RULE.to_string())];

        let result = cash_with_sums(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_line_without_the_funds_when_the_total_also_has_restricted_cash() {
        let facts = facts(&[
            (CASH_WITHOUT_FUNDS, None, 956),
            (CASH_OF_FUNDS, None, 27),
            (RESTRICTED_CASH_CURRENT, None, 5),
            (WIDER_CASH, None, 983),
        ]);
        let sums = assets_with_each(&facts[..3]);

        let expected_result = vec![(BigDecimal::from(956), LINE_RULE.to_string())];

        let result = cash_with_sums(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cash_when_no_total_adds_the_line_without_the_funds() {
        let facts = facts(&[
            (CASH_WITHOUT_FUNDS, None, 956),
            (CASH_OF_FUNDS, None, 27),
            (WIDER_CASH, None, 983),
        ]);
        let sums = assets_with_each(&facts[1..2]);

        let expected_result = Vec::new();

        let result = cash_with_sums(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_scope_when_the_filing_reports_no_restricted_cash_next_to_the_line() {
        let facts = facts(&[
            (CASH_WITHOUT_FUNDS, None, 956),
            (CASH_OF_FUNDS, None, 27),
            (WIDER_CASH, None, 983),
        ]);
        let sums = assets_with_each(&facts[..2]);

        let expected_result = vec![None];

        let result = cash_candidates(&facts, &sums)
            .into_iter()
            .map(|candidate| candidate.scope)
            .collect::<Vec<_>>();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_scope_when_the_filing_reports_segregated_cash_next_to_the_line() {
        let facts = facts(&[
            (CASH_WITHOUT_FUNDS, None, 956),
            (CASH_OF_FUNDS, None, 27),
            (SEGREGATED_CASH, None, 499),
            (WIDER_CASH, None, 983),
        ]);
        let sums = assets_with_each(&facts[..3]);

        let expected_result = vec![Some(Scope::CanIncludeRestrictedCash)];

        let result = cash_candidates(&facts, &sums)
            .into_iter()
            .map(|candidate| candidate.scope)
            .collect::<Vec<_>>();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_scope_when_the_filing_reports_restricted_cash_next_to_the_line() {
        let facts = facts(&[
            (CASH_WITHOUT_FUNDS, None, 956),
            (CASH_OF_FUNDS, None, 27),
            (WIDER_CASH, None, 983),
            (RESTRICTED_CASH_CURRENT, None, 5),
        ]);
        let sums = assets_with_each(&facts[..2]);

        let expected_result = vec![Some(Scope::CanIncludeRestrictedCash)];

        let result = cash_candidates(&facts, &sums)
            .into_iter()
            .map(|candidate| candidate.scope)
            .collect::<Vec<_>>();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_scope_when_only_the_funds_report_restricted_cash_next_to_the_line() {
        let facts = facts(&[
            (CASH_WITHOUT_FUNDS, None, 956),
            (CASH_OF_FUNDS, None, 27),
            (WIDER_CASH, None, 983),
            (RESTRICTED_CASH_CURRENT, Some(FUNDS), 5),
        ]);
        let sums = assets_with_each(&facts[..2]);

        let expected_result = vec![None];

        let result = cash_candidates(&facts, &sums)
            .into_iter()
            .map(|candidate| candidate.scope)
            .collect::<Vec<_>>();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cash_when_the_total_subtracts_the_line_without_the_funds() {
        let facts = facts(&[
            (CASH_WITHOUT_FUNDS, None, 956),
            (CASH_OF_FUNDS, None, 27),
            (WIDER_CASH, None, 983),
        ]);
        let mut sums = assets_with_each(&facts[..2]);
        sums[0].weight = BigDecimal::from(-1);

        let expected_result = Vec::new();

        let result = cash_with_sums(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cash_when_only_a_sum_of_the_cash_has_the_line_without_the_funds() {
        let facts = facts(&[
            (CASH_WITHOUT_FUNDS, None, 956),
            (CASH, Some(FUNDS), 27),
            (WIDER_CASH, None, 983),
        ]);
        let mut sums = assets_with_each(&facts[..1]);
        sums[0].parent = facts[2].concept.clone();

        let expected_result = Vec::new();

        let result = cash_with_sums(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_line_without_the_funds_when_the_sum_differs_within_the_rounding() {
        // Each of the three values has a rounding of half a million USD.
        let facts = facts(&[
            (CASH_WITHOUT_FUNDS, None, 956),
            (CASH_OF_FUNDS, None, 27),
            (WIDER_CASH, None, 984),
        ]);
        let sums = assets_with_each(&facts[..2]);

        let expected_result = vec![(BigDecimal::from(956), LINE_RULE.to_string())];

        let result = cash_with_sums(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cash_when_the_sum_with_the_funds_differs_by_more_than_the_rounding() {
        // Each of the three values has a rounding of half a million USD.
        let facts = facts(&[
            (CASH_WITHOUT_FUNDS, None, 956),
            (CASH_OF_FUNDS, None, 27),
            (WIDER_CASH, None, 985),
        ]);
        let sums = assets_with_each(&facts[..2]);

        let expected_result = Vec::new();

        let result = cash_with_sums(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_scope_when_the_name_of_the_line_has_restricted_cash() {
        let facts = facts(&[
            (
                "CashCashEquivalentsRestrictedCashExcludingVariableInterestEntities",
                None,
                956,
            ),
            (CASH_OF_FUNDS, None, 27),
            (WIDER_CASH, None, 983),
        ]);
        let sums = assets_with_each(&facts[..2]);

        let expected_result = vec![Some(Scope::CanIncludeRestrictedCash)];

        let result = cash_candidates(&facts, &sums)
            .into_iter()
            .map(|candidate| candidate.scope)
            .collect::<Vec<_>>();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cash_when_the_only_line_is_a_share_without_the_word_cash() {
        let facts = facts(&[
            ("FederalFundsSold", None, 956),
            (CASH, Some(FUNDS), 27),
            (WIDER_CASH, None, 983),
        ]);
        let sums = assets_with_each(&facts[..1]);

        let expected_result = Vec::new();

        let result = cash_with_sums(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cash_when_the_filing_reports_two_amounts_for_the_line_of_the_funds() {
        let facts = facts(&[
            (CASH_WITHOUT_FUNDS, None, 956),
            (CASH_OF_FUNDS, None, 27),
            (CASH_OF_FUNDS, None, 31),
            (CASH, Some(FUNDS), 27),
            (WIDER_CASH, None, 983),
        ]);
        let sums = assets_with_each(&facts[..2]);

        let expected_result = Vec::new();

        let result = cash_with_sums(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_cash_when_the_filing_reports_two_amounts_for_a_member_of_the_funds() {
        let facts = facts(&[
            (CASH_WITHOUT_FUNDS, None, 956),
            (CASH_OF_FUNDS, None, 27),
            (CASH, Some(FUNDS), 20),
            (CASH, Some(FUNDS), 31),
            (WIDER_CASH, None, 983),
        ]);
        let sums = assets_with_each(&facts[..2]);

        let expected_result = Vec::new();

        let result = cash_with_sums(&facts, &sums);

        assert_eq!(result, expected_result);
    }
}

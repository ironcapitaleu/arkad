//! # Entity Split
//!
//! Provides [`add_split_lines`], which gives the amount of a filer that reports a line of its balance sheet only for groups of
//! its entities, for example without some consolidated funds, and for these funds alone.
//!
//! The rules come from [`BalanceLineRule::split`], so this module names no concept of a taxonomy.

use std::collections::{BTreeMap, BTreeSet};

use bigdecimal::{BigDecimal, Zero};

use super::alias::FilingCandidates;
use super::candidate::{Candidate, CandidateValue, SeriesKey};
use super::concept::ConceptName;
use super::confidence::Confidence;
use super::dedup::Copies;
use super::fact::{AsIsFact, Dimensions, FactValue};
use super::filed_sum::{PeriodKey, Reported, Values, half_unit, instant_values};
use super::line_sum::lowest_decimals;
use super::period::Period;
use super::scope::Scope;
use super::taxonomy::balance_line::{BalanceLineRule, BalanceLineRules, EntitySplit};
use super::taxonomy::reference::CalculationArc;
use super::taxonomy::registry::Registry;

/// Adds the amount of the filer without some consolidated entities, if the filing proves the split.
///
/// For example, Artisan Partners reports the cash without its consolidated investment products as one member, and the
/// cash of these products as another. Every cash value has a dimension.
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
///    reports its cash for the manufacturing group and for the finance group.
/// 2. **A member of [`EntitySplit::alone_members`] has the value of the wider element**, and the filing reports no extra amount. The
///    line is this value. It is a part of the whole line, and the whole line is a part of the wider element. So all three are equal.
///
/// In case 1, the first extra amount of [`EntitySplit::extras`] with a value can be a part of the sum or not. If the sum needs it,
/// the members leave it out. If the members add up without it, one of them holds it, and the value has the scope
/// [`BalanceLineRule::scope`].
///
/// So a member that overlaps with another one gives no value. A conflict on one of these amounts gives none either.
///
/// `sums` is the calculation linkbase of the filer. It must add [`EntitySplit::concept`] to one of
/// [`BalanceLineRule::totals`], and none of [`BalanceLineRule::lines`]. Otherwise the balance sheet can have one line for all
/// entities, and the rule gives no value. Without a linkbase, the two cases decide alone.
///
/// # Candidate
///
/// The value of a member has the confidence [`Confidence::Synonym`] and the rule [`EntitySplit::rule`]. A sum has the
/// confidence [`Confidence::Computed`] and the rule [`EntitySplit::sum_rule`].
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
            if !is_line_of_the_balance_sheet(rule, split, sums) {
                continue;
            }
            let groups = members_by_instant(copies, split);
            if groups.is_empty() {
                continue;
            }
            let instants = instant_values(copies);
            let found = groups.iter().filter_map(|(key, members)| {
                let found = line_of_groups(rule, split, members, instants.get(key)?)?;
                Some(candidate(plugin, rule, split, key, found))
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

/// The line that the members of an instant prove.
struct FoundLine<'a> {
    /// The members whose values add up to the line.
    members: Vec<&'a AsIsFact>,
    value: BigDecimal,
    scope: Option<Scope>,
}

/// Returns the line that `members` prove by one of the two cases of [`add_split_lines`]. `values` holds the values of the same
/// instant without dimensions.
fn line_of_groups<'a>(
    rule: &BalanceLineRule,
    split: &EntitySplit,
    members: &[Member<'a>],
    values: &Values<'_>,
) -> Option<FoundLine<'a>> {
    let wider = (*rule.lines.iter().find_map(|line| values.get(line))?)?;
    let extra = match split.extras.iter().find_map(|extra| values.get(extra)) {
        Some(extra) => Some((*extra)?).filter(|extra| !extra.value.is_zero()),
        None => None,
    };
    let (alone, groups): (Vec<&Member<'a>>, Vec<&Member<'a>>) = members
        .iter()
        .partition(|member| split.alone_members.contains(&member.name));
    sum_of_groups(rule, split, &groups, &wider, extra.as_ref()).or_else(|| {
        let member = alone
            .into_iter()
            .find(|member| member.value == Some(wider.value))?;
        (extra.is_none() && !wider.value.is_zero()).then(|| FoundLine {
            members: vec![member.fact],
            value: wider.value.clone(),
            scope: None,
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
    if !is_next_to_extra && open.abs() > rounding {
        return None;
    }
    let scope = (extra.is_some() && !is_next_to_extra).then_some(rule.scope);
    let mut filers = groups
        .iter()
        .filter(|member| member.name.starts_with(split.start));
    match (filers.next(), filers.next()) {
        (Some(filer), None) => Some(FoundLine {
            members: vec![filer.fact],
            value: filer.value?.clone(),
            scope,
        }),
        (None, _) => Some(FoundLine {
            members: groups.iter().map(|member| member.fact).collect(),
            value: sum,
            scope,
        }),
        (Some(_), Some(_)) => None,
    }
}

fn candidate(
    plugin: &dyn BalanceLineRules,
    rule: &BalanceLineRule,
    split: &EntitySplit,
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
        rule: if is_sum {
            split.sum_rule.clone()
        } else {
            split.rule.clone()
        },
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
    use crate::tests::fixtures::sample_fact::{date, fact, source};
    use crate::us_gaap::UsGaap;

    const CASH: &str = "CashAndCashEquivalentsAtCarryingValue";
    const SEGREGATED_CASH: &str = "CashAndSecuritiesSegregatedUnderFederalAndOtherRegulations";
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

    /// The cash of Voya Financial at the end of 2025, 0001535929-26-000043. One of the two members holds the restricted cash.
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
        // Ameriprise Financial, 2025, 0000820027-26-000011.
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

    #[test]
    fn should_add_the_groups_when_no_member_leaves_entities_out() {
        // Textron, 2025, 0000217346-26-000006.
        let facts = facts(&[
            (CASH, Some("ManufacturingGroup"), 1_940),
            (CASH, Some("FinanceGroup"), 85),
            (WIDER_CASH, None, 2_025),
        ]);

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
}

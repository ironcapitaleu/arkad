//! # Closed Group
//!
//! Provides [`derive_from_closed_groups`], the rules `core/roll-up/<group>@1`: a closed group of the
//! roll-up tree with exactly one unknown member gives that member.

use std::collections::{BTreeMap, BTreeSet};
use std::str::FromStr;

use bigdecimal::BigDecimal;
use jiff::civil::Date;

use super::candidate::SeriesKey;
use super::check_tolerance::{ROLL_UP_TOLERANCE_BASIS_POINTS, exceeds_tolerance};
use super::confidence::Confidence;
use super::dedup::Series;
use super::elements::statement::{groups, placements};
use super::elements::{
    CanonicalElementKind, CashFlowConcept, Group, GroupKind, GroupName, IncomeStatementConcept,
    Placement, Weight,
};
use super::fact::Dimensions;
use super::filing::EntityId;
use super::period_template::PeriodTemplates;
use super::rule::RuleId;
use super::scope::Scope;
use super::standardized::StandardizedFact;
use super::statement::mixed_starts;
use super::template::Template;
use super::unit::Unit;

/// The concepts that no group derives.
///
/// `gross-profit` never derives `GrossProfit`. A single-step filer chooses not to present gross
/// profit, and its cost of revenue can leave out depreciation.
const NEVER_DERIVED: [CanonicalElementKind; 1] = [IncomeStatementConcept::GrossProfit.element()];

/// The most days between the ends of two periods for which other owners in one stop the zero in the other. A fiscal year has up to
/// 371 days.
const DAYS_NEAR_OTHER_OWNERS: i32 = 371;

/// The children that are zero if absent only in the check, not in the derivation.
///
/// A filer that reports no exchange rate effect can still have one under a concept outside the
/// alias list. If the effect counted as zero, the rule would derive a wrong `NetChangeInCash`.
const ZERO_IN_CHECK_ONLY: [CanonicalElementKind; 1] =
    [CashFlowConcept::ExchangeRateEffect.element()];

/// The members of a closed group whose values carry a scope. A value with no scope covers the full
/// scope.
///
/// The three cash flow totals carry no scope: each is the total of one activity in either scope.
/// So a value of another concept counts with either scope.
const SCOPED: [CanonicalElementKind; 2] = [
    CashFlowConcept::NetChangeInCash.element(),
    CashFlowConcept::ExchangeRateEffect.element(),
];

/// Applies the rules `core/roll-up/<group>@1` to the series of one entity, and returns the derived
/// facts.
///
/// `fourth_quarters` holds the facts of `core/period/q4-from-fy@2` for the same series. The rule
/// reads them as it reads `series.facts`.
///
/// A closed group with exactly one unknown member gives that member: the parent, the start of a
/// step, or a child. The members satisfy parent = start + Σ(weight × child). A member is unknown if
/// the series holds no value for it at the period. A child that is zero if absent counts as known
/// with zero, except `ExchangeRateEffect` and a child with a filed value only in another unit. Open groups derive nothing, and `gross-profit` never
/// derives `GrossProfit`. A noncontrolling interest does not count as zero if a net income of the parent of the kind
/// [`RuleId::REPLACED_TOTAL_KIND`] ends at most 371 days before or after. The company then has other owners, so the group derives nothing
/// without a value for them. If the period has a net income of the parent of another kind, the interest still counts as zero.
///
/// `templates` gives the groups of each period. A period of a bank also gets the closed groups of a
/// bank, such as `bank-revenue`. A period whose filing has no classified balance sheet skips the
/// groups `assets` and `liabilities`.
///
/// The rule reads only values without dimensions. The identities of the tree do not hold for the
/// value of one segment.
///
/// The rule derives each unit of a period on its own. Many foreign filers add a translation into US dollars to the newest
/// period. The group derives nothing in a unit if dedup blocks a member there. It also derives nothing if a child that is
/// zero if absent has a filed value only in another unit. So a noncontrolling interest that the filer did not translate
/// never counts as zero. It also derives nothing if two facts
/// that [`Statement`](super::statement::Statement) counts in the group have different exact
/// starts, such as a quarter and a 4-month stub, or if a counted concept has two values, such as
/// two short durations of one end. A member with no value counts as the members of
/// the group that makes it, so the group derives nothing even if its own inputs share one start.
/// The group also derives nothing if two members with a value differ in scope, such as a
/// `NetChangeInCash` with no scope and an `ExchangeRateEffect` with `ExcludesRestrictedCash`.
/// [`check_roll_ups`](super::roll_up_check::check_roll_ups) reports such a group.
///
/// If a closed group that only the template has, such as `bank-revenue`, fails its check, it stops
/// each closed group that shares a member with it. A stopped group derives nothing for the period.
/// So a filed `Revenue` that is not the net revenue of a bank gives no other line. The check reads
/// the values derived so far. A failed group of [`groups`], such as `gross-profit`, stops no group.
///
/// The rule repeats until no group gives a new value, so a derived value can feed another group. In
/// each pass, it visits the closed groups that only a template has, then those of [`groups`]. The
/// first group that gives a value wins.
///
/// The fact takes the period, the unit, and the release of its first known member. The confidence
/// is [`Confidence::Derived`], or the weakest confidence of an input. The fact has `restated` if an
/// input has it. A derived `NetChangeInCash` or `ExchangeRateEffect` takes the scope of the
/// input that carries one. Any other derived fact has no scope.
#[must_use]
pub fn derive_from_closed_groups(
    series: &Series,
    fourth_quarters: &[StandardizedFact],
    templates: &PeriodTemplates<'_>,
) -> Vec<StandardizedFact> {
    let own: Vec<&Group> = Template::ALL
        .into_iter()
        .flat_map(Template::own_groups)
        .filter(|group| group.closed)
        .collect();
    // The groups of a template run first, so a failed one stops a core group in the same pass.
    let closed: Vec<(&Group, Vec<Member>)> = own
        .iter()
        .copied()
        .chain(groups().filter(|group| group.closed))
        .map(|group| (group, members(*group)))
        .collect();
    let mut known = KnownValues::of(series, fourth_quarters);
    // A derived value enters the slot of its inputs, so no pass adds a slot.
    let slots: Vec<(Slot, Vec<&Group>)> = known
        .slots()
        .into_iter()
        .map(|slot| {
            let groups = templates.groups_at(&slot.entity, slot.period_end);
            (slot, groups)
        })
        .collect();
    let mut derived = Vec::new();
    loop {
        let before = derived.len();
        for (group, members) in &closed {
            for (slot, groups) in slots.iter().filter(|(_, groups)| groups.contains(group)) {
                let fact = known
                    .derive(group, members, slot, groups)
                    .filter(|_| !known.is_stopped(group, &own, slot, groups));
                if let Some(fact) = fact {
                    known.insert(slot.clone(), fact.clone());
                    derived.push(fact);
                }
            }
        }
        if derived.len() == before {
            return derived;
        }
    }
}

/// Returns the ID of the rule that derives a member of `group`, such as
/// `core/roll-up/liabilities@1`.
///
/// # Panics
///
/// Never in practice: each group has a kebab-case name without whitespace, so the ID always parses.
#[must_use]
pub fn roll_up_rule(group: GroupName) -> RuleId {
    RuleId::from_str(&format!("core/roll-up/{group}@1"))
        .expect("Given a kebab-case group name without whitespace, the rule ID should always parse")
}

/// One member of a group, with its sign in the sum that equals zero: parent − start − Σ(weight ×
/// child) = 0.
///
/// `zero_if_absent` is the field of the placement. The derivation leaves out the children of
/// [`ZERO_IN_CHECK_ONLY`].
#[derive(Debug)]
pub(super) struct Member {
    pub(super) concept: CanonicalElementKind,
    pub(super) sign: Weight,
    pub(super) zero_if_absent: bool,
}

/// Returns the parent, the start of a step, and the children of `group`, in this order. The
/// children keep the order of [`placements`].
pub(super) fn members(group: Group) -> Vec<Member> {
    let parent = Member {
        concept: group.parent,
        sign: Weight::Plus,
        zero_if_absent: false,
    };
    let start = match group.kind {
        GroupKind::Step { start } => Some(Member {
            concept: start,
            sign: Weight::Minus,
            zero_if_absent: false,
        }),
        GroupKind::Breakdown => None,
    };
    let children = placements().filter_map(|(concept, placement)| match placement {
        Placement::Child {
            group: name,
            weight,
            zero_if_absent,
        } if name == group.name => Some(Member {
            concept,
            sign: opposite(weight),
            zero_if_absent,
        }),
        _ => None,
    });
    std::iter::once(parent)
        .chain(start)
        .chain(children)
        .collect()
}

/// Returns `true` if a concept is a member of both `left` and `right`.
fn share_member(left: &Group, right: &Group) -> bool {
    let others = members(*right);
    members(*left)
        .iter()
        .any(|member| others.iter().any(|other| other.concept == member.concept))
}

const fn opposite(weight: Weight) -> Weight {
    match weight {
        Weight::Minus => Weight::Plus,
        Weight::Plus => Weight::Minus,
    }
}

/// Returns the concepts of the members of `group` with a value, if two of the members differ in
/// scope. Returns `None` if the members share one scope.
///
/// `value_of` gives the fact of a concept in one period. Only the concepts of [`SCOPED`] carry a
/// scope. The concepts keep the order of [`members`].
pub(super) fn mixed_scopes<'a>(
    group: Group,
    value_of: impl Fn(CanonicalElementKind) -> Option<&'a StandardizedFact>,
) -> Option<Vec<CanonicalElementKind>> {
    let facts: Vec<&StandardizedFact> = members(group)
        .iter()
        .filter_map(|member| value_of(member.concept))
        .collect();
    let mut scopes = facts
        .iter()
        .filter(|fact| SCOPED.contains(&fact.concept))
        .map(|fact| fact.scope);
    let first = scopes.next()?;
    scopes
        .any(|scope| scope != first)
        .then(|| facts.iter().map(|fact| fact.concept).collect())
}

/// Returns the members of the closed group `group` with a value, if the group fails its check: the
/// start and the weighted children differ from the parent by more than the tolerance.
///
/// `facts_of` gives the facts of a concept in one period and unit, and `is_blocked` tells whether
/// dedup blocks a concept there. `groups` holds the groups of the period. Returns `None` if the
/// group holds or if it gets no check, as [`check_roll_ups`](super::roll_up_check::check_roll_ups)
/// says.
pub(super) fn failed_inputs<'a>(
    group: Group,
    groups: &[&Group],
    facts_of: impl Fn(CanonicalElementKind) -> Vec<&'a StandardizedFact>,
    is_blocked: impl Fn(CanonicalElementKind) -> bool,
) -> Option<Vec<&'a StandardizedFact>> {
    let value_of = |concept| facts_of(concept).first().copied();
    if mixed_starts(group, groups, &facts_of).is_some() || mixed_scopes(group, value_of).is_some() {
        return None;
    }
    let mut difference = BigDecimal::default();
    let mut facts = Vec::new();
    for member in members(group) {
        if is_blocked(member.concept) {
            return None;
        }
        match value_of(member.concept) {
            Some(fact) => {
                difference += signed(member.sign, &fact.value);
                facts.push(fact);
            }
            None if member.zero_if_absent => {}
            None => return None,
        }
    }
    exceeds_tolerance(&difference, &facts, ROLL_UP_TOLERANCE_BASIS_POINTS).then_some(facts)
}

/// Returns the scope of a value of `concept` derived from `inputs`: the scope of the first input
/// that carries one, if `concept` carries a scope, and `None` otherwise.
fn derived_scope(concept: CanonicalElementKind, inputs: &[&StandardizedFact]) -> Option<Scope> {
    if !SCOPED.contains(&concept) {
        return None;
    }
    inputs
        .iter()
        .find(|fact| SCOPED.contains(&fact.concept))
        .and_then(|fact| fact.scope)
}

/// Returns `value` with the sign `sign`.
pub(super) fn signed(sign: Weight, value: &BigDecimal) -> BigDecimal {
    match sign {
        Weight::Minus => -value,
        Weight::Plus => value.clone(),
    }
}

/// The period and the unit of a value without dimensions. The period is the end and the length in quarters, not the exact
/// start. The slot leaves out the concept. A concept can hold two values in one slot,
/// such as two short durations of one end.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Slot {
    entity: EntityId,
    period_end: Date,
    quarters: u16,
    dimensions: Dimensions,
    unit: Unit,
}

impl Slot {
    fn of(key: SeriesKey) -> Self {
        Self {
            entity: key.entity,
            period_end: key.period_end,
            quarters: key.quarters,
            dimensions: key.dimensions,
            unit: key.unit,
        }
    }
}

/// A period and a concept, without the unit.
type ConceptAtPeriod = (EntityId, Date, u16, CanonicalElementKind);

/// The values of each slot by concept, the concepts that dedup blocks in each slot, the units of each concept before
/// the derivation, and the period ends of the values that show other owners.
#[derive(Debug)]
struct KnownValues {
    values: BTreeMap<Slot, BTreeMap<CanonicalElementKind, Vec<StandardizedFact>>>,
    blocked: BTreeMap<Slot, BTreeSet<CanonicalElementKind>>,
    /// The units in which a concept has a value or a conflict. Fourth quarters count. Values that this rule derives do not count.
    units: BTreeMap<ConceptAtPeriod, BTreeSet<Unit>>,
    /// The end of each period whose net income of the parent replaces a filed total of all owners.
    ends_with_other_owners: BTreeMap<EntityId, BTreeSet<Date>>,
}

impl KnownValues {
    fn of(series: &Series, fourth_quarters: &[StandardizedFact]) -> Self {
        let mut known = Self {
            values: BTreeMap::new(),
            blocked: BTreeMap::new(),
            units: BTreeMap::new(),
            ends_with_other_owners: BTreeMap::new(),
        };
        for key in series
            .blocked
            .iter()
            .filter(|key| key.dimensions.is_empty())
        {
            known.add_unit(key);
            known
                .blocked
                .entry(Slot::of(key.clone()))
                .or_default()
                .insert(key.concept);
        }
        for fact in series
            .facts
            .iter()
            .chain(fourth_quarters)
            .filter(|fact| fact.dimensions.is_empty())
        {
            if fact.concept == IncomeStatementConcept::NetIncomeAttributableToParent.element()
                && fact.rule.kind() == RuleId::REPLACED_TOTAL_KIND
            {
                known
                    .ends_with_other_owners
                    .entry(fact.entity.clone())
                    .or_default()
                    .insert(fact.period.end());
            }
            let key = fact.series_key();
            known.add_unit(&key);
            known.insert(Slot::of(key), fact.clone());
        }
        known
    }

    fn add_unit(&mut self, key: &SeriesKey) {
        self.units
            .entry((
                key.entity.clone(),
                key.period_end,
                key.quarters,
                key.concept,
            ))
            .or_default()
            .insert(key.unit.clone());
    }

    /// Returns `true` if `concept` has no value and no conflict in the unit of `slot`, but one in another unit.
    fn is_only_in_another_unit(&self, concept: CanonicalElementKind, slot: &Slot) -> bool {
        let period = (slot.entity.clone(), slot.period_end, slot.quarters, concept);
        self.units
            .get(&period)
            .is_some_and(|units| !units.contains(&slot.unit))
    }

    /// Returns `true` if `concept` is the noncontrolling interest, a value that shows other owners ends at most
    /// [`DAYS_NEAR_OTHER_OWNERS`] days before or after `slot`, and `slot` has no net income of the parent or only a replacing one.
    fn has_unreported_interest(&self, concept: CanonicalElementKind, slot: &Slot) -> bool {
        let has_other_parent_income = || {
            self.values
                .get(slot)
                .and_then(|values| {
                    values.get(&IncomeStatementConcept::NetIncomeAttributableToParent.element())
                })
                .into_iter()
                .flatten()
                .any(|fact| fact.rule.kind() != RuleId::REPLACED_TOTAL_KIND)
        };
        concept == IncomeStatementConcept::NetIncomeAttributableToNoncontrollingInterest.element()
            && !has_other_parent_income()
            && self
                .ends_with_other_owners
                .get(&slot.entity)
                .into_iter()
                .flatten()
                .any(|end| (*end - slot.period_end).get_days().abs() <= DAYS_NEAR_OTHER_OWNERS)
    }

    fn slots(&self) -> Vec<Slot> {
        self.values.keys().cloned().collect()
    }

    fn insert(&mut self, slot: Slot, fact: StandardizedFact) {
        self.values
            .entry(slot)
            .or_default()
            .entry(fact.concept)
            .or_default()
            .push(fact);
    }

    /// Returns the value that `group` with `members` gives for its one unknown member in `slot`,
    /// or `None` if the group gives no value. `groups` holds the groups of the period.
    fn derive(
        &self,
        group: &Group,
        members: &[Member],
        slot: &Slot,
        groups: &[&Group],
    ) -> Option<StandardizedFact> {
        let values = self.values.get(slot)?;
        let value_of = |concept| match values.get(&concept).map(Vec::as_slice) {
            Some([fact]) => Some(fact),
            _ => None,
        };
        let facts_of = |concept| {
            values
                .get(&concept)
                .map_or_else(Vec::new, |facts| facts.iter().collect())
        };
        if mixed_starts(*group, groups, facts_of).is_some()
            || mixed_scopes(*group, value_of).is_some()
        {
            return None;
        }
        let blocked = self.blocked.get(slot);
        let mut unknown = None;
        let mut inputs: Vec<(Weight, &StandardizedFact)> = Vec::new();
        for member in members {
            if blocked.is_some_and(|concepts| concepts.contains(&member.concept)) {
                return None;
            }
            match values.get(&member.concept).map(Vec::as_slice) {
                Some([fact]) => inputs.push((member.sign, fact)),
                None if self.has_unreported_interest(member.concept, slot) => return None,
                None if member.zero_if_absent
                    && self.is_only_in_another_unit(member.concept, slot) =>
                {
                    return None;
                }
                None if member.zero_if_absent && !ZERO_IN_CHECK_ONLY.contains(&member.concept) => {}
                None if unknown.is_none() => unknown = Some(member),
                _ => return None,
            }
        }
        let unknown = unknown.filter(|member| !NEVER_DERIVED.contains(&member.concept))?;
        let (_, first) = *inputs.first()?;
        let sum: BigDecimal = inputs
            .iter()
            .map(|(sign, fact)| signed(*sign, &fact.value))
            .sum();
        let facts: Vec<&StandardizedFact> = inputs.iter().map(|(_, fact)| *fact).collect();
        Some(StandardizedFact {
            entity: first.entity.clone(),
            concept: unknown.concept,
            period: first.period,
            unit: first.unit.clone(),
            dimensions: first.dimensions.clone(),
            value: signed(opposite(unknown.sign), &sum),
            confidence: inputs
                .iter()
                .map(|(_, fact)| fact.confidence)
                .fold(Confidence::Derived, Confidence::max),
            rule: roll_up_rule(group.name),
            release: first.release.clone(),
            inputs: inputs
                .iter()
                .flat_map(|(_, fact)| fact.inputs.iter().cloned())
                .collect(),
            restated: inputs.iter().any(|(_, fact)| fact.restated),
            scope: derived_scope(unknown.concept, &facts),
        })
    }

    /// Returns `true` if `group` shares a member with another group that fails its check in `slot`
    /// and that is in `own`, the closed groups that only a template has.
    ///
    /// `groups` holds the groups of the period.
    fn is_stopped(&self, group: &Group, own: &[&Group], slot: &Slot, groups: &[&Group]) -> bool {
        let facts_of = |concept| {
            self.values
                .get(slot)
                .and_then(|values| values.get(&concept))
                .into_iter()
                .flatten()
                .collect()
        };
        let is_blocked = |concept| {
            self.blocked
                .get(slot)
                .is_some_and(|concepts| concepts.contains(&concept))
        };
        groups
            .iter()
            .filter(|other| **other != group && own.contains(other) && share_member(group, other))
            .any(|other| failed_inputs(**other, groups, facts_of, is_blocked).is_some())
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::elements::BalanceSheetConcept;
    use crate::core::fact::FactKey;
    use crate::core::period::{Duration, Period};
    use crate::core::release::{Sha256, TaxonomyRelease};
    use crate::tests::fixtures::sample_fact::{date, in_cloud_segment, standardized};
    use crate::tests::fixtures::sample_template::quarterly_report;

    /// The concept, value, confidence, and rule of a derived fact.
    type Summary = (CanonicalElementKind, BigDecimal, Confidence, String);

    fn instant() -> Period {
        Period::Instant {
            end: date(2026, 9, 30),
        }
    }

    fn quarter() -> Period {
        Period::Duration(
            Duration::from_dates(date(2026, 7, 1), date(2026, 9, 30))
                .expect("Given an end after the start, the creation should always succeed"),
        )
    }

    fn value(
        concept: impl Into<CanonicalElementKind>,
        period: Period,
        amount: &str,
    ) -> StandardizedFact {
        let mut fact = standardized(period, amount);
        fact.concept = concept.into();
        fact
    }

    /// Returns the duration from `start` to 2026-09-30.
    fn since(start: Date) -> Period {
        Period::Duration(
            Duration::from_dates(start, date(2026, 9, 30))
                .expect("Given a start before the end, the creation should always succeed"),
        )
    }

    fn balance_sheet(concept: BalanceSheetConcept, amount: &str) -> StandardizedFact {
        value(concept.element(), instant(), amount)
    }

    fn series(facts: Vec<StandardizedFact>) -> Series {
        Series {
            facts,
            blocked: Vec::new(),
        }
    }

    fn summary(facts: Vec<StandardizedFact>) -> Vec<Summary> {
        facts
            .into_iter()
            .map(|fact| {
                (
                    fact.concept,
                    fact.value,
                    fact.confidence,
                    fact.rule.to_string(),
                )
            })
            .collect()
    }

    fn derived(concept: CanonicalElementKind, amount: i64, rule: &str) -> Summary {
        (
            concept,
            BigDecimal::from(amount),
            Confidence::Derived,
            rule.to_string(),
        )
    }

    #[test]
    fn should_derive_liabilities_when_temporary_equity_is_absent() {
        let facts = series(vec![
            balance_sheet(BalanceSheetConcept::LiabilitiesAndEquity, "7216"),
            balance_sheet(BalanceSheetConcept::Equity, "-252"),
            balance_sheet(BalanceSheetConcept::EquityAttributableToParent, "-252"),
        ]);

        let expected_result = vec![derived(
            BalanceSheetConcept::Liabilities.element(),
            7468,
            "core/roll-up/liabilities-and-equity@1",
        )];

        let result = summary(derive_from_closed_groups(
            &facts,
            &[],
            &PeriodTemplates::default(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_nothing_when_the_members_of_a_closed_group_carry_a_business_segment() {
        let facts = series(in_cloud_segment(vec![
            balance_sheet(BalanceSheetConcept::LiabilitiesAndEquity, "7216"),
            balance_sheet(BalanceSheetConcept::Equity, "-252"),
            balance_sheet(BalanceSheetConcept::EquityAttributableToParent, "-252"),
        ]));

        let expected_result: Vec<Summary> = Vec::new();

        let result = summary(derive_from_closed_groups(
            &facts,
            &[],
            &PeriodTemplates::default(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_non_current_liabilities_from_derived_liabilities_when_the_chain_holds_in_one_pass()
     {
        let facts = series(vec![
            balance_sheet(BalanceSheetConcept::LiabilitiesAndEquity, "100"),
            balance_sheet(BalanceSheetConcept::Equity, "40"),
            balance_sheet(BalanceSheetConcept::EquityAttributableToParent, "40"),
            balance_sheet(BalanceSheetConcept::CurrentLiabilities, "25"),
        ]);

        let expected_result = vec![
            derived(
                BalanceSheetConcept::Liabilities.element(),
                60,
                "core/roll-up/liabilities-and-equity@1",
            ),
            derived(
                BalanceSheetConcept::NonCurrentLiabilities.element(),
                35,
                "core/roll-up/liabilities@1",
            ),
        ];

        let result = summary(derive_from_closed_groups(
            &facts,
            &[],
            &PeriodTemplates::default(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_liabilities_from_derived_equity_when_a_later_group_feeds_an_earlier_group() {
        let facts = series(vec![
            balance_sheet(BalanceSheetConcept::LiabilitiesAndEquity, "100"),
            balance_sheet(BalanceSheetConcept::EquityAttributableToParent, "40"),
        ]);

        let expected_result = vec![
            derived(
                BalanceSheetConcept::Equity.element(),
                40,
                "core/roll-up/equity@1",
            ),
            derived(
                BalanceSheetConcept::Liabilities.element(),
                60,
                "core/roll-up/liabilities-and-equity@1",
            ),
        ];

        let result = summary(derive_from_closed_groups(
            &facts,
            &[],
            &PeriodTemplates::default(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_liabilities_from_the_first_group_when_two_closed_groups_can_derive_it() {
        let facts = series(vec![
            balance_sheet(BalanceSheetConcept::LiabilitiesAndEquity, "100"),
            balance_sheet(BalanceSheetConcept::Equity, "40"),
            balance_sheet(BalanceSheetConcept::EquityAttributableToParent, "40"),
            balance_sheet(BalanceSheetConcept::CurrentLiabilities, "10"),
            balance_sheet(BalanceSheetConcept::NonCurrentLiabilities, "20"),
        ]);

        let expected_result = vec![derived(
            BalanceSheetConcept::Liabilities.element(),
            60,
            "core/roll-up/liabilities-and-equity@1",
        )];

        let result = summary(derive_from_closed_groups(
            &facts,
            &[],
            &PeriodTemplates::default(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_net_income_when_the_noncontrolling_interest_is_absent() {
        let facts = series(vec![value(
            IncomeStatementConcept::NetIncomeAttributableToParent.element(),
            quarter(),
            "230",
        )]);

        let expected_result = vec![derived(
            IncomeStatementConcept::NetIncome.element(),
            230,
            "core/roll-up/net-income-attribution@1",
        )];

        let result = summary(derive_from_closed_groups(
            &facts,
            &[],
            &PeriodTemplates::default(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_nothing_when_the_exchange_rate_effect_is_absent() {
        let facts = series(vec![
            value(
                CashFlowConcept::OperatingCashFlow.element(),
                quarter(),
                "390",
            ),
            value(
                CashFlowConcept::InvestingCashFlow.element(),
                quarter(),
                "-138",
            ),
            value(
                CashFlowConcept::FinancingCashFlow.element(),
                quarter(),
                "-114",
            ),
        ]);

        let expected_result: Vec<Summary> = Vec::new();

        let result = summary(derive_from_closed_groups(
            &facts,
            &[],
            &PeriodTemplates::default(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_the_net_change_in_cash_when_the_exchange_rate_effect_is_known() {
        let facts = series(vec![
            value(
                CashFlowConcept::OperatingCashFlow.element(),
                quarter(),
                "390",
            ),
            value(
                CashFlowConcept::InvestingCashFlow.element(),
                quarter(),
                "-138",
            ),
            value(
                CashFlowConcept::FinancingCashFlow.element(),
                quarter(),
                "-114",
            ),
            value(
                CashFlowConcept::ExchangeRateEffect.element(),
                quarter(),
                "-1",
            ),
        ]);

        let expected_result = vec![derived(
            CashFlowConcept::NetChangeInCash.element(),
            137,
            "core/roll-up/net-change-in-cash@1",
        )];

        let result = summary(derive_from_closed_groups(
            &facts,
            &[],
            &PeriodTemplates::default(),
        ));

        assert_eq!(result, expected_result);
    }

    /// Returns `fact` with the scope `ExcludesRestrictedCash`.
    fn without_restricted_cash(mut fact: StandardizedFact) -> StandardizedFact {
        fact.scope = Some(Scope::ExcludesRestrictedCash);
        fact
    }

    /// Returns the three cash flow totals of the quarter, with no scope.
    fn cash_flow_totals() -> Vec<StandardizedFact> {
        vec![
            value(
                CashFlowConcept::OperatingCashFlow.element(),
                quarter(),
                "390",
            ),
            value(
                CashFlowConcept::InvestingCashFlow.element(),
                quarter(),
                "-138",
            ),
            value(
                CashFlowConcept::FinancingCashFlow.element(),
                quarter(),
                "-114",
            ),
        ]
    }

    #[test]
    fn should_give_the_derived_net_change_in_cash_the_scope_of_the_exchange_rate_effect_when_the_effect_leaves_out_restricted_cash()
     {
        let mut facts = cash_flow_totals();
        facts.push(without_restricted_cash(value(
            CashFlowConcept::ExchangeRateEffect.element(),
            quarter(),
            "-1",
        )));
        let facts = series(facts);

        let expected_result = vec![(
            CashFlowConcept::NetChangeInCash.element(),
            Some(Scope::ExcludesRestrictedCash),
        )];

        let result: Vec<(CanonicalElementKind, Option<Scope>)> =
            derive_from_closed_groups(&facts, &[], &PeriodTemplates::default())
                .into_iter()
                .map(|fact| (fact.concept, fact.scope))
                .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_derived_exchange_rate_effect_the_scope_of_the_change_in_cash_when_the_change_leaves_out_restricted_cash()
     {
        let mut facts = cash_flow_totals();
        facts.push(without_restricted_cash(value(
            CashFlowConcept::NetChangeInCash.element(),
            quarter(),
            "137",
        )));
        let facts = series(facts);

        let expected_result = vec![(
            CashFlowConcept::ExchangeRateEffect.element(),
            Some(Scope::ExcludesRestrictedCash),
        )];

        let result: Vec<(CanonicalElementKind, Option<Scope>)> =
            derive_from_closed_groups(&facts, &[], &PeriodTemplates::default())
                .into_iter()
                .map(|fact| (fact.concept, fact.scope))
                .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_scope_to_a_derived_cash_flow_total_when_the_change_in_cash_leaves_out_restricted_cash()
     {
        let facts = series(vec![
            value(
                CashFlowConcept::OperatingCashFlow.element(),
                quarter(),
                "390",
            ),
            value(
                CashFlowConcept::InvestingCashFlow.element(),
                quarter(),
                "-138",
            ),
            without_restricted_cash(value(
                CashFlowConcept::ExchangeRateEffect.element(),
                quarter(),
                "-1",
            )),
            without_restricted_cash(value(
                CashFlowConcept::NetChangeInCash.element(),
                quarter(),
                "137",
            )),
        ]);

        let expected_result = vec![(CashFlowConcept::FinancingCashFlow.element(), None)];

        let result: Vec<(CanonicalElementKind, Option<Scope>)> =
            derive_from_closed_groups(&facts, &[], &PeriodTemplates::default())
                .into_iter()
                .map(|fact| (fact.concept, fact.scope))
                .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_nothing_when_the_change_in_cash_and_the_exchange_rate_effect_differ_in_scope()
    {
        let facts = series(vec![
            value(
                CashFlowConcept::OperatingCashFlow.element(),
                quarter(),
                "390",
            ),
            value(
                CashFlowConcept::InvestingCashFlow.element(),
                quarter(),
                "-138",
            ),
            without_restricted_cash(value(
                CashFlowConcept::ExchangeRateEffect.element(),
                quarter(),
                "-1",
            )),
            value(CashFlowConcept::NetChangeInCash.element(), quarter(), "137"),
        ]);

        let expected_result: Vec<Summary> = Vec::new();

        let result = summary(derive_from_closed_groups(
            &facts,
            &[],
            &PeriodTemplates::default(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_no_operating_cash_flow_when_a_child_of_the_unknown_member_holds_two_short_durations()
     {
        let month = since(date(2026, 9, 1));
        let facts = series(vec![
            value(CashFlowConcept::NetChangeInCash.element(), month, "137"),
            value(CashFlowConcept::InvestingCashFlow.element(), month, "-138"),
            value(CashFlowConcept::FinancingCashFlow.element(), month, "-114"),
            value(CashFlowConcept::ExchangeRateEffect.element(), month, "-1"),
            value(IncomeStatementConcept::NetIncome.element(), month, "147"),
            value(
                CashFlowConcept::ShareBasedCompensation.element(),
                month,
                "16",
            ),
            value(
                CashFlowConcept::ShareBasedCompensation.element(),
                since(date(2026, 9, 16)),
                "8",
            ),
        ]);

        // Only `net-income-attribution` derives. `net-change-in-cash` counts the children of the
        // unknown operating cash flow, and share-based compensation has two starts.
        let expected_result = vec![derived(
            IncomeStatementConcept::NetIncomeAttributableToParent.element(),
            147,
            "core/roll-up/net-income-attribution@1",
        )];

        let result = summary(derive_from_closed_groups(
            &facts,
            &[],
            &PeriodTemplates::default(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_nothing_when_the_members_of_a_closed_group_have_two_exact_starts() {
        let four_months = since(date(2026, 6, 1));
        let facts = series(vec![
            value(
                CashFlowConcept::OperatingCashFlow.element(),
                since(date(2026, 7, 1)),
                "390",
            ),
            value(
                CashFlowConcept::InvestingCashFlow.element(),
                four_months,
                "-138",
            ),
            value(
                CashFlowConcept::FinancingCashFlow.element(),
                four_months,
                "-114",
            ),
            value(
                CashFlowConcept::ExchangeRateEffect.element(),
                four_months,
                "-1",
            ),
        ]);

        let expected_result: Vec<Summary> = Vec::new();

        let result = summary(derive_from_closed_groups(
            &facts,
            &[],
            &PeriodTemplates::default(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_no_operating_cash_flow_when_the_children_of_the_unknown_member_have_two_exact_starts()
     {
        let four_months = since(date(2026, 6, 1));
        let facts = series(vec![
            value(
                CashFlowConcept::NetChangeInCash.element(),
                four_months,
                "137",
            ),
            value(
                CashFlowConcept::InvestingCashFlow.element(),
                four_months,
                "-138",
            ),
            value(
                CashFlowConcept::FinancingCashFlow.element(),
                four_months,
                "-114",
            ),
            value(
                CashFlowConcept::ExchangeRateEffect.element(),
                four_months,
                "-1",
            ),
            value(
                IncomeStatementConcept::NetIncome.element(),
                since(date(2026, 7, 1)),
                "147",
            ),
            value(
                CashFlowConcept::ShareBasedCompensation.element(),
                four_months,
                "16",
            ),
        ]);

        // Only `net-income-attribution` derives. `net-change-in-cash` counts the children of the
        // missing operating cash flow, which have two starts.
        let expected_result = vec![derived(
            IncomeStatementConcept::NetIncomeAttributableToParent.element(),
            147,
            "core/roll-up/net-income-attribution@1",
        )];

        let result = summary(derive_from_closed_groups(
            &facts,
            &[],
            &PeriodTemplates::default(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_nothing_when_gross_profit_is_the_unknown_member() {
        let facts = series(vec![
            value(IncomeStatementConcept::Revenue.element(), quarter(), "1000"),
            value(
                IncomeStatementConcept::CostOfRevenue.element(),
                quarter(),
                "600",
            ),
        ]);

        let expected_result: Vec<Summary> = Vec::new();

        let result = summary(derive_from_closed_groups(
            &facts,
            &[],
            &PeriodTemplates::default(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_the_cost_of_revenue_when_revenue_and_gross_profit_are_known() {
        let facts = series(vec![
            value(IncomeStatementConcept::Revenue.element(), quarter(), "1000"),
            value(
                IncomeStatementConcept::GrossProfit.element(),
                quarter(),
                "400",
            ),
        ]);

        let expected_result = vec![derived(
            IncomeStatementConcept::CostOfRevenue.element(),
            600,
            "core/roll-up/gross-profit@1",
        )];

        let result = summary(derive_from_closed_groups(
            &facts,
            &[],
            &PeriodTemplates::default(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_revenue_when_gross_profit_and_the_cost_of_revenue_are_known() {
        let facts = series(vec![
            value(
                IncomeStatementConcept::GrossProfit.element(),
                quarter(),
                "400",
            ),
            value(
                IncomeStatementConcept::CostOfRevenue.element(),
                quarter(),
                "600",
            ),
        ]);

        let expected_result = vec![derived(
            IncomeStatementConcept::Revenue.element(),
            1000,
            "core/roll-up/gross-profit@1",
        )];

        let result = summary(derive_from_closed_groups(
            &facts,
            &[],
            &PeriodTemplates::default(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_nothing_when_the_group_is_open() {
        let facts = series(vec![
            balance_sheet(BalanceSheetConcept::CashAndEquivalents, "388"),
            balance_sheet(BalanceSheetConcept::ShortTermInvestments, "0"),
            balance_sheet(BalanceSheetConcept::AccountsReceivable, "1262"),
            balance_sheet(BalanceSheetConcept::Inventory, "0"),
        ]);

        let expected_result: Vec<Summary> = Vec::new();

        let result = summary(derive_from_closed_groups(
            &facts,
            &[],
            &PeriodTemplates::default(),
        ));

        assert_eq!(result, expected_result);
    }

    /// Returns `fact` with the unit yuan.
    fn in_yuan(mut fact: StandardizedFact) -> StandardizedFact {
        fact.unit = Unit::from_str("CNY")
            .expect("Given a hardcoded currency code, the parse should always succeed");
        fact
    }

    #[test]
    fn should_derive_the_member_in_each_unit_when_the_filer_adds_a_translation() {
        let facts = series(vec![
            in_yuan(balance_sheet(BalanceSheetConcept::Equity, "700")),
            in_yuan(balance_sheet(
                BalanceSheetConcept::NoncontrollingInterest,
                "70",
            )),
            balance_sheet(BalanceSheetConcept::Equity, "100"),
            balance_sheet(BalanceSheetConcept::NoncontrollingInterest, "10"),
        ]);

        let expected_result = vec![
            (
                BalanceSheetConcept::EquityAttributableToParent.element(),
                BigDecimal::from(630),
                "CNY".to_string(),
            ),
            (
                BalanceSheetConcept::EquityAttributableToParent.element(),
                BigDecimal::from(90),
                "USD".to_string(),
            ),
        ];

        let result: Vec<_> = derive_from_closed_groups(&facts, &[], &PeriodTemplates::default())
            .into_iter()
            .map(|fact| (fact.concept, fact.value, fact.unit.to_string()))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_nothing_in_the_translation_when_the_filer_did_not_translate_the_other_owners()
    {
        let facts = series(vec![
            in_yuan(balance_sheet(BalanceSheetConcept::Equity, "700")),
            in_yuan(balance_sheet(
                BalanceSheetConcept::NoncontrollingInterest,
                "70",
            )),
            balance_sheet(BalanceSheetConcept::Equity, "100"),
        ]);

        let expected_result = vec![(
            BalanceSheetConcept::EquityAttributableToParent.element(),
            BigDecimal::from(630),
            "CNY".to_string(),
        )];

        let result: Vec<_> = derive_from_closed_groups(&facts, &[], &PeriodTemplates::default())
            .into_iter()
            .map(|fact| (fact.concept, fact.value, fact.unit.to_string()))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_the_member_in_the_translation_when_the_filer_translated_only_the_others() {
        let facts = series(vec![
            in_yuan(balance_sheet(BalanceSheetConcept::Equity, "700")),
            in_yuan(balance_sheet(
                BalanceSheetConcept::NoncontrollingInterest,
                "70",
            )),
            in_yuan(balance_sheet(
                BalanceSheetConcept::EquityAttributableToParent,
                "630",
            )),
            balance_sheet(BalanceSheetConcept::Equity, "100"),
            balance_sheet(BalanceSheetConcept::NoncontrollingInterest, "10"),
        ]);

        let expected_result = vec![(
            BalanceSheetConcept::EquityAttributableToParent.element(),
            BigDecimal::from(90),
            "USD".to_string(),
        )];

        let result: Vec<_> = derive_from_closed_groups(&facts, &[], &PeriodTemplates::default())
            .into_iter()
            .map(|fact| (fact.concept, fact.value, fact.unit.to_string()))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_no_exchange_rate_effect_when_the_filer_reports_it_only_in_another_unit() {
        let mut facts = cash_flow_totals();
        facts.push(value(
            CashFlowConcept::NetChangeInCash.element(),
            quarter(),
            "138",
        ));
        facts.push(in_yuan(value(
            CashFlowConcept::ExchangeRateEffect.element(),
            quarter(),
            "-7",
        )));
        let facts = series(facts);

        let expected_result: Vec<Summary> = Vec::new();

        let result = summary(derive_from_closed_groups(
            &facts,
            &[],
            &PeriodTemplates::default(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_nothing_when_dedup_blocks_the_zero_if_absent_child_only_in_another_unit() {
        let interest = in_yuan(balance_sheet(
            BalanceSheetConcept::NoncontrollingInterest,
            "70",
        ));
        let facts = Series {
            facts: vec![balance_sheet(BalanceSheetConcept::Equity, "100")],
            blocked: vec![interest.series_key()],
        };

        let expected_result: Vec<Summary> = Vec::new();

        let result = summary(derive_from_closed_groups(
            &facts,
            &[],
            &PeriodTemplates::default(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_mark_the_derived_fact_restated_when_an_input_is_restated() {
        let mut equity = balance_sheet(BalanceSheetConcept::Equity, "-252");
        equity.restated = true;
        let facts = series(vec![
            balance_sheet(BalanceSheetConcept::LiabilitiesAndEquity, "7216"),
            balance_sheet(BalanceSheetConcept::EquityAttributableToParent, "-252"),
            equity,
        ]);

        let expected_result = vec![true];

        let result: Vec<bool> = derive_from_closed_groups(&facts, &[], &PeriodTemplates::default())
            .into_iter()
            .map(|fact| fact.restated)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_inputs_of_every_known_member_when_it_derives_a_member() {
        let liabilities_and_equity =
            balance_sheet(BalanceSheetConcept::LiabilitiesAndEquity, "7216");
        let mut equity = balance_sheet(BalanceSheetConcept::Equity, "-252");
        equity.inputs[0].copy_rank = 1;
        let facts = series(vec![
            liabilities_and_equity.clone(),
            balance_sheet(BalanceSheetConcept::EquityAttributableToParent, "-252"),
            equity.clone(),
        ]);

        let expected_result = vec![vec![
            liabilities_and_equity.inputs[0].clone(),
            equity.inputs[0].clone(),
        ]];

        let result: Vec<Vec<FactKey>> =
            derive_from_closed_groups(&facts, &[], &PeriodTemplates::default())
                .into_iter()
                .map(|fact| fact.inputs)
                .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_release_of_the_first_known_member_when_it_derives_a_member() {
        let liabilities_and_equity =
            balance_sheet(BalanceSheetConcept::LiabilitiesAndEquity, "7216");
        let mut equity = balance_sheet(BalanceSheetConcept::Equity, "-252");
        equity.release.checksum = Sha256::new([1; 32]);
        let facts = series(vec![
            liabilities_and_equity.clone(),
            balance_sheet(BalanceSheetConcept::EquityAttributableToParent, "-252"),
            equity,
        ]);

        let expected_result = vec![liabilities_and_equity.release];

        let result: Vec<TaxonomyRelease> =
            derive_from_closed_groups(&facts, &[], &PeriodTemplates::default())
                .into_iter()
                .map(|fact| fact.release)
                .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_nothing_when_dedup_blocks_the_zero_if_absent_child() {
        let liabilities_and_equity =
            balance_sheet(BalanceSheetConcept::LiabilitiesAndEquity, "7216");
        let mut temporary_equity = liabilities_and_equity.series_key();
        temporary_equity.concept = BalanceSheetConcept::TemporaryEquity.element();
        let facts = Series {
            facts: vec![
                liabilities_and_equity,
                balance_sheet(BalanceSheetConcept::Equity, "-252"),
                balance_sheet(BalanceSheetConcept::EquityAttributableToParent, "-252"),
            ],
            blocked: vec![temporary_equity],
        };

        let expected_result: Vec<Summary> = Vec::new();

        let result = summary(derive_from_closed_groups(
            &facts,
            &[],
            &PeriodTemplates::default(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_nothing_when_every_member_is_known() {
        let facts = series(vec![
            balance_sheet(BalanceSheetConcept::Assets, "7216"),
            balance_sheet(BalanceSheetConcept::CurrentAssets, "1846"),
            balance_sheet(BalanceSheetConcept::NonCurrentAssets, "5000"),
        ]);

        let expected_result: Vec<Summary> = Vec::new();

        let result = summary(derive_from_closed_groups(
            &facts,
            &[],
            &PeriodTemplates::default(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_weakest_confidence_when_an_input_is_computed() {
        let mut equity = balance_sheet(BalanceSheetConcept::Equity, "-252");
        equity.confidence = Confidence::Computed;
        let facts = series(vec![
            balance_sheet(BalanceSheetConcept::LiabilitiesAndEquity, "7216"),
            balance_sheet(BalanceSheetConcept::EquityAttributableToParent, "-252"),
            equity,
        ]);

        let expected_result = vec![Confidence::Computed];

        let result: Vec<Confidence> =
            derive_from_closed_groups(&facts, &[], &PeriodTemplates::default())
                .into_iter()
                .map(|fact| fact.confidence)
                .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_from_a_fourth_quarter_when_the_period_identity_gave_it() {
        let facts = series(Vec::new());
        let fourth_quarters = vec![value(
            IncomeStatementConcept::NetIncomeAttributableToParent.element(),
            quarter(),
            "230",
        )];

        let expected_result = vec![derived(
            IncomeStatementConcept::NetIncome.element(),
            230,
            "core/roll-up/net-income-attribution@1",
        )];

        let result = summary(derive_from_closed_groups(
            &facts,
            &fourth_quarters,
            &PeriodTemplates::default(),
        ));

        assert_eq!(result, expected_result);
    }

    fn income(concept: IncomeStatementConcept, amount: &str) -> StandardizedFact {
        value(concept.element(), quarter(), amount)
    }

    /// Returns the income statement of Banner for 2025 in thousand USD, which tags neither its
    /// revenue nor its noninterest income.
    fn banner() -> Series {
        series(vec![
            income(IncomeStatementConcept::NetInterestIncome, "587919"),
            income(IncomeStatementConcept::ProvisionForCreditLosses, "13045"),
            income(IncomeStatementConcept::NoninterestExpense, "408774"),
            income(IncomeStatementConcept::PretaxIncome, "238914"),
        ])
    }

    #[test]
    fn should_derive_the_revenue_and_then_the_noninterest_income_when_the_filing_is_a_bank() {
        let facts = banner();
        let (filings, assignments) = quarterly_report(Template::Bank, false);
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result = vec![
            derived(
                IncomeStatementConcept::Revenue.element(),
                660_733,
                "core/roll-up/bank-pretax-income@1",
            ),
            derived(
                IncomeStatementConcept::NoninterestIncome.element(),
                72_814,
                "core/roll-up/bank-revenue@1",
            ),
        ];

        let result = summary(derive_from_closed_groups(&facts, &[], &templates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_no_line_of_a_bank_when_the_filing_has_another_template() {
        let facts = banner();
        let (filings, assignments) = quarterly_report(Template::Industrial, true);
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result: Vec<Summary> = Vec::new();

        let result = summary(derive_from_closed_groups(&facts, &[], &templates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_no_line_of_a_bank_when_the_filing_has_no_template() {
        let facts = banner();

        let expected_result: Vec<Summary> = Vec::new();

        let result = summary(derive_from_closed_groups(
            &facts,
            &[],
            &PeriodTemplates::default(),
        ));

        assert_eq!(result, expected_result);
    }

    /// Returns a balance sheet with the noncurrent subtotals and without the current ones.
    fn only_non_current_subtotals() -> Series {
        series(vec![
            balance_sheet(BalanceSheetConcept::Assets, "100"),
            balance_sheet(BalanceSheetConcept::NonCurrentAssets, "60"),
            balance_sheet(BalanceSheetConcept::Liabilities, "50"),
            balance_sheet(BalanceSheetConcept::NonCurrentLiabilities, "20"),
        ])
    }

    #[test]
    fn should_derive_no_current_subtotal_when_the_balance_sheet_is_not_classified() {
        let facts = only_non_current_subtotals();
        let (filings, assignments) = quarterly_report(Template::Bank, false);
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result: Vec<Summary> = Vec::new();

        let result = summary(derive_from_closed_groups(&facts, &[], &templates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_both_current_subtotals_when_the_balance_sheet_is_classified() {
        let facts = only_non_current_subtotals();
        let (filings, assignments) = quarterly_report(Template::Industrial, true);
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result = vec![
            derived(
                BalanceSheetConcept::CurrentAssets.element(),
                40,
                "core/roll-up/assets@1",
            ),
            derived(
                BalanceSheetConcept::CurrentLiabilities.element(),
                30,
                "core/roll-up/liabilities@1",
            ),
        ];

        let result = summary(derive_from_closed_groups(&facts, &[], &templates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_no_revenue_of_a_bank_when_the_lines_of_the_revenue_have_two_exact_starts() {
        let facts = series(vec![
            value(
                IncomeStatementConcept::NetInterestIncome.element(),
                since(date(2026, 6, 1)),
                "60",
            ),
            income(IncomeStatementConcept::NoninterestIncome, "40"),
            income(IncomeStatementConcept::ProvisionForCreditLosses, "10"),
            income(IncomeStatementConcept::NoninterestExpense, "50"),
            income(IncomeStatementConcept::PretaxIncome, "30"),
        ]);
        let (filings, assignments) = quarterly_report(Template::Bank, false);
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result: Vec<Summary> = Vec::new();

        let result = summary(derive_from_closed_groups(&facts, &[], &templates));

        assert_eq!(result, expected_result);
    }

    /// Returns the income statement of a bank in million USD that lacks its noninterest expense.
    ///
    /// The net revenue is 3,385, as at Zions. Its split into two lines, the provision, and the
    /// pretax income are made up.
    fn bank_without_noninterest_expense(revenue: &str) -> Vec<StandardizedFact> {
        vec![
            income(IncomeStatementConcept::NetInterestIncome, "2600"),
            income(IncomeStatementConcept::NoninterestIncome, "785"),
            income(IncomeStatementConcept::Revenue, revenue),
            income(IncomeStatementConcept::ProvisionForCreditLosses, "85"),
            income(IncomeStatementConcept::PretaxIncome, "1200"),
        ]
    }

    #[test]
    fn should_derive_no_line_of_a_bank_when_the_filed_revenue_is_not_the_net_revenue() {
        let facts = series(bank_without_noninterest_expense("662"));
        let (filings, assignments) = quarterly_report(Template::Bank, false);
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result: Vec<Summary> = Vec::new();

        let result = summary(derive_from_closed_groups(&facts, &[], &templates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_the_noninterest_expense_when_the_filed_revenue_is_the_net_revenue() {
        let facts = series(bank_without_noninterest_expense("3385"));
        let (filings, assignments) = quarterly_report(Template::Bank, false);
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result = vec![derived(
            IncomeStatementConcept::NoninterestExpense.element(),
            2_100,
            "core/roll-up/bank-pretax-income@1",
        )];

        let result = summary(derive_from_closed_groups(&facts, &[], &templates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_stop_the_next_group_when_a_derived_value_makes_the_revenue_group_fail() {
        let mut filed = bank_without_noninterest_expense("662");
        filed.retain(|fact| fact.concept != IncomeStatementConcept::NetInterestIncome.element());
        filed.push(income(
            IncomeStatementConcept::OperatingInterestIncome,
            "4000",
        ));
        filed.push(income(
            IncomeStatementConcept::OperatingInterestExpense,
            "1400",
        ));
        let facts = series(filed);
        let (filings, assignments) = quarterly_report(Template::Bank, false);
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result = vec![derived(
            IncomeStatementConcept::NetInterestIncome.element(),
            2_600,
            "core/roll-up/net-interest-income@1",
        )];

        let result = summary(derive_from_closed_groups(&facts, &[], &templates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_no_line_of_a_bank_when_the_revenue_group_fails_in_one_of_two_units() {
        // The group holds with this value, so a check that mixes the units finds no failure.
        let mut in_euro = income(IncomeStatementConcept::NoninterestIncome, "-1938");
        in_euro.unit = Unit::from_str("EUR")
            .expect("Given a hardcoded currency code, the parse should always succeed");
        let mut filed = vec![in_euro];
        filed.extend(bank_without_noninterest_expense("662"));
        let facts = series(filed);
        let (filings, assignments) = quarterly_report(Template::Bank, false);
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result: Vec<Summary> = Vec::new();

        let result = summary(derive_from_closed_groups(&facts, &[], &templates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_no_cost_of_revenue_of_a_bank_when_the_revenue_group_fails() {
        let mut filed = bank_without_noninterest_expense("662");
        filed.push(income(IncomeStatementConcept::GrossProfit, "600"));
        let facts = series(filed);
        let (filings, assignments) = quarterly_report(Template::Bank, false);
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result: Vec<Summary> = Vec::new();

        let result = summary(derive_from_closed_groups(&facts, &[], &templates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_the_noninterest_expense_when_only_the_gross_profit_group_fails() {
        let mut filed = bank_without_noninterest_expense("3385");
        filed.push(income(IncomeStatementConcept::CostOfRevenue, "10"));
        filed.push(income(IncomeStatementConcept::GrossProfit, "600"));
        let facts = series(filed);
        let (filings, assignments) = quarterly_report(Template::Bank, false);
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result = vec![derived(
            IncomeStatementConcept::NoninterestExpense.element(),
            2_100,
            "core/roll-up/bank-pretax-income@1",
        )];

        let result = summary(derive_from_closed_groups(&facts, &[], &templates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_no_cost_of_revenue_of_a_bank_when_a_derived_value_makes_the_revenue_group_fail()
     {
        let mut filed = bank_without_noninterest_expense("662");
        filed.retain(|fact| fact.concept != IncomeStatementConcept::NetInterestIncome.element());
        filed.push(income(
            IncomeStatementConcept::OperatingInterestIncome,
            "4000",
        ));
        filed.push(income(
            IncomeStatementConcept::OperatingInterestExpense,
            "1400",
        ));
        filed.push(income(IncomeStatementConcept::GrossProfit, "600"));
        let facts = series(filed);
        let (filings, assignments) = quarterly_report(Template::Bank, false);
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result = vec![derived(
            IncomeStatementConcept::NetInterestIncome.element(),
            2_600,
            "core/roll-up/net-interest-income@1",
        )];

        let result = summary(derive_from_closed_groups(&facts, &[], &templates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_the_revenue_of_a_bank_from_its_two_lines_when_it_also_files_a_gross_profit() {
        let facts = series(vec![
            income(IncomeStatementConcept::NetInterestIncome, "2600"),
            income(IncomeStatementConcept::NoninterestIncome, "785"),
            income(IncomeStatementConcept::CostOfRevenue, "10"),
            income(IncomeStatementConcept::GrossProfit, "600"),
        ]);
        let (filings, assignments) = quarterly_report(Template::Bank, false);
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result = vec![derived(
            IncomeStatementConcept::Revenue.element(),
            3_385,
            "core/roll-up/bank-revenue@1",
        )];

        let result = summary(derive_from_closed_groups(&facts, &[], &templates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_stop_the_next_group_when_dedup_blocks_a_line_of_the_failed_group_in_another_unit() {
        let mut in_euro = income(IncomeStatementConcept::NoninterestIncome, "700");
        in_euro.unit = Unit::from_str("EUR")
            .expect("Given a hardcoded currency code, the parse should always succeed");
        let facts = Series {
            facts: bank_without_noninterest_expense("662"),
            blocked: vec![in_euro.series_key()],
        };
        let (filings, assignments) = quarterly_report(Template::Bank, false);
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result: Vec<Summary> = Vec::new();

        let result = summary(derive_from_closed_groups(&facts, &[], &templates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_no_noninterest_income_when_the_pretax_income_group_fails() {
        let mut filed = bank_without_noninterest_expense("3385");
        filed.retain(|fact| fact.concept != IncomeStatementConcept::NoninterestIncome.element());
        filed.push(income(IncomeStatementConcept::NoninterestExpense, "900"));
        let facts = series(filed);
        let (filings, assignments) = quarterly_report(Template::Bank, false);
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result: Vec<Summary> = Vec::new();

        let result = summary(derive_from_closed_groups(&facts, &[], &templates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_no_noninterest_income_when_the_net_interest_income_group_fails() {
        let facts = series(vec![
            income(IncomeStatementConcept::OperatingInterestIncome, "4000"),
            income(IncomeStatementConcept::OperatingInterestExpense, "1000"),
            income(IncomeStatementConcept::NetInterestIncome, "2600"),
            income(IncomeStatementConcept::Revenue, "3385"),
        ]);
        let (filings, assignments) = quarterly_report(Template::Bank, false);
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result: Vec<Summary> = Vec::new();

        let result = summary(derive_from_closed_groups(&facts, &[], &templates));

        assert_eq!(result, expected_result);
    }
}

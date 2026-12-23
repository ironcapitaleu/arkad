//! # Roll-Up Check
//!
//! Provides [`check_roll_ups`], the checks of the roll-up tree on the standardized series of one
//! entity. Each failed check is a [`Finding`]. A check never removes a value.

use std::collections::{BTreeMap, BTreeSet};

use bigdecimal::{BigDecimal, Signed, Zero};
use jiff::civil::Date;

use super::check_tolerance::{exceeds_tolerance, weakest};
use super::closed_group::{members, mixed_scopes, roll_up_rule, signed};
use super::dedup::Series;
use super::elements::statement::balance_sheet::BalanceSheetGroup;
use super::elements::statement::groups;
use super::elements::statement::income_statement::IncomeStatementGroup;
use super::elements::{
    BalanceSheetConcept, CanonicalElementKind, CashFlowConcept, Group, GroupName, StatementConcept,
    Weight,
};
use super::fact::Dimensions;
use super::filing::EntityId;
use super::finding::{Finding, RollForward, RollUpCheck};
use super::period::Period;
use super::period_template::PeriodTemplates;
use super::scope::Scope;
use super::standardized::StandardizedFact;
use super::statement::{Line, Statement, StatementKind, mixed_starts};
use super::taxonomy::reference::PeriodType;
use super::template::{Relation, TemplateCheck};
use super::unit::Unit;

/// The groups whose other line must not fall below zero.
///
/// Each child of these groups is a part of the parent with the same sign. Other lines of steps and
/// of equity can fall below zero, so they get no check.
const NEGATIVE_OTHER_GROUPS: [GroupName; 5] = [
    BalanceSheetGroup::CurrentAssets.name(),
    BalanceSheetGroup::NonCurrentAssets.name(),
    BalanceSheetGroup::CurrentLiabilities.name(),
    BalanceSheetGroup::NonCurrentLiabilities.name(),
    IncomeStatementGroup::OperatingExpenses.name(),
];

/// The tolerance of a check in basis points of its base: 10, or 0.1%.
const TOLERANCE_BASIS_POINTS: u32 = 10;

/// Runs the checks of the roll-up tree on the series of one entity, and returns a finding for each
/// failed check.
///
/// `added` holds the facts that later rules give for the series, such as
/// `core/period/q4-from-fy@2` and `core/roll-up/<group>@1`. The checks read them as they read
/// `series.facts`. The checks read only values without dimensions. They run on each period and
/// unit, in this order:
///
/// 1. Each closed group, in the order of [`Template::groups`](super::template::Template::groups): the start and the weighted children must
///    equal the parent. A failure is a [`Finding::RollUpMismatch`].
/// 2. The balance sheet identity: `Assets` must equal `LiabilitiesAndEquity`. A failure is a
///    [`Finding::RollUpMismatch`].
/// 3. The other line of `current-assets`, `non-current-assets`, `current-liabilities`,
///    `non-current-liabilities`, and `operating-expenses` must not fall below zero. A failure is a
///    [`Finding::NegativeOther`]. The other line is the one of [`Statement`].
/// 4. The cash roll forward: the opening balance plus `NetChangeInCash` must equal the closing
///    balance. A failure is a [`Finding::RollForwardMismatch`].
/// 5. Each [`TemplateCheck`] of the template of the period, such as `insurer-claims`. A failure is
///    a [`Finding::RollUpMismatch`]. The check does not run for a period if a concept has no value
///    or two values, if dedup blocks one, or if the values have different exact starts.
///
/// `templates` gives the groups and the template checks of each period. A period of a bank also gets
/// the groups of a bank, such as `bank-pretax-income`. A period whose filing has no classified
/// balance sheet skips the groups `assets` and `liabilities`.
///
/// A check passes within ±0.1% of the largest absolute value of its values, not of the parent. In
/// a step, the parent can be near zero while its members are large.
///
/// A closed group gets no check for a period if a member has no value and is not zero if absent,
/// or if dedup blocks a member. A child that is zero if absent counts as zero,
/// `ExchangeRateEffect` included. A closed
/// group also gets no check for a period if `core/roll-up/<group>@1` derived a value of that group
/// for the period, because the group then holds by construction.
///
/// The cash roll forward reads `CashAndRestrictedCash` for a change with no scope, and
/// `CashAndEquivalents` for a change with the scope [`Scope::ExcludesRestrictedCash`]. The opening
/// balance is the instant at the day before the exact start of the change, with no window. The
/// closing balance is the instant at the end. A balance must have the unit of the change. The cash
/// roll forward gets no check for a period if the change or a balance has no value, or if dedup
/// blocks one of them.
///
/// A slot holds the values of one period end and length in quarters, and keeps every value of a
/// concept. Before these checks, each group of the slot, open or closed, gets a
/// [`Finding::MixedStarts`] if two of the facts that [`Statement`] counts in it have different
/// exact starts, or if a counted concept has two values with different exact starts, such as two
/// short durations of one end. Such a group gets no other check and no other line. The other
/// groups of the slot keep their checks.
///
/// Each closed group of the slot without a [`Finding::MixedStarts`] gets a
/// [`Finding::MixedScopes`] if two of its members with a value differ in scope. Such a group gets
/// no check.
///
/// Neither finding stops the cash roll forward of the slot. It reads only the change and the
/// balances of the scope of the change.
#[must_use]
pub fn check_roll_ups(
    series: &Series,
    added: &[StandardizedFact],
    templates: &PeriodTemplates<'_>,
) -> Vec<Finding> {
    let balances = Balances::all(series, added);
    let mut findings = Vec::new();
    for slot in Slot::all(series, added) {
        let groups = templates.groups_at(&slot.entity, slot.period.end());
        let closed = || groups.iter().filter(|group| group.closed);
        findings.extend(
            groups
                .iter()
                .filter_map(|group| slot.check_starts(**group, &groups)),
        );
        findings.extend(closed().filter_map(|group| slot.check_scopes(**group, &groups)));
        findings.extend(closed().filter_map(|group| slot.check_closed_group(**group, &groups)));
        findings.extend(slot.check_balance_sheet());
        findings.extend(slot.check_negative_others(&groups));
        findings.extend(slot.check_cash_roll_forward(&balances));
        findings.extend(
            templates
                .checks_at(&slot.entity, slot.period.end())
                .iter()
                .filter_map(|check| slot.check_template(check)),
        );
    }
    findings
}

/// The key of a balance in [`Balances`]: the entity, the concept, the instant, and the unit.
type BalanceKey<'a> = (&'a EntityId, CanonicalElementKind, Date, &'a Unit);

/// The instant values without dimensions of each entity, and the instants that dedup blocks.
struct Balances<'a> {
    values: BTreeMap<BalanceKey<'a>, &'a StandardizedFact>,
    blocked: BTreeSet<BalanceKey<'a>>,
}

impl<'a> Balances<'a> {
    /// Returns the instant values of `series` and `added`, and the blocked keys of `series` with
    /// 0 quarters and no start. A blocked key of a short duration blocks no instant.
    fn all(series: &'a Series, added: &'a [StandardizedFact]) -> Self {
        let values = series
            .facts
            .iter()
            .chain(added)
            .filter(|fact| {
                fact.dimensions.is_empty() && fact.period.period_type() == PeriodType::Instant
            })
            .map(|fact| {
                let key = (&fact.entity, fact.concept, fact.period.end(), &fact.unit);
                (key, fact)
            })
            .collect();
        let blocked = series
            .blocked
            .iter()
            .filter(|key| {
                key.dimensions.is_empty() && key.quarters == 0 && key.period_start.is_none()
            })
            .map(|key| (&key.entity, key.concept, key.period_end, &key.unit))
            .collect();
        Self { values, blocked }
    }

    /// Returns the value of `key`, or `None` if it has no value or dedup blocks it.
    fn get(&self, key: BalanceKey<'a>) -> Option<&'a StandardizedFact> {
        if self.blocked.contains(&key) {
            return None;
        }
        self.values.get(&key).copied()
    }
}

/// Returns the balance concept that the cash roll forward reads for a change with `scope`. No
/// change in cash carries [`Scope::IncludesFinanceLeases`], [`Scope::CostOfTreasuryShares`], or
/// [`Scope::IncludesUnpaidClaims`].
const fn cash_balance(scope: Option<Scope>) -> CanonicalElementKind {
    match scope {
        None
        | Some(
            Scope::IncludesFinanceLeases
            | Scope::CostOfTreasuryShares
            | Scope::IncludesUnpaidClaims,
        ) => CashFlowConcept::CashAndRestrictedCash.element(),
        Some(Scope::ExcludesRestrictedCash) => BalanceSheetConcept::CashAndEquivalents.element(),
    }
}

/// The key of a [`Slot`]: the entity, the period end, the length in quarters, the period type, the
/// unit, and the dimensions, which are always empty.
type SlotKey<'a> = (
    &'a EntityId,
    Date,
    u16,
    PeriodType,
    &'a Unit,
    &'a Dimensions,
);

/// The values without dimensions of one entity, period, and unit, by concept.
struct Slot<'a> {
    entity: EntityId,
    period: Period,
    unit: Unit,
    dimensions: Dimensions,
    values: BTreeMap<CanonicalElementKind, Vec<&'a StandardizedFact>>,
    blocked: BTreeSet<CanonicalElementKind>,
}

impl<'a> Slot<'a> {
    /// Returns the slots of `series` and `added`, sorted by their key.
    ///
    /// A slot holds the values of one period end, length in quarters, and period type, and keeps
    /// every value of a concept. So values whose periods differ only in the start share a slot, as
    /// in the derivation from a closed group. An instant and a duration of 0 quarters with the same
    /// end get separate slots. The slot takes the period of its first value.
    fn all(series: &'a Series, added: &'a [StandardizedFact]) -> Vec<Self> {
        let mut slots: BTreeMap<SlotKey<'a>, Self> = BTreeMap::new();
        for fact in series
            .facts
            .iter()
            .chain(added)
            .filter(|fact| fact.dimensions.is_empty())
        {
            let key = (
                &fact.entity,
                fact.period.end(),
                fact.period.quarters(),
                fact.period.period_type(),
                &fact.unit,
                &fact.dimensions,
            );
            slots
                .entry(key)
                .or_insert_with(|| Self {
                    entity: fact.entity.clone(),
                    period: fact.period,
                    unit: fact.unit.clone(),
                    dimensions: fact.dimensions.clone(),
                    values: BTreeMap::new(),
                    blocked: BTreeSet::new(),
                })
                .values
                .entry(fact.concept)
                .or_default()
                .push(fact);
        }
        // A series key has no period type, so the blocked concept marks the slot of each type. A
        // concept belongs to one statement, so the mark in the other slot changes no check.
        for key in series
            .blocked
            .iter()
            .filter(|key| key.dimensions.is_empty())
        {
            for period_type in [PeriodType::Instant, PeriodType::Duration] {
                let slot_key = (
                    &key.entity,
                    key.period_end,
                    key.quarters,
                    period_type,
                    &key.unit,
                    &key.dimensions,
                );
                if let Some(slot) = slots.get_mut(&slot_key) {
                    slot.blocked.insert(key.concept);
                }
            }
        }
        slots.into_values().collect()
    }

    /// Returns the first value of `concept`, or `None` if the slot has no value of it.
    fn value(&self, concept: CanonicalElementKind) -> Option<&'a StandardizedFact> {
        self.values.get(&concept)?.first().copied()
    }

    /// Returns the concepts of the facts that [`Statement`] counts in `group`, if two of them
    /// have different exact starts, or if a counted concept has two values with different exact
    /// starts. `groups` holds the groups of the period.
    fn mixed_starts(&self, group: Group, groups: &[&Group]) -> Option<Vec<CanonicalElementKind>> {
        mixed_starts(group, groups, |concept| {
            self.values.get(&concept).cloned().unwrap_or_default()
        })
    }

    /// Returns a [`Finding::MixedStarts`] if two facts that [`Statement`] counts in `group` have
    /// different exact starts, or if a counted concept has two values with different exact starts.
    fn check_starts(&self, group: Group, groups: &[&Group]) -> Option<Finding> {
        let concepts = self.mixed_starts(group, groups)?;
        Some(Finding::MixedStarts {
            entity: self.entity.clone(),
            period: self.period,
            unit: self.unit.clone(),
            dimensions: self.dimensions.clone(),
            concepts,
            reason: group.name,
        })
    }

    /// Returns a [`Finding::MixedScopes`] if two members of `group` with a value differ in scope.
    /// A group with two exact starts gets no [`Finding::MixedScopes`], because
    /// [`Self::check_starts`] reports it.
    fn check_scopes(&self, group: Group, groups: &[&Group]) -> Option<Finding> {
        if self.mixed_starts(group, groups).is_some() {
            return None;
        }
        let concepts = mixed_scopes(group, |concept| self.value(concept))?;
        Some(Finding::MixedScopes {
            entity: self.entity.clone(),
            period: self.period,
            unit: self.unit.clone(),
            dimensions: self.dimensions.clone(),
            concepts,
            reason: group.name,
        })
    }

    /// Checks the closed group `group`, and returns a [`Finding::RollUpMismatch`] if it fails.
    fn check_closed_group(&self, group: Group, groups: &[&Group]) -> Option<Finding> {
        let rule = roll_up_rule(group.name);
        if self.values.values().flatten().any(|fact| fact.rule == rule) {
            return None;
        }
        if self.mixed_starts(group, groups).is_some()
            || mixed_scopes(group, |concept| self.value(concept)).is_some()
        {
            return None;
        }
        let mut inputs = Vec::new();
        for member in members(group) {
            if self.blocked.contains(&member.concept) {
                return None;
            }
            match self.value(member.concept) {
                Some(fact) => inputs.push((member.sign, fact)),
                None if member.zero_if_absent => {}
                None => return None,
            }
        }
        let difference: BigDecimal = inputs
            .iter()
            .map(|(sign, fact)| signed(*sign, &fact.value))
            .sum();
        let facts: Vec<&StandardizedFact> = inputs.into_iter().map(|(_, fact)| fact).collect();
        exceeds_tolerance(&difference, &facts, TOLERANCE_BASIS_POINTS)
            .then(|| self.mismatch(RollUpCheck::Group(group.name), &facts))
    }

    /// Checks the balance sheet identity, and returns a [`Finding::RollUpMismatch`] if it fails.
    fn check_balance_sheet(&self) -> Option<Finding> {
        let assets = self.value(BalanceSheetConcept::Assets.element())?;
        let liabilities_and_equity =
            self.value(BalanceSheetConcept::LiabilitiesAndEquity.element())?;
        let difference = &assets.value - &liabilities_and_equity.value;
        let facts = [assets, liabilities_and_equity];
        exceeds_tolerance(&difference, &facts, TOLERANCE_BASIS_POINTS)
            .then(|| self.mismatch(RollUpCheck::BalanceSheet, &facts))
    }

    /// Runs the check `check` of an industry template, and returns a [`Finding::RollUpMismatch`] if
    /// it fails. The check does not run if a concept has no value or two values, if dedup blocks
    /// one, or if the values cover different periods.
    fn check_template(&self, check: &TemplateCheck) -> Option<Finding> {
        let whole = (check.whole(), Weight::Minus);
        let mut excess = BigDecimal::zero();
        let mut facts: Vec<&StandardizedFact> = Vec::new();
        for (concept, sign) in check.terms().iter().copied().chain([whole]) {
            let [fact] = self.values.get(&concept)?.as_slice() else {
                return None;
            };
            if self.blocked.contains(&concept) || facts.iter().any(|of| of.period != fact.period) {
                return None;
            }
            excess += signed(sign, &fact.value);
            facts.push(fact);
        }
        let can_fail = match check.relation() {
            Relation::Equal => true,
            Relation::AtMost => excess.is_positive(),
        };
        (can_fail && exceeds_tolerance(&excess, &facts, TOLERANCE_BASIS_POINTS))
            .then(|| self.mismatch(RollUpCheck::Template(check.name()), &facts))
    }

    /// Checks the other line of each group of [`NEGATIVE_OTHER_GROUPS`], and returns a
    /// [`Finding::NegativeOther`] for each other line below zero.
    fn check_negative_others(&self, period_groups: &[&Group]) -> Vec<Finding> {
        let statements: Vec<Statement> =
            [StatementKind::BalanceSheet, StatementKind::IncomeStatement]
                .into_iter()
                .filter_map(|kind| self.statement(kind))
                .collect();
        let mut findings = Vec::new();
        for group in groups()
            .filter(|group| NEGATIVE_OTHER_GROUPS.contains(&group.name))
            .filter(|group| self.mixed_starts(**group, period_groups).is_none())
        {
            let other = Line::Other { group: group.name };
            let Some(value) = statements
                .iter()
                .flat_map(Statement::lines)
                .find(|line| line.line() == other)
                .and_then(|line| line.value())
            else {
                continue;
            };
            let facts = self.parent_and_children(*group);
            if value.is_negative() && exceeds_tolerance(value, &facts, TOLERANCE_BASIS_POINTS) {
                findings.push(Finding::NegativeOther {
                    entity: self.entity.clone(),
                    period: self.period,
                    unit: self.unit.clone(),
                    dimensions: self.dimensions.clone(),
                    concepts: facts.iter().map(|fact| fact.concept).collect(),
                    reason: group.name,
                    confidence: weakest(&facts),
                });
            }
        }
        findings
    }

    /// Checks the cash roll forward of each change in cash of the slot, and returns a
    /// [`Finding::RollForwardMismatch`] for each change that fails.
    fn check_cash_roll_forward(&self, balances: &Balances<'a>) -> Vec<Finding> {
        let change_concept = CashFlowConcept::NetChangeInCash.element();
        if self.blocked.contains(&change_concept) {
            return Vec::new();
        }
        self.values
            .get(&change_concept)
            .into_iter()
            .flatten()
            .filter_map(|change| self.roll_forward_of(change, balances))
            .collect()
    }

    /// Checks the cash roll forward of `change`, and returns a [`Finding::RollForwardMismatch`] if
    /// it fails.
    fn roll_forward_of(
        &self,
        change: &'a StandardizedFact,
        balances: &Balances<'a>,
    ) -> Option<Finding> {
        let change_concept = change.concept;
        let opening_day = change.period.start()?.yesterday().ok()?;
        let balance = cash_balance(change.scope);
        let opening = balances.get((&self.entity, balance, opening_day, &self.unit))?;
        let closing = balances.get((&self.entity, balance, change.period.end(), &self.unit))?;
        let difference = &opening.value + &change.value - &closing.value;
        let facts = [opening, change, closing];
        exceeds_tolerance(&difference, &facts, TOLERANCE_BASIS_POINTS).then(|| {
            Finding::RollForwardMismatch {
                entity: self.entity.clone(),
                period: change.period,
                unit: self.unit.clone(),
                dimensions: self.dimensions.clone(),
                concepts: vec![balance, change_concept],
                reason: RollForward::Cash,
                confidence: weakest(&facts),
            }
        })
    }

    /// Builds the [`Statement`] of `kind` from the first value of each concept of the slot that
    /// `kind` places, or returns `None` if the slot has no such value.
    fn statement(&self, kind: StatementKind) -> Option<Statement> {
        let facts = self
            .values
            .values()
            .filter_map(|facts| facts.first().copied())
            .filter(|fact| statement_of(fact.concept) == Some(kind));
        Statement::build(kind, facts).ok()
    }

    /// Returns the facts of the parent and of the children of `group`, in the order of
    /// [`members`]. A concept with no value has no fact.
    fn parent_and_children(&self, group: Group) -> Vec<&'a StandardizedFact> {
        members(group)
            .iter()
            .filter_map(|member| self.value(member.concept))
            .collect()
    }

    /// Returns the [`Finding::RollUpMismatch`] of the check `reason` on `facts`.
    fn mismatch(&self, reason: RollUpCheck, facts: &[&StandardizedFact]) -> Finding {
        Finding::RollUpMismatch {
            entity: self.entity.clone(),
            period: self.period,
            unit: self.unit.clone(),
            dimensions: self.dimensions.clone(),
            concepts: facts.iter().map(|fact| fact.concept).collect(),
            reason,
            confidence: weakest(facts),
        }
    }
}

/// Returns the statement of `concept`, or `None` for a concept of a disclosure.
const fn statement_of(concept: CanonicalElementKind) -> Option<StatementKind> {
    match concept {
        CanonicalElementKind::Statement(StatementConcept::BalanceSheet(_)) => {
            Some(StatementKind::BalanceSheet)
        }
        CanonicalElementKind::Statement(StatementConcept::IncomeStatement(_)) => {
            Some(StatementKind::IncomeStatement)
        }
        CanonicalElementKind::Statement(StatementConcept::CashFlow(_)) => {
            Some(StatementKind::CashFlow)
        }
        CanonicalElementKind::Disclosure(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::candidate::SeriesKey;
    use crate::core::confidence::Confidence;
    use crate::core::elements::IncomeStatementConcept;
    use crate::core::elements::statement::cash_flow::CashFlowGroup;
    use crate::core::period::Duration;
    use crate::core::rule::RuleId;
    use crate::core::scope::Scope;
    use crate::core::template::Template;
    use crate::tests::fixtures::sample_fact::{date, in_cloud_segment, standardized};
    use crate::tests::fixtures::sample_template::quarterly_report;

    /// Returns the entity of [`standardized`].
    fn entity() -> EntityId {
        standardized(instant(), "0").entity
    }

    /// Returns the unit of [`standardized`].
    fn unit() -> Unit {
        standardized(instant(), "0").unit
    }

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

    /// Returns the 4-month stub that ends on 2026-09-30.
    fn four_months() -> Period {
        since(date(2026, 6, 1))
    }

    /// Returns the 3-month quarter that ends on 2026-09-30.
    fn three_months() -> Period {
        since(date(2026, 7, 1))
    }

    /// Returns the operating cash flow of the fixture filing: a 4-month total and share-based
    /// compensation, with net income and D&A of the quarter.
    fn operating_cash_flow() -> Vec<StandardizedFact> {
        vec![
            value(
                CashFlowConcept::OperatingCashFlow.element(),
                four_months(),
                "390",
            ),
            value(
                IncomeStatementConcept::NetIncome.element(),
                three_months(),
                "147",
            ),
            value(
                CashFlowConcept::DepreciationAmortization.element(),
                three_months(),
                "114",
            ),
            value(
                CashFlowConcept::ShareBasedCompensation.element(),
                four_months(),
                "16",
            ),
        ]
    }

    /// Returns the [`Finding::MixedStarts`] of `operating-cash-flow` for [`operating_cash_flow`].
    fn mixed_operating_cash_flow() -> Finding {
        Finding::MixedStarts {
            entity: entity(),
            period: four_months(),
            unit: unit(),
            dimensions: Dimensions::default(),
            concepts: vec![
                CashFlowConcept::OperatingCashFlow.element(),
                IncomeStatementConcept::NetIncome.element(),
                CashFlowConcept::DepreciationAmortization.element(),
                CashFlowConcept::ShareBasedCompensation.element(),
            ],
            reason: CashFlowGroup::OperatingCashFlow.name(),
        }
    }

    fn balance_sheet(concept: BalanceSheetConcept, amount: &str) -> StandardizedFact {
        value(concept.element(), instant(), amount)
    }

    fn cash_flow(concept: CashFlowConcept, amount: &str) -> StandardizedFact {
        value(concept.element(), quarter(), amount)
    }

    fn series(facts: Vec<StandardizedFact>) -> Series {
        Series {
            facts,
            blocked: Vec::new(),
        }
    }

    fn assets(non_current_assets: &str) -> Series {
        series(vec![
            balance_sheet(BalanceSheetConcept::Assets, "100000"),
            balance_sheet(BalanceSheetConcept::CurrentAssets, "60000"),
            balance_sheet(BalanceSheetConcept::NonCurrentAssets, non_current_assets),
        ])
    }

    fn mismatch(
        period: Period,
        concepts: Vec<CanonicalElementKind>,
        reason: RollUpCheck,
        confidence: Confidence,
    ) -> Finding {
        Finding::RollUpMismatch {
            entity: entity(),
            period,
            unit: unit(),
            dimensions: Dimensions::default(),
            concepts,
            reason,
            confidence,
        }
    }

    #[test]
    fn should_return_no_finding_when_a_closed_group_misses_by_exactly_the_tolerance() {
        let facts = assets("40100");

        let expected_result: Vec<Finding> = Vec::new();

        let result = check_roll_ups(&facts, &[], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_a_roll_up_mismatch_when_a_closed_group_misses_by_more_than_the_tolerance() {
        let facts = assets("40101");

        let expected_result = vec![mismatch(
            instant(),
            vec![
                BalanceSheetConcept::Assets.element(),
                BalanceSheetConcept::CurrentAssets.element(),
                BalanceSheetConcept::NonCurrentAssets.element(),
            ],
            RollUpCheck::Group(BalanceSheetGroup::Assets.name()),
            Confidence::Exact,
        )];

        let result = check_roll_ups(&facts, &[], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_no_roll_up_mismatch_when_the_values_carry_a_business_segment() {
        let facts = series(in_cloud_segment(assets("40101").facts));

        let expected_result: Vec<Finding> = Vec::new();

        let result = check_roll_ups(&facts, &[], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_skip_the_check_of_a_closed_group_when_the_group_derived_a_value_for_the_period() {
        let facts = series(vec![
            balance_sheet(BalanceSheetConcept::Assets, "100000"),
            balance_sheet(BalanceSheetConcept::CurrentAssets, "60000"),
        ]);
        let mut derived = balance_sheet(BalanceSheetConcept::NonCurrentAssets, "50000");
        derived.rule = RuleId::from_str("core/roll-up/assets@1").expect(
            "Given a hardcoded rule ID in the documented form, the parse should always succeed",
        );

        let expected_result: Vec<Finding> = Vec::new();

        let result = check_roll_ups(&facts, &[derived], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_check_another_closed_group_when_one_group_derived_a_value_for_the_period() {
        let facts = series(vec![
            balance_sheet(BalanceSheetConcept::Assets, "100000"),
            balance_sheet(BalanceSheetConcept::CurrentAssets, "60000"),
            balance_sheet(BalanceSheetConcept::LiabilitiesAndEquity, "100000"),
            balance_sheet(BalanceSheetConcept::Liabilities, "50000"),
            balance_sheet(BalanceSheetConcept::Equity, "40000"),
        ]);
        let mut derived = balance_sheet(BalanceSheetConcept::NonCurrentAssets, "40000");
        derived.rule = RuleId::from_str("core/roll-up/assets@1").expect(
            "Given a hardcoded rule ID in the documented form, the parse should always succeed",
        );

        let expected_result = vec![mismatch(
            instant(),
            vec![
                BalanceSheetConcept::LiabilitiesAndEquity.element(),
                BalanceSheetConcept::Liabilities.element(),
                BalanceSheetConcept::Equity.element(),
            ],
            RollUpCheck::Group(BalanceSheetGroup::LiabilitiesAndEquity.name()),
            Confidence::Exact,
        )];

        let result = check_roll_ups(&facts, &[derived], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_check_values_together_when_their_periods_differ_only_in_the_start() {
        let facts = series(vec![
            value(
                IncomeStatementConcept::NetIncome.element(),
                quarter(),
                "100",
            ),
            value(
                IncomeStatementConcept::NetIncomeAttributableToParent.element(),
                quarter(),
                "90",
            ),
        ]);
        let with_start = Period::Duration(
            Duration::from_dates(date(2026, 7, 1), date(2026, 9, 30))
                .expect("Given a start before the end, the creation should always succeed"),
        );
        let noncontrolling = value(
            IncomeStatementConcept::NetIncomeAttributableToNoncontrollingInterest.element(),
            with_start,
            "10",
        );

        let expected_result: Vec<Finding> = Vec::new();

        let result = check_roll_ups(&facts, &[noncontrolling], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_mixed_starts_when_a_step_starts_from_a_quarter_and_holds_4_month_items() {
        let facts = series(operating_cash_flow());

        let expected_result = vec![mixed_operating_cash_flow()];

        let result = check_roll_ups(&facts, &[], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_check_of_another_group_when_one_group_of_the_slot_mixes_starts() {
        let mut facts = operating_cash_flow();
        facts.extend([
            value(
                CashFlowConcept::NetChangeInCash.element(),
                four_months(),
                "200",
            ),
            value(
                CashFlowConcept::InvestingCashFlow.element(),
                four_months(),
                "-138",
            ),
            value(
                CashFlowConcept::FinancingCashFlow.element(),
                four_months(),
                "-114",
            ),
        ]);
        let facts = series(facts);

        let expected_result = vec![
            mixed_operating_cash_flow(),
            mismatch(
                four_months(),
                vec![
                    CashFlowConcept::NetChangeInCash.element(),
                    CashFlowConcept::OperatingCashFlow.element(),
                    CashFlowConcept::InvestingCashFlow.element(),
                    CashFlowConcept::FinancingCashFlow.element(),
                ],
                RollUpCheck::Group(CashFlowGroup::NetChangeInCash.name()),
                Confidence::Exact,
            ),
        ];

        let result = check_roll_ups(&facts, &[], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }

    /// Returns `fact` with the scope `ExcludesRestrictedCash`.
    fn without_restricted_cash(mut fact: StandardizedFact) -> StandardizedFact {
        fact.scope = Some(Scope::ExcludesRestrictedCash);
        fact
    }

    #[test]
    fn should_report_a_roll_up_mismatch_and_no_mixed_scopes_when_the_change_in_cash_and_the_exchange_rate_effect_both_leave_out_restricted_cash()
     {
        let facts = series(vec![
            without_restricted_cash(value(
                CashFlowConcept::NetChangeInCash.element(),
                quarter(),
                "200",
            )),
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
            without_restricted_cash(value(
                CashFlowConcept::ExchangeRateEffect.element(),
                quarter(),
                "-1",
            )),
        ]);

        let expected_result = vec![mismatch(
            quarter(),
            vec![
                CashFlowConcept::NetChangeInCash.element(),
                CashFlowConcept::OperatingCashFlow.element(),
                CashFlowConcept::InvestingCashFlow.element(),
                CashFlowConcept::FinancingCashFlow.element(),
                CashFlowConcept::ExchangeRateEffect.element(),
            ],
            RollUpCheck::Group(CashFlowGroup::NetChangeInCash.name()),
            Confidence::Exact,
        )];

        let result = check_roll_ups(&facts, &[], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_mixed_scopes_and_a_roll_forward_mismatch_when_the_scopes_differ_and_the_balances_miss()
     {
        let mut facts = cash_roll_forward("251", "389");
        facts.push(without_restricted_cash(value(
            CashFlowConcept::ExchangeRateEffect.element(),
            four_months(),
            "-1",
        )));
        let facts = series(facts);

        let expected_result = vec!["MixedScopes", "RollForwardMismatch"];

        let result: Vec<&str> = check_roll_ups(&facts, &[], &PeriodTemplates::default())
            .iter()
            .map(|finding| match finding {
                Finding::MixedScopes { .. } => "MixedScopes",
                Finding::RollForwardMismatch { .. } => "RollForwardMismatch",
                _ => "other",
            })
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_only_mixed_starts_when_a_closed_group_has_two_starts_and_two_scopes() {
        let facts = series(vec![
            value(
                CashFlowConcept::NetChangeInCash.element(),
                three_months(),
                "137",
            ),
            value(
                CashFlowConcept::OperatingCashFlow.element(),
                four_months(),
                "390",
            ),
            value(
                CashFlowConcept::InvestingCashFlow.element(),
                three_months(),
                "-138",
            ),
            value(
                CashFlowConcept::FinancingCashFlow.element(),
                three_months(),
                "-114",
            ),
            without_restricted_cash(value(
                CashFlowConcept::ExchangeRateEffect.element(),
                three_months(),
                "-1",
            )),
        ]);

        let expected_result = vec!["MixedStarts"];

        let result: Vec<&str> = check_roll_ups(&facts, &[], &PeriodTemplates::default())
            .iter()
            .map(|finding| match finding {
                Finding::MixedStarts { .. } => "MixedStarts",
                Finding::MixedScopes { .. } => "MixedScopes",
                _ => "other",
            })
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_one_mixed_scopes_and_no_roll_up_mismatch_when_the_change_in_cash_and_the_exchange_rate_effect_differ_in_scope()
     {
        let exchange_rate_effect = without_restricted_cash(value(
            CashFlowConcept::ExchangeRateEffect.element(),
            quarter(),
            "-1",
        ));
        let facts = series(vec![
            value(CashFlowConcept::NetChangeInCash.element(), quarter(), "200"),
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
            exchange_rate_effect,
        ]);

        let expected_result = vec![Finding::MixedScopes {
            entity: entity(),
            period: quarter(),
            unit: unit(),
            dimensions: Dimensions::default(),
            concepts: vec![
                CashFlowConcept::NetChangeInCash.element(),
                CashFlowConcept::OperatingCashFlow.element(),
                CashFlowConcept::InvestingCashFlow.element(),
                CashFlowConcept::FinancingCashFlow.element(),
                CashFlowConcept::ExchangeRateEffect.element(),
            ],
            reason: CashFlowGroup::NetChangeInCash.name(),
        }];

        let result = check_roll_ups(&facts, &[], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_mixed_starts_and_no_roll_up_mismatch_when_a_closed_group_has_two_starts() {
        let facts = series(vec![
            value(
                CashFlowConcept::NetChangeInCash.element(),
                three_months(),
                "200",
            ),
            value(
                CashFlowConcept::OperatingCashFlow.element(),
                four_months(),
                "390",
            ),
            value(
                CashFlowConcept::InvestingCashFlow.element(),
                four_months(),
                "-138",
            ),
            value(
                CashFlowConcept::FinancingCashFlow.element(),
                four_months(),
                "-114",
            ),
        ]);

        let expected_result = vec![Finding::MixedStarts {
            entity: entity(),
            period: three_months(),
            unit: unit(),
            dimensions: Dimensions::default(),
            concepts: vec![
                CashFlowConcept::NetChangeInCash.element(),
                CashFlowConcept::OperatingCashFlow.element(),
                CashFlowConcept::InvestingCashFlow.element(),
                CashFlowConcept::FinancingCashFlow.element(),
            ],
            reason: CashFlowGroup::NetChangeInCash.name(),
        }];

        let result = check_roll_ups(&facts, &[], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_mixed_starts_when_a_member_holds_two_short_durations_of_one_end() {
        let month = since(date(2026, 9, 1));
        let facts = series(vec![
            value(CashFlowConcept::NetChangeInCash.element(), month, "200"),
            value(CashFlowConcept::OperatingCashFlow.element(), month, "390"),
            value(CashFlowConcept::InvestingCashFlow.element(), month, "-138"),
            value(CashFlowConcept::FinancingCashFlow.element(), month, "-52"),
            value(
                CashFlowConcept::FinancingCashFlow.element(),
                since(date(2026, 9, 16)),
                "-114",
            ),
        ]);

        let expected_result = vec![
            Finding::MixedStarts {
                entity: entity(),
                period: month,
                unit: unit(),
                dimensions: Dimensions::default(),
                concepts: vec![
                    CashFlowConcept::NetChangeInCash.element(),
                    CashFlowConcept::OperatingCashFlow.element(),
                    CashFlowConcept::InvestingCashFlow.element(),
                    CashFlowConcept::FinancingCashFlow.element(),
                ],
                reason: CashFlowGroup::NetChangeInCash.name(),
            },
            Finding::MixedStarts {
                entity: entity(),
                period: month,
                unit: unit(),
                dimensions: Dimensions::default(),
                concepts: vec![CashFlowConcept::FinancingCashFlow.element()],
                reason: CashFlowGroup::FinancingCashFlow.name(),
            },
        ];

        let result = check_roll_ups(&facts, &[], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_mixed_starts_of_both_groups_when_a_transparent_operating_cash_flow_mixes_starts()
     {
        let facts = series(vec![
            value(
                CashFlowConcept::NetChangeInCash.element(),
                four_months(),
                "137",
            ),
            value(
                IncomeStatementConcept::NetIncome.element(),
                three_months(),
                "147",
            ),
            value(
                CashFlowConcept::ShareBasedCompensation.element(),
                four_months(),
                "16",
            ),
        ]);

        let expected_result = vec![
            Finding::MixedStarts {
                entity: entity(),
                period: four_months(),
                unit: unit(),
                dimensions: Dimensions::default(),
                concepts: vec![
                    CashFlowConcept::NetChangeInCash.element(),
                    IncomeStatementConcept::NetIncome.element(),
                    CashFlowConcept::ShareBasedCompensation.element(),
                ],
                reason: CashFlowGroup::NetChangeInCash.name(),
            },
            Finding::MixedStarts {
                entity: entity(),
                period: four_months(),
                unit: unit(),
                dimensions: Dimensions::default(),
                concepts: vec![
                    IncomeStatementConcept::NetIncome.element(),
                    CashFlowConcept::ShareBasedCompensation.element(),
                ],
                reason: CashFlowGroup::OperatingCashFlow.name(),
            },
        ];

        let result = check_roll_ups(&facts, &[], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_a_negative_other_when_a_zero_quarter_duration_ends_on_a_balance_sheet_date() {
        let stub = Period::Duration(
            Duration::from_dates(date(2026, 9, 1), date(2026, 9, 30))
                .expect("Given an end after the start, the creation should always succeed"),
        );
        let facts = series(vec![
            balance_sheet(BalanceSheetConcept::Assets, "100000"),
            value(
                IncomeStatementConcept::OperatingExpenses.element(),
                stub,
                "100",
            ),
            value(
                IncomeStatementConcept::SellingGeneralAdmin.element(),
                stub,
                "80",
            ),
            value(
                IncomeStatementConcept::ResearchDevelopment.element(),
                stub,
                "30",
            ),
        ]);

        let expected_result = vec![Finding::NegativeOther {
            entity: entity(),
            period: stub,
            unit: unit(),
            dimensions: Dimensions::default(),
            concepts: vec![
                IncomeStatementConcept::OperatingExpenses.element(),
                IncomeStatementConcept::SellingGeneralAdmin.element(),
                IncomeStatementConcept::ResearchDevelopment.element(),
            ],
            reason: IncomeStatementGroup::OperatingExpenses.name(),
            confidence: Confidence::Exact,
        }];

        let result = check_roll_ups(&facts, &[], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_skip_the_check_of_a_closed_group_when_dedup_blocks_a_member() {
        let mut facts = assets("50000");
        let mut blocked: SeriesKey = facts.facts[2].series_key();
        blocked.concept = BalanceSheetConcept::TemporaryEquity.element();
        facts.blocked = vec![blocked];
        facts.facts.truncate(2);
        facts.facts.extend([
            balance_sheet(BalanceSheetConcept::LiabilitiesAndEquity, "100000"),
            balance_sheet(BalanceSheetConcept::Liabilities, "50000"),
            balance_sheet(BalanceSheetConcept::Equity, "40000"),
        ]);

        let expected_result: Vec<Finding> = Vec::new();

        let result = check_roll_ups(&facts, &[], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_the_weakest_confidence_when_a_closed_group_fails() {
        let mut facts = assets("45000");
        facts.facts[1].confidence = Confidence::Synonym;
        facts.facts[2].confidence = Confidence::Derived;

        let expected_result = vec![mismatch(
            instant(),
            vec![
                BalanceSheetConcept::Assets.element(),
                BalanceSheetConcept::CurrentAssets.element(),
                BalanceSheetConcept::NonCurrentAssets.element(),
            ],
            RollUpCheck::Group(BalanceSheetGroup::Assets.name()),
            Confidence::Derived,
        )];

        let result = check_roll_ups(&facts, &[], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_a_missing_exchange_rate_effect_as_zero_when_net_change_in_cash_is_checked() {
        let facts = series(vec![
            cash_flow(CashFlowConcept::NetChangeInCash, "137"),
            cash_flow(CashFlowConcept::OperatingCashFlow, "390"),
            cash_flow(CashFlowConcept::InvestingCashFlow, "-138"),
            cash_flow(CashFlowConcept::FinancingCashFlow, "-114"),
        ]);

        let expected_result = vec![mismatch(
            quarter(),
            vec![
                CashFlowConcept::NetChangeInCash.element(),
                CashFlowConcept::OperatingCashFlow.element(),
                CashFlowConcept::InvestingCashFlow.element(),
                CashFlowConcept::FinancingCashFlow.element(),
            ],
            RollUpCheck::Group(CashFlowGroup::NetChangeInCash.name()),
            Confidence::Exact,
        )];

        let result = check_roll_ups(&facts, &[], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_finding_when_the_balance_sheet_identity_misses_by_exactly_the_tolerance() {
        let facts = series(vec![
            balance_sheet(BalanceSheetConcept::Assets, "999000"),
            balance_sheet(BalanceSheetConcept::LiabilitiesAndEquity, "1000000"),
        ]);

        let expected_result: Vec<Finding> = Vec::new();

        let result = check_roll_ups(&facts, &[], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_a_roll_up_mismatch_when_the_balance_sheet_identity_misses_by_more_than_the_tolerance()
     {
        let facts = series(vec![
            balance_sheet(BalanceSheetConcept::Assets, "1000000"),
            balance_sheet(BalanceSheetConcept::LiabilitiesAndEquity, "1001002"),
        ]);

        let expected_result = vec![mismatch(
            instant(),
            vec![
                BalanceSheetConcept::Assets.element(),
                BalanceSheetConcept::LiabilitiesAndEquity.element(),
            ],
            RollUpCheck::BalanceSheet,
            Confidence::Exact,
        )];

        let result = check_roll_ups(&facts, &[], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }

    fn current_assets(receivables: &str) -> Series {
        series(vec![
            balance_sheet(BalanceSheetConcept::CurrentAssets, "1000"),
            balance_sheet(BalanceSheetConcept::CashAndEquivalents, "600"),
            balance_sheet(BalanceSheetConcept::AccountsReceivable, receivables),
        ])
    }

    #[test]
    fn should_return_no_finding_when_the_other_line_falls_below_zero_by_exactly_the_tolerance() {
        let facts = current_assets("401");

        let expected_result: Vec<Finding> = Vec::new();

        let result = check_roll_ups(&facts, &[], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_a_negative_other_when_the_other_line_falls_below_zero_by_more_than_the_tolerance()
     {
        let facts = current_assets("401.5");

        let expected_result = vec![Finding::NegativeOther {
            entity: entity(),
            period: instant(),
            unit: unit(),
            dimensions: Dimensions::default(),
            concepts: vec![
                BalanceSheetConcept::CurrentAssets.element(),
                BalanceSheetConcept::CashAndEquivalents.element(),
                BalanceSheetConcept::AccountsReceivable.element(),
            ],
            reason: BalanceSheetGroup::CurrentAssets.name(),
            confidence: Confidence::Exact,
        }];

        let result = check_roll_ups(&facts, &[], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_a_negative_other_when_accrued_liabilities_also_hold_the_current_lease_liability()
     {
        // Accounts payable and accrued liabilities make up the whole parent, so the lease liability
        // of the note counts twice.
        let facts = series(vec![
            balance_sheet(BalanceSheetConcept::CurrentLiabilities, "1000"),
            balance_sheet(BalanceSheetConcept::AccountsPayable, "600"),
            balance_sheet(BalanceSheetConcept::AccruedLiabilities, "400"),
            balance_sheet(BalanceSheetConcept::OperatingLeaseLiabilitiesCurrent, "50"),
        ]);

        let expected_result = vec![Finding::NegativeOther {
            entity: entity(),
            period: instant(),
            unit: unit(),
            dimensions: Dimensions::default(),
            concepts: vec![
                BalanceSheetConcept::CurrentLiabilities.element(),
                BalanceSheetConcept::AccountsPayable.element(),
                BalanceSheetConcept::AccruedLiabilities.element(),
                BalanceSheetConcept::OperatingLeaseLiabilitiesCurrent.element(),
            ],
            reason: BalanceSheetGroup::CurrentLiabilities.name(),
            confidence: Confidence::Exact,
        }];

        let result = check_roll_ups(&facts, &[], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_no_negative_other_when_the_values_carry_a_business_segment() {
        let facts = series(in_cloud_segment(current_assets("401.5").facts));

        let expected_result: Vec<Finding> = Vec::new();

        let result = check_roll_ups(&facts, &[], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_a_negative_other_when_operating_expenses_fall_below_their_children() {
        let facts = series(vec![
            value(
                IncomeStatementConcept::OperatingExpenses.element(),
                quarter(),
                "100",
            ),
            value(
                IncomeStatementConcept::SellingGeneralAdmin.element(),
                quarter(),
                "80",
            ),
            value(
                IncomeStatementConcept::ResearchDevelopment.element(),
                quarter(),
                "30",
            ),
        ]);

        let expected_result = vec![Finding::NegativeOther {
            entity: entity(),
            period: quarter(),
            unit: unit(),
            dimensions: Dimensions::default(),
            concepts: vec![
                IncomeStatementConcept::OperatingExpenses.element(),
                IncomeStatementConcept::SellingGeneralAdmin.element(),
                IncomeStatementConcept::ResearchDevelopment.element(),
            ],
            reason: IncomeStatementGroup::OperatingExpenses.name(),
            confidence: Confidence::Exact,
        }];

        let result = check_roll_ups(&facts, &[], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_finding_when_the_other_line_of_equity_falls_below_zero() {
        let facts = series(vec![
            balance_sheet(BalanceSheetConcept::EquityAttributableToParent, "100"),
            balance_sheet(BalanceSheetConcept::RetainedEarnings, "150"),
        ]);

        let expected_result: Vec<Finding> = Vec::new();

        let result = check_roll_ups(&facts, &[], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }

    /// Returns the value of `concept` at the instant `day`.
    fn balance_at(
        concept: impl Into<CanonicalElementKind>,
        day: Date,
        amount: &str,
    ) -> StandardizedFact {
        value(concept, Period::Instant { end: day }, amount)
    }

    /// Returns the change in cash of the fixture filing for [`four_months`], and the balances
    /// `CashAndRestrictedCash` of `opening` on 2026-05-31 and of `closing` on 2026-09-30.
    fn cash_roll_forward(opening: &str, closing: &str) -> Vec<StandardizedFact> {
        vec![
            value(
                CashFlowConcept::NetChangeInCash.element(),
                four_months(),
                "137",
            ),
            balance_at(
                CashFlowConcept::CashAndRestrictedCash.element(),
                date(2026, 5, 31),
                opening,
            ),
            balance_at(
                CashFlowConcept::CashAndRestrictedCash.element(),
                date(2026, 9, 30),
                closing,
            ),
        ]
    }

    /// Returns the [`Finding::RollForwardMismatch`] of the cash roll forward of `balance` for
    /// `period`.
    fn roll_forward_mismatch(
        period: Period,
        balance: CanonicalElementKind,
        confidence: Confidence,
    ) -> Finding {
        Finding::RollForwardMismatch {
            entity: entity(),
            period,
            unit: unit(),
            dimensions: Dimensions::default(),
            concepts: vec![balance, CashFlowConcept::NetChangeInCash.element()],
            reason: RollForward::Cash,
            confidence,
        }
    }

    #[test]
    fn should_return_no_finding_when_the_opening_cash_plus_the_change_equals_the_closing_cash() {
        let facts = series(cash_roll_forward("251", "388"));

        let expected_result: Vec<Finding> = Vec::new();

        let result = check_roll_ups(&facts, &[], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_a_roll_forward_mismatch_when_the_closing_cash_misses_by_more_than_the_tolerance()
     {
        let facts = series(cash_roll_forward("251", "389"));

        let expected_result = vec![roll_forward_mismatch(
            four_months(),
            CashFlowConcept::CashAndRestrictedCash.element(),
            Confidence::Exact,
        )];

        let result = check_roll_ups(&facts, &[], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_a_roll_forward_mismatch_when_dedup_blocks_a_short_duration_of_the_closing_cash()
     {
        let mut facts = series(cash_roll_forward("251", "389"));
        let short_cash = value(
            CashFlowConcept::CashAndRestrictedCash.element(),
            since(date(2026, 9, 1)),
            "389",
        );
        facts.blocked = vec![short_cash.series_key()];

        let expected_result = vec![roll_forward_mismatch(
            four_months(),
            CashFlowConcept::CashAndRestrictedCash.element(),
            Confidence::Exact,
        )];

        let result = check_roll_ups(&facts, &[], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_a_roll_forward_mismatch_when_only_the_second_short_change_misses() {
        let cash = CashFlowConcept::CashAndRestrictedCash.element();
        let change = CashFlowConcept::NetChangeInCash.element();
        let facts = series(vec![
            value(change, since(date(2026, 9, 1)), "100"),
            value(change, since(date(2026, 9, 16)), "60"),
            balance_at(cash, date(2026, 8, 31), "1000"),
            balance_at(cash, date(2026, 9, 15), "1000"),
            balance_at(cash, date(2026, 9, 30), "1100"),
        ]);

        let expected_result = vec![
            Finding::MixedStarts {
                entity: entity(),
                period: since(date(2026, 9, 1)),
                unit: unit(),
                dimensions: Dimensions::default(),
                concepts: vec![change],
                reason: CashFlowGroup::NetChangeInCash.name(),
            },
            roll_forward_mismatch(since(date(2026, 9, 16)), cash, Confidence::Exact),
        ];

        let result = check_roll_ups(&facts, &[], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_finding_when_the_closing_cash_misses_by_exactly_the_tolerance() {
        let facts = series(vec![
            value(
                CashFlowConcept::NetChangeInCash.element(),
                four_months(),
                "0",
            ),
            balance_at(
                CashFlowConcept::CashAndRestrictedCash.element(),
                date(2026, 5, 31),
                "999",
            ),
            balance_at(
                CashFlowConcept::CashAndRestrictedCash.element(),
                date(2026, 9, 30),
                "1000",
            ),
        ]);

        let expected_result: Vec<Finding> = Vec::new();

        let result = check_roll_ups(&facts, &[], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_finding_when_the_change_in_cash_has_no_value() {
        let mut facts = cash_roll_forward("251", "389");
        facts.remove(0);
        let facts = series(facts);

        let expected_result: Vec<Finding> = Vec::new();

        let result = check_roll_ups(&facts, &[], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_finding_when_the_opening_cash_has_no_value() {
        let mut facts = cash_roll_forward("251", "389");
        facts.remove(1);
        let facts = series(facts);

        let expected_result: Vec<Finding> = Vec::new();

        let result = check_roll_ups(&facts, &[], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_finding_when_the_closing_cash_has_no_value() {
        let mut facts = cash_roll_forward("251", "389");
        facts.remove(2);
        let facts = series(facts);

        let expected_result: Vec<Finding> = Vec::new();

        let result = check_roll_ups(&facts, &[], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_finding_when_the_opening_cash_lies_at_the_exact_start_instead_of_the_day_before()
     {
        let mut facts = cash_roll_forward("251", "389");
        facts[1] = balance_at(
            CashFlowConcept::CashAndRestrictedCash.element(),
            date(2026, 6, 1),
            "251",
        );
        let facts = series(facts);

        let expected_result: Vec<Finding> = Vec::new();

        let result = check_roll_ups(&facts, &[], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_finding_when_dedup_blocks_the_opening_cash() {
        let mut facts = series(cash_roll_forward("251", "389"));
        facts.blocked = vec![facts.facts[1].series_key()];

        let expected_result: Vec<Finding> = Vec::new();

        let result = check_roll_ups(&facts, &[], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_finding_when_dedup_blocks_the_change_in_cash() {
        let mut facts = series(cash_roll_forward("251", "389"));
        facts.blocked = vec![facts.facts[0].series_key()];

        let expected_result: Vec<Finding> = Vec::new();

        let result = check_roll_ups(&facts, &[], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_finding_when_dedup_blocks_the_closing_cash() {
        let mut facts = series(cash_roll_forward("251", "389"));
        facts.blocked = vec![facts.facts[2].series_key()];

        let expected_result: Vec<Finding> = Vec::new();

        let result = check_roll_ups(&facts, &[], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_finding_when_a_balance_that_breaks_the_roll_forward_carries_a_business_segment()
     {
        let mut facts = cash_roll_forward("251", "388");
        facts.extend(in_cloud_segment(vec![balance_at(
            CashFlowConcept::CashAndRestrictedCash.element(),
            date(2026, 9, 30),
            "500",
        )]));
        let facts = series(facts);

        let expected_result: Vec<Finding> = Vec::new();

        let result = check_roll_ups(&facts, &[], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_finding_when_the_change_has_another_unit_than_the_balances() {
        let mut facts = cash_roll_forward("251", "389");
        facts[0].unit = Unit::from_str("EUR")
            .expect("Given a hardcoded ISO 4217 code, the parse should always succeed");
        let facts = series(facts);

        let expected_result: Vec<Finding> = Vec::new();

        let result = check_roll_ups(&facts, &[], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_read_cash_and_equivalents_when_the_change_excludes_restricted_cash() {
        let mut facts = cash_roll_forward("251", "388");
        facts[0].scope = Some(Scope::ExcludesRestrictedCash);
        facts.extend([
            balance_at(
                BalanceSheetConcept::CashAndEquivalents.element(),
                date(2026, 5, 31),
                "200",
            ),
            balance_at(
                BalanceSheetConcept::CashAndEquivalents.element(),
                date(2026, 9, 30),
                "300",
            ),
        ]);
        let facts = series(facts);

        let expected_result = vec![roll_forward_mismatch(
            four_months(),
            BalanceSheetConcept::CashAndEquivalents.element(),
            Confidence::Exact,
        )];

        let result = check_roll_ups(&facts, &[], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_read_the_cash_at_the_prior_fiscal_year_end_when_the_change_is_year_to_date() {
        let year_to_date = since(date(2026, 1, 1));
        let facts = series(vec![
            value(
                CashFlowConcept::NetChangeInCash.element(),
                year_to_date,
                "137",
            ),
            balance_at(
                CashFlowConcept::CashAndRestrictedCash.element(),
                date(2025, 12, 31),
                "251",
            ),
            balance_at(
                CashFlowConcept::CashAndRestrictedCash.element(),
                date(2026, 9, 30),
                "389",
            ),
        ]);

        let expected_result = vec![roll_forward_mismatch(
            year_to_date,
            CashFlowConcept::CashAndRestrictedCash.element(),
            Confidence::Exact,
        )];

        let result = check_roll_ups(&facts, &[], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_the_weakest_confidence_when_a_derived_change_in_cash_fails() {
        let mut facts = cash_roll_forward("251", "389");
        let mut derived = facts.remove(0);
        derived.confidence = Confidence::Derived;
        derived.rule = RuleId::from_str("core/roll-up/net-change-in-cash@1").expect(
            "Given a hardcoded rule ID in the documented form, the parse should always succeed",
        );
        let facts = series(facts);

        let expected_result = vec![roll_forward_mismatch(
            four_months(),
            CashFlowConcept::CashAndRestrictedCash.element(),
            Confidence::Derived,
        )];

        let result = check_roll_ups(&facts, &[derived], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }

    /// Returns the check and the concepts of each [`Finding::RollUpMismatch`] of `findings`.
    fn mismatches(findings: Vec<Finding>) -> Vec<(&'static str, Vec<&'static str>)> {
        findings
            .into_iter()
            .filter_map(|finding| match finding {
                Finding::RollUpMismatch {
                    reason, concepts, ..
                } => Some((
                    reason.as_str(),
                    concepts
                        .into_iter()
                        .map(CanonicalElementKind::name)
                        .collect(),
                )),
                _ => None,
            })
            .collect()
    }

    fn income(concept: IncomeStatementConcept, amount: &str) -> StandardizedFact {
        value(concept.element(), quarter(), amount)
    }

    /// Returns the income statement of `JPMorgan Chase` for 2025 in million USD, with `pretax_income`.
    fn jpmorgan_chase(pretax_income: &str) -> Series {
        series(vec![
            income(IncomeStatementConcept::Revenue, "182447"),
            income(IncomeStatementConcept::NetInterestIncome, "95443"),
            income(IncomeStatementConcept::NoninterestIncome, "87004"),
            income(IncomeStatementConcept::ProvisionForCreditLosses, "14212"),
            income(IncomeStatementConcept::NoninterestExpense, "95640"),
            income(IncomeStatementConcept::PretaxIncome, pretax_income),
        ])
    }

    #[test]
    fn should_report_nothing_when_the_pretax_identity_of_a_bank_holds() {
        let facts = jpmorgan_chase("72595");
        let (filings, assignments) = quarterly_report(Template::Bank, false);
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result = Vec::new();

        let result = mismatches(check_roll_ups(&facts, &[], &templates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_the_bank_pretax_income_when_the_pretax_identity_of_a_bank_fails() {
        let facts = jpmorgan_chase("70000");
        let (filings, assignments) = quarterly_report(Template::Bank, false);
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result = vec![(
            "bank-pretax-income",
            vec![
                "PretaxIncome",
                "Revenue",
                "ProvisionForCreditLosses",
                "NoninterestExpense",
            ],
        )];

        let result = mismatches(check_roll_ups(&facts, &[], &templates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_nothing_when_the_pretax_identity_of_a_bank_fails_for_another_template() {
        let facts = jpmorgan_chase("70000");
        let (filings, assignments) = quarterly_report(Template::Industrial, false);
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result = Vec::new();

        let result = mismatches(check_roll_ups(&facts, &[], &templates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_check_the_assets_group_when_the_balance_sheet_is_not_classified() {
        let facts = assets("30000");
        let (filings, assignments) = quarterly_report(Template::Industrial, false);
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result = Vec::new();

        let result = mismatches(check_roll_ups(&facts, &[], &templates));

        assert_eq!(result, expected_result);
    }

    /// Returns the claims `claims` and the total costs 73,448 of an insurer.
    fn claims_and_costs(claims: StandardizedFact) -> Series {
        series(vec![
            claims,
            income(IncomeStatementConcept::BenefitsLossesAndExpenses, "73448"),
        ])
    }

    #[test]
    fn should_report_nothing_when_the_claims_of_an_insurer_are_below_its_total_costs() {
        let claims = income(
            IncomeStatementConcept::PolicyholderBenefitsAndClaims,
            "53959",
        );
        let facts = claims_and_costs(claims);
        let (filings, assignments) = quarterly_report(Template::Insurer, false);
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result = Vec::new();

        let result = mismatches(check_roll_ups(&facts, &[], &templates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_the_insurer_claims_when_the_claims_exceed_the_total_costs() {
        let claims = income(
            IncomeStatementConcept::PolicyholderBenefitsAndClaims,
            "80000",
        );
        let facts = claims_and_costs(claims);
        let (filings, assignments) = quarterly_report(Template::Insurer, false);
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result = vec![(
            "insurer-claims",
            vec!["PolicyholderBenefitsAndClaims", "BenefitsLossesAndExpenses"],
        )];

        let result = mismatches(check_roll_ups(&facts, &[], &templates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_check_the_insurer_claims_when_the_claims_have_another_exact_start() {
        let claims = value(
            IncomeStatementConcept::PolicyholderBenefitsAndClaims.element(),
            four_months(),
            "80000",
        );
        let facts = claims_and_costs(claims);
        let (filings, assignments) = quarterly_report(Template::Insurer, false);
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result = Vec::new();

        let result = mismatches(check_roll_ups(&facts, &[], &templates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_check_the_insurer_claims_when_dedup_blocks_the_claims() {
        let claims = income(
            IncomeStatementConcept::PolicyholderBenefitsAndClaims,
            "80000",
        );
        let mut facts = claims_and_costs(claims);
        facts.blocked = vec![facts.facts[0].series_key()];
        let (filings, assignments) = quarterly_report(Template::Insurer, false);
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result = Vec::new();

        let result = mismatches(check_roll_ups(&facts, &[], &templates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_check_the_insurer_claims_when_the_claims_have_two_values() {
        let claims = income(
            IncomeStatementConcept::PolicyholderBenefitsAndClaims,
            "80000",
        );
        let mut facts = claims_and_costs(claims);
        facts.facts.push(value(
            IncomeStatementConcept::PolicyholderBenefitsAndClaims.element(),
            four_months(),
            "90000",
        ));
        let (filings, assignments) = quarterly_report(Template::Insurer, false);
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result = Vec::new();

        let result = mismatches(check_roll_ups(&facts, &[], &templates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_mixed_starts_when_an_open_group_of_the_template_has_two_exact_starts() {
        let facts = series(vec![
            income(IncomeStatementConcept::NoninterestExpense, "100"),
            value(
                IncomeStatementConcept::CompensationExpense.element(),
                four_months(),
                "60",
            ),
        ]);
        let (filings, assignments) = quarterly_report(Template::Bank, false);
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result = vec!["noninterest-expense"];

        let result: Vec<&str> = check_roll_ups(&facts, &[], &templates)
            .into_iter()
            .filter_map(|finding| match finding {
                Finding::MixedStarts { reason, .. } => Some(reason.as_str()),
                _ => None,
            })
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_an_equal_check_but_not_an_at_most_check_when_the_sum_is_below_the_whole() {
        const TERMS: &[(CanonicalElementKind, Weight)] = &[(
            IncomeStatementConcept::PolicyholderBenefitsAndClaims.element(),
            Weight::Plus,
        )];
        let claims = income(
            IncomeStatementConcept::PolicyholderBenefitsAndClaims,
            "53959",
        );
        let facts = claims_and_costs(claims);
        let slots = Slot::all(&facts, &[]);
        let checks = [Relation::Equal, Relation::AtMost].map(|relation| {
            let whole = IncomeStatementConcept::BenefitsLossesAndExpenses.element();
            TemplateCheck::new("claims", TERMS, relation, whole)
        });

        let expected_result = [true, false];

        let result = checks.map(|check| slots[0].check_template(&check).is_some());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_check_the_insurer_claims_when_the_total_costs_have_no_value() {
        let facts = series(vec![income(
            IncomeStatementConcept::PolicyholderBenefitsAndClaims,
            "80000",
        )]);
        let (filings, assignments) = quarterly_report(Template::Insurer, false);
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result = Vec::new();

        let result = mismatches(check_roll_ups(&facts, &[], &templates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_mixed_starts_of_each_step_from_the_revenue_when_the_missing_revenue_of_a_bank_has_two_starts()
     {
        let facts = series(vec![
            value(
                IncomeStatementConcept::NetInterestIncome.element(),
                four_months(),
                "60",
            ),
            income(IncomeStatementConcept::NoninterestIncome, "40"),
            income(IncomeStatementConcept::ProvisionForCreditLosses, "10"),
            income(IncomeStatementConcept::NoninterestExpense, "50"),
            income(IncomeStatementConcept::PretaxIncome, "30"),
        ]);
        let (filings, assignments) = quarterly_report(Template::Bank, false);
        let templates = PeriodTemplates::new(&filings, &assignments);

        let expected_result = vec![
            "gross-profit",
            "operating-income",
            "pretax-income",
            "bank-revenue",
            "bank-pretax-income",
        ];

        let result: Vec<&str> = check_roll_ups(&facts, &[], &templates)
            .into_iter()
            .filter_map(|finding| match finding {
                Finding::MixedStarts { reason, .. } => Some(reason.as_str()),
                _ => None,
            })
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_count_the_pretax_income_in_the_operating_cash_flow_when_the_net_income_has_no_value()
     {
        let facts = series(vec![
            value(
                IncomeStatementConcept::PretaxIncome.element(),
                four_months(),
                "30",
            ),
            cash_flow(CashFlowConcept::OperatingCashFlow, "390"),
        ]);

        let expected_result: Vec<Finding> = Vec::new();

        let result = check_roll_ups(&facts, &[], &PeriodTemplates::default());

        assert_eq!(result, expected_result);
    }
}

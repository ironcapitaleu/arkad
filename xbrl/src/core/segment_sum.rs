//! # Segment Sum
//!
//! Provides [`sum_segments`], the rules `core/segment-sum/<axis kind>@1`: if the members of one axis
//! cover the company, their sum gives a value that the company reports only per member.
//!
//! The axis kinds come from [`SegmentAxes`](super::taxonomy::segment::SegmentAxes) of the plug-in
//! that resolved each candidate, so this module names no axis and no member of a taxonomy.

use std::collections::{BTreeMap, BTreeSet};
use std::str::FromStr;

use bigdecimal::{BigDecimal, Signed};
use jiff::civil::Date;

use super::candidate::{Candidate, CandidateValue, SeriesKey};
use super::confidence::Confidence;
use super::dedup::{Series, filing_order, numbers_agree};
use super::elements::statement::{groups, placements};
use super::elements::{BalanceSheetConcept, CanonicalElementKind, Placement};
use super::fact::{Dimensions, FilingSource};
use super::filing::{EntityId, FilingId};
use super::period::Period;
use super::rule::RuleId;
use super::segment::{kind_of, reported};
use super::standardized::StandardizedFact;
use super::taxonomy::registry::Registry;
use super::taxonomy::segment::SegmentAxisKind;
use super::unit::Unit;

/// The rule ID of a sum over the members of an axis of business segments.
pub const BUSINESS_SEGMENT: &str = "core/segment-sum/business-segment@1";

/// The rule ID of a sum over the members of an axis of countries and regions.
pub const GEOGRAPHY: &str = "core/segment-sum/geography@1";

/// The rule ID of a sum over the members of an axis of products and services.
pub const PRODUCT: &str = "core/segment-sum/product@1";

/// The axis kinds whose members can cover the company, with the rule of each. An earlier kind names
/// the rule if two axes give the same sum.
const AXIS_RULES: [(SegmentAxisKind, &str); 3] = [
    (SegmentAxisKind::BusinessSegment, BUSINESS_SEGMENT),
    (SegmentAxisKind::Geography, GEOGRAPHY),
    (SegmentAxisKind::Product, PRODUCT),
];

/// The concept whose member values show that the members cover the company.
const TESTED: CanonicalElementKind = BalanceSheetConcept::Assets.element();

/// Sums the member values of each concept that the company reports only per member.
///
/// Returns one fact per filled slot, sorted by entity, date, unit, and concept. The concepts are those
/// below `Assets` in the roll-up groups of every company. A concept of a template group, such as
/// `LoansNet` in `bank-assets`, gets no sum.
///
/// A slot is a concept, a date, and a unit, without dimensions. `candidates` holds the candidates of
/// every filing of the entity, `series` the result of
/// [`newest_filing`](super::dedup::newest_filing) on them, and `added` the facts of the other rules.
/// A slot with a fact in `series` or `added`, or with a key in [`Series::blocked`], gets no sum.
///
/// A **member value** is a candidate at an instant with exactly one pair, on an axis of kind
/// [`SegmentAxisKind::BusinessSegment`], [`SegmentAxisKind::Geography`], or
/// [`SegmentAxisKind::Product`]. A value of an elimination or a corporate item on an axis of kind
/// [`SegmentAxisKind::ConsolidationItems`] is no member value.
///
/// The newest filing that has a member value of the concept and one of `Assets` on one axis decides
/// the slot. No older filing fills in. The members of an axis with a value of `Assets` **cover** the
/// company if all of these conditions hold:
///
/// - There are at least two of them.
/// - None of their `Assets` values is blocked or negative.
/// - These values add up exactly to the consolidated `Assets` of the filing.
///
/// The sum needs a value of the concept from every covering member, and one scope for all of them.
/// The consolidated `Assets` and each summed value must agree with the newest filing that reports the
/// same series. If two axes of the filing give different sums, the slot gets no value. If they give
/// the same sum, the first axis names the rule: business segments, then geography, then products.
///
/// The fact has the confidence [`Confidence::Computed`] and the inputs of the summed values, sorted
/// by member. It has `restated` if a summed value has it in `series`.
///
/// # Panics
///
/// Panics if a hardcoded rule ID breaks the form of [`RuleId`], which a unit test rules out.
#[must_use]
pub fn sum_segments(
    candidates: &[Candidate],
    series: &Series,
    added: &[StandardizedFact],
    registry: &Registry<'_>,
) -> Vec<StandardizedFact> {
    let filled = concepts_below(TESTED);
    let relevant: Vec<&Candidate> = candidates
        .iter()
        .filter(|candidate| candidate.concept == TESTED || filled.contains(&candidate.concept))
        .collect();
    let newest = newest_candidates(&relevant);
    let taken: BTreeSet<SeriesKey> = series
        .facts
        .iter()
        .chain(added)
        .filter(|fact| fact.dimensions.is_empty() && filled.contains(&fact.concept))
        .map(StandardizedFact::series_key)
        .chain(series.blocked.iter().cloned())
        .collect();
    let restated: BTreeSet<SeriesKey> = series
        .facts
        .iter()
        .filter(|fact| fact.restated && filled.contains(&fact.concept))
        .map(StandardizedFact::series_key)
        .collect();
    let mut facts = Vec::new();
    for (balance, reports) in reports_by_balance(&relevant, registry) {
        for &concept in &filled {
            if taken.contains(&balance.series_key(concept)) {
                continue;
            }
            let sum = deciding_report(&reports, concept).and_then(|report| {
                let (rule, addends) = report.sum(concept, &newest)?;
                fact(rule, &addends, &restated)
            });
            facts.extend(sum);
        }
    }
    facts
}

/// Returns the concepts below `parent` in the groups of every company, at any depth.
fn concepts_below(parent: CanonicalElementKind) -> BTreeSet<CanonicalElementKind> {
    let mut below = BTreeSet::new();
    let mut parents = vec![parent];
    while let Some(parent) = parents.pop() {
        for group in groups().filter(|group| group.parent == parent) {
            let children = placements().filter_map(|(concept, placement)| match placement {
                Placement::Child { group: name, .. } if name == group.name => Some(concept),
                _ => None,
            });
            parents.extend(children.filter(|concept| below.insert(*concept)));
        }
    }
    below
}

/// Returns the candidate of the newest filing for each series key.
fn newest_candidates<'a>(candidates: &[&'a Candidate]) -> BTreeMap<SeriesKey, &'a Candidate> {
    let mut newest: BTreeMap<SeriesKey, &Candidate> = BTreeMap::new();
    for &candidate in candidates {
        newest
            .entry(candidate.series_key())
            .and_modify(|kept| {
                if filing_order(&candidate.source, &kept.source).is_gt() {
                    *kept = candidate;
                }
            })
            .or_insert(candidate);
    }
    newest
}

/// The entity, date, and unit of one balance sheet.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Balance {
    entity: EntityId,
    date: Date,
    unit: Unit,
}

impl Balance {
    /// Returns the series key of `concept` for the company.
    fn series_key(&self, concept: CanonicalElementKind) -> SeriesKey {
        SeriesKey {
            entity: self.entity.clone(),
            concept,
            period_end: self.date,
            quarters: 0,
            period_start: None,
            unit: self.unit.clone(),
            dimensions: Dimensions::default(),
        }
    }
}

/// A segment axis: the position of its kind in [`AXIS_RULES`], then its name.
type Axis<'a> = (usize, &'a str);

/// The member values of one axis by concept, then by member.
type AxisValues<'a> = BTreeMap<CanonicalElementKind, BTreeMap<&'a str, &'a Candidate>>;

/// The values of one filing for one [`Balance`].
struct Report<'a> {
    source: &'a FilingSource,
    /// The candidate of [`TESTED`] without dimensions.
    total: Option<&'a Candidate>,
    axes: BTreeMap<Axis<'a>, AxisValues<'a>>,
}

impl<'a> Report<'a> {
    /// Returns the rule and the summed values of the first axis that gives a sum of `concept`, or
    /// `None` if no axis gives one or two sums differ.
    fn sum(
        &self,
        concept: CanonicalElementKind,
        newest: &BTreeMap<SeriesKey, &Candidate>,
    ) -> Option<(RuleId, Vec<&'a Candidate>)> {
        let total = self
            .total
            .filter(|total| agrees_with_newest(total, newest))?;
        let mut sums = self.axes.iter().filter_map(|((rank, _), values)| {
            let addends = addends(values, concept, reported(total)?, newest)?;
            Some((*rank, total_of(&addends)?, addends))
        });
        let (rank, value, addends) = sums.next()?;
        sums.all(|(_, other, _)| other == value)
            .then(|| (rule_of(rank), addends))
    }
}

/// Groups `candidates` by balance sheet, then by filing.
fn reports_by_balance<'a>(
    candidates: &[&'a Candidate],
    registry: &Registry<'_>,
) -> BTreeMap<Balance, BTreeMap<&'a FilingId, Report<'a>>> {
    let mut balances: BTreeMap<Balance, BTreeMap<&FilingId, Report<'_>>> = BTreeMap::new();
    for &candidate in candidates {
        let Period::Instant { end: date } = candidate.period else {
            continue;
        };
        let member = member_of(candidate, registry);
        let is_total = candidate.dimensions.is_empty() && candidate.concept == TESTED;
        if member.is_none() && !is_total {
            continue;
        }
        let balance = Balance {
            entity: candidate.entity.clone(),
            date,
            unit: candidate.unit.clone(),
        };
        let report = balances
            .entry(balance)
            .or_default()
            .entry(&candidate.source.filing)
            .or_insert_with(|| Report {
                source: &candidate.source,
                total: None,
                axes: BTreeMap::new(),
            });
        match member {
            Some((axis, member)) => {
                let values = report.axes.entry(axis).or_default();
                let members = values.entry(candidate.concept).or_default();
                members.insert(member, candidate);
            }
            None => report.total = Some(candidate),
        }
    }
    balances
}

/// Returns the axis and the member of `candidate`, or `None` if it is no member value, as
/// [`sum_segments`] defines it.
fn member_of<'a>(candidate: &'a Candidate, registry: &Registry<'_>) -> Option<(Axis<'a>, &'a str)> {
    let mut pairs = candidate.dimensions.iter();
    let (axis, member) = pairs.next()?;
    if pairs.next().is_some() {
        return None;
    }
    let plugin = registry.segment_axes(candidate.inputs.first()?.concept.family())?;
    let rank = axis_rank(kind_of(plugin, axis)?)?;
    Some(((rank, axis), member))
}

/// Returns the position of `kind` in [`AXIS_RULES`], or `None` for another kind.
fn axis_rank(kind: SegmentAxisKind) -> Option<usize> {
    AXIS_RULES.iter().position(|(ranked, _)| *ranked == kind)
}

/// Returns the rule at `rank` in [`AXIS_RULES`].
fn rule_of(rank: usize) -> RuleId {
    let (_, rule) = AXIS_RULES[rank];
    RuleId::from_str(rule)
        .expect("Given a hardcoded rule ID in the documented form, the parse should always succeed")
}

/// Returns the newest report with an axis that has a member value of `concept` and one of
/// [`TESTED`].
fn deciding_report<'r, 'a>(
    reports: &'r BTreeMap<&FilingId, Report<'a>>,
    concept: CanonicalElementKind,
) -> Option<&'r Report<'a>> {
    reports
        .values()
        .filter(|report| {
            let mut axes = report.axes.values();
            axes.any(|values| values.contains_key(&TESTED) && values.contains_key(&concept))
        })
        .max_by(|left, right| filing_order(left.source, right.source))
}

/// Returns the value of `concept` of each covering member, sorted by member, or `None` if the
/// members do not cover the company or the values give no sum.
fn addends<'a>(
    values: &AxisValues<'a>,
    concept: CanonicalElementKind,
    total: &BigDecimal,
    newest: &BTreeMap<SeriesKey, &Candidate>,
) -> Option<Vec<&'a Candidate>> {
    let covering = values.get(&TESTED)?;
    let tested: Vec<&Candidate> = covering.values().copied().collect();
    let is_negative = |candidate: &&Candidate| reported(candidate).is_some_and(Signed::is_negative);
    if tested.len() < 2 || tested.iter().any(is_negative) || total_of(&tested)? != *total {
        return None;
    }
    let of_concept = values.get(&concept)?;
    let addends: Vec<&Candidate> = covering
        .keys()
        .map(|member| of_concept.get(member).copied())
        .collect::<Option<_>>()?;
    let has_one_scope = addends
        .iter()
        .all(|addend| addend.scope == addends[0].scope);
    let is_current = addends
        .iter()
        .all(|addend| agrees_with_newest(addend, newest));
    (has_one_scope && is_current).then_some(addends)
}

/// Returns `true` if `candidate` and the newest candidate of its series report values that agree, by
/// the rule for the copies of one fact.
fn agrees_with_newest(candidate: &Candidate, newest: &BTreeMap<SeriesKey, &Candidate>) -> bool {
    let newest = newest
        .get(&candidate.series_key())
        .map(|newest| &newest.value);
    match (&candidate.value, newest) {
        (
            CandidateValue::Reported {
                value, decimals, ..
            },
            Some(CandidateValue::Reported {
                value: newest_value,
                decimals: newest_decimals,
                ..
            }),
        ) => numbers_agree(value, *decimals, newest_value, *newest_decimals),
        _ => false,
    }
}

/// Returns the sum of `candidates`, or `None` if one is blocked.
fn total_of(candidates: &[&Candidate]) -> Option<BigDecimal> {
    candidates
        .iter()
        .try_fold(BigDecimal::default(), |total, candidate| {
            Some(total + reported(candidate)?)
        })
}

/// Returns the fact of the company whose value is the sum of `addends`.
fn fact(
    rule: RuleId,
    addends: &[&Candidate],
    restated: &BTreeSet<SeriesKey>,
) -> Option<StandardizedFact> {
    let first = addends.first()?;
    Some(StandardizedFact {
        entity: first.entity.clone(),
        concept: first.concept,
        period: first.period,
        unit: first.unit.clone(),
        dimensions: Dimensions::default(),
        value: total_of(addends)?,
        confidence: Confidence::Computed,
        rule,
        release: first.release.clone(),
        inputs: addends
            .iter()
            .flat_map(|addend| addend.inputs.iter().cloned())
            .collect(),
        restated: addends
            .iter()
            .any(|addend| restated.contains(&addend.series_key())),
        scope: first.scope,
    })
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::dedup::newest_filing;
    use crate::core::fact::Decimals;
    use crate::core::scope::Scope;
    use crate::core::taxonomy::registry::Plugin;
    use crate::tests::fixtures::sample_fact::{candidate, date, source};
    use crate::us_gaap::UsGaap;

    const ASSETS: BalanceSheetConcept = BalanceSheetConcept::Assets;
    const CASH: BalanceSheetConcept = BalanceSheetConcept::CashAndEquivalents;
    const PROPERTY: BalanceSheetConcept = BalanceSheetConcept::PropertyPlantEquipment;

    /// The pairs of a value of the company.
    const COMPANY: &[(&str, &str)] = &[];
    const INSURANCE: &[(&str, &str)] = &[("ProductOrService", "InsuranceAndOther")];
    const RAILROAD: &[(&str, &str)] = &[("ProductOrService", "RailroadUtilitiesAndEnergy")];

    /// Returns the annual report of 2025, filed on 2026-03-02.
    fn annual_report() -> FilingSource {
        source("0001193125-26-083899", date(2026, 3, 2))
    }

    /// Returns a quarterly report that is newer than [`annual_report`].
    fn later_report() -> FilingSource {
        source("0001193125-26-200000", date(2026, 5, 4))
    }

    /// Returns the candidate `concept` = `amount` at 2025-12-31 from `filing`, with `pairs` as its
    /// dimensions.
    fn value(
        filing: &FilingSource,
        concept: BalanceSheetConcept,
        pairs: &[(&str, &str)],
        amount: &str,
    ) -> Candidate {
        Candidate {
            concept: concept.element(),
            period: Period::Instant {
                end: date(2025, 12, 31),
            },
            dimensions: Dimensions::new(pairs.iter().copied()).expect(
                "Given hardcoded axis and member pairs, the creation should always succeed",
            ),
            ..candidate(filing, amount)
        }
    }

    /// Returns the `Assets` of Berkshire Hathaway from `filing`: the company and its two members.
    fn berkshire_assets(filing: &FilingSource) -> Vec<Candidate> {
        vec![
            value(filing, ASSETS, COMPANY, "1222176000000"),
            value(filing, ASSETS, INSURANCE, "976000000000"),
            value(filing, ASSETS, RAILROAD, "246176000000"),
        ]
    }

    /// Returns the cash of the two members of Berkshire Hathaway from `filing`.
    fn berkshire_cash(filing: &FilingSource) -> Vec<Candidate> {
        vec![
            value(filing, CASH, INSURANCE, "47719000000"),
            value(filing, CASH, RAILROAD, "4158000000"),
        ]
    }

    /// Returns the `Assets` and the cash of Berkshire Hathaway from [`annual_report`].
    fn berkshire() -> Vec<Candidate> {
        [
            berkshire_assets(&annual_report()),
            berkshire_cash(&annual_report()),
        ]
        .concat()
    }

    /// Runs [`sum_segments`] on `candidates` and their series, with [`UsGaap`] and its segment axes.
    fn facts_of(candidates: &[Candidate]) -> Vec<StandardizedFact> {
        let us_gaap = UsGaap::new();
        let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&us_gaap)])
            .expect("Given one plug-in with distinct families, the registry should always start");
        sum_segments(candidates, &newest_filing(candidates), &[], &registry)
    }

    /// The concept, the value, and the rule of a fact.
    type Summary = (CanonicalElementKind, String, String);

    /// Returns the [`Summary`] of each fact of [`facts_of`].
    fn sums_of(candidates: &[Candidate]) -> Vec<Summary> {
        facts_of(candidates)
            .into_iter()
            .map(|fact| (fact.concept, fact.value.to_string(), fact.rule.to_string()))
            .collect()
    }

    fn summary(concept: BalanceSheetConcept, value: &str, rule: &str) -> Summary {
        (concept.element(), value.to_owned(), rule.to_owned())
    }

    #[test]
    fn should_sum_the_cash_and_the_property_when_the_members_cover_the_company() {
        let mut candidates = berkshire();
        candidates.extend([
            value(&annual_report(), PROPERTY, INSURANCE, "31885000000"),
            value(&annual_report(), PROPERTY, RAILROAD, "184740000000"),
        ]);

        let expected_result = vec![
            summary(CASH, "51877000000", "core/segment-sum/product@1"),
            summary(PROPERTY, "216625000000", "core/segment-sum/product@1"),
        ];

        let result = sums_of(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_every_field_of_the_fact_when_the_members_cover_the_company() {
        let candidates = berkshire();
        let insurance = candidates[3].clone();
        let railroad = candidates[4].clone();

        let expected_result = vec![StandardizedFact {
            entity: insurance.entity.clone(),
            concept: CASH.element(),
            period: insurance.period,
            unit: insurance.unit.clone(),
            dimensions: Dimensions::default(),
            value: BigDecimal::from(51_877_000_000_i64),
            confidence: Confidence::Computed,
            rule: RuleId::from_str(PRODUCT)
                .expect("Given a hardcoded rule ID, the parse should always succeed"),
            release: insurance.release.clone(),
            inputs: vec![insurance.inputs[0].clone(), railroad.inputs[0].clone()],
            restated: false,
            scope: None,
        }];

        let result = facts_of(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_ignore_a_member_when_it_has_no_assets() {
        let railroad_alone = &[("ProductOrService", "Railroad")];
        let mut candidates = berkshire();
        candidates.push(value(&annual_report(), CASH, railroad_alone, "1000000000"));

        let expected_result = vec![summary(CASH, "51877000000", "core/segment-sum/product@1")];

        let result = sums_of(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_a_member_when_its_value_is_zero() {
        let mut candidates = berkshire_assets(&annual_report());
        candidates.extend([
            value(&annual_report(), CASH, INSURANCE, "47719000000"),
            value(&annual_report(), CASH, RAILROAD, "0"),
        ]);

        let expected_result = vec![summary(CASH, "47719000000", "core/segment-sum/product@1")];

        let result = sums_of(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_value_when_the_assets_of_the_members_differ_by_1_usd() {
        let mut candidates = berkshire();
        candidates[2] = value(&annual_report(), ASSETS, RAILROAD, "246175999999");

        let expected_result: Vec<Summary> = Vec::new();

        let result = sums_of(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_value_when_one_member_holds_all_assets() {
        let candidates = vec![
            value(&annual_report(), ASSETS, COMPANY, "1222176000000"),
            value(&annual_report(), ASSETS, INSURANCE, "1222176000000"),
            value(&annual_report(), CASH, INSURANCE, "47719000000"),
        ];

        let expected_result: Vec<Summary> = Vec::new();

        let result = sums_of(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_value_when_a_member_has_negative_assets() {
        let candidates = vec![
            value(&annual_report(), ASSETS, COMPANY, "900000000"),
            value(&annual_report(), ASSETS, INSURANCE, "1000000000"),
            value(&annual_report(), ASSETS, RAILROAD, "-100000000"),
            value(&annual_report(), CASH, INSURANCE, "30000000"),
            value(&annual_report(), CASH, RAILROAD, "20000000"),
        ];

        let expected_result: Vec<Summary> = Vec::new();

        let result = sums_of(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_value_when_a_covering_member_lacks_the_concept() {
        let mut candidates = berkshire();
        candidates.pop();

        let expected_result: Vec<Summary> = Vec::new();

        let result = sums_of(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_value_when_the_concept_of_a_covering_member_is_blocked() {
        let mut candidates = berkshire();
        candidates[4].value = CandidateValue::Blocked;

        let expected_result: Vec<Summary> = Vec::new();

        let result = sums_of(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_carry_the_scope_of_the_members_when_all_have_the_same_scope() {
        let mut candidates = berkshire();
        candidates[3].scope = Some(Scope::ExcludesRestrictedCash);
        candidates[4].scope = Some(Scope::ExcludesRestrictedCash);

        let expected_result = vec![Some(Scope::ExcludesRestrictedCash)];

        let result: Vec<Option<Scope>> = facts_of(&candidates)
            .into_iter()
            .map(|fact| fact.scope)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_value_when_the_members_have_different_scopes() {
        let mut candidates = berkshire();
        candidates[4].scope = Some(Scope::ExcludesRestrictedCash);

        let expected_result: Vec<Summary> = Vec::new();

        let result = sums_of(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_value_when_an_older_filing_reports_the_value_of_the_company() {
        let older = source("0001193125-26-010000", date(2026, 1, 15));
        let mut candidates = berkshire();
        candidates.push(value(&older, CASH, COMPANY, "50000000000"));

        let expected_result: Vec<Summary> = Vec::new();

        let result = sums_of(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_value_when_a_conflict_blocks_the_value_of_the_company() {
        let mut blocked = value(&annual_report(), CASH, COMPANY, "50000000000");
        blocked.value = CandidateValue::Blocked;
        let mut candidates = berkshire();
        candidates.push(blocked);

        let expected_result: Vec<Summary> = Vec::new();

        let result = sums_of(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_value_when_another_rule_gives_the_value_of_the_company() {
        let candidates = berkshire();
        let us_gaap = UsGaap::new();
        let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&us_gaap)])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let derived = newest_filing(&[value(&annual_report(), CASH, COMPANY, "50000000000")]).facts;

        let expected_result: Vec<StandardizedFact> = Vec::new();

        let result = sum_segments(
            &candidates,
            &newest_filing(&candidates),
            &derived,
            &registry,
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_value_when_the_members_reach_the_assets_only_with_an_elimination() {
        let elimination = &[("ConsolidationItems", "IntersegmentElimination")];
        let mut candidates = berkshire();
        candidates[0] = value(&annual_report(), ASSETS, COMPANY, "1222000000000");
        candidates.push(value(&annual_report(), ASSETS, elimination, "-176000000"));

        let expected_result: Vec<Summary> = Vec::new();

        let result = sums_of(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_value_when_a_later_filing_restates_the_assets_of_the_company() {
        let mut candidates = berkshire();
        candidates.push(value(&later_report(), ASSETS, COMPANY, "1222900000000"));

        let expected_result: Vec<Summary> = Vec::new();

        let result = sums_of(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_value_when_a_later_filing_restates_the_value_of_a_member() {
        let mut candidates = berkshire();
        candidates.push(value(&later_report(), CASH, RAILROAD, "4200000000"));

        let expected_result: Vec<Summary> = Vec::new();

        let result = sums_of(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_value_when_a_later_filing_rounds_the_assets_of_the_company() {
        let mut rounded = value(&later_report(), ASSETS, COMPANY, "1222200000000");
        if let CandidateValue::Reported { decimals, .. } = &mut rounded.value {
            *decimals = Some(Decimals::Finite(-8));
        }
        let mut candidates = berkshire();
        candidates.push(rounded);

        let expected_result = vec![summary(CASH, "51877000000", "core/segment-sum/product@1")];

        let result = sums_of(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_value_when_the_newest_filing_does_not_cover_and_an_older_one_does() {
        let mut candidates = berkshire();
        candidates.push(value(&later_report(), ASSETS, INSURANCE, "976000000000"));
        candidates.push(value(&later_report(), CASH, INSURANCE, "47719000000"));

        let expected_result: Vec<Summary> = Vec::new();

        let result = sums_of(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_mark_the_value_as_restated_when_the_newest_filing_restates_a_member() {
        let older = source("0001193125-26-010000", date(2026, 1, 15));
        let mut candidates = berkshire();
        candidates.push(value(&older, CASH, RAILROAD, "4200000000"));

        let expected_result = vec![true];

        let result: Vec<bool> = facts_of(&candidates)
            .iter()
            .map(|fact| fact.restated)
            .collect();

        assert_eq!(result, expected_result);
    }

    /// Returns [`berkshire`] with a second axis whose members cover the company and hold the cash
    /// `united_states` and 1,877 million USD.
    fn berkshire_with_two_axes(united_states: &str) -> Vec<Candidate> {
        let domestic = &[("Geographical", "US")];
        let foreign = &[("Geographical", "NonUs")];
        let mut candidates = berkshire();
        candidates.extend([
            value(&annual_report(), ASSETS, domestic, "1000000000000"),
            value(&annual_report(), ASSETS, foreign, "222176000000"),
            value(&annual_report(), CASH, domestic, united_states),
            value(&annual_report(), CASH, foreign, "1877000000"),
        ]);
        candidates
    }

    #[test]
    fn should_give_no_value_when_two_axes_give_different_sums() {
        let candidates = berkshire_with_two_axes("49000000000");

        let expected_result: Vec<Summary> = Vec::new();

        let result = sums_of(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_rule_of_the_first_axis_kind_when_two_axes_give_the_same_sum() {
        let candidates = berkshire_with_two_axes("50000000000");

        let expected_result = vec![summary(CASH, "51877000000", "core/segment-sum/geography@1")];

        let result = sums_of(&candidates);

        assert_eq!(result, expected_result);
    }

    /// Returns the `Assets` and the cash of a company and its two business segments. Each value of a
    /// segment has the pair of its segment and `more_pairs`.
    fn truck_and_finance(more_pairs: &[(&str, &str)]) -> Vec<Candidate> {
        let truck = [&[("BusinessSegments", "Truck")], more_pairs].concat();
        let finance = [&[("BusinessSegments", "FinancialServices")], more_pairs].concat();
        vec![
            value(&annual_report(), ASSETS, COMPANY, "300000000"),
            value(&annual_report(), ASSETS, &truck, "200000000"),
            value(&annual_report(), ASSETS, &finance, "100000000"),
            value(&annual_report(), CASH, &truck, "20000000"),
            value(&annual_report(), CASH, &finance, "10000000"),
        ]
    }

    #[test]
    fn should_name_the_business_segment_rule_when_the_segments_cover_the_company() {
        let candidates = truck_and_finance(&[]);

        let expected_result = vec![summary(
            CASH,
            "30000000",
            "core/segment-sum/business-segment@1",
        )];

        let result = sums_of(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_value_when_the_members_have_a_second_pair() {
        let candidates = truck_and_finance(&[("ConsolidationItems", "OperatingSegments")]);

        let expected_result: Vec<Summary> = Vec::new();

        let result = sums_of(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_value_when_the_assets_of_a_member_are_blocked() {
        let other = &[("ProductOrService", "Other")];
        let mut blocked = value(&annual_report(), ASSETS, other, "1000000000");
        blocked.value = CandidateValue::Blocked;
        let mut candidates = berkshire();
        candidates.extend([blocked, value(&annual_report(), CASH, other, "1000000000")]);

        let expected_result: Vec<Summary> = Vec::new();

        let result = sums_of(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_value_when_the_assets_of_the_company_are_blocked() {
        let mut candidates = berkshire();
        candidates[0].value = CandidateValue::Blocked;

        let expected_result: Vec<Summary> = Vec::new();

        let result = sums_of(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_value_when_the_newest_assets_of_the_company_are_blocked() {
        let mut newest = value(&later_report(), ASSETS, COMPANY, "1222176000000");
        newest.value = CandidateValue::Blocked;
        let mut candidates = berkshire();
        candidates.push(newest);

        let expected_result: Vec<Summary> = Vec::new();

        let result = sums_of(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_value_when_a_later_filing_has_the_assets_and_the_cash_on_different_axes() {
        let domestic = &[("Geographical", "US")];
        let foreign = &[("Geographical", "NonUs")];
        let mut candidates = berkshire();
        candidates.extend(berkshire_assets(&later_report()));
        candidates.extend([
            value(&later_report(), CASH, domestic, "50000000000"),
            value(&later_report(), CASH, foreign, "1877000000"),
        ]);

        let expected_result = vec![summary(CASH, "51877000000", "core/segment-sum/product@1")];

        let result = sums_of(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_value_when_the_concept_is_not_below_the_assets() {
        let liabilities = BalanceSheetConcept::Liabilities;
        let mut candidates = berkshire_assets(&annual_report());
        candidates.extend([
            value(&annual_report(), liabilities, INSURANCE, "300000000000"),
            value(&annual_report(), liabilities, RAILROAD, "150000000000"),
        ]);

        let expected_result: Vec<Summary> = Vec::new();

        let result = sums_of(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_find_the_concepts_at_any_depth_below_the_assets() {
        let parent = ASSETS.element();

        let expected_result = BTreeSet::from([
            BalanceSheetConcept::CurrentAssets.element(),
            BalanceSheetConcept::NonCurrentAssets.element(),
            CASH.element(),
            BalanceSheetConcept::ShortTermInvestments.element(),
            BalanceSheetConcept::AccountsReceivable.element(),
            BalanceSheetConcept::Inventory.element(),
            PROPERTY.element(),
            BalanceSheetConcept::Goodwill.element(),
            BalanceSheetConcept::IntangibleAssets.element(),
            BalanceSheetConcept::OperatingLeaseAssets.element(),
        ]);

        let result = concepts_below(parent);

        assert_eq!(result, expected_result);
    }
}

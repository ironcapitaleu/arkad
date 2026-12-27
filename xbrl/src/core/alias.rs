//! # Alias
//!
//! Provides [`resolve_aliases`], tiers 1 and 2 of resolution: the alias lists of the plug-ins
//! turn the as-is facts of one filing into candidates. The line total of a plug-in runs with them.

use std::collections::{BTreeMap, BTreeSet};

use bigdecimal::{BigDecimal, Signed, Zero};
use jiff::civil::Date;

use super::candidate::{Candidate, CandidateValue};
use super::check_tolerance::exceeds_basis_points;
use super::concept::ConceptName;
use super::confidence::Confidence;
use super::dedup::{Copies, conflicts_with};
use super::elements::CanonicalElementKind;
use super::fact::{AsIsFact, Dimensions, FactKey, FactValue};
use super::filing::EntityId;
use super::finding::Finding;
use super::rule::RuleId;
use super::scope::Scope;
use super::taxonomy::Taxonomy;
use super::taxonomy::reference::{
    ConceptAliases, DetailAxis, LineTotal, LineTotalOrder, NeededLines, PartAliases,
};
use super::taxonomy::registry::Registry;
use super::unit::Unit;

/// The candidates and findings of one filing after tiers 1 and 2.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilingCandidates {
    /// At most one candidate per standard concept, period, and set of dimensions.
    pub candidates: Vec<Candidate>,
    /// One [`Finding::Conflict`] per value key whose copy ranks disagree.
    pub findings: Vec<Finding>,
}

/// Applies tiers 1 and 2 to the as-is facts of one filing after `core/dedup/more-precise@1`.
///
/// A fact without dimensions and a segment fact give candidates. A fact is a segment fact if each
/// of its axes is a segment axis. [`Registry::segment_axes`] returns the segment axes for the
/// family of the concept. A segment fact gives a candidate under its own dimensions, with the alias
/// lists of the value without dimensions. It gives no candidate of a
/// [`CanonicalElementKind::Disclosure`] concept. For example, a per-share value counts the shares
/// of the whole company, so it has no segment value. Any other fact with dimensions gives no
/// candidate, but it still counts in the part rule and still gives its [`Finding::Conflict`].
///
/// For each period and each alias list, the first concept of the list that the filing reports
/// wins, unless the segment check below rejects it. The first concept gives confidence [`Confidence::Exact`], a later one
/// [`Confidence::Synonym`]. A fact counts only if the registry routes its family to the plug-in of
/// the list, and only if it has a unit and a numeric value. If the standard concept has a unit,
/// from [`CanonicalElementKind::unit`], a fact in another unit gives no candidate of it.
///
/// A zero without dimensions gives way to the first value above zero, from the list or then from the parts, if
/// [`ConceptAliases::is_zero_replaced`] is `true`. For example, Eaton files `Revenues` of zero next to its net
/// sales. Without such a value, the zero counts.
///
/// If no concept of the list resolves, the part rule runs on [`ConceptAliases::parts`]. Of the
/// parts that the filing reports, the first that no other part blocks wins, with the part rule and
/// confidence [`Confidence::Synonym`]. The other parts of a part are [`PartAliases::other_parts`]
/// and its own other parts, [`PartAliases::own_other_parts`]. A part never blocks itself, so two
/// parts can each be an other part of the other. A value of zero does not block. A conflict does.
///
/// An other part blocks a part if the filing reports it in a period that falls within the period
/// of the part. A period falls within another if it has the same entity, end, length, and unit,
/// and holds each of its dimensions. For a value without dimensions, every period falls within it.
/// So an other part with a member, such as the noncontrolling interest on the equity components
/// axis, also stops the part. For a segment fact, an other part outside its dimensions blocks only
/// at 1% or more of the consolidated value. The consolidated value is the value of the standard
/// concept without dimensions. A sibling segment and an axis that the segment lacks lie outside.
/// If the standard concept has no such value, each other part outside blocks.
///
/// A total of [`PartAliases::other_part_totals`] blocks the part in the same way, but only if the
/// filing reports none of the other parts in the period, in any dimension, with any value, zero
/// included.
///
/// A concept of [`PartAliases::parts_checked_for_segments`], a part or an alias, gives a segment
/// value only if the filing shows that the concept is the whole. The filing must report the concept
/// without dimensions in the span of the segment, and its absolute value must lie within 0.5% of the
/// consolidated value. Without a consolidated value, such a concept gives no segment value. If the
/// check rejects an alias, the next alias or the parts can win. The check reads the facts of this
/// filing only.
///
/// A part of [`PartAliases::parts_proven_on_axis`] counts only if it is above zero and the filing
/// reports the same value for one member of the named axis in the same span. It gives no segment
/// value. A part of [`PartAliases::parts_only_without`] counts only if the filing reports none of the
/// named concepts in any period. [`PartAliases::detail_axes`] names the facts of these
/// concepts that do not count.
///
/// The line total rule runs on [`ConceptAliases::line_total`]. With [`LineTotalOrder::AfterParts`],
/// it runs if no concept of the list and no part resolves. With [`LineTotalOrder::BeforeAliases`], it
/// runs first, and the list and the parts run if it gives no candidate. The sum adds
/// [`LineTotal::lines`] and subtracts [`LineTotal::subtracted_lines`], in one period, unit, and set of
/// dimensions. [`LineTotal::needed_lines`] says which lines must have a value there. If the filing
/// reports the upper line of an entry of [`LineTotal::replaced_parts`] with a value other than zero or
/// with a conflict, the sum leaves out the parts of the entry.
/// A line of [`LineTotal::blocking_lines`] blocks the sum in the way that an other part blocks a part.
/// If the filing reports a concept of [`LineTotal::only_without`] without dimensions in any period, the
/// sum gives no candidate. It also gives none if a member reports more than the sum in the same period,
/// or if the filer has an own element that [`LineTotal::own_payment_words`] describes.
///
/// [`ConceptAliases::parts_total`] is a second sum of the same form. It runs last, if no other rule of
/// the list gives a candidate.
///
/// The candidate holds the sum, with the rule of the line total and confidence
/// [`Confidence::Computed`], and `inputs` holds the value key of each line in the sum. A conflict on
/// a line of the sum gives a blocked candidate. The line total runs on segment facts, as the part
/// rule does.
///
/// The candidate takes the scope that [`ConceptAliases::scopes`] names for the winning concept or
/// part. A candidate of the line total carries no scope.
///
/// If the winning concept has a conflict, the filing gives a blocked candidate under the dimensions
/// of the conflict. A conflict on a segment fact leaves the candidate without dimensions as it is.
/// A conflict on a lower alias, or on a concept no plug-in maps, blocks nothing. Every conflict
/// gives a [`Finding::Conflict`], with the standard concept if an alias list of its plug-in names
/// the concept as an alias, a part, or a line. If two plug-ins map one standard concept, the plug-in of the first family in name
/// order wins.
#[must_use]
pub fn resolve_aliases(copies: &Copies<'_>, registry: &Registry<'_>) -> FilingCandidates {
    let mut periods: BTreeMap<PeriodKey, BTreeMap<&ConceptName, Reported<'_>>> = BTreeMap::new();
    for fact in &copies.facts {
        if let (Some(key), FactValue::Numeric(_)) = (PeriodKey::of(fact), &fact.value) {
            let concepts = periods.entry(key).or_default();
            concepts.insert(&fact.concept, Reported::Single(fact));
        }
    }
    for ranks in &copies.conflicts {
        if let Some(key) = PeriodKey::of(ranks[0]) {
            let concepts = periods.entry(key).or_default();
            concepts.insert(&ranks[0].concept, Reported::Conflict(ranks));
        }
    }
    let reported = reported_periods(&periods);
    let mut candidates = Vec::new();
    let mut taken = BTreeSet::new();
    // Keyed by element first, so a lookup reads only the values of one standard concept.
    let mut consolidated: BTreeMap<CanonicalElementKind, BTreeMap<&PeriodKey, BigDecimal>> =
        BTreeMap::new();
    for plugin in plugins(copies, registry) {
        for aliases in plugin.aliases() {
            for (period, concepts) in periods.iter().filter(|(period, _)| {
                (period.dimensions.is_empty()
                    || !matches!(aliases.element, CanonicalElementKind::Disclosure(_)))
                    && has_unit_of(aliases.element, &period.unit)
            }) {
                if taken.contains(&(aliases.element, period)) {
                    continue;
                }
                let outside = OutsideParts {
                    reported: &reported,
                    period,
                    consolidated: consolidated.get(&aliases.element).and_then(|values| {
                        values
                            .iter()
                            .find(|(key, _)| key.has_span_of(period))
                            .map(|(_, value)| value)
                    }),
                };
                let blockers = PartBlockers {
                    present: &|other| {
                        reported_within(&reported, other, period, true) || outside.material(other)
                    },
                    reported: &|other| reported_in_span(&reported, other, period),
                    shows_whole: &|part| outside.shows_whole(part),
                    proven_on: &|part, axis| proven_on_axis(&reported, part, axis, period),
                    reported_beside: &|part, other, detail_axes| {
                        reported_beside(&reported, part, other, detail_axes, period)
                    },
                    reported_for_company: &|other| {
                        reported.get(other).is_some_and(|periods| {
                            periods.iter().any(|(other, _)| {
                                other.entity == period.entity && other.dimensions.is_empty()
                            })
                        })
                    },
                    own_payment: &|words| own_payment(&reported, words, period, registry),
                    exceeds_on_member: &|other, sum| {
                        reported.get(other).is_some_and(|periods| {
                            periods.iter().any(|(other, value)| {
                                other.dimensions != period.dimensions
                                    && other.falls_within(period)
                                    && value.is_some_and(|value| value.abs() > sum.abs())
                            })
                        })
                    },
                };
                let resolves = |concept: &ConceptName| {
                    routes_to(concept, plugin, registry)
                        && names_each_axis(concept, &period.dimensions, registry)
                };
                if let Some(candidate) = pick(plugin, aliases, concepts, &resolves, &blockers) {
                    taken.insert((aliases.element, period));
                    if let (true, CandidateValue::Reported { value, .. }) =
                        (period.dimensions.is_empty(), &candidate.value)
                    {
                        consolidated
                            .entry(aliases.element)
                            .or_default()
                            .insert(period, value.abs());
                    }
                    candidates.push(candidate);
                }
            }
        }
    }
    let findings = copies
        .conflicts
        .iter()
        .map(|ranks| conflict(ranks, registry))
        .collect();
    FilingCandidates {
        candidates,
        findings,
    }
}

/// The facts of one concept in one period: one agreeing fact, or the ranks of a conflict.
#[derive(Debug, Clone, Copy)]
enum Reported<'a> {
    Single(&'a AsIsFact),
    Conflict(&'a [&'a AsIsFact]),
}

impl<'a> Reported<'a> {
    const fn first(self) -> &'a AsIsFact {
        match self {
            Self::Single(fact) => fact,
            Self::Conflict(ranks) => ranks[0],
        }
    }

    /// Returns the numeric value, or `None` for a conflict.
    const fn value(self) -> Option<&'a BigDecimal> {
        match self {
            Self::Single(AsIsFact {
                value: FactValue::Numeric(value),
                ..
            }) => Some(value),
            _ => None,
        }
    }
}

/// The fields of a value key that a candidate shares with its as-is facts, without the concept.
///
/// `dimensions` comes last, so a period without dimensions sorts before its segments.
/// [`resolve_aliases`] needs that order to know the consolidated value when it reaches a segment.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct PeriodKey {
    entity: EntityId,
    period_end: Date,
    quarters: u16,
    unit: Unit,
    dimensions: Dimensions,
}

impl PeriodKey {
    /// Returns `true` if this period has the entity, end, length, and unit of `period`, and holds
    /// each dimension of `period`. Each period falls within a period without dimensions.
    fn falls_within(&self, period: &Self) -> bool {
        self.has_span_of(period)
            && period
                .dimensions
                .iter()
                .all(|pair| self.dimensions.iter().any(|own| own == pair))
    }

    /// Returns `true` if this period has the entity, end, length, and unit of `period`.
    fn has_span_of(&self, period: &Self) -> bool {
        self.entity == period.entity
            && self.period_end == period.period_end
            && self.quarters == period.quarters
            && self.unit == period.unit
    }

    fn of(fact: &AsIsFact) -> Option<Self> {
        Some(Self {
            entity: fact.context.entity.clone(),
            period_end: fact.context.period.end(),
            quarters: fact.context.period.quarters(),
            unit: fact.unit.clone()?,
            dimensions: fact.context.dimensions.clone(),
        })
    }
}

/// Returns `true` if `element` has no unit of its own, or if `unit` is its unit.
fn has_unit_of(element: CanonicalElementKind, unit: &Unit) -> bool {
    element.unit().is_none_or(|text| unit.has_text(text))
}

pub(super) fn plugins<'a>(copies: &Copies<'_>, registry: &Registry<'a>) -> Vec<&'a dyn Taxonomy> {
    let families: BTreeMap<_, _> = copies
        .facts
        .iter()
        .copied()
        .chain(copies.conflicts.iter().map(|ranks| ranks[0]))
        .filter_map(|fact| {
            let family = fact.concept.family();
            registry.resolver(family).map(|plugin| (family, plugin))
        })
        .collect();
    let mut plugins: Vec<&'a dyn Taxonomy> = Vec::new();
    for plugin in families.into_values() {
        if !plugins
            .iter()
            .any(|known| std::ptr::addr_eq(*known, plugin))
        {
            plugins.push(plugin);
        }
    }
    plugins
}

/// The periods in which the filing reports each concept, each with the value of the concept in
/// the period. A conflict has no value.
type ReportedPeriods<'p> = BTreeMap<&'p ConceptName, Vec<(&'p PeriodKey, Option<&'p BigDecimal>)>>;

/// Returns the periods in which the filing reports each concept, zero included.
fn reported_periods<'p>(
    periods: &'p BTreeMap<PeriodKey, BTreeMap<&ConceptName, Reported<'p>>>,
) -> ReportedPeriods<'p> {
    let mut reported: ReportedPeriods<'p> = BTreeMap::new();
    for (period, concepts) in periods {
        for (concept, fact) in concepts {
            reported
                .entry(*concept)
                .or_default()
                .push((period, fact.value()));
        }
    }
    reported
}

/// Returns `true` if a value is other than zero, or if it has a conflict.
fn is_present(value: Option<&BigDecimal>) -> bool {
    value.is_none_or(|value| !value.is_zero())
}

/// Returns `true` if the filing reports a purchase under an element of the filer. No plug-in owns such a
/// concept, its name starts with `Payment` or contains `Procurement`, and it contains one of `words`. Its
/// value is other than zero. It lies within `period`, or it has no dimensions, the unit of `period`, and a
/// length of 1 quarter or more. So a percentage does not count. A balance counts only at the end of a
/// `period` of 0 quarters.
fn own_payment(
    reported: &ReportedPeriods<'_>,
    words: &[&str],
    period: &PeriodKey,
    registry: &Registry<'_>,
) -> bool {
    !words.is_empty()
        && reported.iter().any(|(concept, periods)| {
            let name = concept.local_name();
            (name.starts_with("Payment") || name.contains("Procurement"))
                && words.iter().any(|word| name.contains(word))
                && registry.resolver(concept.family()).is_none()
                && periods.iter().any(|(other, value)| {
                    is_present(*value)
                        && (other.falls_within(period)
                            || (other.entity == period.entity
                                && other.unit == period.unit
                                && other.quarters > 0
                                && other.dimensions.is_empty()))
                })
        })
}

/// Returns `true` if the filing reports `concept` in a period that falls within `period`. If
/// `present_only` is `true`, a value of zero does not count.
fn reported_within(
    reported: &ReportedPeriods<'_>,
    concept: &ConceptName,
    period: &PeriodKey,
    present_only: bool,
) -> bool {
    reported.get(concept).is_some_and(|periods| {
        periods.iter().any(|(other, value)| {
            (is_present(*value) || !present_only) && other.falls_within(period)
        })
    })
}

/// Returns `true` if the filing reports `concept` with the span of `period`, in any dimension,
/// zero included.
fn reported_in_span(
    reported: &ReportedPeriods<'_>,
    concept: &ConceptName,
    period: &PeriodKey,
) -> bool {
    reported
        .get(concept)
        .is_some_and(|periods| periods.iter().any(|(other, _)| other.has_span_of(period)))
}

/// Returns `true` if `part` is above zero in `period` and the filing reports the same value for one
/// member of `axis` alone, with the span of `period`. A period with dimensions gives `false`.
fn proven_on_axis(
    reported: &ReportedPeriods<'_>,
    part: &ConceptName,
    axis: &str,
    period: &PeriodKey,
) -> bool {
    let Some(periods) = reported.get(part).filter(|_| period.dimensions.is_empty()) else {
        return false;
    };
    let is_on_axis = |other: &PeriodKey| {
        let mut names = other.dimensions.iter().map(|(name, _)| name);
        names.next() == Some(axis) && names.next().is_none()
    };
    let values = || {
        periods
            .iter()
            .filter(|(other, _)| other.has_span_of(period))
            .filter_map(|(other, value)| Some((*other, (*value)?)))
    };
    values()
        .find(|(other, _)| other.dimensions.is_empty())
        .filter(|(_, value)| **value > BigDecimal::zero())
        .is_some_and(|(_, value)| {
            values().any(|(other, on_member)| is_on_axis(other) && on_member == value)
        })
}

/// Returns `true` if the filing reports `other` in any period, zero included. A detail does not count. A
/// detail is a fact on one of `detail_axes`, with none of their `whole_members` on any axis. Its amount is
/// not above the value of `part` in `period`.
///
/// If `part` also has a fact on such an axis, there is no detail. The filer then splits the part along the
/// axis, and the value of the part without dimensions can leave out a member.
fn reported_beside(
    reported: &ReportedPeriods<'_>,
    part: &ConceptName,
    other: &ConceptName,
    detail_axes: &[DetailAxis],
    period: &PeriodKey,
) -> bool {
    let facts_of = |concept: &ConceptName| {
        reported
            .get(concept)
            .into_iter()
            .flatten()
            .filter(|(key, _)| key.entity == period.entity)
    };
    let is_on_axis = |key: &PeriodKey| {
        key.dimensions
            .iter()
            .any(|(axis, _)| detail_axes.iter().any(|detail| detail.axis == axis))
    };
    let is_on_whole = |key: &PeriodKey| {
        key.dimensions.iter().any(|(_, member)| {
            detail_axes
                .iter()
                .any(|detail| detail.whole_members.iter().any(|whole| whole == member))
        })
    };
    let splits_part = facts_of(part).any(|(key, _)| is_on_axis(key));
    let part_value = facts_of(part)
        .find(|(key, _)| *key == period)
        .and_then(|(_, value)| *value);
    let is_detail = |key: &PeriodKey, value: Option<&BigDecimal>| {
        !splits_part
            && is_on_axis(key)
            && !is_on_whole(key)
            && key.unit == period.unit
            && value
                .zip(part_value)
                .is_some_and(|(value, whole)| value.abs() <= whole.abs())
    };
    facts_of(other).any(|(key, value)| !is_detail(key, *value))
}

/// The other parts of a segment period that lie outside its dimensions.
struct OutsideParts<'a, 'p> {
    reported: &'a ReportedPeriods<'p>,
    /// The period of the segment value.
    period: &'a PeriodKey,
    /// The absolute value without dimensions of the standard concept in the span of `period`.
    consolidated: Option<&'a BigDecimal>,
}

impl OutsideParts<'_, '_> {
    /// Returns `true` if `concept` lies outside the dimensions of a segment period with an absolute
    /// value of at least [`MATERIAL_SHARE_PERCENT`] percent of the consolidated value. A conflict
    /// counts. Without a consolidated value, each value other than zero counts. A period without
    /// dimensions has no other part outside it.
    fn material(&self, concept: &ConceptName) -> bool {
        if self.period.dimensions.is_empty() {
            return false;
        }
        self.reported.get(concept).is_some_and(|periods| {
            periods.iter().any(|(other, value)| {
                other.has_span_of(self.period)
                    && !other.falls_within(self.period)
                    && is_present(*value)
                    && match (value, self.consolidated) {
                        (None, _) | (Some(_), None) => true,
                        (Some(value), Some(consolidated)) => {
                            value.abs() * BigDecimal::from(100)
                                >= consolidated * BigDecimal::from(MATERIAL_SHARE_PERCENT)
                        }
                    }
            })
        })
    }

    /// Returns `true` if the filing shows that `part` is the whole of the standard concept: it
    /// reports `part` without dimensions in the span of the period, and the absolute value lies
    /// within [`WHOLE_PART_ALLOWANCE_BASIS_POINTS`] of the consolidated value. A period without
    /// dimensions needs no such proof.
    fn shows_whole(&self, part: &ConceptName) -> bool {
        if self.period.dimensions.is_empty() {
            return true;
        }
        let (Some(consolidated), Some(periods)) = (self.consolidated, self.reported.get(part))
        else {
            return false;
        };
        periods.iter().any(|(other, value)| {
            other.dimensions.is_empty()
                && other.has_span_of(self.period)
                && value.is_some_and(|value| {
                    !exceeds_basis_points(
                        &(value.abs() - consolidated),
                        consolidated,
                        WHOLE_PART_ALLOWANCE_BASIS_POINTS,
                    )
                })
        })
    }
}

/// The share of the consolidated value, in percent, from which an other part outside the
/// dimensions of a segment blocks the part of the segment.
const MATERIAL_SHARE_PERCENT: u32 = 1;

/// How far, in basis points of the consolidated value, the value without dimensions of a checked
/// part can lie from the consolidated value and still show that the part is the whole.
///
/// If the part is the whole, its two values in one filing differ only by rounding to other
/// `decimals`. A value rounded to millions lies at most 0.5 million from the exact value, which is
/// 0.5% of a revenue of 100 million.
const WHOLE_PART_ALLOWANCE_BASIS_POINTS: u32 = 50;

/// The checks of the part rule and the line total rule on the concepts of the periods that fall within
/// one period. [`PartBlockers::reported_beside`] and [`PartBlockers::reported_for_company`] look at every
/// period.
struct PartBlockers<'a> {
    /// Accepts a concept with a value other than zero, or with a conflict.
    present: &'a dyn Fn(&ConceptName) -> bool,
    /// Accepts a concept with any value, zero included, or with a conflict.
    reported: &'a dyn Fn(&ConceptName) -> bool,
    /// Accepts a part that the filing shows to be the whole of the standard concept.
    shows_whole: &'a dyn Fn(&ConceptName) -> bool,
    /// Accepts a part, the first argument, that the filing proves on an axis, the second one.
    proven_on: &'a dyn Fn(&ConceptName, &str) -> bool,
    /// Accepts a part, the first argument, and a concept that the filing reports beside it in any period.
    /// See [`reported_beside`] for the axes.
    reported_beside: &'a dyn Fn(&ConceptName, &ConceptName, &[DetailAxis]) -> bool,
    /// Accepts a concept that the filing reports without dimensions in any period, with any value.
    reported_for_company: &'a dyn Fn(&ConceptName) -> bool,
    /// Returns `true` if the filing reports a purchase under an element of the filer that has one of the
    /// words in its name.
    own_payment: &'a dyn Fn(&[&'static str]) -> bool,
    /// Accepts a concept that has a value on a member within the period above the given sum.
    exceeds_on_member: &'a dyn Fn(&ConceptName, &BigDecimal) -> bool,
}

impl PartBlockers<'_> {
    /// Returns `true` if an other part or a total of other parts stops `part`. A part of
    /// [`PartAliases::parts_checked_for_segments`] also stops if the filing does not show that it
    /// is the whole. A part of [`PartAliases::parts_proven_on_axis`] also stops without its proof,
    /// and a part of [`PartAliases::parts_only_without`] stops if the filing reports one of the named
    /// concepts in any period, as [`PartAliases::detail_axes`] limits it.
    fn block(&self, part: &ConceptName, parts: &PartAliases) -> bool {
        let others = || parts.other_parts_of(part);
        let blocked_by_total = || {
            !others().any(|other| (self.reported)(other))
                && parts
                    .other_part_totals
                    .iter()
                    .filter(|total| *total != part)
                    .any(|total| (self.present)(total))
        };
        let unproven_on_axis = || {
            parts
                .parts_proven_on_axis
                .iter()
                .any(|(owner, axis)| owner == part && !(self.proven_on)(part, axis))
        };
        others().any(|other| (self.present)(other))
            || blocked_by_total()
            || self.is_unproven_segment(part, parts)
            || unproven_on_axis()
            || parts.parts_only_without.iter().any(|(owner, others)| {
                owner == part
                    && others
                        .iter()
                        .any(|other| (self.reported_beside)(part, other, &parts.detail_axes))
            })
    }

    /// Returns `true` if `concept` is in [`PartAliases::parts_checked_for_segments`], and the filing does
    /// not show that it is the whole. A period without dimensions needs no proof.
    fn is_unproven_segment(&self, concept: &ConceptName, parts: &PartAliases) -> bool {
        parts.parts_checked_for_segments.contains(concept) && !(self.shows_whole)(concept)
    }
}

/// Picks the candidate of one alias list in one period, from the list, the parts, the line total, or
/// the parts total.
/// `resolves` accepts a concept that routes to `plugin` and whose plug-in names each axis of the
/// period.
fn pick(
    plugin: &dyn Taxonomy,
    aliases: &ConceptAliases,
    concepts: &BTreeMap<&ConceptName, Reported<'_>>,
    resolves: &dyn Fn(&ConceptName) -> bool,
    blockers: &PartBlockers<'_>,
) -> Option<Candidate> {
    let total_at = |order: LineTotalOrder| {
        let total = aliases.line_total.as_ref()?;
        (total.order == order)
            .then(|| add_lines(plugin, aliases, total, concepts, resolves, blockers))
            .flatten()
    };
    total_at(LineTotalOrder::BeforeAliases)
        .or_else(|| pick_filed(plugin, aliases, concepts, resolves, blockers))
        .or_else(|| total_at(LineTotalOrder::AfterParts))
        .or_else(|| {
            let total = aliases.parts_total.as_ref()?;
            add_lines(plugin, aliases, total, concepts, resolves, blockers)
        })
}

/// Picks the candidate of one alias list in one period from the list, then from the parts. With
/// [`ConceptAliases::is_zero_replaced`], a zero without dimensions gives way to a value above zero.
fn pick_filed(
    plugin: &dyn Taxonomy,
    aliases: &ConceptAliases,
    concepts: &BTreeMap<&ConceptName, Reported<'_>>,
    resolves: &dyn Fn(&ConceptName) -> bool,
    blockers: &PartBlockers<'_>,
) -> Option<Candidate> {
    let resolves_as_whole = |concept: &ConceptName| {
        let is_unproven = aliases
            .parts
            .as_ref()
            .is_some_and(|parts| blockers.is_unproven_segment(concept, parts));
        resolves(concept) && !is_unproven
    };
    let first_that = |counts: &dyn Fn(Reported<'_>) -> bool| {
        let from_list = aliases
            .concepts
            .iter()
            .enumerate()
            .filter(|(_, concept)| resolves_as_whole(concept))
            .filter_map(|(position, concept)| Some((position, *concepts.get(concept)?)))
            .find(|(_, reported)| counts(*reported))
            .map(|(position, reported)| {
                let confidence = if position == 0 {
                    Confidence::Exact
                } else {
                    Confidence::Synonym
                };
                (confidence, reported, aliases.rule.clone())
            });
        from_list.or_else(|| {
            let parts = aliases.parts.as_ref()?;
            parts
                .parts
                .iter()
                .filter(|part| resolves(part))
                .filter_map(|part| Some((part, *concepts.get(part)?)))
                .find(|(part, reported)| counts(*reported) && !blockers.block(part, parts))
                .map(|(part, reported)| (Confidence::Synonym, reported, parts.rule_of(part)))
        })
    };
    let first = first_that(&|_| true)?;
    let gives_way = aliases.is_zero_replaced
        && first.1.first().context.dimensions.is_empty()
        && !is_present(first.1.value());
    let (confidence, reported, rule) = gives_way
        .then(|| first_that(&|reported| reported.value().is_some_and(Signed::is_positive)))
        .flatten()
        .unwrap_or(first);
    let fact = reported.first();
    let (value, inputs) = match reported {
        Reported::Single(fact) => {
            let FactValue::Numeric(value) = &fact.value else {
                return None;
            };
            let value = CandidateValue::Reported {
                value: value.clone(),
                decimals: fact.decimals,
                confidence,
            };
            (value, vec![fact.key()])
        }
        Reported::Conflict(ranks) => (CandidateValue::Blocked, keys_of(ranks)),
    };
    let scope = aliases.scope_of(&fact.concept);
    candidate(plugin, aliases, fact, value, &rule, inputs, scope)
}

/// Adds and subtracts the lines of `total` in one period and set of dimensions. Gives no candidate if
/// a needed line has no value there, if two lines cover different periods, if a blocking line
/// blocks the sum, or if the filing reports a concept of [`LineTotal::only_without`]
/// or an own element that [`LineTotal::own_payment_words`] describes.
///
/// The value is the sum, with confidence [`Confidence::Computed`] and the least precise
/// `decimals` of the lines. A conflict on a line blocks the candidate, and `inputs` then names each
/// rank of each line with a conflict.
fn add_lines(
    plugin: &dyn Taxonomy,
    aliases: &ConceptAliases,
    total: &LineTotal,
    concepts: &BTreeMap<&ConceptName, Reported<'_>>,
    resolves: &dyn Fn(&ConceptName) -> bool,
    blockers: &PartBlockers<'_>,
) -> Option<Candidate> {
    if total
        .blocking_lines
        .iter()
        .any(|line| (blockers.present)(line))
        || total
            .only_without
            .iter()
            .any(|concept| (blockers.reported_for_company)(concept))
    {
        return None;
    }
    let filed = |line: &ConceptName| concepts.get(line).copied().filter(|_| resolves(line));
    let replaced: BTreeSet<&ConceptName> = total
        .replaced_parts
        .iter()
        .filter(|(upper, _)| filed(upper).is_some_and(|line| is_present(line.value())))
        .flat_map(|(_, parts)| parts)
        .collect();
    let filed_of = |lines: &[ConceptName]| -> Option<Vec<Reported<'_>>> {
        let values = lines
            .iter()
            .filter(|line| !replaced.contains(line))
            .map(filed);
        match total.needed_lines {
            NeededLines::Each => values.collect(),
            NeededLines::AtLeastOne | NeededLines::First | NeededLines::OneOfTheFirst(_) => {
                Some(values.flatten().collect())
            }
        }
    };
    let needed_first = match total.needed_lines {
        NeededLines::Each | NeededLines::AtLeastOne => total.lines.len(),
        NeededLines::First => 1,
        NeededLines::OneOfTheFirst(count) => count,
    };
    if !total
        .lines
        .iter()
        .take(needed_first)
        .any(|line| filed(line).is_some())
    {
        return None;
    }
    // This check reads every concept of the filing, so it runs only if the sum has a line.
    if (blockers.own_payment)(&total.own_payment_words) {
        return None;
    }
    let added = filed_of(&total.lines)?;
    let subtracted = filed_of(&total.subtracted_lines)?;
    let first = added.first()?.first();
    let lines: Vec<Reported<'_>> = added.iter().chain(&subtracted).copied().collect();
    if lines
        .iter()
        .any(|line| line.first().context.period != first.context.period)
    {
        return None;
    }
    let conflicts: Vec<FactKey> = lines
        .iter()
        .filter_map(|line| match line {
            Reported::Single(_) => None,
            Reported::Conflict(ranks) => Some(keys_of(ranks)),
        })
        .flatten()
        .collect();
    let (value, inputs) = if conflicts.is_empty() {
        let value = computed_sum(
            added.iter().map(|line| line.first()),
            subtracted.iter().map(|line| line.first()),
        )?;
        if let CandidateValue::Reported { value, .. } = &value {
            let exceeds = |concept| (blockers.exceeds_on_member)(concept, value);
            if total.only_without.iter().any(exceeds) {
                return None;
            }
        }
        (value, lines.iter().map(|line| line.first().key()).collect())
    } else {
        (CandidateValue::Blocked, conflicts)
    };
    candidate(plugin, aliases, first, value, &total.rule, inputs, None)
}

/// Returns the sum of the values of `added` less the values of `subtracted`, with confidence
/// [`Confidence::Computed`] and the least precise `decimals` of the facts. Returns `None` if `added`
/// is empty or a fact is not numeric.
///
/// A fact without `decimals` gives the sum no `decimals`.
fn computed_sum<'a>(
    added: impl IntoIterator<Item = &'a AsIsFact>,
    subtracted: impl IntoIterator<Item = &'a AsIsFact>,
) -> Option<CandidateValue> {
    let mut added = added.into_iter();
    let first = added.next()?;
    let FactValue::Numeric(first_value) = &first.value else {
        return None;
    };
    let mut sum = first_value.clone();
    let mut decimals = first.decimals;
    let signed = added
        .map(|fact| (fact, false))
        .chain(subtracted.into_iter().map(|fact| (fact, true)));
    for (fact, is_subtracted) in signed {
        let FactValue::Numeric(value) = &fact.value else {
            return None;
        };
        if is_subtracted {
            sum -= value;
        } else {
            sum += value;
        }
        decimals = decimals
            .zip(fact.decimals)
            .map(|(left, right)| left.min(right));
    }
    Some(CandidateValue::Reported {
        value: sum,
        decimals,
        confidence: Confidence::Computed,
    })
}

/// Returns the value key of each rank of a conflict.
fn keys_of(ranks: &[&AsIsFact]) -> Vec<FactKey> {
    ranks.iter().map(|rank| rank.key()).collect()
}

/// Returns the candidate of `aliases` with the filing, period, unit, and dimensions of `fact`.
fn candidate(
    plugin: &dyn Taxonomy,
    aliases: &ConceptAliases,
    fact: &AsIsFact,
    value: CandidateValue,
    rule: &RuleId,
    inputs: Vec<FactKey>,
    scope: Option<Scope>,
) -> Option<Candidate> {
    Some(Candidate {
        source: fact.source.clone(),
        entity: fact.context.entity.clone(),
        concept: aliases.element,
        period: fact.context.period,
        unit: fact.unit.clone()?,
        dimensions: fact.context.dimensions.clone(),
        value,
        rule: rule.clone(),
        release: plugin.release().clone(),
        inputs,
        scope,
    })
}

fn routes_to(concept: &ConceptName, plugin: &dyn Taxonomy, registry: &Registry<'_>) -> bool {
    registry
        .resolver(concept.family())
        .is_some_and(|resolver| std::ptr::addr_eq(resolver, plugin))
}

/// Returns `true` if `dimensions` is empty, or if the plug-in that resolves `concept` names each
/// axis of `dimensions` as a segment axis.
fn names_each_axis(
    concept: &ConceptName,
    dimensions: &Dimensions,
    registry: &Registry<'_>,
) -> bool {
    if dimensions.is_empty() {
        return true;
    }
    registry
        .segment_axes(concept.family())
        .is_some_and(|plugin| {
            dimensions.iter().all(|(axis, _)| {
                plugin
                    .segment_axes()
                    .iter()
                    .any(|segment_axis| segment_axis.name() == axis)
            })
        })
}

fn conflict(ranks: &[&AsIsFact], registry: &Registry<'_>) -> Finding {
    let first = ranks[0];
    let disagreeing = ranks[1..]
        .iter()
        .filter(|rank| conflicts_with(first, rank))
        .map(|rank| rank.copy_rank)
        .collect();
    let standard_concept = registry
        .resolver(first.concept.family())
        .and_then(|plugin| {
            plugin
                .aliases()
                .iter()
                .find(|aliases| {
                    aliases.concepts.contains(&first.concept)
                        || aliases.parts.as_ref().is_some_and(|parts| {
                            parts.parts.contains(&first.concept)
                                || parts.parts_only_proven.contains(&first.concept)
                        })
                        || aliases.totals().any(|total| {
                            total
                                .added_and_subtracted_lines()
                                .any(|line| line == &first.concept)
                        })
                })
                .map(|aliases| aliases.element)
        });
    Finding::Conflict {
        entity: first.context.entity.clone(),
        key: first.key(),
        ranks: disagreeing,
        standard_concept,
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use bigdecimal::BigDecimal;
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::concept::NamespaceFamily;
    use crate::core::dedup::{more_precise, newest_filing};
    use crate::core::elements::{
        BalanceSheetConcept, CashFlowConcept, IncomeStatementConcept, ShareCountConcept,
    };
    use crate::core::fact::{Decimals, FilingSource};
    use crate::core::period::{Duration, Period};
    use crate::core::release::TaxonomyReleaseId;
    use crate::core::rule::RuleId;
    use crate::core::scope::Scope;
    use crate::core::taxonomy::registry::Plugin;
    use crate::tests::fixtures::sample_fact::{apple, date, fact, source, us_gaap_plugin};
    use crate::tests::fixtures::sample_taxonomy::{FakeTaxonomy, declaration, plugin_with_aliases};

    fn concept_of(family: &str, local_name: &str) -> ConceptName {
        let family = NamespaceFamily::new(family).expect(
            "Given a hardcoded family without whitespace, the creation should always succeed",
        );
        ConceptName::new(family, local_name).expect(
            "Given a hardcoded local name without a colon, the creation should always succeed",
        )
    }

    fn revenue_list(concepts: Vec<ConceptName>) -> ConceptAliases {
        ConceptAliases {
            element: IncomeStatementConcept::Revenue.element(),
            rule: RuleId::from_str("aaa/alias/revenue@1").expect(
                "Given a hardcoded rule ID in the documented form, the parse should always succeed",
            ),
            concepts,
            is_zero_replaced: false,
            parts: None,
            line_total: None,
            parts_total: None,
            scopes: Vec::new(),
            extensions: Vec::new(),
        }
    }

    fn rule_of(text: &str) -> RuleId {
        RuleId::from_str(text).expect(
            "Given a hardcoded rule ID in the documented form, the parse should always succeed",
        )
    }

    /// Returns a plug-in whose equity list holds the total, with `StockholdersEquity` and then
    /// `ParentEquity` as parts next to `MinorityInterest`.
    fn equity_plugin() -> FakeTaxonomy {
        let equity = ConceptAliases {
            element: BalanceSheetConcept::Equity.element(),
            rule: rule_of("us-gaap/alias/equity@1"),
            concepts: vec![concept_of(
                "us-gaap",
                "StockholdersEquityIncludingPortionAttributableToNoncontrollingInterest",
            )],
            is_zero_replaced: false,
            parts: Some(PartAliases {
                rule: rule_of("us-gaap/part/equity@1"),
                parts: vec![
                    concept_of("us-gaap", "StockholdersEquity"),
                    concept_of("us-gaap", "ParentEquity"),
                ],
                own_other_parts: vec![],
                other_part_totals: vec![],
                parts_checked_for_segments: vec![],
                parts_only_proven: vec![],
                narrow_parts: vec![],
                parts_proven_on_axis: vec![],
                parts_only_without: vec![],
                detail_axes: vec![],
                other_parts: vec![concept_of("us-gaap", "MinorityInterest")],
            }),
            line_total: None,
            parts_total: None,
            scopes: Vec::new(),
            extensions: Vec::new(),
        };
        plugin_with_aliases(
            "us-gaap/2026",
            vec![declaration(
                "us-gaap",
                "http://fasb.org/us-gaap/{release}",
                true,
            )],
            vec![equity],
        )
    }

    /// Returns a plug-in whose operating cash flow list holds the total, with the total of
    /// continuing operations as the part, the flow of discontinued operations as the other part,
    /// and the discontinued operations of all activities as the total of other parts.
    fn operating_cash_flow_plugin() -> FakeTaxonomy {
        let operating_cash_flow = ConceptAliases {
            element: CashFlowConcept::OperatingCashFlow.element(),
            rule: rule_of("us-gaap/alias/operating-cash-flow@1"),
            concepts: vec![concept_of(
                "us-gaap",
                "NetCashProvidedByUsedInOperatingActivities",
            )],
            is_zero_replaced: false,
            parts: Some(PartAliases {
                rule: rule_of("us-gaap/part/operating-cash-flow@1"),
                parts: vec![concept_of(
                    "us-gaap",
                    "NetCashProvidedByUsedInOperatingActivitiesContinuingOperations",
                )],
                other_parts: vec![concept_of(
                    "us-gaap",
                    "CashProvidedByUsedInOperatingActivitiesDiscontinuedOperations",
                )],
                own_other_parts: vec![],
                other_part_totals: vec![concept_of(
                    "us-gaap",
                    "NetCashProvidedByUsedInDiscontinuedOperations",
                )],
                parts_checked_for_segments: vec![],
                parts_only_proven: vec![],
                narrow_parts: vec![],
                parts_proven_on_axis: vec![],
                parts_only_without: vec![],
                detail_axes: vec![],
            }),
            line_total: None,
            parts_total: None,
            scopes: Vec::new(),
            extensions: Vec::new(),
        };
        plugin_with_aliases(
            "us-gaap/2026",
            vec![declaration(
                "us-gaap",
                "http://fasb.org/us-gaap/{release}",
                true,
            )],
            vec![operating_cash_flow],
        )
    }

    /// Returns a plug-in whose revenue list holds the total, with the contract revenue part and the
    /// goods part. The services line is an own other part of the goods part only.
    /// `OtherSalesRevenueNet` is a total of other parts.
    fn revenue_plugin() -> FakeTaxonomy {
        let revenue = ConceptAliases {
            element: IncomeStatementConcept::Revenue.element(),
            rule: rule_of("us-gaap/alias/revenue@1"),
            concepts: vec![concept_of("us-gaap", "Revenues")],
            is_zero_replaced: false,
            parts: Some(PartAliases {
                rule: rule_of("us-gaap/part/revenue@1"),
                parts: vec![
                    concept_of(
                        "us-gaap",
                        "RevenueFromContractWithCustomerExcludingAssessedTax",
                    ),
                    concept_of("us-gaap", "SalesRevenueGoodsNet"),
                ],
                own_other_parts: vec![(
                    concept_of("us-gaap", "SalesRevenueGoodsNet"),
                    vec![concept_of("us-gaap", "SalesRevenueServicesNet")],
                )],
                other_part_totals: vec![concept_of("us-gaap", "OtherSalesRevenueNet")],
                parts_checked_for_segments: vec![],
                parts_only_proven: vec![],
                narrow_parts: vec![],
                parts_proven_on_axis: vec![],
                parts_only_without: vec![],
                detail_axes: vec![],
                other_parts: vec![],
            }),
            line_total: None,
            parts_total: None,
            scopes: Vec::new(),
            extensions: Vec::new(),
        };
        plugin_with_aliases(
            "us-gaap/2026",
            vec![declaration(
                "us-gaap",
                "http://fasb.org/us-gaap/{release}",
                true,
            )],
            vec![revenue],
        )
    }

    /// Returns a plug-in whose short-term debt list holds the total, with two parts that are each
    /// an other part of the other.
    fn short_term_debt_plugin() -> FakeTaxonomy {
        let parts = vec![
            concept_of("us-gaap", "LongTermDebtAndCapitalLeaseObligationsCurrent"),
            concept_of("us-gaap", "ShortTermBorrowings"),
        ];
        let short_term_debt = ConceptAliases {
            element: BalanceSheetConcept::ShortTermDebt.element(),
            rule: rule_of("us-gaap/alias/short-term-debt@1"),
            concepts: vec![concept_of("us-gaap", "DebtCurrent")],
            is_zero_replaced: false,
            parts: Some(PartAliases {
                rule: rule_of("us-gaap/part/short-term-debt@1"),
                parts: parts.clone(),
                own_other_parts: vec![],
                other_part_totals: vec![],
                parts_checked_for_segments: vec![],
                parts_only_proven: vec![],
                narrow_parts: vec![],
                parts_proven_on_axis: vec![],
                parts_only_without: vec![],
                detail_axes: vec![],
                other_parts: parts,
            }),
            line_total: None,
            parts_total: None,
            scopes: Vec::new(),
            extensions: Vec::new(),
        };
        plugin_with_aliases(
            "us-gaap/2026",
            vec![declaration(
                "us-gaap",
                "http://fasb.org/us-gaap/{release}",
                true,
            )],
            vec![short_term_debt],
        )
    }

    /// Returns a plug-in whose exchange rate effect list holds the effect on cash with restricted
    /// cash, then the effect on cash without it, with the effect of continuing operations as a part.
    /// The concepts without restricted cash carry the scope `ExcludesRestrictedCash`.
    fn exchange_rate_effect_plugin() -> FakeTaxonomy {
        let narrow = concept_of("us-gaap", "EffectOfExchangeRateOnCashAndCashEquivalents");
        let continuing = concept_of(
            "us-gaap",
            "EffectOfExchangeRateOnCashAndCashEquivalentsContinuingOperations",
        );
        let exchange_rate_effect = ConceptAliases {
            element: CashFlowConcept::ExchangeRateEffect.element(),
            rule: rule_of("us-gaap/alias/exchange-rate-effect@1"),
            concepts: vec![
                concept_of(
                    "us-gaap",
                    "EffectOfExchangeRateOnCashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents",
                ),
                narrow.clone(),
            ],
            is_zero_replaced: false,
            parts: Some(PartAliases {
                rule: rule_of("us-gaap/part/exchange-rate-effect@1"),
                parts: vec![continuing.clone()],
                other_parts: vec![concept_of(
                    "us-gaap",
                    "EffectOfExchangeRateOnCashAndCashEquivalentsDiscontinuedOperations",
                )],
                own_other_parts: vec![],
                other_part_totals: Vec::new(),
                parts_checked_for_segments: vec![],
                parts_only_proven: vec![],
                narrow_parts: vec![],
                parts_proven_on_axis: vec![],
                parts_only_without: vec![],
                detail_axes: vec![],
            }),
            line_total: None,
            parts_total: None,
            scopes: vec![
                (narrow, Scope::ExcludesRestrictedCash),
                (continuing, Scope::ExcludesRestrictedCash),
            ],
            extensions: Vec::new(),
        };
        plugin_with_aliases(
            "us-gaap/2026",
            vec![declaration(
                "us-gaap",
                "http://fasb.org/us-gaap/{release}",
                true,
            )],
            vec![exchange_rate_effect],
        )
    }

    /// Returns a plug-in whose revenue list holds `Revenues`, with the contract revenue part and the
    /// line total of `InterestIncomeExpenseNet` and `NoninterestIncome`. The part has no other part.
    fn bank_revenue_plugin() -> FakeTaxonomy {
        bank_revenue_plugin_with_other_parts(vec![])
    }

    /// Returns [`bank_revenue_plugin`] with `other_parts` as the other parts of the contract revenue
    /// part.
    fn bank_revenue_plugin_with_other_parts(other_parts: Vec<ConceptName>) -> FakeTaxonomy {
        bank_revenue_plugin_with_others(other_parts, vec![])
    }

    /// Returns [`bank_revenue_plugin`] with `blocking_lines` as the blocking lines of the line total.
    fn bank_revenue_plugin_with_blocking_lines(blocking_lines: Vec<ConceptName>) -> FakeTaxonomy {
        bank_revenue_plugin_with_others(vec![], blocking_lines)
    }

    /// Returns [`bank_revenue_plugin`] with `other_parts` as the other parts of the contract revenue
    /// part, and `blocking_lines` as the blocking lines of the line total.
    fn bank_revenue_plugin_with_others(
        other_parts: Vec<ConceptName>,
        blocking_lines: Vec<ConceptName>,
    ) -> FakeTaxonomy {
        let revenue = ConceptAliases {
            element: IncomeStatementConcept::Revenue.element(),
            rule: rule_of("us-gaap/alias/revenue@1"),
            concepts: vec![concept_of("us-gaap", "Revenues")],
            is_zero_replaced: false,
            parts: Some(PartAliases {
                rule: rule_of("us-gaap/part/revenue@1"),
                parts: vec![concept_of(
                    "us-gaap",
                    "RevenueFromContractWithCustomerExcludingAssessedTax",
                )],
                other_parts,
                own_other_parts: vec![],
                other_part_totals: vec![],
                parts_checked_for_segments: vec![],
                parts_only_proven: vec![],
                narrow_parts: vec![],
                parts_proven_on_axis: vec![],
                parts_only_without: vec![],
                detail_axes: vec![],
            }),
            line_total: Some(LineTotal {
                rule: rule_of("us-gaap/total/revenue@1"),
                lines: vec![
                    concept_of("us-gaap", "InterestIncomeExpenseNet"),
                    concept_of("us-gaap", "NoninterestIncome"),
                ],
                subtracted_lines: vec![],
                needed_lines: NeededLines::Each,
                replaced_parts: vec![],
                blocking_lines,
                only_without: vec![],
                own_payment_words: vec![],
                order: LineTotalOrder::AfterParts,
            }),
            parts_total: None,
            scopes: Vec::new(),
            extensions: Vec::new(),
        };
        plugin_with_aliases(
            "us-gaap/2026",
            vec![declaration(
                "us-gaap",
                "http://fasb.org/us-gaap/{release}",
                true,
            )],
            vec![revenue],
        )
    }

    /// Returns the net interest income and the noninterest income of one bank filing.
    fn bank_lines(filing: &FilingSource) -> Vec<AsIsFact> {
        vec![
            fact(filing, "InterestIncomeExpenseNet", "3262000000"),
            fact(filing, "NoninterestIncome", "2019000000"),
        ]
    }

    /// Returns the rule and the value of each candidate.
    fn rules_and_values(candidates: &FilingCandidates) -> Vec<(RuleId, CandidateValue)> {
        candidates
            .candidates
            .iter()
            .map(|candidate| (candidate.rule.clone(), candidate.value.clone()))
            .collect()
    }

    fn values(candidates: &FilingCandidates) -> Vec<CandidateValue> {
        candidates
            .candidates
            .iter()
            .map(|candidate| candidate.value.clone())
            .collect()
    }

    /// Returns a plug-in whose list of the shares outstanding holds `CommonStockSharesOutstanding`.
    fn shares_outstanding_plugin() -> FakeTaxonomy {
        let shares_outstanding = ConceptAliases {
            element: ShareCountConcept::SharesOutstanding.element(),
            rule: rule_of("us-gaap/alias/shares-outstanding@1"),
            concepts: vec![concept_of("us-gaap", "CommonStockSharesOutstanding")],
            is_zero_replaced: false,
            parts: None,
            line_total: None,
            parts_total: None,
            scopes: Vec::new(),
            extensions: Vec::new(),
        };
        plugin_with_aliases(
            "us-gaap/2026",
            vec![declaration(
                "us-gaap",
                "http://fasb.org/us-gaap/{release}",
                true,
            )],
            vec![shares_outstanding],
        )
    }

    /// Returns the fact `CommonStockSharesOutstanding` = 14,840,390,000 of `filing` in `unit`.
    fn shares_outstanding_fact(filing: &FilingSource, unit: &str) -> AsIsFact {
        let mut shares = fact(filing, "CommonStockSharesOutstanding", "14840390000");
        shares.unit = Some(
            Unit::from_str(unit)
                .expect("Given a hardcoded unit with one measure, the parse should always succeed"),
        );
        shares
    }

    /// Returns the dimensions of the segment member `member` on the business segments axis.
    fn segment(member: &str) -> Dimensions {
        Dimensions::new([("BusinessSegments", member)])
            .expect("Given one hardcoded pair, the creation should always succeed")
    }

    /// Returns two ranks of revenue on the services segment that disagree.
    fn segment_conflict(filing: &FilingSource) -> Vec<AsIsFact> {
        let mut quarter = fact(filing, "Revenues", "24000000000");
        quarter.context.dimensions = segment("ServicesMember");
        let mut stub = quarter.clone();
        stub.value = FactValue::Numeric(BigDecimal::from(16_000_000_000_i64));
        stub.copy_rank = 1;
        vec![quarter, stub]
    }

    /// Returns the facts of Alphabet for 2025: the revenue total, the hedging gains of
    /// `other_part_value` without dimensions, and the contract revenue of Google Cloud.
    fn alphabet_facts(filing: &FilingSource, other_part_value: &str) -> Vec<AsIsFact> {
        let mut cloud_revenue = fact(
            filing,
            "RevenueFromContractWithCustomerExcludingAssessedTax",
            "58705000000",
        );
        cloud_revenue.context.dimensions = segment("GoogleCloud");
        vec![
            fact(filing, "Revenues", "402836000000"),
            fact(
                filing,
                "RevenueNotFromContractWithCustomer",
                other_part_value,
            ),
            cloud_revenue,
        ]
    }

    /// Returns a plug-in whose revenue list holds `Revenues`, with the goods part. The goods part
    /// gives a segment value only if the filing shows that it is the whole.
    fn checked_goods_plugin() -> FakeTaxonomy {
        let goods = concept_of("us-gaap", "SalesRevenueGoodsNet");
        let revenue = ConceptAliases {
            element: IncomeStatementConcept::Revenue.element(),
            rule: rule_of("us-gaap/alias/revenue@1"),
            concepts: vec![concept_of("us-gaap", "Revenues")],
            is_zero_replaced: false,
            parts: Some(PartAliases {
                rule: rule_of("us-gaap/part/revenue@2"),
                parts: vec![goods.clone()],
                other_parts: vec![],
                own_other_parts: vec![],
                other_part_totals: vec![],
                parts_checked_for_segments: vec![goods],
                parts_only_proven: vec![],
                narrow_parts: vec![],
                parts_proven_on_axis: vec![],
                parts_only_without: vec![],
                detail_axes: vec![],
            }),
            line_total: None,
            parts_total: None,
            scopes: Vec::new(),
            extensions: Vec::new(),
        };
        plugin_with_aliases(
            "us-gaap/2026",
            vec![declaration(
                "us-gaap",
                "http://fasb.org/us-gaap/{release}",
                true,
            )],
            vec![revenue],
        )
    }

    /// Returns the facts of a filing with the `Revenues` of Lincoln Electric for 2015,
    /// 2,535,791,000, the goods revenue without dimensions of `goods_value`, and a goods revenue of
    /// the segment `US`.
    fn lincoln_electric_facts(filing: &FilingSource, goods_value: &str) -> Vec<AsIsFact> {
        let mut us_goods = fact(filing, "SalesRevenueGoodsNet", "1712000000");
        us_goods.context.dimensions = segment("US");
        vec![
            fact(filing, "Revenues", "2535791000"),
            fact(filing, "SalesRevenueGoodsNet", goods_value),
            us_goods,
        ]
    }

    /// Returns the dimensions and the rule of each candidate.
    fn dimensions_and_rules(candidates: FilingCandidates) -> Vec<(Dimensions, RuleId)> {
        candidates
            .candidates
            .into_iter()
            .map(|candidate| (candidate.dimensions, candidate.rule))
            .collect()
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_filing_candidates() {
        implements_auto_traits::<FilingCandidates>();
    }

    #[test]
    fn should_give_an_exact_candidate_when_the_filing_reports_the_first_alias() {
        let plugin = us_gaap_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(&filing, "SalesRevenueNet", "390000000000"),
            fact(&filing, "Revenues", "391035000000"),
        ];
        let copies = more_precise(&facts);

        let expected_result = vec![CandidateValue::Reported {
            value: BigDecimal::from(391_035_000_000_i64),
            decimals: Some(Decimals::Finite(-6)),
            confidence: Confidence::Exact,
        }];

        let result = values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_a_synonym_candidate_when_the_filing_reports_a_later_alias_only() {
        let plugin = us_gaap_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(&filing, "SalesRevenueNet", "390000000000")];
        let copies = more_precise(&facts);

        let expected_result = vec![CandidateValue::Reported {
            value: BigDecimal::from(390_000_000_000_i64),
            decimals: Some(Decimals::Finite(-6)),
            confidence: Confidence::Synonym,
        }];

        let result = values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    /// Returns the revenue plug-in with [`ConceptAliases::is_zero_replaced`], and `SalesRevenueNet` as the
    /// second concept of the list.
    fn zero_replaced_plugin() -> FakeTaxonomy {
        let mut revenue = revenue_plugin().aliases()[0].clone();
        revenue.is_zero_replaced = true;
        revenue
            .concepts
            .push(concept_of("us-gaap", "SalesRevenueNet"));
        plugin_with_aliases(
            "us-gaap/2026",
            vec![declaration(
                "us-gaap",
                "http://fasb.org/us-gaap/{release}",
                true,
            )],
            vec![revenue],
        )
    }

    /// Returns the rule and the value of each candidate of `plugin` for one filing with `facts`.
    fn picked(plugin: &FakeTaxonomy, facts: &[(&str, &str)]) -> Vec<(RuleId, CandidateValue)> {
        let registry = Registry::new(vec![plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0001551182-17-000014", date(2017, 2, 22));
        let facts: Vec<AsIsFact> = facts
            .iter()
            .map(|(concept, value)| fact(&filing, concept, value))
            .collect();
        rules_and_values(&resolve_aliases(&more_precise(&facts), &registry))
    }

    fn reported(rule: &str, value: i64, confidence: Confidence) -> Vec<(RuleId, CandidateValue)> {
        vec![(
            rule_of(rule),
            CandidateValue::Reported {
                value: BigDecimal::from(value),
                decimals: Some(Decimals::Finite(-6)),
                confidence,
            },
        )]
    }

    #[test]
    fn should_take_a_later_concept_when_the_first_concept_is_zero() {
        let plugin = zero_replaced_plugin();
        let facts = [("Revenues", "0"), ("SalesRevenueNet", "20855000000")];

        let expected_result = reported(
            "us-gaap/alias/revenue@1",
            20_855_000_000,
            Confidence::Synonym,
        );

        let result = picked(&plugin, &facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_a_part_when_the_only_filed_total_is_zero() {
        let plugin = zero_replaced_plugin();
        let facts = [
            ("Revenues", "0"),
            (
                "RevenueFromContractWithCustomerExcludingAssessedTax",
                "4729260000",
            ),
        ];

        let expected_result =
            reported("us-gaap/part/revenue@1", 4_729_260_000, Confidence::Synonym);

        let result = picked(&plugin, &facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_a_later_part_when_the_first_part_is_zero() {
        let plugin = zero_replaced_plugin();
        let facts = [
            ("RevenueFromContractWithCustomerExcludingAssessedTax", "0"),
            ("SalesRevenueGoodsNet", "5000000"),
        ];

        let expected_result = reported("us-gaap/part/revenue@1", 5_000_000, Confidence::Synonym);

        let result = picked(&plugin, &facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_zero_when_an_other_part_blocks_the_part() {
        let plugin = zero_replaced_plugin();
        let facts = [
            ("Revenues", "0"),
            ("SalesRevenueGoodsNet", "5000000"),
            ("SalesRevenueServicesNet", "2000000"),
        ];

        let expected_result = reported("us-gaap/alias/revenue@1", 0, Confidence::Exact);

        let result = picked(&plugin, &facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_zero_when_the_part_is_below_zero() {
        let plugin = zero_replaced_plugin();
        let facts = [("Revenues", "0"), ("SalesRevenueGoodsNet", "-5000000")];

        let expected_result = reported("us-gaap/alias/revenue@1", 0, Confidence::Exact);

        let result = picked(&plugin, &facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_zero_when_no_other_concept_has_a_value() {
        let plugin = zero_replaced_plugin();
        let facts = [("Revenues", "0")];

        let expected_result = reported("us-gaap/alias/revenue@1", 0, Confidence::Exact);

        let result = picked(&plugin, &facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_zero_when_the_concept_does_not_replace_zeros() {
        let plugin = revenue_plugin();
        let facts = [("Revenues", "0"), ("SalesRevenueGoodsNet", "5000000")];

        let expected_result = reported("us-gaap/alias/revenue@1", 0, Confidence::Exact);

        let result = picked(&plugin, &facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_first_concept_when_it_is_above_zero() {
        let plugin = zero_replaced_plugin();
        let facts = [("Revenues", "3000000"), ("SalesRevenueNet", "5000000")];

        let expected_result = reported("us-gaap/alias/revenue@1", 3_000_000, Confidence::Exact);

        let result = picked(&plugin, &facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_zero_when_it_is_the_value_of_a_segment() {
        let plugin = zero_replaced_plugin();
        let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&plugin)]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0001551182-17-000014", date(2017, 2, 22));
        let mut total = fact(&filing, "Revenues", "0");
        total.context.dimensions = segment("Vehicle");
        let mut sales = fact(&filing, "SalesRevenueNet", "5000000");
        sales.context.dimensions = segment("Vehicle");
        let facts = vec![total, sales];

        let expected_result = reported("us-gaap/alias/revenue@1", 0, Confidence::Exact);

        let result = rules_and_values(&resolve_aliases(&more_precise(&facts), &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_a_blocked_candidate_when_the_winning_alias_has_a_conflict() {
        let plugin = us_gaap_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let mut stub = fact(&filing, "Revenues", "61000000000");
        stub.copy_rank = 1;
        let facts = vec![
            fact(&filing, "Revenues", "94930000000"),
            stub,
            fact(&filing, "SalesRevenueNet", "94930000000"),
        ];
        let copies = more_precise(&facts);

        let expected_result = vec![CandidateValue::Blocked];

        let result = values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_block_nothing_when_the_conflict_is_on_a_lower_alias() {
        let plugin = us_gaap_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let mut stub = fact(&filing, "SalesRevenueNet", "61000000000");
        stub.copy_rank = 1;
        let facts = vec![
            fact(&filing, "Revenues", "94930000000"),
            fact(&filing, "SalesRevenueNet", "94930000000"),
            stub,
        ];
        let copies = more_precise(&facts);

        let expected_result = vec![CandidateValue::Reported {
            value: BigDecimal::from(94_930_000_000_i64),
            decimals: Some(Decimals::Finite(-6)),
            confidence: Confidence::Exact,
        }];

        let result = values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_standard_concept_in_the_conflict_when_a_plugin_maps_the_concept() {
        let plugin = us_gaap_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let quarter = fact(&filing, "SalesRevenueNet", "94930000000");
        let mut stub = fact(&filing, "SalesRevenueNet", "61000000000");
        stub.copy_rank = 1;
        let facts = vec![quarter.clone(), stub];
        let copies = more_precise(&facts);

        let expected_result = vec![Finding::Conflict {
            entity: apple(),
            key: quarter.key(),
            ranks: vec![1],
            standard_concept: Some(IncomeStatementConcept::Revenue.element()),
        }];

        let result = resolve_aliases(&copies, &registry).findings;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_no_standard_concept_in_the_conflict_when_no_plugin_maps_the_concept() {
        let plugin = us_gaap_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let first = fact(&filing, "OtherIncome", "5000000");
        let mut second = fact(&filing, "OtherIncome", "7000000");
        second.copy_rank = 1;
        let facts = vec![first.clone(), second];
        let copies = more_precise(&facts);

        let expected_result = vec![Finding::Conflict {
            entity: apple(),
            key: first.key(),
            ranks: vec![1],
            standard_concept: None,
        }];

        let result = resolve_aliases(&copies, &registry).findings;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_only_the_disagreeing_ranks_in_the_conflict_when_one_rank_agrees() {
        let plugin = us_gaap_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let quarter = fact(&filing, "Revenues", "94930000000");
        let mut copy = fact(&filing, "Revenues", "94930000000");
        copy.copy_rank = 1;
        let mut stub = fact(&filing, "Revenues", "61000000000");
        stub.copy_rank = 2;
        let facts = vec![quarter.clone(), copy, stub];
        let copies = more_precise(&facts);

        let expected_result = vec![Finding::Conflict {
            entity: apple(),
            key: quarter.key(),
            ranks: vec![2],
            standard_concept: Some(IncomeStatementConcept::Revenue.element()),
        }];

        let result = resolve_aliases(&copies, &registry).findings;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_restatement_when_a_newer_filing_restates_under_a_renamed_concept() {
        let plugin = us_gaap_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let older = source("0000320193-24-000123", date(2024, 11, 1));
        let newer = source("0000320193-25-000010", date(2025, 10, 31));
        let older_facts = vec![fact(&older, "Revenues", "391000000000")];
        let newer_facts = vec![fact(
            &newer,
            "RevenueFromContractWithCustomerExcludingAssessedTax",
            "395000000000",
        )];
        let mut candidates = resolve_aliases(&more_precise(&older_facts), &registry).candidates;
        candidates.extend(resolve_aliases(&more_precise(&newer_facts), &registry).candidates);

        let expected_result = vec![(
            BigDecimal::from(395_000_000_000_i64),
            Confidence::Synonym,
            true,
        )];

        let result: Vec<(BigDecimal, Confidence, bool)> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| (fact.value, fact.confidence, fact.restated))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_plugin_of_the_first_family_in_name_order_when_two_plugins_map_a_concept() {
        let aaa = plugin_with_aliases(
            "aaa/2026",
            vec![declaration("aaa", "http://aaa.example/{release}", true)],
            vec![revenue_list(vec![concept_of("aaa", "Revenues")])],
        );
        let us_gaap = us_gaap_plugin();
        let registry = Registry::new(vec![&us_gaap, &aaa])
            .expect("Given two plug-ins with distinct families, the registry creation should always succeed");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let mut aaa_fact = fact(&filing, "Revenues", "100000000");
        aaa_fact.concept = concept_of("aaa", "Revenues");
        let facts = vec![fact(&filing, "Revenues", "200000000"), aaa_fact];
        let copies = more_precise(&facts);

        let expected_result = vec![TaxonomyReleaseId::new("aaa/2026").expect(
            "Given a hardcoded release ID with a year, the creation should always succeed",
        )];

        let result: Vec<TaxonomyReleaseId> = resolve_aliases(&copies, &registry)
            .candidates
            .into_iter()
            .map(|candidate| candidate.release.id)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_a_candidate_when_a_concept_in_shares_has_a_fact_in_shares() {
        let plugin = shares_outstanding_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![shares_outstanding_fact(&filing, "shares")];
        let copies = more_precise(&facts);

        let expected_result = vec![CandidateValue::Reported {
            value: BigDecimal::from(14_840_390_000_i64),
            decimals: Some(Decimals::Finite(-6)),
            confidence: Confidence::Exact,
        }];

        let result = values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_candidate_when_a_concept_in_shares_has_a_fact_in_another_unit() {
        let plugin = shares_outstanding_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![shares_outstanding_fact(&filing, "USD")];
        let copies = more_precise(&facts);

        let expected_result: Vec<CandidateValue> = Vec::new();

        let result = values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_candidate_when_the_fact_has_no_unit() {
        let plugin = us_gaap_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let mut no_unit = fact(&filing, "Revenues", "391035000000");
        no_unit.unit = None;
        let facts = vec![no_unit];
        let copies = more_precise(&facts);

        let expected_result: Vec<CandidateValue> = Vec::new();

        let result = values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_next_alias_when_the_first_alias_is_nil() {
        let plugin = us_gaap_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let mut nil = fact(&filing, "Revenues", "0");
        nil.value = FactValue::Nil;
        let facts = vec![nil, fact(&filing, "SalesRevenueNet", "390000000000")];
        let copies = more_precise(&facts);

        let expected_result = vec![CandidateValue::Reported {
            value: BigDecimal::from(390_000_000_000_i64),
            decimals: Some(Decimals::Finite(-6)),
            confidence: Confidence::Synonym,
        }];

        let result = values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_candidate_when_the_alias_family_routes_to_another_plugin() {
        let srt = plugin_with_aliases(
            "srt/2026",
            vec![declaration("srt", "http://fasb.org/srt/{release}", true)],
            Vec::new(),
        );
        let us_gaap = plugin_with_aliases(
            "us-gaap/2026",
            vec![declaration(
                "us-gaap",
                "http://fasb.org/us-gaap/{release}",
                true,
            )],
            vec![revenue_list(vec![concept_of("srt", "Revenues")])],
        );
        let registry = Registry::new(vec![&us_gaap, &srt])
            .expect("Given two plug-ins with distinct families, the registry creation should always succeed");
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let mut srt_fact = fact(&filing, "Revenues", "391035000000");
        srt_fact.concept = concept_of("srt", "Revenues");
        let facts = vec![srt_fact];
        let copies = more_precise(&facts);

        let expected_result: Vec<CandidateValue> = Vec::new();

        let result = values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_a_synonym_candidate_with_the_part_rule_when_the_filing_reports_a_part_alone() {
        let plugin = equity_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(&filing, "StockholdersEquity", "56950000000")];
        let copies = more_precise(&facts);

        let expected_result = vec![(
            rule_of("us-gaap/part/equity@1"),
            CandidateValue::Reported {
                value: BigDecimal::from(56_950_000_000_i64),
                decimals: Some(Decimals::Finite(-6)),
                confidence: Confidence::Synonym,
            },
        )];

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_scope_of_the_winning_concept_to_the_candidate_and_the_value_for_each_concept()
     {
        let plugin = exchange_rate_effect_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let reported = [
            "EffectOfExchangeRateOnCashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents",
            "EffectOfExchangeRateOnCashAndCashEquivalents",
            "EffectOfExchangeRateOnCashAndCashEquivalentsContinuingOperations",
        ];

        let expected_result = vec![
            (rule_of("us-gaap/alias/exchange-rate-effect@1"), None, None),
            (
                rule_of("us-gaap/alias/exchange-rate-effect@1"),
                Some(Scope::ExcludesRestrictedCash),
                Some(Scope::ExcludesRestrictedCash),
            ),
            (
                rule_of("us-gaap/part/exchange-rate-effect@1"),
                Some(Scope::ExcludesRestrictedCash),
                Some(Scope::ExcludesRestrictedCash),
            ),
        ];

        let result: Vec<(RuleId, Option<Scope>, Option<Scope>)> = reported
            .into_iter()
            .map(|local_name| {
                let facts = vec![fact(&filing, local_name, "-42000000")];
                let candidates = resolve_aliases(&more_precise(&facts), &registry).candidates;
                let value = newest_filing(&candidates).facts.remove(0);
                (candidates[0].rule.clone(), candidates[0].scope, value.scope)
            })
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_candidate_when_the_filing_reports_a_part_next_to_another_part() {
        let plugin = equity_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(&filing, "StockholdersEquity", "56950000000"),
            fact(&filing, "MinorityInterest", "1000000000"),
        ];
        let copies = more_precise(&facts);

        let expected_result: Vec<(RuleId, CandidateValue)> = Vec::new();

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_candidate_when_another_part_has_a_conflict() {
        let plugin = equity_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let minority = fact(&filing, "MinorityInterest", "1000000000");
        let mut other_minority = fact(&filing, "MinorityInterest", "2000000000");
        other_minority.copy_rank = 1;
        let facts = vec![
            fact(&filing, "StockholdersEquity", "56950000000"),
            minority,
            other_minority,
        ];
        let copies = more_precise(&facts);

        let expected_result: Vec<(RuleId, CandidateValue)> = Vec::new();

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_list_concept_over_the_part_when_the_filing_reports_both() {
        let plugin = equity_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(&filing, "StockholdersEquity", "56950000000"),
            fact(
                &filing,
                "StockholdersEquityIncludingPortionAttributableToNoncontrollingInterest",
                "57950000000",
            ),
        ];
        let copies = more_precise(&facts);

        let expected_result = vec![(
            rule_of("us-gaap/alias/equity@1"),
            CandidateValue::Reported {
                value: BigDecimal::from(57_950_000_000_i64),
                decimals: Some(Decimals::Finite(-6)),
                confidence: Confidence::Exact,
            },
        )];

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_a_blocked_candidate_with_the_part_rule_when_the_winning_part_has_a_conflict() {
        let plugin = equity_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let mut other_equity = fact(&filing, "StockholdersEquity", "50000000000");
        other_equity.copy_rank = 1;
        let facts = vec![
            fact(&filing, "StockholdersEquity", "56950000000"),
            other_equity,
        ];
        let copies = more_precise(&facts);

        let expected_result = vec![(rule_of("us-gaap/part/equity@1"), CandidateValue::Blocked)];

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_standard_concept_in_the_conflict_when_the_concept_is_a_part() {
        let plugin = equity_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let equity = fact(&filing, "StockholdersEquity", "56950000000");
        let mut other_equity = fact(&filing, "StockholdersEquity", "50000000000");
        other_equity.copy_rank = 1;
        let facts = vec![equity.clone(), other_equity];
        let copies = more_precise(&facts);

        let expected_result = vec![Finding::Conflict {
            entity: apple(),
            key: equity.key(),
            ranks: vec![1],
            standard_concept: Some(BalanceSheetConcept::Equity.element()),
        }];

        let result = resolve_aliases(&copies, &registry).findings;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_candidate_when_another_part_has_a_member_of_an_axis() {
        let plugin = equity_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let mut minority = fact(&filing, "MinorityInterest", "1000000000");
        minority.context.dimensions = Dimensions::new([(
            "StatementEquityComponentsAxis",
            "NoncontrollingInterestMember",
        )])
        .expect("Given one hardcoded pair, the creation should always succeed");
        let facts = vec![fact(&filing, "StockholdersEquity", "56950000000"), minority];
        let copies = more_precise(&facts);

        let expected_result: Vec<(RuleId, CandidateValue)> = Vec::new();

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_a_part_candidate_when_another_part_is_zero() {
        let plugin = equity_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(&filing, "StockholdersEquity", "56950000000"),
            fact(&filing, "MinorityInterest", "0"),
        ];
        let copies = more_precise(&facts);

        let expected_result = vec![(
            rule_of("us-gaap/part/equity@1"),
            CandidateValue::Reported {
                value: BigDecimal::from(56_950_000_000_i64),
                decimals: Some(Decimals::Finite(-6)),
                confidence: Confidence::Synonym,
            },
        )];

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_candidate_when_the_filing_reports_a_total_of_other_parts_and_none_of_the_other_parts()
     {
        let plugin = operating_cash_flow_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(
                &filing,
                "NetCashProvidedByUsedInOperatingActivitiesContinuingOperations",
                "500000000",
            ),
            fact(
                &filing,
                "NetCashProvidedByUsedInDiscontinuedOperations",
                "40000000",
            ),
        ];
        let copies = more_precise(&facts);

        let expected_result: Vec<(RuleId, CandidateValue)> = Vec::new();

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_a_part_candidate_when_the_filing_reports_a_total_of_other_parts_next_to_an_other_part_of_zero()
     {
        let plugin = operating_cash_flow_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(
                &filing,
                "NetCashProvidedByUsedInOperatingActivitiesContinuingOperations",
                "500000000",
            ),
            fact(
                &filing,
                "NetCashProvidedByUsedInDiscontinuedOperations",
                "40000000",
            ),
            fact(
                &filing,
                "CashProvidedByUsedInOperatingActivitiesDiscontinuedOperations",
                "0",
            ),
        ];
        let copies = more_precise(&facts);

        let expected_result = vec![(
            rule_of("us-gaap/part/operating-cash-flow@1"),
            CandidateValue::Reported {
                value: BigDecimal::from(500_000_000_i64),
                decimals: Some(Decimals::Finite(-6)),
                confidence: Confidence::Synonym,
            },
        )];

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_a_part_candidate_when_the_total_of_other_parts_is_zero() {
        let plugin = operating_cash_flow_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(
                &filing,
                "NetCashProvidedByUsedInOperatingActivitiesContinuingOperations",
                "500000000",
            ),
            fact(
                &filing,
                "NetCashProvidedByUsedInDiscontinuedOperations",
                "0",
            ),
        ];
        let copies = more_precise(&facts);

        let expected_result = vec![(
            rule_of("us-gaap/part/operating-cash-flow@1"),
            CandidateValue::Reported {
                value: BigDecimal::from(500_000_000_i64),
                decimals: Some(Decimals::Finite(-6)),
                confidence: Confidence::Synonym,
            },
        )];

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_second_part_when_the_filing_reports_only_the_second_part() {
        let plugin = equity_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(&filing, "ParentEquity", "56950000000")];
        let copies = more_precise(&facts);

        let expected_result = vec![(
            rule_of("us-gaap/part/equity@1"),
            CandidateValue::Reported {
                value: BigDecimal::from(56_950_000_000_i64),
                decimals: Some(Decimals::Finite(-6)),
                confidence: Confidence::Synonym,
            },
        )];

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_first_part_when_the_filing_reports_it_alone_and_it_is_an_other_part_of_the_second()
     {
        let plugin = short_term_debt_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(
            &filing,
            "LongTermDebtAndCapitalLeaseObligationsCurrent",
            "45000000",
        )];
        let copies = more_precise(&facts);

        let expected_result = vec![(
            rule_of("us-gaap/part/short-term-debt@1"),
            CandidateValue::Reported {
                value: BigDecimal::from(45_000_000_i64),
                decimals: Some(Decimals::Finite(-6)),
                confidence: Confidence::Synonym,
            },
        )];

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_second_part_when_the_filing_reports_it_alone_and_it_is_an_other_part_of_the_first()
     {
        let plugin = short_term_debt_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(&filing, "ShortTermBorrowings", "45000000")];
        let copies = more_precise(&facts);

        let expected_result = vec![(
            rule_of("us-gaap/part/short-term-debt@1"),
            CandidateValue::Reported {
                value: BigDecimal::from(45_000_000_i64),
                decimals: Some(Decimals::Finite(-6)),
                confidence: Confidence::Synonym,
            },
        )];

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_second_part_when_the_first_part_is_zero_and_each_is_an_other_part_of_the_other()
     {
        let plugin = short_term_debt_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(
                &filing,
                "LongTermDebtAndCapitalLeaseObligationsCurrent",
                "0",
            ),
            fact(&filing, "ShortTermBorrowings", "500000000"),
        ];
        let copies = more_precise(&facts);

        let expected_result = vec![(
            rule_of("us-gaap/part/short-term-debt@1"),
            CandidateValue::Reported {
                value: BigDecimal::from(500_000_000_i64),
                decimals: Some(Decimals::Finite(-6)),
                confidence: Confidence::Synonym,
            },
        )];

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_candidate_when_the_filing_reports_two_parts_that_are_each_an_other_part_of_the_other()
     {
        let plugin = short_term_debt_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(
                &filing,
                "LongTermDebtAndCapitalLeaseObligationsCurrent",
                "45000000",
            ),
            fact(&filing, "ShortTermBorrowings", "756000000"),
        ];
        let copies = more_precise(&facts);

        let expected_result: Vec<(RuleId, CandidateValue)> = Vec::new();

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_contract_revenue_part_when_the_filing_reports_it_next_to_an_own_other_part_of_another_part()
     {
        let plugin = revenue_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(
                &filing,
                "RevenueFromContractWithCustomerExcludingAssessedTax",
                "100000000",
            ),
            fact(&filing, "SalesRevenueServicesNet", "40000000"),
        ];
        let copies = more_precise(&facts);

        let expected_result = vec![(
            rule_of("us-gaap/part/revenue@1"),
            CandidateValue::Reported {
                value: BigDecimal::from(100_000_000_i64),
                decimals: Some(Decimals::Finite(-6)),
                confidence: Confidence::Synonym,
            },
        )];

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_candidate_when_the_filing_reports_a_part_next_to_its_own_other_part() {
        let plugin = revenue_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(&filing, "SalesRevenueGoodsNet", "60000000"),
            fact(&filing, "SalesRevenueServicesNet", "40000000"),
        ];
        let copies = more_precise(&facts);

        let expected_result: Vec<(RuleId, CandidateValue)> = Vec::new();

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_part_when_the_filing_reports_a_total_of_other_parts_next_to_an_own_other_part_of_zero()
     {
        let plugin = revenue_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![
            fact(&filing, "SalesRevenueGoodsNet", "60000000"),
            fact(&filing, "SalesRevenueServicesNet", "0"),
            fact(&filing, "OtherSalesRevenueNet", "40000000"),
        ];
        let copies = more_precise(&facts);

        let expected_result = vec![(
            rule_of("us-gaap/part/revenue@1"),
            CandidateValue::Reported {
                value: BigDecimal::from(60_000_000_i64),
                decimals: Some(Decimals::Finite(-6)),
                confidence: Confidence::Synonym,
            },
        )];

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_only_the_candidate_without_dimensions_when_the_plugin_has_no_segment_axes() {
        let plugin = us_gaap_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let mut segment_revenue = fact(&filing, "Revenues", "100000000000");
        segment_revenue.context.dimensions = segment("ServicesMember");
        let facts = vec![fact(&filing, "Revenues", "391035000000"), segment_revenue];
        let copies = more_precise(&facts);

        let expected_result = vec![(
            Dimensions::default(),
            CandidateValue::Reported {
                value: BigDecimal::from(391_035_000_000_i64),
                decimals: Some(Decimals::Finite(-6)),
                confidence: Confidence::Exact,
            },
        )];

        let result: Vec<(Dimensions, CandidateValue)> = resolve_aliases(&copies, &registry)
            .candidates
            .into_iter()
            .map(|candidate| (candidate.dimensions, candidate.value))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_blocked_candidate_when_the_plugin_of_the_conflict_has_no_segment_axes() {
        let plugin = us_gaap_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = segment_conflict(&filing);
        let copies = more_precise(&facts);

        let expected_result: Vec<CandidateValue> = Vec::new();

        let result = values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_a_conflict_finding_when_the_conflict_is_on_a_fact_with_dimensions() {
        let plugin = us_gaap_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = segment_conflict(&filing);
        let quarter = &facts[0];
        let copies = more_precise(&facts);

        let expected_result = vec![Finding::Conflict {
            entity: apple(),
            key: quarter.key(),
            ranks: vec![1],
            standard_concept: Some(IncomeStatementConcept::Revenue.element()),
        }];

        let result = resolve_aliases(&copies, &registry).findings;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_alias_when_the_filing_reports_an_alias_next_to_each_line() {
        let plugin = bank_revenue_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let mut facts = bank_lines(&filing);
        facts.push(fact(&filing, "Revenues", "5281000000"));
        let copies = more_precise(&facts);

        let expected_result = vec![(
            rule_of("us-gaap/alias/revenue@1"),
            CandidateValue::Reported {
                value: BigDecimal::from(5_281_000_000_i64),
                decimals: Some(Decimals::Finite(-6)),
                confidence: Confidence::Exact,
            },
        )];

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_part_when_the_filing_reports_a_part_next_to_each_line() {
        let plugin = bank_revenue_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let mut facts = bank_lines(&filing);
        facts.push(fact(
            &filing,
            "RevenueFromContractWithCustomerExcludingAssessedTax",
            "1500000000",
        ));
        let copies = more_precise(&facts);

        let expected_result = vec![(
            rule_of("us-gaap/part/revenue@1"),
            CandidateValue::Reported {
                value: BigDecimal::from(1_500_000_000_i64),
                decimals: Some(Decimals::Finite(-6)),
                confidence: Confidence::Synonym,
            },
        )];

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_computed_sum_with_the_line_total_rule_when_the_filing_reports_each_line() {
        let plugin = bank_revenue_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = bank_lines(&filing);
        let copies = more_precise(&facts);

        let expected_result = vec![(
            rule_of("us-gaap/total/revenue@1"),
            CandidateValue::Reported {
                value: BigDecimal::from(5_281_000_000_i64),
                decimals: Some(Decimals::Finite(-6)),
                confidence: Confidence::Computed,
            },
        )];

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_value_key_of_each_line_as_inputs_when_the_line_total_resolves() {
        let plugin = bank_revenue_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = bank_lines(&filing);
        let copies = more_precise(&facts);

        let expected_result = vec![vec![facts[0].key(), facts[1].key()]];

        let result: Vec<Vec<FactKey>> = resolve_aliases(&copies, &registry)
            .candidates
            .into_iter()
            .map(|candidate| candidate.inputs)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_least_precise_decimals_when_the_last_line_is_the_least_precise() {
        let plugin = bank_revenue_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let mut facts = bank_lines(&filing);
        facts[0].decimals = Some(Decimals::Finite(-3));
        let copies = more_precise(&facts);

        let expected_result = vec![CandidateValue::Reported {
            value: BigDecimal::from(5_281_000_000_i64),
            decimals: Some(Decimals::Finite(-6)),
            confidence: Confidence::Computed,
        }];

        let result = values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_line_total_when_an_other_part_blocks_the_part() {
        let plugin =
            bank_revenue_plugin_with_other_parts(vec![concept_of("us-gaap", "NoninterestIncome")]);
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let mut facts = bank_lines(&filing);
        facts.push(fact(
            &filing,
            "RevenueFromContractWithCustomerExcludingAssessedTax",
            "1500000000",
        ));
        let copies = more_precise(&facts);

        let expected_result = vec![(
            rule_of("us-gaap/total/revenue@1"),
            CandidateValue::Reported {
                value: BigDecimal::from(5_281_000_000_i64),
                decimals: Some(Decimals::Finite(-6)),
                confidence: Confidence::Computed,
            },
        )];

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_least_precise_decimals_when_the_first_line_is_the_least_precise() {
        let plugin = bank_revenue_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let mut facts = bank_lines(&filing);
        facts[1].decimals = Some(Decimals::Finite(-3));
        let copies = more_precise(&facts);

        let expected_result = vec![CandidateValue::Reported {
            value: BigDecimal::from(5_281_000_000_i64),
            decimals: Some(Decimals::Finite(-6)),
            confidence: Confidence::Computed,
        }];

        let result = values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_candidate_when_the_filing_reports_one_line_only() {
        let plugin = bank_revenue_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let facts = vec![fact(&filing, "InterestIncomeExpenseNet", "3262000000")];
        let copies = more_precise(&facts);

        let expected_result: Vec<(RuleId, CandidateValue)> = Vec::new();

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_candidate_when_the_filing_reports_a_blocking_line_next_to_each_line() {
        let plugin =
            bank_revenue_plugin_with_blocking_lines(vec![concept_of("us-gaap", "FeeIncome")]);
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let mut facts = bank_lines(&filing);
        facts.push(fact(&filing, "FeeIncome", "40000000"));
        let copies = more_precise(&facts);

        let expected_result: Vec<CandidateValue> = Vec::new();

        let result = values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_line_total_when_the_blocking_line_is_zero() {
        let plugin =
            bank_revenue_plugin_with_blocking_lines(vec![concept_of("us-gaap", "FeeIncome")]);
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let mut facts = bank_lines(&filing);
        facts.push(fact(&filing, "FeeIncome", "0"));
        let copies = more_precise(&facts);

        let expected_result = vec![CandidateValue::Reported {
            value: BigDecimal::from(5_281_000_000_i64),
            decimals: Some(Decimals::Finite(-6)),
            confidence: Confidence::Computed,
        }];

        let result = values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_a_blocked_candidate_with_the_line_total_rule_when_a_line_has_a_conflict() {
        let plugin = bank_revenue_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let mut stub = fact(&filing, "NoninterestIncome", "1000000000");
        stub.copy_rank = 1;
        let mut facts = bank_lines(&filing);
        facts.push(stub);
        let copies = more_precise(&facts);

        let expected_result = vec![(rule_of("us-gaap/total/revenue@1"), CandidateValue::Blocked)];

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_standard_concept_in_the_conflict_when_the_concept_is_a_line() {
        let plugin = bank_revenue_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let line = fact(&filing, "NoninterestIncome", "2019000000");
        let mut stub = fact(&filing, "NoninterestIncome", "1000000000");
        stub.copy_rank = 1;
        let facts = vec![line.clone(), stub];
        let copies = more_precise(&facts);

        let expected_result = vec![Finding::Conflict {
            entity: apple(),
            key: line.key(),
            ranks: vec![1],
            standard_concept: Some(IncomeStatementConcept::Revenue.element()),
        }];

        let result = resolve_aliases(&copies, &registry).findings;

        assert_eq!(result, expected_result);
    }

    /// Returns the line total `us-gaap/total/operating-expenses@1` that needs and adds each of
    /// `lines`, after the parts.
    fn total_of(lines: &[&str]) -> LineTotal {
        LineTotal {
            rule: rule_of("us-gaap/total/operating-expenses@1"),
            lines: lines
                .iter()
                .map(|line| concept_of("us-gaap", line))
                .collect(),
            subtracted_lines: vec![],
            needed_lines: NeededLines::Each,
            replaced_parts: vec![],
            blocking_lines: vec![],
            only_without: vec![],
            own_payment_words: vec![],
            order: LineTotalOrder::AfterParts,
        }
    }

    /// Returns the line total that subtracts the net interest income after the provision from the one
    /// before it.
    fn provision_total() -> LineTotal {
        LineTotal {
            subtracted_lines: vec![concept_of(
                "us-gaap",
                "InterestIncomeExpenseAfterProvisionForLoanLoss",
            )],
            ..total_of(&["InterestIncomeExpenseNet"])
        }
    }

    /// Returns the line total of three lines that needs one of them. `RepaymentsOfDebt` replaces
    /// `RepaymentsOfSecuredDebt`.
    fn repayments_total() -> LineTotal {
        LineTotal {
            needed_lines: NeededLines::AtLeastOne,
            replaced_parts: vec![(
                concept_of("us-gaap", "RepaymentsOfDebt"),
                vec![concept_of("us-gaap", "RepaymentsOfSecuredDebt")],
            )],
            ..total_of(&[
                "RepaymentsOfDebt",
                "RepaymentsOfSecuredDebt",
                "RepaymentsOfNotesPayable",
            ])
        }
    }

    /// Returns a plug-in whose list of the operating expenses holds `OperatingExpenses`, with
    /// `line_total`.
    fn line_total_plugin(line_total: LineTotal) -> FakeTaxonomy {
        let operating_expenses = ConceptAliases {
            element: IncomeStatementConcept::OperatingExpenses.element(),
            rule: rule_of("us-gaap/alias/operating-expenses@1"),
            concepts: vec![concept_of("us-gaap", "OperatingExpenses")],
            is_zero_replaced: false,
            parts: None,
            line_total: Some(line_total),
            parts_total: None,
            scopes: Vec::new(),
            extensions: Vec::new(),
        };
        plugin_with_aliases(
            "us-gaap/2026",
            vec![declaration(
                "us-gaap",
                "http://fasb.org/us-gaap/{release}",
                true,
            )],
            vec![operating_expenses],
        )
    }

    /// Returns the computed value `value` with the `decimals` -6.
    fn computed(value: i64) -> CandidateValue {
        CandidateValue::Reported {
            value: BigDecimal::from(value),
            decimals: Some(Decimals::Finite(-6)),
            confidence: Confidence::Computed,
        }
    }

    fn registry_of(plugin: &FakeTaxonomy) -> Registry<'_> {
        Registry::new(vec![plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        )
    }

    /// Returns one fact of one filing for each name and value of `facts`.
    fn filed(facts: &[(&str, &str)]) -> Vec<AsIsFact> {
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        facts
            .iter()
            .map(|(name, value)| fact(&filing, name, value))
            .collect()
    }

    /// Returns a second copy of `fact` with another value.
    fn conflicting_copy(fact: &AsIsFact) -> AsIsFact {
        AsIsFact {
            value: FactValue::Numeric(BigDecimal::from(100_000_000)),
            copy_rank: 1,
            ..fact.clone()
        }
    }

    #[test]
    fn should_give_the_difference_when_the_line_total_subtracts_a_line() {
        let plugin = line_total_plugin(provision_total());
        let registry = registry_of(&plugin);
        let facts = filed(&[
            ("InterestIncomeExpenseNet", "95443000000"),
            (
                "InterestIncomeExpenseAfterProvisionForLoanLoss",
                "81231000000",
            ),
        ]);
        let copies = more_precise(&facts);

        let expected_result = vec![(
            rule_of("us-gaap/total/operating-expenses@1"),
            computed(14_212_000_000),
        )];

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_candidate_when_a_subtracted_line_has_no_value() {
        let plugin = line_total_plugin(provision_total());
        let registry = registry_of(&plugin);
        let facts = filed(&[("InterestIncomeExpenseNet", "95443000000")]);
        let copies = more_precise(&facts);

        let expected_result: Vec<(RuleId, CandidateValue)> = Vec::new();

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_value_of_the_line_when_the_filing_reports_one_line_and_the_line_total_needs_one()
     {
        let plugin = line_total_plugin(repayments_total());
        let registry = registry_of(&plugin);
        let facts = filed(&[("RepaymentsOfNotesPayable", "20000000")]);
        let copies = more_precise(&facts);

        let expected_result = vec![(
            rule_of("us-gaap/total/operating-expenses@1"),
            computed(20_000_000),
        )];

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_candidate_when_the_filing_reports_no_line_and_the_line_total_needs_one() {
        let plugin = line_total_plugin(repayments_total());
        let registry = registry_of(&plugin);
        let facts = filed(&[("Assets", "364980000000")]);
        let copies = more_precise(&facts);

        let expected_result: Vec<(RuleId, CandidateValue)> = Vec::new();

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_candidate_when_the_filing_reports_only_a_subtracted_line_and_the_line_total_needs_one()
     {
        let plugin = line_total_plugin(LineTotal {
            needed_lines: NeededLines::AtLeastOne,
            ..provision_total()
        });
        let registry = registry_of(&plugin);
        let facts = filed(&[(
            "InterestIncomeExpenseAfterProvisionForLoanLoss",
            "81231000000",
        )]);
        let copies = more_precise(&facts);

        let expected_result: Vec<(RuleId, CandidateValue)> = Vec::new();

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_out_the_missing_line_when_the_line_total_needs_only_the_first_line() {
        let plugin = line_total_plugin(LineTotal {
            needed_lines: NeededLines::First,
            ..repayments_total()
        });
        let registry = registry_of(&plugin);
        let facts = filed(&[("RepaymentsOfDebt", "700000000")]);
        let copies = more_precise(&facts);

        let expected_result = vec![(
            rule_of("us-gaap/total/operating-expenses@1"),
            computed(700_000_000),
        )];

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_candidate_when_the_filing_reports_another_line_but_not_the_first_needed_line()
    {
        let plugin = line_total_plugin(LineTotal {
            needed_lines: NeededLines::First,
            ..repayments_total()
        });
        let registry = registry_of(&plugin);
        let facts = filed(&[("RepaymentsOfNotesPayable", "20000000")]);
        let copies = more_precise(&facts);

        let expected_result: Vec<(RuleId, CandidateValue)> = Vec::new();

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_second_line_when_the_line_total_needs_one_of_the_first_two() {
        let plugin = line_total_plugin(LineTotal {
            needed_lines: NeededLines::OneOfTheFirst(2),
            ..repayments_total()
        });
        let registry = registry_of(&plugin);
        let facts = filed(&[("RepaymentsOfSecuredDebt", "20000000")]);
        let copies = more_precise(&facts);

        let expected_result = vec![(
            rule_of("us-gaap/total/operating-expenses@1"),
            computed(20_000_000),
        )];

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_candidate_when_the_filing_reports_only_the_third_line_and_the_line_total_needs_one_of_the_first_two()
     {
        let plugin = line_total_plugin(LineTotal {
            needed_lines: NeededLines::OneOfTheFirst(2),
            ..repayments_total()
        });
        let registry = registry_of(&plugin);
        let facts = filed(&[("RepaymentsOfNotesPayable", "20000000")]);
        let copies = more_precise(&facts);

        let expected_result: Vec<(RuleId, CandidateValue)> = Vec::new();

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_out_the_replaced_part_when_the_filing_reports_the_upper_line() {
        let plugin = line_total_plugin(repayments_total());
        let registry = registry_of(&plugin);
        let facts = filed(&[
            ("RepaymentsOfDebt", "700000000"),
            ("RepaymentsOfSecuredDebt", "300000000"),
            ("RepaymentsOfNotesPayable", "20000000"),
        ]);
        let copies = more_precise(&facts);

        let expected_result = vec![(
            rule_of("us-gaap/total/operating-expenses@1"),
            computed(720_000_000),
        )];

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_the_part_when_the_upper_line_is_zero() {
        let plugin = line_total_plugin(repayments_total());
        let registry = registry_of(&plugin);
        let facts = filed(&[
            ("RepaymentsOfDebt", "0"),
            ("RepaymentsOfSecuredDebt", "300000000"),
            ("RepaymentsOfNotesPayable", "20000000"),
        ]);
        let copies = more_precise(&facts);

        let expected_result = vec![(
            rule_of("us-gaap/total/operating-expenses@1"),
            computed(320_000_000),
        )];

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_the_part_when_the_filing_does_not_report_the_upper_line() {
        let plugin = line_total_plugin(repayments_total());
        let registry = registry_of(&plugin);
        let facts = filed(&[
            ("RepaymentsOfSecuredDebt", "300000000"),
            ("RepaymentsOfNotesPayable", "20000000"),
        ]);
        let copies = more_precise(&facts);

        let expected_result = vec![(
            rule_of("us-gaap/total/operating-expenses@1"),
            computed(320_000_000),
        )];

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_candidate_when_a_blocking_line_stops_a_line_total_that_needs_one_line() {
        let plugin = line_total_plugin(LineTotal {
            blocking_lines: vec![concept_of("us-gaap", "RepaymentsOfOtherDebt")],
            ..repayments_total()
        });
        let registry = registry_of(&plugin);
        let facts = filed(&[
            ("RepaymentsOfNotesPayable", "20000000"),
            ("RepaymentsOfOtherDebt", "5000000"),
        ]);
        let copies = more_precise(&facts);

        let expected_result: Vec<(RuleId, CandidateValue)> = Vec::new();

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_line_total_when_it_runs_before_the_aliases_and_the_filing_reports_the_alias()
    {
        let plugin = line_total_plugin(LineTotal {
            order: LineTotalOrder::BeforeAliases,
            ..provision_total()
        });
        let registry = registry_of(&plugin);
        let facts = filed(&[
            ("InterestIncomeExpenseNet", "95443000000"),
            (
                "InterestIncomeExpenseAfterProvisionForLoanLoss",
                "81231000000",
            ),
            ("OperatingExpenses", "90000000000"),
        ]);
        let copies = more_precise(&facts);

        let expected_result = vec![(
            rule_of("us-gaap/total/operating-expenses@1"),
            computed(14_212_000_000),
        )];

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_alias_when_the_line_total_before_the_aliases_misses_a_line() {
        let plugin = line_total_plugin(LineTotal {
            order: LineTotalOrder::BeforeAliases,
            ..provision_total()
        });
        let registry = registry_of(&plugin);
        let facts = filed(&[
            ("InterestIncomeExpenseNet", "95443000000"),
            ("OperatingExpenses", "90000000000"),
        ]);
        let copies = more_precise(&facts);

        let expected_result = vec![(
            rule_of("us-gaap/alias/operating-expenses@1"),
            CandidateValue::Reported {
                value: BigDecimal::from(90_000_000_000_i64),
                decimals: Some(Decimals::Finite(-6)),
                confidence: Confidence::Exact,
            },
        )];

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_alias_when_a_blocking_line_stops_the_line_total_before_the_aliases() {
        let plugin = line_total_plugin(LineTotal {
            blocking_lines: vec![concept_of("us-gaap", "FeeIncome")],
            order: LineTotalOrder::BeforeAliases,
            ..provision_total()
        });
        let registry = registry_of(&plugin);
        let facts = filed(&[
            ("InterestIncomeExpenseNet", "95443000000"),
            (
                "InterestIncomeExpenseAfterProvisionForLoanLoss",
                "81231000000",
            ),
            ("OperatingExpenses", "90000000000"),
            ("FeeIncome", "5000000"),
        ]);
        let copies = more_precise(&facts);

        let expected_result = vec![(
            rule_of("us-gaap/alias/operating-expenses@1"),
            CandidateValue::Reported {
                value: BigDecimal::from(90_000_000_000_i64),
                decimals: Some(Decimals::Finite(-6)),
                confidence: Confidence::Exact,
            },
        )];

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_line_total_when_a_replaced_part_has_a_conflict() {
        let plugin = line_total_plugin(repayments_total());
        let registry = registry_of(&plugin);
        let mut facts = filed(&[
            ("RepaymentsOfDebt", "700000000"),
            ("RepaymentsOfSecuredDebt", "300000000"),
        ]);
        facts.push(conflicting_copy(&facts[1]));
        let copies = more_precise(&facts);

        let expected_result = vec![computed(700_000_000)];

        let result = values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_a_blocked_candidate_when_a_subtracted_line_has_a_conflict() {
        let plugin = line_total_plugin(provision_total());
        let registry = registry_of(&plugin);
        let mut facts = filed(&[
            ("InterestIncomeExpenseNet", "95443000000"),
            (
                "InterestIncomeExpenseAfterProvisionForLoanLoss",
                "81231000000",
            ),
        ]);
        facts.push(conflicting_copy(&facts[1]));
        let copies = more_precise(&facts);

        let expected_result = vec![CandidateValue::Blocked];

        let result = values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_candidate_when_the_lines_cover_different_periods_and_the_line_total_needs_one()
     {
        let plugin = line_total_plugin(repayments_total());
        let registry = registry_of(&plugin);
        let mut facts = filed(&[
            ("RepaymentsOfSecuredDebt", "300000000"),
            ("RepaymentsOfNotesPayable", "20000000"),
        ]);
        facts[1].context.period = Period::Duration(
            Duration::from_dates(date(2023, 9, 30), date(2024, 9, 28))
                .expect("Given an end after the start, the creation should always succeed"),
        );
        let copies = more_precise(&facts);

        let expected_result: Vec<(RuleId, CandidateValue)> = Vec::new();

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_a_blocked_candidate_when_an_upper_line_has_a_conflict() {
        let plugin = line_total_plugin(repayments_total());
        let registry = registry_of(&plugin);
        let mut facts = filed(&[
            ("RepaymentsOfDebt", "700000000"),
            ("RepaymentsOfSecuredDebt", "300000000"),
        ]);
        facts.push(conflicting_copy(&facts[0]));
        let copies = more_precise(&facts);

        let expected_result = vec![CandidateValue::Blocked];

        let result = values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_a_blocked_candidate_when_a_line_has_a_conflict_before_the_aliases_and_the_filing_reports_the_alias()
     {
        let plugin = line_total_plugin(LineTotal {
            order: LineTotalOrder::BeforeAliases,
            ..provision_total()
        });
        let registry = registry_of(&plugin);
        let mut facts = filed(&[
            ("InterestIncomeExpenseNet", "95443000000"),
            (
                "InterestIncomeExpenseAfterProvisionForLoanLoss",
                "81231000000",
            ),
            ("OperatingExpenses", "90000000000"),
        ]);
        facts.push(conflicting_copy(&facts[1]));
        let copies = more_precise(&facts);

        let expected_result = vec![CandidateValue::Blocked];

        let result = values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_standard_concept_in_the_conflict_when_the_concept_is_a_subtracted_line() {
        let plugin = line_total_plugin(provision_total());
        let registry = registry_of(&plugin);
        let mut facts = filed(&[(
            "InterestIncomeExpenseAfterProvisionForLoanLoss",
            "81231000000",
        )]);
        facts.push(conflicting_copy(&facts[0]));
        let copies = more_precise(&facts);

        let expected_result = vec![Finding::Conflict {
            entity: apple(),
            key: facts[0].key(),
            ranks: vec![1],
            standard_concept: Some(IncomeStatementConcept::OperatingExpenses.element()),
        }];

        let result = resolve_aliases(&copies, &registry).findings;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_value_key_of_the_added_and_the_subtracted_line_when_the_difference_resolves()
    {
        let plugin = line_total_plugin(provision_total());
        let registry = registry_of(&plugin);
        let facts = filed(&[
            ("InterestIncomeExpenseNet", "95443000000"),
            (
                "InterestIncomeExpenseAfterProvisionForLoanLoss",
                "81231000000",
            ),
        ]);
        let copies = more_precise(&facts);

        let expected_result = vec![vec![facts[0].key(), facts[1].key()]];

        let result: Vec<Vec<FactKey>> = resolve_aliases(&copies, &registry)
            .candidates
            .into_iter()
            .map(|candidate| candidate.inputs)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_candidate_when_the_lines_have_different_dimensions() {
        let plugin = bank_revenue_plugin();
        let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&plugin)]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let mut facts = bank_lines(&filing);
        facts[1].context.dimensions = segment("ConsumerBankingMember");
        let copies = more_precise(&facts);

        let expected_result: Vec<(RuleId, CandidateValue)> = Vec::new();

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_candidate_when_the_lines_cover_different_periods() {
        let plugin = bank_revenue_plugin();
        let registry = Registry::new(vec![&plugin]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let mut facts = bank_lines(&filing);
        facts[1].context.period = Period::Duration(
            Duration::from_dates(date(2023, 9, 30), date(2024, 9, 28))
                .expect("Given an end after the start, the creation should always succeed"),
        );
        let copies = more_precise(&facts);

        let expected_result: Vec<(RuleId, CandidateValue)> = Vec::new();

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_a_segment_its_own_line_total_when_the_alias_resolves_only_without_dimensions() {
        let plugin = bank_revenue_plugin();
        let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&plugin)]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let mut facts: Vec<AsIsFact> = bank_lines(&filing)
            .into_iter()
            .map(|mut line| {
                line.context.dimensions = segment("ConsumerBankingMember");
                line
            })
            .collect();
        facts.push(fact(&filing, "Revenues", "7526000000"));
        let copies = more_precise(&facts);

        let expected_result = vec![
            (Dimensions::default(), rule_of("us-gaap/alias/revenue@1")),
            (
                segment("ConsumerBankingMember"),
                rule_of("us-gaap/total/revenue@1"),
            ),
        ];

        let result: Vec<(Dimensions, RuleId)> = resolve_aliases(&copies, &registry)
            .candidates
            .into_iter()
            .map(|candidate| (candidate.dimensions, candidate.rule))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_a_segment_the_part_when_another_part_has_no_dimensions() {
        let plugin = bank_revenue_plugin_with_other_parts(vec![concept_of(
            "us-gaap",
            "RevenueNotFromContractWithCustomer",
        )]);
        let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&plugin)]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0001652044-26-000018", date(2026, 2, 5));
        let mut cloud_revenue = fact(
            &filing,
            "RevenueFromContractWithCustomerExcludingAssessedTax",
            "58705000000",
        );
        cloud_revenue.context.dimensions = segment("GoogleCloud");
        let facts = vec![
            fact(&filing, "Revenues", "402836000000"),
            fact(&filing, "RevenueNotFromContractWithCustomer", "-127000000"),
            cloud_revenue,
        ];
        let copies = more_precise(&facts);

        let expected_result = vec![
            (Dimensions::default(), rule_of("us-gaap/alias/revenue@1")),
            (segment("GoogleCloud"), rule_of("us-gaap/part/revenue@1")),
        ];

        let result: Vec<(Dimensions, RuleId)> = resolve_aliases(&copies, &registry)
            .candidates
            .into_iter()
            .map(|candidate| (candidate.dimensions, candidate.rule))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_a_segment_no_part_when_another_part_has_a_member_of_an_added_axis() {
        let plugin = bank_revenue_plugin_with_other_parts(vec![concept_of(
            "us-gaap",
            "RevenueNotFromContractWithCustomer",
        )]);
        let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&plugin)]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0001652044-26-000018", date(2026, 2, 5));
        let mut cloud_revenue = fact(
            &filing,
            "RevenueFromContractWithCustomerExcludingAssessedTax",
            "58705000000",
        );
        cloud_revenue.context.dimensions = segment("GoogleCloud");
        let mut cloud_lease_income = fact(&filing, "RevenueNotFromContractWithCustomer", "4000000");
        cloud_lease_income.context.dimensions = Dimensions::new([
            ("BusinessSegments", "GoogleCloud"),
            ("ProductOrService", "LeaseMember"),
        ])
        .expect("Given two hardcoded pairs, the creation should always succeed");
        let facts = vec![cloud_revenue, cloud_lease_income];
        let copies = more_precise(&facts);

        let expected_result: Vec<(RuleId, CandidateValue)> = Vec::new();

        let result = rules_and_values(&resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_a_segment_no_part_when_another_part_has_the_dimensions_of_the_segment() {
        let plugin = bank_revenue_plugin_with_other_parts(vec![concept_of(
            "us-gaap",
            "RevenueNotFromContractWithCustomer",
        )]);
        let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&plugin)]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0001652044-26-000018", date(2026, 2, 5));
        let mut cloud_revenue = fact(
            &filing,
            "RevenueFromContractWithCustomerExcludingAssessedTax",
            "58705000000",
        );
        cloud_revenue.context.dimensions = segment("GoogleCloud");
        let mut cloud_hedging = fact(&filing, "RevenueNotFromContractWithCustomer", "-127000000");
        cloud_hedging.context.dimensions = segment("GoogleCloud");
        let facts = vec![
            fact(&filing, "Revenues", "402836000000"),
            cloud_revenue,
            cloud_hedging,
        ];
        let copies = more_precise(&facts);

        let expected_result = vec![(Dimensions::default(), rule_of("us-gaap/alias/revenue@1"))];

        let result: Vec<(Dimensions, RuleId)> = resolve_aliases(&copies, &registry)
            .candidates
            .into_iter()
            .map(|candidate| (candidate.dimensions, candidate.rule))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_a_segment_no_part_when_another_part_without_dimensions_is_material() {
        let plugin = bank_revenue_plugin_with_other_parts(vec![concept_of(
            "us-gaap",
            "RevenueNotFromContractWithCustomer",
        )]);
        let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&plugin)]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0001652044-26-000018", date(2026, 2, 5));
        let facts = alphabet_facts(&filing, "4028360000");
        let copies = more_precise(&facts);

        let expected_result = vec![(Dimensions::default(), rule_of("us-gaap/alias/revenue@1"))];

        let result = dimensions_and_rules(resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_a_segment_the_part_when_another_part_without_dimensions_is_just_below_the_share()
    {
        let plugin = bank_revenue_plugin_with_other_parts(vec![concept_of(
            "us-gaap",
            "RevenueNotFromContractWithCustomer",
        )]);
        let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&plugin)]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0001652044-26-000018", date(2026, 2, 5));
        let facts = alphabet_facts(&filing, "4028359999");
        let copies = more_precise(&facts);

        let expected_result = vec![
            (Dimensions::default(), rule_of("us-gaap/alias/revenue@1")),
            (segment("GoogleCloud"), rule_of("us-gaap/part/revenue@1")),
        ];

        let result = dimensions_and_rules(resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_a_segment_no_part_when_another_part_lies_outside_and_the_concept_has_no_consolidated_value()
     {
        let plugin = bank_revenue_plugin_with_other_parts(vec![concept_of(
            "us-gaap",
            "RevenueNotFromContractWithCustomer",
        )]);
        let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&plugin)]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0001652044-26-000018", date(2026, 2, 5));
        let facts: Vec<AsIsFact> = alphabet_facts(&filing, "-127000000")
            .into_iter()
            .filter(|fact| fact.concept.local_name() != "Revenues")
            .collect();
        let copies = more_precise(&facts);

        let expected_result: Vec<(Dimensions, RuleId)> = Vec::new();

        let result = dimensions_and_rules(resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_a_segment_the_part_when_a_small_other_part_has_only_an_axis_the_segment_lacks() {
        let plugin = bank_revenue_plugin_with_other_parts(vec![concept_of(
            "us-gaap",
            "RevenueNotFromContractWithCustomer",
        )]);
        let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&plugin)]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0001652044-26-000018", date(2026, 2, 5));
        let mut facts = alphabet_facts(&filing, "0");
        let mut lease_income = fact(&filing, "RevenueNotFromContractWithCustomer", "127000000");
        lease_income.context.dimensions = Dimensions::new([("ProductOrService", "LeaseMember")])
            .expect("Given one hardcoded pair, the creation should always succeed");
        facts.push(lease_income);
        let copies = more_precise(&facts);

        let expected_result = vec![
            (Dimensions::default(), rule_of("us-gaap/alias/revenue@1")),
            (segment("GoogleCloud"), rule_of("us-gaap/part/revenue@1")),
        ];

        let result = dimensions_and_rules(resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_a_segment_no_part_when_a_sibling_segment_has_a_material_other_part() {
        let plugin = bank_revenue_plugin_with_other_parts(vec![concept_of(
            "us-gaap",
            "RevenueNotFromContractWithCustomer",
        )]);
        let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&plugin)]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0001652044-26-000018", date(2026, 2, 5));
        let mut facts = alphabet_facts(&filing, "0");
        let mut services_lease_income =
            fact(&filing, "RevenueNotFromContractWithCustomer", "20141800000");
        services_lease_income.context.dimensions = segment("GoogleServices");
        facts.push(services_lease_income);
        let copies = more_precise(&facts);

        let expected_result = vec![(Dimensions::default(), rule_of("us-gaap/alias/revenue@1"))];

        let result = dimensions_and_rules(resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_a_segment_the_part_when_the_outside_other_part_and_the_consolidated_value_are_zero()
     {
        let plugin = bank_revenue_plugin_with_other_parts(vec![concept_of(
            "us-gaap",
            "RevenueNotFromContractWithCustomer",
        )]);
        let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&plugin)]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0001652044-26-000018", date(2026, 2, 5));
        let facts: Vec<AsIsFact> = alphabet_facts(&filing, "0")
            .into_iter()
            .map(|mut fact| {
                if fact.concept.local_name() == "Revenues" {
                    fact.value = FactValue::Numeric(BigDecimal::from(0));
                }
                fact
            })
            .collect();
        let copies = more_precise(&facts);

        let expected_result = vec![
            (Dimensions::default(), rule_of("us-gaap/alias/revenue@1")),
            (segment("GoogleCloud"), rule_of("us-gaap/part/revenue@1")),
        ];

        let result = dimensions_and_rules(resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_a_segment_the_checked_part_when_the_part_without_dimensions_equals_the_consolidated_value()
     {
        let plugin = checked_goods_plugin();
        let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&plugin)]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000059527-16-000036", date(2016, 2, 19));
        let facts = lincoln_electric_facts(&filing, "2535791000");
        let copies = more_precise(&facts);

        let expected_result = vec![
            (Dimensions::default(), rule_of("us-gaap/alias/revenue@1")),
            (segment("US"), rule_of("us-gaap/part/revenue@2")),
        ];

        let result = dimensions_and_rules(resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_a_segment_the_checked_part_when_the_part_without_dimensions_lies_at_the_allowance()
     {
        let plugin = checked_goods_plugin();
        let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&plugin)]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000059527-16-000036", date(2016, 2, 19));
        let goods_at_the_allowance = "2523112045";
        let facts = lincoln_electric_facts(&filing, goods_at_the_allowance);
        let copies = more_precise(&facts);

        let expected_result = vec![
            (Dimensions::default(), rule_of("us-gaap/alias/revenue@1")),
            (segment("US"), rule_of("us-gaap/part/revenue@2")),
        ];

        let result = dimensions_and_rules(resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_a_segment_no_checked_part_when_the_part_without_dimensions_lies_beyond_the_allowance()
     {
        let plugin = checked_goods_plugin();
        let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&plugin)]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000059527-16-000036", date(2016, 2, 19));
        let goods_beyond_the_allowance = "2523112044";
        let facts = lincoln_electric_facts(&filing, goods_beyond_the_allowance);
        let copies = more_precise(&facts);

        let expected_result = vec![(Dimensions::default(), rule_of("us-gaap/alias/revenue@1"))];

        let result = dimensions_and_rules(resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_a_segment_no_checked_part_when_the_filing_reports_the_part_only_on_segments() {
        let plugin = checked_goods_plugin();
        let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&plugin)]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000059527-16-000036", date(2016, 2, 19));
        let facts: Vec<AsIsFact> = lincoln_electric_facts(&filing, "2535791000")
            .into_iter()
            .filter(|fact| {
                fact.concept.local_name() != "SalesRevenueGoodsNet"
                    || !fact.context.dimensions.is_empty()
            })
            .collect();
        let copies = more_precise(&facts);

        let expected_result = vec![(Dimensions::default(), rule_of("us-gaap/alias/revenue@1"))];

        let result = dimensions_and_rules(resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_a_segment_the_checked_part_when_the_part_is_also_the_consolidated_value() {
        let plugin = checked_goods_plugin();
        let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&plugin)]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000059527-16-000036", date(2016, 2, 19));
        let facts: Vec<AsIsFact> = lincoln_electric_facts(&filing, "2535791000")
            .into_iter()
            .filter(|fact| fact.concept.local_name() != "Revenues")
            .collect();
        let copies = more_precise(&facts);

        let expected_result = vec![
            (Dimensions::default(), rule_of("us-gaap/part/revenue@2")),
            (segment("US"), rule_of("us-gaap/part/revenue@2")),
        ];

        let result = dimensions_and_rules(resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_a_segment_no_checked_part_when_the_consolidated_value_is_blocked() {
        let plugin = checked_goods_plugin();
        let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&plugin)]).expect(
            "Given one plug-in with one family, the registry creation should always succeed",
        );
        let filing = source("0000059527-16-000036", date(2016, 2, 19));
        let mut facts = lincoln_electric_facts(&filing, "2535791000");
        let mut disagreeing_revenues = fact(&filing, "Revenues", "2600000000");
        disagreeing_revenues.copy_rank = 1;
        facts.push(disagreeing_revenues);
        let copies = more_precise(&facts);

        let expected_result = vec![(Dimensions::default(), rule_of("us-gaap/alias/revenue@1"))];

        let result = dimensions_and_rules(resolve_aliases(&copies, &registry));

        assert_eq!(result, expected_result);
    }
}

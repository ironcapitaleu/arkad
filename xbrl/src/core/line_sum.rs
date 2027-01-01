//! # Line Sum
//!
//! Provides [`add_line_sums`], the rules `core/line-sum/<axis kind>@1`. They give a line of revenue that
//! the company reports only per member. The members must add up to the revenue of the company, and the
//! lines of each member to its own revenue. A sum of an approved extension concept has the rule of its
//! [`ExtensionAlias`](super::taxonomy::reference::ExtensionAlias) instead.
//!
//! The axis kinds come from [`SegmentAxes`](super::taxonomy::segment::SegmentAxes) and the concepts
//! from the alias lists of the plug-in that resolves the revenue, so this module names no axis and no
//! concept of a taxonomy.

use std::collections::{BTreeMap, BTreeSet};
use std::str::FromStr;

use bigdecimal::{BigDecimal, Signed, Zero};
use jiff::civil::Date;

use super::alias::FilingCandidates;
use super::candidate::{Candidate, CandidateValue};
use super::concept::{ConceptName, NamespaceFamily};
use super::confidence::Confidence;
use super::dedup::Copies;
use super::elements::statement::{bank_groups, groups, insurer_groups, placements};
use super::elements::{CanonicalElementKind, Group, GroupName, IncomeStatementConcept, Placement};
use super::fact::{AsIsFact, Decimals, Dimensions, FactValue};
use super::filing::{EntityId, FilingId};
use super::rule::RuleId;
use super::segment::kind_of;
use super::taxonomy::Taxonomy;
use super::taxonomy::reference::Balance;
use super::taxonomy::registry::Registry;
use super::taxonomy::segment::SegmentAxisKind;
use super::unit::Unit;

/// The rule ID of a line sum over the members of an axis of business segments.
pub const BUSINESS_SEGMENT: &str = "core/line-sum/business-segment@1";

/// The rule ID of a line sum over the members of an axis of countries and regions.
pub const GEOGRAPHY: &str = "core/line-sum/geography@1";

/// The rule ID of a line sum over the members of an axis of products and services.
pub const PRODUCT: &str = "core/line-sum/product@1";

/// The axis kinds whose members can add up to the company, with the rule of each. For one
/// alias, an earlier kind names the rule if two axes give the same sum.
const AXIS_RULES: [(SegmentAxisKind, &str); 3] = [
    (SegmentAxisKind::BusinessSegment, BUSINESS_SEGMENT),
    (SegmentAxisKind::Geography, GEOGRAPHY),
    (SegmentAxisKind::Product, PRODUCT),
];

/// The concept whose member values show that the members add up to the company.
const TOTAL: CanonicalElementKind = IncomeStatementConcept::Revenue.element();

/// The most lines of one member that the search reads. A member with more lines gives no set, because
/// the count of sets doubles with each line.
const MAX_LINES: usize = 16;

/// Adds one candidate for each line of revenue that the filing reports only per member.
///
/// A line of revenue is a standard concept in an open group whose parent is
/// [`IncomeStatementConcept::Revenue`], in any template. A closed group derives its missing line. The candidates of `resolved` stay as they
/// are. A line with a candidate without dimensions, blocked or not, gets no sum for that period.
///
/// A **member** is a pair of an axis and a member name, on an axis of kind
/// [`SegmentAxisKind::BusinessSegment`], [`SegmentAxisKind::Geography`], or
/// [`SegmentAxisKind::Product`]. A value of a member has this pair as its only dimension. The rule
/// tests one axis, for one alias of the revenue, one entity, one period, and one unit:
///
/// 1. At least two members report the revenue. Together they add up exactly to the value without
///    dimensions.
/// 2. For each of these members, exactly one set of two or more of its lines adds up to its revenue.
///
/// A line that a member does not report is then zero for this member, so the sum over the other
/// members is the value of the company. If the set of a member lacks the line, each of these stops the sum:
///
/// - The member reports the line, another alias of it, or a concept below one of them in the calculation
///   tree, with a value other than zero.
/// - The set of the member holds a concept above the line or above another alias of it.
///
/// An [extension concept](super::taxonomy::reference::ExtensionAlias) that the plug-in approves for the
/// entity of the filing also stands for its standard concept. It counts as an alias in the tests above,
/// and its own rule names the candidate.
///
/// The lines of a set do not overlap. A set can hold the line and a relative of it. A relative is another
/// alias, or a concept above or below an alias in the calculation tree. Each holds only a part of the
/// amount, so the line gets no sum on this axis.
///
/// The lines of a member are its values above zero and below its revenue. Costs and profits also add up
/// to the revenue, so these concepts are no lines:
///
/// - A concept of the taxonomy with a debit balance, or one that the release in use does not hold.
/// - An alias or a part of a standard concept that is no line of revenue, such as the net income.
///
/// An alias of a line of revenue and a part of the revenue always count. So does an alias of the revenue in
/// [`PartAliases::parts_checked_for_segments`](super::taxonomy::reference::PartAliases::parts_checked_for_segments),
/// because a filer can report it for one line. An extension concept also counts, although its balance is unknown. If a conflict blocks a line, the member has no set.
///
/// If two axes give different sums, the line gets no candidate. If the sums are equal, the first alias in
/// the list decides. For one alias, the first axis names the rule: business segments, then geography, then
/// products. The rule of an approved extension concept replaces the rule of the axis.
///
/// The candidate has the confidence [`Confidence::Computed`]. Its inputs are the summed facts, sorted
/// by member.
///
/// # Panics
///
/// Panics if a hardcoded rule ID breaks the form of [`RuleId`], or if the name of an extension concept
/// breaks the form of [`ConceptName`]. Unit tests rule both out.
#[must_use]
pub fn add_line_sums(
    resolved: FilingCandidates,
    copies: &Copies<'_>,
    registry: &Registry<'_>,
) -> FilingCandidates {
    let FilingCandidates {
        mut candidates,
        findings,
    } = resolved;
    let mut taken: BTreeSet<(Span, CanonicalElementKind)> = candidates
        .iter()
        .filter(|candidate| candidate.dimensions.is_empty())
        .map(|candidate| (Span::of_candidate(candidate), candidate.concept))
        .collect();
    let mut members: Option<BTreeMap<Span, Vec<Reported<'_>>>> = None;
    for total in copies.facts.iter().copied() {
        let Some(plugin) = registry.resolver(total.concept.family()) else {
            continue;
        };
        let Some(span) = Span::of(total).filter(|_| is_total(total, plugin)) else {
            continue;
        };
        let reported = members
            .get_or_insert_with(|| member_values(copies))
            .get(&span)
            .map_or(&[][..], Vec::as_slice);
        let sums = line_sums(total, reported, plugin, registry);
        for candidate in line_candidates(total, &sums, plugin) {
            if taken.insert((span.clone(), candidate.concept)) {
                candidates.push(candidate);
            }
        }
    }
    FilingCandidates {
        candidates,
        findings,
    }
}

/// The entity, period, and unit of a value. Two values of one filing with one span can be added.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Span {
    entity: EntityId,
    period_end: Date,
    quarters: u16,
    unit: Unit,
}

impl Span {
    fn of(fact: &AsIsFact) -> Option<Self> {
        Some(Self {
            entity: fact.context.entity.clone(),
            period_end: fact.context.period.end(),
            quarters: fact.context.period.quarters(),
            unit: fact.unit.clone()?,
        })
    }

    fn of_candidate(candidate: &Candidate) -> Self {
        Self {
            entity: candidate.entity.clone(),
            period_end: candidate.period.end(),
            quarters: candidate.period.quarters(),
            unit: candidate.unit.clone(),
        }
    }
}

/// A value with exactly one pair: the fact, and its number. The number is `None` if a conflict blocks
/// it.
#[derive(Debug, Clone, Copy)]
struct Reported<'a> {
    fact: &'a AsIsFact,
    value: Option<&'a BigDecimal>,
}

/// The values of one member by concept.
type Lines<'a> = BTreeMap<&'a ConceptName, Reported<'a>>;

/// The sum of one concept over the members of one axis, with the summed facts.
struct LineSum<'a> {
    rule: &'static str,
    value: BigDecimal,
    facts: Vec<&'a AsIsFact>,
}

/// Returns `true` if `fact` is a revenue of the company.
fn is_total(fact: &AsIsFact, plugin: &dyn Taxonomy) -> bool {
    fact.context.dimensions.is_empty()
        && plugin
            .aliases()
            .iter()
            .any(|aliases| aliases.element == TOTAL && aliases.concepts.contains(&fact.concept))
}

/// Groups the values with exactly one pair by span.
fn member_values<'a>(copies: &Copies<'a>) -> BTreeMap<Span, Vec<Reported<'a>>> {
    let single = copies.facts.iter().filter_map(|&fact| {
        let value = Some(number(fact)?);
        Some(Reported { fact, value })
    });
    let blocked = copies.conflicts.iter().map(|ranks| Reported {
        fact: ranks[0],
        value: None,
    });
    let mut spans: BTreeMap<Span, Vec<Reported<'a>>> = BTreeMap::new();
    for reported in single.chain(blocked) {
        if reported.fact.context.dimensions.iter().count() != 1 {
            continue;
        }
        if let Some(span) = Span::of(reported.fact) {
            spans.entry(span).or_default().push(reported);
        }
    }
    spans
}

/// Returns the sum of each concept that the members of `reported` give for the company, by the rules of
/// [`add_line_sums`]. A concept with two different sums is `None`.
fn line_sums<'a>(
    total: &AsIsFact,
    reported: &[Reported<'a>],
    plugin: &dyn Taxonomy,
    registry: &Registry<'_>,
) -> BTreeMap<&'a ConceptName, Option<LineSum<'a>>> {
    let mut sums: BTreeMap<&ConceptName, Option<LineSum<'_>>> = BTreeMap::new();
    let Some(axes_plugin) = registry.segment_axes(total.concept.family()) else {
        return sums;
    };
    let mut by_axis: BTreeMap<(usize, &str), BTreeMap<&str, Lines<'a>>> = BTreeMap::new();
    for &value in reported {
        let Some((axis, member)) = value.fact.context.dimensions.iter().next() else {
            continue;
        };
        let rank = kind_of(axes_plugin, axis)
            .and_then(|kind| AXIS_RULES.iter().position(|(ruled, _)| *ruled == kind));
        if let Some(rank) = rank {
            let lines = by_axis.entry((rank, axis)).or_default().entry(member);
            lines.or_default().insert(&value.fact.concept, value);
        }
    }
    if by_axis.is_empty() {
        return sums;
    }
    let mapped = MappedConcepts::of(plugin, total);
    for ((rank, _), members) in &by_axis {
        let Some(sets) = line_sets(total, members, &mapped, registry) else {
            continue;
        };
        for (concept, facts) in sums_of_sets(members, &sets, &mapped) {
            let value: BigDecimal = facts.iter().filter_map(|fact| number(fact)).sum();
            sums.entry(concept)
                .and_modify(|first| {
                    if first.as_ref().is_some_and(|first| first.value != value) {
                        *first = None;
                    }
                })
                .or_insert_with(|| {
                    Some(LineSum {
                        rule: AXIS_RULES[*rank].1,
                        value: value.clone(),
                        facts,
                    })
                });
        }
    }
    sums
}

/// Returns the one set of lines of each member that reports the revenue, or `None` if the members do
/// not add up to `total` or if a member has no set or several sets.
fn line_sets<'a, 'm>(
    total: &AsIsFact,
    members: &BTreeMap<&'m str, Lines<'a>>,
    mapped: &MappedConcepts<'_>,
    registry: &Registry<'_>,
) -> Option<BTreeMap<&'m str, BTreeSet<&'a ConceptName>>> {
    let revenues: Vec<(&str, &BigDecimal, &Lines<'_>)> = members
        .iter()
        .filter_map(|(member, lines)| Some((*member, lines.get(&total.concept)?, lines)))
        .map(|(member, revenue, lines)| Some((member, revenue.value?, lines)))
        .collect::<Option<_>>()?;
    let sum: BigDecimal = revenues.iter().map(|(_, revenue, _)| *revenue).sum();
    let covers = revenues.len() >= 2 && number(total) == Some(&sum);
    if !covers {
        return None;
    }
    revenues
        .into_iter()
        .map(|(member, revenue, lines)| {
            let lines: Vec<(&ConceptName, &BigDecimal)> = lines
                .iter()
                .filter(|(concept, _)| mapped.allows(concept, registry))
                .map(|(concept, line)| Some((*concept, line.value?)))
                .filter(|line| line.is_none_or(|(_, value)| value.is_positive() && value < revenue))
                .collect::<Option<_>>()?;
            only_set(lines, revenue).map(|set| (member, set))
        })
        .collect()
}

/// Returns the concepts of the one set of at least two of `lines` that adds up to `total`, or `None` if
/// no set or more than one set does, or if `lines` holds more than [`MAX_LINES`].
fn only_set<'a>(
    mut lines: Vec<(&'a ConceptName, &BigDecimal)>,
    total: &BigDecimal,
) -> Option<BTreeSet<&'a ConceptName>> {
    if lines.len() > MAX_LINES {
        return None;
    }
    // Each value is above zero, so a branch ends when it passes the total or can no longer reach it.
    lines.sort_by(|(_, left), (_, right)| right.cmp(left));
    let mut sets = Vec::new();
    collect_sets(&lines, total, &mut Vec::new(), &mut sets);
    match sets.as_slice() {
        [set] => Some(set.iter().copied().collect()),
        _ => None,
    }
}

/// Adds each set of `lines` that adds up to `rest`, with the lines of `chosen` before it, to `sets`. It
/// stops after two sets.
fn collect_sets<'a>(
    lines: &[(&'a ConceptName, &BigDecimal)],
    rest: &BigDecimal,
    chosen: &mut Vec<&'a ConceptName>,
    sets: &mut Vec<Vec<&'a ConceptName>>,
) {
    if rest.is_zero() {
        if chosen.len() >= 2 {
            sets.push(chosen.clone());
        }
        return;
    }
    let reachable: BigDecimal = lines.iter().map(|(_, value)| *value).sum();
    let Some(((concept, value), others)) = lines.split_first() else {
        return;
    };
    if sets.len() > 1 || &reachable < rest {
        return;
    }
    if *value <= rest {
        chosen.push(concept);
        collect_sets(others, &(rest - *value), chosen, sets);
        chosen.pop();
    }
    collect_sets(others, rest, chosen, sets);
}

/// Returns the facts of each concept in a set of `sets` that the rule can give, sorted by member. Leaves
/// out a concept if the set of a member lacks it, and [`reports_line`] or [`holds_relative`] is true for
/// this member. Also leaves out a concept if [`holds_another_part`] is true for the set of a member.
fn sums_of_sets<'a>(
    members: &BTreeMap<&str, Lines<'a>>,
    sets: &BTreeMap<&str, BTreeSet<&'a ConceptName>>,
    mapped: &MappedConcepts<'_>,
) -> BTreeMap<&'a ConceptName, Vec<&'a AsIsFact>> {
    let concepts: BTreeSet<&ConceptName> = sets.values().flatten().copied().collect();
    concepts
        .into_iter()
        .filter(|concept| mapped.gives(concept))
        .filter_map(|concept| {
            let mut facts = Vec::new();
            for (member, set) in sets {
                let lines = members.get(member)?;
                if set.contains(concept) {
                    if holds_another_part(set, concept, mapped) {
                        return None;
                    }
                    facts.push(lines.get(concept)?.fact);
                } else if mapped.aliases_of(concept).any(|alias| {
                    reports_line(lines, alias) || holds_relative(lines, set, alias, mapped.plugin)
                }) {
                    return None;
                }
            }
            Some((concept, facts))
        })
        .collect()
}

/// Returns `true` if `set` holds, next to `concept`, another alias of it, or a concept above or below one
/// of its aliases in the calculation tree. The lines of a set do not overlap, so that line holds another
/// part of the amount.
fn holds_another_part(
    set: &BTreeSet<&ConceptName>,
    concept: &ConceptName,
    mapped: &MappedConcepts<'_>,
) -> bool {
    let tree = mapped.plugin.calculation_tree();
    mapped.aliases_of(concept).any(|alias| {
        let below = tree.below(alias);
        set.iter().any(|&line| {
            line != concept
                && (line == alias || below.contains(line) || tree.below(line).contains(alias))
        })
    })
}

/// Returns `true` if `lines` holds a conflict or a value other than zero for `concept`.
fn reports_line(lines: &Lines<'_>, concept: &ConceptName) -> bool {
    lines
        .get(concept)
        .is_some_and(|line| line.value.is_none_or(|value| !value.is_zero()))
}

/// Returns `true` if `lines` reports a concept below `concept` in the calculation tree, or if `set` holds
/// a concept above it, such as a total that can hold an amount of `concept`. The revenue is above every
/// line, so a concept above counts only in the set.
fn holds_relative(
    lines: &Lines<'_>,
    set: &BTreeSet<&ConceptName>,
    concept: &ConceptName,
    plugin: &dyn Taxonomy,
) -> bool {
    let tree = plugin.calculation_tree();
    let below = tree.below(concept);
    below.iter().any(|part| reports_line(lines, part))
        || set.iter().any(|line| tree.below(line).contains(concept))
}

/// Returns one candidate per line of revenue with a sum. Two aliases of one line have a sum only on
/// different axes. If the sums differ, the line gets no candidate. If they are equal, the first alias
/// decides, and an extension concept comes last.
fn line_candidates(
    total: &AsIsFact,
    sums: &BTreeMap<&ConceptName, Option<LineSum<'_>>>,
    plugin: &dyn Taxonomy,
) -> Vec<Candidate> {
    if sums.is_empty() {
        return Vec::new();
    }
    let lines = given_lines();
    let extensions = extensions_for(total, plugin, &lines);
    plugin
        .aliases()
        .iter()
        .filter(|aliases| lines.contains(&aliases.element))
        .filter_map(|aliases| {
            let extensions = extensions_of(&extensions, aliases.element);
            let mut found = aliases
                .concepts
                .iter()
                .map(|concept| (concept, None))
                .chain(extensions.map(|extension| (&extension.concept, Some(extension.rule))))
                .filter_map(|(concept, rule)| Some((concept, rule, sums.get(concept)?.as_ref())));
            let (concept, extension_rule, sum) = found.next()?;
            let sum = sum?;
            if found.any(|(_, _, other)| other.is_none_or(|other| other.value != sum.value)) {
                return None;
            }
            Some(Candidate {
                source: total.source.clone(),
                entity: total.context.entity.clone(),
                concept: aliases.element,
                period: total.context.period,
                unit: total.unit.clone()?,
                dimensions: Dimensions::default(),
                value: CandidateValue::Reported {
                    value: sum.value.clone(),
                    decimals: lowest_decimals(&sum.facts),
                    confidence: Confidence::Computed,
                },
                rule: extension_rule.cloned().unwrap_or_else(|| {
                    RuleId::from_str(sum.rule).expect(
                        "Given a hardcoded rule ID in the documented form, the parse should always succeed",
                    )
                }),
                release: plugin.release().clone(),
                inputs: sum.facts.iter().map(|fact| fact.key()).collect(),
                scope: aliases.scope_of(concept),
            })
        })
        .collect()
}

/// Returns the lowest precision of `facts`, or `None` if one of them has none.
pub(super) fn lowest_decimals(facts: &[&AsIsFact]) -> Option<Decimals> {
    let decimals: Option<Vec<Decimals>> = facts.iter().map(|fact| fact.decimals).collect();
    decimals?.into_iter().min()
}

/// Returns the lines of revenue that the rule can give. A closed group derives its one missing line from the
/// revenue, so a sum is no better there.
fn given_lines() -> BTreeSet<CanonicalElementKind> {
    revenue_lines(|group| !group.closed)
}

/// Returns the standard concepts in each group that `keep` accepts and whose parent is the revenue, in any
/// template.
fn revenue_lines(keep: impl Fn(&Group) -> bool) -> BTreeSet<CanonicalElementKind> {
    let names: BTreeSet<GroupName> = groups()
        .chain(bank_groups())
        .chain(insurer_groups())
        .filter(|group| group.parent == TOTAL && keep(group))
        .map(|group| group.name)
        .collect();
    placements()
        .filter(|(_, placement)| {
            matches!(placement, Placement::Child { group, .. } if names.contains(group))
        })
        .map(|(concept, _)| concept)
        .collect()
}

/// An approved extension concept of the company, with the name that it has in this filing.
struct Extension<'a> {
    element: CanonicalElementKind,
    concept: ConceptName,
    rule: &'a RuleId,
}

/// The concepts of the alias lists of one plug-in, split by what they mean for the revenue.
struct MappedConcepts<'a> {
    plugin: &'a dyn Taxonomy,
    /// The approved extension concepts of each line of revenue that the rule can give.
    extensions: Vec<Extension<'a>>,
    /// The aliases of each line of revenue, the parts of the revenue, and its aliases that need the segment check.
    lines: BTreeSet<&'a ConceptName>,
    /// The aliases of each line of revenue that the rule can give.
    given: BTreeSet<&'a ConceptName>,
    /// The aliases of the revenue, and every alias and part of the other standard concepts.
    others: BTreeSet<&'a ConceptName>,
}

impl<'a> MappedConcepts<'a> {
    /// Splits the concepts of `plugin`, with the extension concepts for the entity and the filing of
    /// `total`.
    fn of(plugin: &'a dyn Taxonomy, total: &AsIsFact) -> Self {
        let revenue_lines = revenue_lines(|_| true);
        let mut lines = BTreeSet::new();
        let mut others = BTreeSet::new();
        let given_lines = given_lines();
        let given = plugin
            .aliases()
            .iter()
            .filter(|aliases| given_lines.contains(&aliases.element))
            .flat_map(|aliases| &aliases.concepts)
            .collect();
        let extensions = extensions_for(total, plugin, &given_lines);
        for aliases in plugin.aliases() {
            let parts = aliases.parts.iter().flat_map(|parts| &parts.parts);
            if aliases.element == TOTAL {
                lines.extend(parts);
                // A filer can report an alias that needs the segment check for one line only.
                let checked = aliases
                    .parts
                    .iter()
                    .flat_map(|parts| &parts.parts_checked_for_segments);
                lines.extend(checked);
                others.extend(&aliases.concepts);
            } else if revenue_lines.contains(&aliases.element) {
                lines.extend(&aliases.concepts);
            } else {
                others.extend(aliases.concepts.iter().chain(parts));
            }
        }
        Self {
            plugin,
            extensions,
            lines,
            given,
            others,
        }
    }

    /// Returns `true` if the rule can give a sum of `concept`.
    fn gives(&self, concept: &ConceptName) -> bool {
        self.given.contains(concept)
            || self
                .extensions
                .iter()
                .any(|extension| extension.concept == *concept)
    }

    /// Returns `concept`, and each other alias and extension concept of its standard concepts.
    fn aliases_of<'c>(&'c self, concept: &'c ConceptName) -> impl Iterator<Item = &'c ConceptName> {
        let others = self
            .plugin
            .aliases()
            .iter()
            .filter(move |aliases| {
                aliases.concepts.contains(concept)
                    || extensions_of(&self.extensions, aliases.element)
                        .any(|extension| extension.concept == *concept)
            })
            .flat_map(|aliases| {
                let extensions = extensions_of(&self.extensions, aliases.element);
                aliases
                    .concepts
                    .iter()
                    .chain(extensions.map(|extension| &extension.concept))
            });
        std::iter::once(concept).chain(others)
    }

    /// Returns `true` if `concept` can be a line of a member, as [`add_line_sums`] says.
    fn allows(&self, concept: &ConceptName, registry: &Registry<'_>) -> bool {
        self.lines.contains(concept)
            || (!self.others.contains(concept)
                && registry.resolver(concept.family()).is_none_or(|plugin| {
                    plugin
                        .element(concept)
                        .is_some_and(|element| element.balance != Some(Balance::Debit))
                }))
    }
}

/// Returns the approved extension concepts of `lines` for the entity of `total`, with their names in the
/// filing of `total`.
fn extensions_for<'a>(
    total: &AsIsFact,
    plugin: &'a dyn Taxonomy,
    lines: &BTreeSet<CanonicalElementKind>,
) -> Vec<Extension<'a>> {
    plugin
        .aliases()
        .iter()
        .filter(|aliases| lines.contains(&aliases.element))
        .flat_map(|aliases| {
            aliases
                .extensions
                .iter()
                .map(|alias| (aliases.element, alias))
        })
        .filter(|(_, alias)| alias.entity == total.context.entity)
        .map(|(element, alias)| Extension {
            element,
            concept: extension_concept(&total.source.filing, &alias.local_name),
            rule: &alias.rule,
        })
        .collect()
}

/// Returns the extension concepts of `element` in `extensions`.
fn extensions_of<'e, 'a>(
    extensions: &'e [Extension<'a>],
    element: CanonicalElementKind,
) -> impl Iterator<Item = &'e Extension<'a>> {
    extensions
        .iter()
        .filter(move |extension| extension.element == element)
}

/// Returns the name of the extension concept `local_name` in `filing`. The filing ID is its family.
fn extension_concept(filing: &FilingId, local_name: &str) -> ConceptName {
    NamespaceFamily::new(filing.to_string())
        .and_then(|family| ConceptName::new(family, local_name))
        .expect("Given a filing ID and a name of the plug-in, the creation should always succeed")
}

/// Returns the number of `fact`, or `None` for a text.
const fn number(fact: &AsIsFact) -> Option<&BigDecimal> {
    match &fact.value {
        FactValue::Numeric(value) => Some(value),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::alias::resolve_aliases;
    use crate::core::dedup::more_precise;
    use crate::core::taxonomy::registry::Plugin;
    use crate::tests::fixtures::sample_fact::{date, fact, source};
    use crate::us_gaap::UsGaap;

    /// One value in million USD: the axis and member, or `None` for the company, the concept, and the
    /// number. A concept with a prefix is an extension concept.
    type Row<'a> = (Option<(&'a str, &'a str)>, &'a str, i64);

    const INSURANCE: Option<(&str, &str)> = Some(("ProductOrService", "InsuranceAndOther"));
    const RAILROAD: Option<(&str, &str)> = Some(("ProductOrService", "RailroadUtilitiesAndEnergy"));

    /// The revenue of Berkshire Hathaway for 2025, without the leases of the insurance group. The
    /// company tags every line except the premiums with a concept of its own.
    const BERKSHIRE: [Row<'_>; 9] = [
        (None, "Revenues", 361_410),
        (INSURANCE, "Revenues", 311_687),
        (INSURANCE, "PremiumsEarnedNet", 88_902),
        (INSURANCE, "brka:SalesAndServiceRevenue", 199_524),
        (
            INSURANCE,
            "brka:InvestmentIncomeInterestDividendAndOther",
            23_261,
        ),
        (RAILROAD, "Revenues", 49_723),
        (RAILROAD, "brka:RailroadTransportationRevenues", 23_330),
        (RAILROAD, "brka:UtilityAndEnergyOperatingRevenues", 21_856),
        (RAILROAD, "brka:ServiceRevenuesAndOtherIncome", 4_537),
    ];

    fn as_is_facts(rows: &[Row<'_>]) -> Vec<AsIsFact> {
        let filing = source("0001193125-26-083899", date(2026, 3, 2));
        rows.iter()
            .map(|(pair, concept, value)| {
                let (prefix, name) = concept.split_once(':').unwrap_or(("us-gaap", concept));
                let mut row = fact(&filing, name, &format!("{value}000000"));
                let family = NamespaceFamily::new(prefix)
                    .expect("Given a hardcoded prefix, the creation should always succeed");
                row.concept = ConceptName::new(family, name)
                    .expect("Given a hardcoded local name, the creation should always succeed");
                row.context.dimensions = Dimensions::new(*pair)
                    .expect("Given at most one hardcoded pair, the creation should always succeed");
                row
            })
            .collect()
    }

    /// Returns the name, the rule, and the value of each candidate that [`add_line_sums`] adds.
    fn added_candidates(facts: &[AsIsFact]) -> Vec<String> {
        let us_gaap = UsGaap::new();
        let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&us_gaap)])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let copies = more_precise(facts);
        let resolved = resolve_aliases(&copies, &registry);
        let known = resolved.candidates.len();
        add_line_sums(resolved, &copies, &registry).candidates[known..]
            .iter()
            .map(|candidate| {
                let CandidateValue::Reported { value, .. } = &candidate.value else {
                    panic!("Given a line sum, the candidate should always hold a value")
                };
                format!("{} {} {value}", candidate.concept.name(), candidate.rule)
            })
            .collect()
    }

    #[test]
    fn should_give_the_premiums_when_only_one_member_reports_them() {
        let facts = as_is_facts(&BERKSHIRE);

        let expected_result = vec!["PremiumsEarned core/line-sum/product@1 88902000000".to_owned()];

        let result = added_candidates(&facts);

        assert_eq!(result, expected_result);
    }

    /// The rows of [`BERKSHIRE`] as filed by the entity `cik`. The extension concepts have the ID of
    /// the filing as family, as the parsers write it.
    fn filed_by(cik: &str, rows: &[Row<'_>]) -> Vec<AsIsFact> {
        let mut facts = as_is_facts(rows);
        for fact in &mut facts {
            fact.context.entity = EntityId::new("http://www.sec.gov/CIK", cik)
                .expect("Given a hardcoded scheme and ID, the creation should always succeed");
            if fact.concept.family().as_str() == "brka" {
                let family = NamespaceFamily::new("sec:0001193125-26-083899")
                    .expect("Given a hardcoded filing ID, the creation should always succeed");
                fact.concept = ConceptName::new(family, fact.concept.local_name())
                    .expect("Given a hardcoded local name, the creation should always succeed");
            }
        }
        facts
    }

    #[test]
    fn should_give_the_investment_income_when_berkshire_hathaway_files_its_approved_extension() {
        let facts = filed_by("0001067983", &BERKSHIRE);

        let expected_result = vec![
            "PremiumsEarned core/line-sum/product@1 88902000000".to_owned(),
            "NetInvestmentIncome us-gaap/extension/net-investment-income@1 23261000000".to_owned(),
        ];

        let result = added_candidates(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_investment_income_when_another_company_files_the_same_extension() {
        let facts = filed_by("0000000001", &BERKSHIRE);

        let expected_result = vec!["PremiumsEarned core/line-sum/product@1 88902000000".to_owned()];

        let result = added_candidates(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_investment_income_when_the_extension_has_another_name() {
        let mut rows = BERKSHIRE;
        rows[4].1 = "brka:InvestmentIncomeAndOther";
        let facts = filed_by("0001067983", &rows);

        let expected_result = vec!["PremiumsEarned core/line-sum/product@1 88902000000".to_owned()];

        let result = added_candidates(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_investment_income_when_the_lines_of_a_member_miss_its_revenue() {
        let mut rows = BERKSHIRE;
        rows[4].2 += 1;
        let facts = filed_by("0001067983", &rows);

        let expected_result: Vec<String> = Vec::new();

        let result = added_candidates(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_investment_income_when_one_member_uses_the_extension_and_the_standard_concept()
     {
        let mut rows = BERKSHIRE.to_vec();
        rows[4].2 = 20_261;
        rows.push((INSURANCE, "NetInvestmentIncome", 3_000));
        let facts = filed_by("0001067983", &rows);

        let expected_result = vec!["PremiumsEarned core/line-sum/product@1 88902000000".to_owned()];

        let result = added_candidates(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_investment_income_when_the_set_holds_a_part_of_it() {
        let mut rows = BERKSHIRE.to_vec();
        rows[4].2 = 20_261;
        rows.push((INSURANCE, "InvestmentIncomeInterestAndDividend", 3_000));
        let facts = filed_by("0001067983", &rows);

        let expected_result = vec!["PremiumsEarned core/line-sum/product@1 88902000000".to_owned()];

        let result = added_candidates(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_premiums_when_the_set_also_holds_a_total_above_them() {
        let rows = [
            (None, "Revenues", 150),
            (INSURANCE, "Revenues", 100),
            (INSURANCE, "PremiumsEarnedNet", 60),
            (INSURANCE, "NoninterestIncome", 40),
            (RAILROAD, "Revenues", 50),
            (RAILROAD, "brka:Freight", 30),
            (RAILROAD, "brka:OtherFees", 20),
        ];
        let facts = as_is_facts(&rows);

        let expected_result: Vec<String> = Vec::new();

        let result = added_candidates(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_axis_of_the_first_alias_when_two_aliases_give_the_same_sum() {
        let us = Some(("Geographical", "US"));
        let non_us = Some(("Geographical", "NonUs"));
        let mut rows = BERKSHIRE.to_vec();
        rows[4].1 = "NetInvestmentIncome";
        rows.extend([
            (us, "Revenues", 300_000),
            (us, "InvestmentIncomeNet", 23_261),
            (us, "brka:OtherFees", 276_739),
            (non_us, "Revenues", 61_410),
            (non_us, "brka:Freight", 61_000),
            (non_us, "brka:OtherFees", 410),
        ]);
        let facts = as_is_facts(&rows);

        let expected_result = vec![
            "PremiumsEarned core/line-sum/product@1 88902000000".to_owned(),
            "NetInvestmentIncome core/line-sum/product@1 23261000000".to_owned(),
        ];

        let result = added_candidates(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_investment_income_when_two_axes_give_different_sums_of_two_aliases() {
        let us = Some(("Geographical", "US"));
        let non_us = Some(("Geographical", "NonUs"));
        let mut rows = BERKSHIRE.to_vec();
        rows.extend([
            (us, "Revenues", 300_000),
            (us, "NetInvestmentIncome", 20_000),
            (us, "brka:OtherFees", 280_000),
            (non_us, "Revenues", 61_410),
            (non_us, "brka:Freight", 61_000),
            (non_us, "brka:OtherFees", 410),
        ]);
        let facts = filed_by("0001067983", &rows);

        let expected_result = vec!["PremiumsEarned core/line-sum/product@1 88902000000".to_owned()];

        let result = added_candidates(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_investment_income_when_the_members_use_the_extension_and_the_standard_concept()
     {
        let mut rows = BERKSHIRE;
        rows[8].1 = "NetInvestmentIncome";
        let facts = filed_by("0001067983", &rows);

        let expected_result = vec!["PremiumsEarned core/line-sum/product@1 88902000000".to_owned()];

        let result = added_candidates(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_the_premiums_when_two_members_report_them() {
        let rows = [
            (None, "Revenues", 150),
            (INSURANCE, "Revenues", 100),
            (INSURANCE, "PremiumsEarnedNet", 90),
            (INSURANCE, "brka:OtherFees", 10),
            (RAILROAD, "Revenues", 50),
            (RAILROAD, "PremiumsEarnedNet", 20),
            (RAILROAD, "brka:Freight", 30),
        ];

        let expected_result = vec!["PremiumsEarned core/line-sum/product@1 110000000".to_owned()];

        let result = added_candidates(&as_is_facts(&rows));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_sum_when_the_filing_reports_the_line_of_the_company() {
        let mut rows = BERKSHIRE.to_vec();
        rows.push((None, "PremiumsEarnedNet", 88_900));

        let expected_result: Vec<String> = Vec::new();

        let result = added_candidates(&as_is_facts(&rows));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_sum_when_the_members_miss_the_revenue_of_the_company() {
        let mut rows = BERKSHIRE;
        rows[0].2 += 1;

        let expected_result: Vec<String> = Vec::new();

        let result = added_candidates(&as_is_facts(&rows));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_sum_when_only_one_member_reports_the_revenue() {
        let rows = [
            (None, "Revenues", 100),
            (INSURANCE, "Revenues", 100),
            (INSURANCE, "PremiumsEarnedNet", 90),
            (INSURANCE, "brka:OtherFees", 10),
        ];

        let expected_result: Vec<String> = Vec::new();

        let result = added_candidates(&as_is_facts(&rows));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_sum_when_the_lines_of_one_member_miss_its_revenue() {
        let mut rows = BERKSHIRE;
        rows[8].2 += 1;

        let expected_result: Vec<String> = Vec::new();

        let result = added_candidates(&as_is_facts(&rows));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_sum_when_two_sets_of_lines_add_up_to_the_revenue_of_a_member() {
        let mut rows = BERKSHIRE.to_vec();
        rows.push((RAILROAD, "brka:FreightAndOther", 27_867));

        let expected_result: Vec<String> = Vec::new();

        let result = added_candidates(&as_is_facts(&rows));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_sum_when_a_member_reports_the_line_outside_its_set() {
        let mut rows = BERKSHIRE.to_vec();
        rows.push((RAILROAD, "PremiumsEarnedNet", 7));

        let expected_result: Vec<String> = Vec::new();

        let result = added_candidates(&as_is_facts(&rows));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_premiums_when_a_member_reports_them_as_zero() {
        let mut rows = BERKSHIRE.to_vec();
        rows.push((RAILROAD, "PremiumsEarnedNet", 0));

        let expected_result = vec!["PremiumsEarned core/line-sum/product@1 88902000000".to_owned()];

        let result = added_candidates(&as_is_facts(&rows));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_sum_when_a_cost_and_the_operating_income_add_up_to_the_revenue_of_a_member() {
        let rows = [
            (None, "Revenues", 150),
            (INSURANCE, "Revenues", 100),
            (INSURANCE, "PremiumsEarnedNet", 90),
            (INSURANCE, "brka:OtherFees", 10),
            (RAILROAD, "Revenues", 50),
            (RAILROAD, "brka:SegmentExpenses", 40),
            (RAILROAD, "OperatingIncomeLoss", 10),
        ];

        let expected_result: Vec<String> = Vec::new();

        let result = added_candidates(&as_is_facts(&rows));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_sum_when_a_line_of_the_set_has_a_debit_balance() {
        let rows = [
            (None, "Revenues", 150),
            (INSURANCE, "Revenues", 100),
            (INSURANCE, "PremiumsEarnedNet", 90),
            (INSURANCE, "brka:OtherFees", 10),
            (RAILROAD, "Revenues", 50),
            (RAILROAD, "AdvertisingExpense", 40),
            (RAILROAD, "brka:SegmentProfit", 10),
        ];

        let expected_result: Vec<String> = Vec::new();

        let result = added_candidates(&as_is_facts(&rows));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_sum_when_a_conflict_blocks_the_revenue_of_a_member() {
        let mut facts = as_is_facts(&BERKSHIRE);
        let mut copy = as_is_facts(&[(RAILROAD, "Revenues", 60_000)]).remove(0);
        copy.copy_rank = 1;
        facts.push(copy);

        let expected_result: Vec<String> = Vec::new();

        let result = added_candidates(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_sum_when_two_axes_give_different_sums() {
        let mut rows = BERKSHIRE.to_vec();
        rows.extend([
            (Some(("Geographical", "US")), "Revenues", 300_000),
            (Some(("Geographical", "US")), "PremiumsEarnedNet", 80_000),
            (Some(("Geographical", "US")), "brka:OtherFees", 220_000),
            (Some(("Geographical", "NonUs")), "Revenues", 61_410),
            (Some(("Geographical", "NonUs")), "brka:Freight", 61_000),
            (Some(("Geographical", "NonUs")), "brka:OtherFees", 410),
        ]);

        let expected_result: Vec<String> = Vec::new();

        let result = added_candidates(&as_is_facts(&rows));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_first_axis_when_two_axes_give_the_same_sum() {
        let mut rows = BERKSHIRE.to_vec();
        rows.extend([
            (Some(("Geographical", "US")), "Revenues", 300_000),
            (Some(("Geographical", "US")), "PremiumsEarnedNet", 88_902),
            (Some(("Geographical", "US")), "brka:OtherFees", 211_098),
            (Some(("Geographical", "NonUs")), "Revenues", 61_410),
            (Some(("Geographical", "NonUs")), "brka:Freight", 61_000),
            (Some(("Geographical", "NonUs")), "brka:OtherFees", 410),
        ]);

        let expected_result =
            vec!["PremiumsEarned core/line-sum/geography@1 88902000000".to_owned()];

        let result = added_candidates(&as_is_facts(&rows));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_sum_when_a_member_has_more_lines_than_the_search_reads() {
        let names: Vec<String> = (0..14).map(|index| format!("brka:Line{index}")).collect();
        let mut rows = BERKSHIRE.to_vec();
        // No set holds one of these lines, because no line has the value of the rest, 1.
        rows.extend(names.iter().map(|name| (RAILROAD, name.as_str(), 49_722)));

        let expected_result: Vec<String> = Vec::new();

        let result = added_candidates(&as_is_facts(&rows));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_summed_facts_as_inputs_when_the_line_gets_a_sum() {
        let us_gaap = UsGaap::new();
        let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&us_gaap)])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let facts = as_is_facts(&BERKSHIRE);
        let copies = more_precise(&facts);
        let resolved = resolve_aliases(&copies, &registry);

        let expected_result = Some(vec![facts[2].key()]);

        let result = add_line_sums(resolved, &copies, &registry)
            .candidates
            .pop()
            .map(|candidate| candidate.inputs);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_sum_when_a_cost_and_the_net_income_add_up_to_the_revenue_of_a_member() {
        let rows = [
            (None, "Revenues", 150),
            (INSURANCE, "Revenues", 100),
            (INSURANCE, "PremiumsEarnedNet", 90),
            (INSURANCE, "brka:OtherFees", 10),
            (RAILROAD, "Revenues", 50),
            (RAILROAD, "brka:SegmentExpenses", 40),
            (RAILROAD, "NetIncomeLoss", 10),
        ];

        let expected_result: Vec<String> = Vec::new();

        let result = added_candidates(&as_is_facts(&rows));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_sum_when_a_cost_and_the_pretax_income_add_up_to_the_revenue_of_a_member() {
        let rows = [
            (None, "Revenues", 150),
            (INSURANCE, "Revenues", 100),
            (INSURANCE, "PremiumsEarnedNet", 90),
            (INSURANCE, "brka:OtherFees", 10),
            (RAILROAD, "Revenues", 50),
            (RAILROAD, "brka:SegmentExpenses", 40),
            (
                RAILROAD,
                "IncomeLossFromContinuingOperationsBeforeIncomeTaxesMinorityInterestAndIncomeLossFromEquityMethodInvestments",
                10,
            ),
        ];

        let expected_result: Vec<String> = Vec::new();

        let result = added_candidates(&as_is_facts(&rows));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_investment_income_when_the_members_report_it_under_two_aliases() {
        let rows = [
            (None, "Revenues", 150),
            (INSURANCE, "Revenues", 100),
            (INSURANCE, "PremiumsEarnedNet", 70),
            (INSURANCE, "NetInvestmentIncome", 30),
            (RAILROAD, "Revenues", 50),
            (RAILROAD, "brka:Freight", 30),
            (RAILROAD, "InvestmentIncomeNet", 20),
        ];

        let expected_result = vec!["PremiumsEarned core/line-sum/product@1 70000000".to_owned()];

        let result = added_candidates(&as_is_facts(&rows));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_both_lines_when_a_member_reports_the_customer_revenue() {
        let rows = [
            (None, "Revenues", 150),
            (INSURANCE, "Revenues", 100),
            (INSURANCE, "PremiumsEarnedNet", 90),
            (INSURANCE, "brka:OtherFees", 10),
            (RAILROAD, "Revenues", 50),
            (
                RAILROAD,
                "RevenueFromContractWithCustomerExcludingAssessedTax",
                40,
            ),
            (RAILROAD, "OperatingLeaseLeaseIncome", 10),
        ];

        let expected_result = vec![
            "PremiumsEarned core/line-sum/product@1 90000000".to_owned(),
            "CustomerRevenue core/line-sum/product@1 40000000".to_owned(),
        ];

        let result = added_candidates(&as_is_facts(&rows));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_segment_rule_when_the_members_are_business_segments() {
        let rows = [
            (None, "Revenues", 150),
            (Some(("BusinessSegments", "Geico")), "Revenues", 100),
            (Some(("BusinessSegments", "Geico")), "PremiumsEarnedNet", 90),
            (Some(("BusinessSegments", "Geico")), "brka:OtherFees", 10),
            (Some(("BusinessSegments", "Bnsf")), "Revenues", 50),
            (Some(("BusinessSegments", "Bnsf")), "brka:Freight", 30),
            (Some(("BusinessSegments", "Bnsf")), "brka:OtherFees", 20),
        ];

        let expected_result =
            vec!["PremiumsEarned core/line-sum/business-segment@1 90000000".to_owned()];

        let result = added_candidates(&as_is_facts(&rows));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_sum_when_a_conflict_blocks_the_line_of_the_company() {
        let mut rows = BERKSHIRE.to_vec();
        rows.push((None, "PremiumsEarnedNet", 7));
        let mut facts = as_is_facts(&rows);
        let mut copy = as_is_facts(&[(None, "PremiumsEarnedNet", 9)]).remove(0);
        copy.copy_rank = 1;
        facts.push(copy);

        let expected_result: Vec<String> = Vec::new();

        let result = added_candidates(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_sum_when_a_conflict_blocks_a_line_of_a_member() {
        let mut rows = BERKSHIRE.to_vec();
        rows.push((RAILROAD, "brka:FreightAndOther", 7));
        let mut facts = as_is_facts(&rows);
        let mut copy = as_is_facts(&[(RAILROAD, "brka:FreightAndOther", 9)]).remove(0);
        copy.copy_rank = 1;
        facts.push(copy);

        let expected_result: Vec<String> = Vec::new();

        let result = added_candidates(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_decimals_when_one_of_two_summed_facts_has_none() {
        let us_gaap = UsGaap::new();
        let registry = Registry::with_plugins(vec![Plugin::WithSegmentAxes(&us_gaap)])
            .expect("Given one plug-in with distinct families, the registry should always start");
        let mut facts = as_is_facts(&[
            (None, "Revenues", 150),
            (INSURANCE, "Revenues", 100),
            (INSURANCE, "PremiumsEarnedNet", 90),
            (INSURANCE, "brka:OtherFees", 10),
            (RAILROAD, "Revenues", 50),
            (RAILROAD, "PremiumsEarnedNet", 20),
            (RAILROAD, "brka:Freight", 30),
        ]);
        facts[2].decimals = None;
        let copies = more_precise(&facts);
        let resolved = resolve_aliases(&copies, &registry);

        let expected_result = Some(CandidateValue::Reported {
            value: BigDecimal::from(110_000_000),
            decimals: None,
            confidence: Confidence::Computed,
        });

        let result = add_line_sums(resolved, &copies, &registry)
            .candidates
            .pop()
            .map(|candidate| candidate.value);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_noninterest_income_when_its_closed_group_can_derive_it() {
        let rows = [
            (None, "Revenues", 150),
            (None, "InterestIncomeExpenseNet", 60),
            (INSURANCE, "Revenues", 100),
            (INSURANCE, "InterestIncomeExpenseNet", 60),
            (INSURANCE, "NoninterestIncome", 40),
            (RAILROAD, "Revenues", 50),
            (RAILROAD, "brka:AdvisoryFees", 30),
            (RAILROAD, "brka:TradingGains", 20),
        ];

        let expected_result: Vec<String> = Vec::new();

        let result = added_candidates(&as_is_facts(&rows));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_sum_when_a_removed_cost_and_profit_add_up_to_the_revenue_of_a_member() {
        let rows = [
            (None, "Revenues", 150),
            (INSURANCE, "Revenues", 100),
            (INSURANCE, "PremiumsEarnedNet", 90),
            (INSURANCE, "brka:OtherFees", 10),
            (RAILROAD, "Revenues", 50),
            (RAILROAD, "CostOfGoodsSold", 40),
            (
                RAILROAD,
                "SegmentReportingInformationOperatingIncomeLoss",
                10,
            ),
        ];

        let expected_result: Vec<String> = Vec::new();

        let result = added_candidates(&as_is_facts(&rows));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_premiums_when_a_member_reports_a_removed_part_of_the_revenue() {
        let rows = [
            (None, "Revenues", 150),
            (INSURANCE, "Revenues", 100),
            (INSURANCE, "PremiumsEarnedNet", 90),
            (INSURANCE, "brka:OtherFees", 10),
            (RAILROAD, "Revenues", 50),
            (RAILROAD, "SalesRevenueGoodsNet", 30),
            (RAILROAD, "SalesRevenueServicesNet", 20),
        ];

        let expected_result = vec!["PremiumsEarned core/line-sum/product@1 90000000".to_owned()];

        let result = added_candidates(&as_is_facts(&rows));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_premiums_when_a_member_reports_the_total_of_a_utility_for_one_line() {
        let rows = [
            (None, "Revenues", 150),
            (INSURANCE, "Revenues", 100),
            (INSURANCE, "PremiumsEarnedNet", 90),
            (INSURANCE, "brka:OtherFees", 10),
            (RAILROAD, "Revenues", 50),
            (RAILROAD, "RegulatedAndUnregulatedOperatingRevenue", 30),
            (RAILROAD, "brka:Freight", 20),
        ];

        let expected_result = vec!["PremiumsEarned core/line-sum/product@1 90000000".to_owned()];

        let result = added_candidates(&as_is_facts(&rows));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_sum_when_a_member_reports_its_revenue_net_of_interest_expense() {
        let rows = [
            (None, "Revenues", 150),
            (INSURANCE, "Revenues", 100),
            (INSURANCE, "PremiumsEarnedNet", 90),
            (INSURANCE, "brka:OtherFees", 10),
            (RAILROAD, "Revenues", 50),
            (RAILROAD, "RevenuesNetOfInterestExpense", 40),
            (RAILROAD, "brka:InterestOnDebt", 10),
        ];

        let expected_result: Vec<String> = Vec::new();

        let result = added_candidates(&as_is_facts(&rows));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_the_investment_income_when_both_members_report_it() {
        let rows = [
            (None, "Revenues", 150),
            (INSURANCE, "Revenues", 100),
            (INSURANCE, "NetInvestmentIncome", 90),
            (INSURANCE, "brka:OtherFees", 10),
            (RAILROAD, "Revenues", 50),
            (RAILROAD, "NetInvestmentIncome", 20),
            (RAILROAD, "brka:Freight", 30),
        ];

        let expected_result =
            vec!["NetInvestmentIncome core/line-sum/product@1 110000000".to_owned()];

        let result = added_candidates(&as_is_facts(&rows));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_investment_income_when_a_member_reports_a_line_below_it() {
        let rows = [
            (None, "Revenues", 150),
            (INSURANCE, "Revenues", 100),
            (INSURANCE, "PremiumsEarnedNet", 70),
            (INSURANCE, "NetInvestmentIncome", 30),
            (RAILROAD, "Revenues", 50),
            (RAILROAD, "PremiumsEarnedNet", 30),
            (RAILROAD, "InsuranceInvestmentIncome", 20),
        ];

        let expected_result = vec!["PremiumsEarned core/line-sum/product@1 100000000".to_owned()];

        let result = added_candidates(&as_is_facts(&rows));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_premiums_when_a_member_reports_a_total_above_them() {
        let rows = [
            (None, "Revenues", 150),
            (INSURANCE, "Revenues", 50),
            (INSURANCE, "PremiumsEarnedNet", 30),
            (INSURANCE, "brka:OtherFees", 20),
            (RAILROAD, "Revenues", 100),
            (RAILROAD, "InterestIncomeExpenseNet", 60),
            (RAILROAD, "NoninterestIncome", 40),
        ];

        let expected_result: Vec<String> = Vec::new();

        let result = added_candidates(&as_is_facts(&rows));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_investment_income_when_a_member_reports_a_line_below_another_alias() {
        let rows = [
            (None, "Revenues", 150),
            (INSURANCE, "Revenues", 100),
            (INSURANCE, "PremiumsEarnedNet", 70),
            (INSURANCE, "NetInvestmentIncome", 30),
            (RAILROAD, "Revenues", 50),
            (RAILROAD, "brka:Freight", 30),
            (RAILROAD, "InvestmentIncomeInterestAndDividend", 20),
        ];

        let expected_result = vec!["PremiumsEarned core/line-sum/product@1 70000000".to_owned()];

        let result = added_candidates(&as_is_facts(&rows));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_premiums_when_a_member_reports_a_line_below_them_outside_its_set() {
        let rows = [
            (None, "Revenues", 150),
            (INSURANCE, "Revenues", 100),
            (INSURANCE, "PremiumsEarnedNet", 90),
            (INSURANCE, "brka:OtherFees", 10),
            (RAILROAD, "Revenues", 50),
            (RAILROAD, "brka:Freight", 30),
            (RAILROAD, "brka:Services", 20),
            (RAILROAD, "DirectPremiumsEarned", 15),
        ];

        let expected_result: Vec<String> = Vec::new();

        let result = added_candidates(&as_is_facts(&rows));

        assert_eq!(result, expected_result);
    }
}

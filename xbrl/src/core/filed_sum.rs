//! # Filed Sum
//!
//! Provides [`add_filed_sums`], which finds the lines of a standard concept in the calculation linkbase of
//! the filer. The linkbase says which lines the filer adds up to which total, its own elements included.
//!
//! The rules come from [`FiledSumRules::filed_sum_rules`], so this module names no concept of a taxonomy.

use std::cell::LazyCell;
use std::collections::{BTreeMap, BTreeSet};

use bigdecimal::{BigDecimal, One, Signed, Zero};

use super::alias::FilingCandidates;
use super::candidate::{Candidate, CandidateValue};
use super::cash_balance::closes_without;
use super::concept::ConceptName;
use super::confidence::Confidence;
use super::dedup::{Copies, numbers_agree};
use super::elements::CanonicalElementKind;
use super::fact::{AsIsFact, Decimals, Dimensions, FactValue};
use super::filing::EntityId;
use super::line_labels::LineLabels;
use super::member_total::{TotalsOfAxis, member_totals};
use super::period::Period;
use super::rule::RuleId;
use super::taxonomy::filed_sum::{FiledSumRule, FiledSumRules, LineSort};
use super::taxonomy::reference::CalculationArc;
use super::taxonomy::registry::Registry;
use super::unit::Unit;

/// Gives each duration the value of `sums`, the calculation linkbase of the filer, before the value of an
/// element.
///
/// Only values without dimensions count, with one exception. If they give no result, a line without a value
/// can take the sum of its members on one axis. The proof then shows that the members are the whole line. A total
/// never takes such a sum. In the same case, a subtotal without a value takes the value of the section total whose only
/// line it is, if its own lines give this value. If `resolved` already holds a candidate of the concept and the period,
/// the filed sum decides what happens to it:
///
/// - The two values agree: the candidate stays, and [`RuleId::confirmed`] marks its rule.
/// - They disagree, or the candidate is blocked: the filed sum replaces the candidate. A higher candidate also gives
///   way, even if a line is unclear.
/// - The filed sum has no counted line, and step 2 leaves out each input of the candidate: the zero replaces it. Step 2
///   leaves out an input by its labels, or because of the filer's own line.
/// - The filed sum has no counted line in any other case, or the filing proves none: the candidate stays as it is.
///
/// 1. **Proof.** The lines of the section must add up to its filed total. If the filing reports no total
///    of the section, or zero, the sum of the whole statement can take its place. It cannot if the total is zero and one
///    of its lines is not, because the section is then not proven. A line without a value counts as zero, and at
///    least one line needs a value. The difference can be as large as the rounding of the values. A line with a conflict
///    proves nothing. For some filers, the lines of a section total add up only without the weights of the linkbase. The filer then
///    reports each line as cash in or cash out, so the sign of the value gives the direction. Other filers do this only for some
///    of the lines that the linkbase subtracts. The lines then add up if every subtracted line lowers the cash, whatever its
///    sign. In this last sum only, a subtotal that adds up as the filer reports it keeps its weights. Both of these sums
///    need a counted line.
/// 2. **Lines.** The total of another section and the lines below it are no lines of this section. A line that is
///    not counted itself gives way to its own lines, if they add up to it. A counted line does the same if
///    its own lines split it into a counted purchase and the proceeds of a sale. A purchase that is not counted
///    also splits the counted line, if no line below the counted line is unclear or an assumed debt.
///    [`LineWords::sort_labeled`](super::taxonomy::filed_sum::LineWords::sort_labeled) then sorts each line that is
///    not zero, by its name and by `labels`, the labels of the filer.
///    If the filer itself calls a line of the statement the standard concept, a line next to it that counts only through a
///    word of [`LineWords::beside_own_total`](super::taxonomy::filed_sum::LineWords::beside_own_total) does not count.
///    Neither do the lines below it, unless the line of the filer stands there.
///    If the lines give no value and `resolved` has no candidate,
///    [`LineWords::sort_unclear`](super::taxonomy::filed_sum::LineWords::sort_unclear) also sorts the lines with an
///    unclear name. So it fills only a gap and changes no value.
///    If this also gives no value, the statement can have no section. The flows of the other sections must then give the
///    net change in cash. The value is zero if no other value of the filing shows a section or a purchase.
/// 3. **Value.** The value is the sum of the counted lines that are cash out, with the rule [`FiledSumRule::sum_rule`]. If there are none and no line is unclear, the value is zero, with the rule
///    [`FiledSumRule::none_rule`] and no inputs. Otherwise the sum gives no value.
///
/// A counted line that is cash in is a net sale. It adds nothing, and it is unclear, because it can hide a
/// purchase. If more than one sum proves the total, the one with the most lines counts. A counted line that is
/// cash out or has a conflict stops the zero if it stands below any sum of the section or of the whole statement, also
/// if that sum proves nothing.
#[must_use]
pub fn add_filed_sums(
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
    let plugins = plugins_of(sums, registry);
    if !plugins.is_empty() {
        let unweighted_arcs = LazyCell::new(|| without_weights(sums));
        let unweighted = LazyCell::new(|| FiledSums::new(&unweighted_arcs));
        let sums = FiledSums::new(sums);
        let mut places: BTreeMap<(PeriodKey, CanonicalElementKind), usize> = candidates
            .iter()
            .enumerate()
            .filter(|(_, candidate)| candidate.dimensions.is_empty())
            .map(|(place, candidate)| {
                (
                    (PeriodKey::of_candidate(candidate), candidate.concept),
                    place,
                )
            })
            .collect();
        let member_totals = member_totals(copies);
        let sorters: Vec<(&dyn FiledSumRules, LineSorter<'_>, LineSorter<'_>)> = plugins
            .iter()
            .flat_map(|plugin| plugin.filed_sum_rules().iter().map(|rule| (*plugin, rule)))
            .map(|(plugin, rule)| {
                let sorter = LineSorter::new(rule, &sums, labels);
                let gap_sorter = sorter.with_unclear_names();
                (plugin, sorter, gap_sorter)
            })
            .collect();
        for (key, values) in &values_by_period(copies) {
            let cash_out_arcs = LazyCell::new(|| without_weights_below_zero(&sums, values));
            let cash_out = LazyCell::new(|| FiledSums::new(&cash_out_arcs));
            for (plugin, sorter, gap_sorter) in &sorters {
                let rule = sorter.rule;
                let place = places.get(&(key.clone(), rule.element)).copied();
                let totals = member_totals.get(key);
                let prove = |sorter: &LineSorter<'_>| {
                    prove_lines(
                        sorter,
                        &sums,
                        &[&|| &unweighted, &|| &cash_out],
                        values,
                        totals,
                    )
                };
                let value_of = |concept| {
                    let place = *places.get(&(key.clone(), concept))?;
                    Some(&candidates[place].value)
                };
                let has_no_section = || {
                    closes_without(rule.section, value_of)
                        && !sums.show_a_section(gap_sorter, key, copies)
                };
                let Some(lines) = prove(sorter).or_else(|| {
                    // The other two proofs only fill a gap, so they change no value.
                    if place.is_some() {
                        return None;
                    }
                    prove(gap_sorter).or_else(|| has_no_section().then(Vec::new))
                }) else {
                    continue;
                };
                let sum = candidate(rule, *plugin, key, values, &lines);
                match place {
                    Some(place) if !lines.is_empty() || sorter.rules_out(&candidates[place]) => {
                        confirm_or_replace(&mut candidates[place], sum);
                    }
                    Some(_) => {}
                    None => {
                        places.insert((key.clone(), rule.element), candidates.len());
                        candidates.push(sum);
                    }
                }
            }
        }
    }
    FilingCandidates {
        candidates,
        findings,
    }
}

/// Returns the counted lines of the statement by the first proof of [`add_filed_sums`] that gives a result. `totals` are
/// the sums of the members of each axis. `signed` gives the other sums to try, in their order, if `sums` does not
/// prove the section. The rule uses the first one that proves it.
fn prove_lines<'v>(
    sorter: &LineSorter<'_>,
    sums: &FiledSums<'v>,
    signed: &[&dyn Fn() -> &'v FiledSums<'v>],
    values: &Values<'v>,
    totals: Option<&'v BTreeMap<&str, TotalsOfAxis<'v>>>,
) -> Option<Vec<Line<'v>>> {
    let rule = sorter.rule;
    counted_lines(sorter, sums, values)
        .or_else(|| counted_lines(sorter, sums, &with_only_lines(rule, sums, values)))
        .or_else(|| {
            totals
                .into_iter()
                .flat_map(BTreeMap::values)
                .find_map(|totals| {
                    let values = with_member_lines(rule, sums, values, totals);
                    counted_lines(sorter, sums, &with_only_lines(rule, sums, &values))
                })
        })
        .or_else(|| {
            let has_section_total = rule
                .section_totals
                .iter()
                .any(|total| values.contains_key(total));
            if !has_section_total || sums.prove_a_section(sorter, values) {
                return None;
            }
            signed
                .iter()
                .map(|sums| sums())
                .find(|sums| sums.prove_a_section(sorter, values))
                .and_then(|sums| counted_lines(sorter, sums, values))
                .filter(|lines| !lines.is_empty())
        })
}

/// Returns `arcs` with the weight 1, for a filer that reports each line as cash in or cash out. For example, Sonic Automotive
/// reports its purchases below zero, although the linkbase subtracts them.
fn without_weights(arcs: &[CalculationArc]) -> Vec<CalculationArc> {
    arcs.iter()
        .cloned()
        .map(|arc| CalculationArc {
            weight: BigDecimal::one(),
            ..arc
        })
        .collect()
}

/// Returns the arcs of `sums` with a weight above zero for each subtracted line that has a value below zero. A sum that
/// adds up as the filer reports it keeps its weights. This is for a filer that reports some cash out above zero and some
/// below. For example, Olin subtracts its purchases in the linkbase, but reports only a part of its cash out below zero.
fn without_weights_below_zero(sums: &FiledSums<'_>, values: &Values<'_>) -> Vec<CalculationArc> {
    let is_below_zero = |line: &ConceptName| matches!(values.get(line), Some(Some(reported)) if reported.value.is_negative());
    sums.by_role
        .values()
        .flatten()
        .flat_map(|(parent, arcs)| {
            let keeps_weights = adds_up(parent, arcs, values);
            arcs.iter().map(move |arc| {
                let mut arc = (*arc).clone();
                if !keeps_weights && arc.weight.is_negative() && is_below_zero(&arc.child) {
                    arc.weight = arc.weight.abs();
                }
                arc
            })
        })
        .collect()
}

/// Marks the rule of `present` as confirmed if its value agrees with the value of `sum`. Otherwise `sum` replaces it.
fn confirm_or_replace(present: &mut Candidate, sum: Candidate) {
    let is_confirmed = match (&present.value, &sum.value) {
        (
            CandidateValue::Reported {
                value, decimals, ..
            },
            CandidateValue::Reported {
                value: sum,
                decimals: sum_decimals,
                ..
            },
        ) => numbers_agree(value, *decimals, sum, *sum_decimals),
        _ => false,
    };
    if is_confirmed {
        present.rule = present.rule.confirmed();
    } else {
        *present = sum;
    }
}

/// The entity, the exact period, and the unit of a value. Two values of one filing with one key can be added.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct PeriodKey {
    pub(super) entity: EntityId,
    pub(super) period: Period,
    pub(super) unit: Unit,
}

impl PeriodKey {
    /// Returns the key of `fact`, or `None` if it has dimensions or no unit.
    fn of(fact: &AsIsFact) -> Option<Self> {
        fact.context
            .dimensions
            .is_empty()
            .then(|| Self::whole_of(fact))
            .flatten()
    }

    /// Returns the key of the whole that `fact` is a member of, or `None` if it has no unit.
    pub(super) fn whole_of(fact: &AsIsFact) -> Option<Self> {
        Some(Self {
            entity: fact.context.entity.clone(),
            period: fact.context.period,
            unit: fact.unit.clone()?,
        })
    }

    pub(super) fn of_candidate(candidate: &Candidate) -> Self {
        Self {
            entity: candidate.entity.clone(),
            period: candidate.period,
            unit: candidate.unit.clone(),
        }
    }
}

/// The values of one period by concept. `None` marks a conflict.
pub(super) type Values<'a> = BTreeMap<&'a ConceptName, Option<Reported<'a>>>;

/// A number with its facts.
#[derive(Debug, Clone, Copy)]
pub(super) struct Reported<'a> {
    pub(super) fact: &'a AsIsFact,
    /// The other facts of the value, if it is the sum of members. `fact` is then the least precise member.
    pub(super) more: &'a [&'a AsIsFact],
    pub(super) value: &'a BigDecimal,
}

/// One line of a proven sum that is not zero.
#[derive(Debug, Clone)]
struct Line<'a> {
    concept: &'a ConceptName,
    reported: Reported<'a>,
    /// The cash that the line adds to the total. Cash out is negative.
    cash: BigDecimal,
}

impl Line<'_> {
    fn sort(&self, sorter: &LineSorter<'_>) -> LineSort {
        sorter.sort(self.concept, self.cash.is_negative())
    }
}

/// Sorts the lines of one filing for one rule.
#[derive(Debug, Clone)]
struct LineSorter<'a> {
    rule: &'a FiledSumRule,
    labels: &'a LineLabels,
    /// The investments next to the filer's own total, and the lines below them.
    investments: BTreeSet<&'a ConceptName>,
    /// `true` if [`LineWords::sort_unclear`](super::taxonomy::filed_sum::LineWords::sort_unclear) sorts the lines with an
    /// unclear name.
    reads_unclear_names: bool,
}

impl<'a> LineSorter<'a> {
    /// Creates the sorter of `rule` for the filing with `sums` and `labels`.
    ///
    /// An own total is a counted line of the statement that the filer itself calls the standard concept. It counts for
    /// every period of the filing, also for one without a value for it. A line with only words of
    /// [`LineWords::beside_own_total`](super::taxonomy::filed_sum::LineWords::beside_own_total) is an investment, unless
    /// it is an own total or stands below one. So is each line below it, unless an own total stands there.
    fn new(rule: &'a FiledSumRule, sums: &FiledSums<'a>, labels: &'a LineLabels) -> Self {
        let mut sorter = Self {
            rule,
            labels,
            investments: BTreeSet::new(),
            reads_unclear_names: false,
        };
        let statements: Vec<&SumsOfRole<'a>> = sums
            .by_role
            .values()
            .filter(|sums| {
                sums.iter().any(|(parent, arcs)| {
                    rule.section_totals.contains(parent) || is_statement(rule, parent, arcs)
                })
            })
            .collect();
        let lines = || {
            statements
                .iter()
                .flat_map(|sums| sums.values().flatten())
                .map(|arc| &arc.child)
        };
        let own_totals: BTreeSet<&ConceptName> = lines()
            .filter(|line| {
                sorter.is_own_total(line) && sorter.sort(line, true) == LineSort::Counted
            })
            .collect();
        if own_totals.is_empty() {
            return sorter;
        }
        let below = |line| -> BTreeSet<&ConceptName> {
            statements
                .iter()
                .flat_map(|sums| names_below(line, sums))
                .collect()
        };
        let held: BTreeSet<&ConceptName> =
            own_totals.iter().flat_map(|total| below(total)).collect();
        for line in lines() {
            let is_investment = rule.words.is_beside_own_total(line.local_name())
                && !own_totals.contains(line)
                && !held.contains(line);
            if is_investment {
                sorter.investments.insert(line);
                let below = below(line);
                if below.is_disjoint(&own_totals) {
                    sorter.investments.extend(below);
                }
            }
        }
        sorter
    }

    /// Returns this sorter, but it also sorts the lines with an unclear name.
    fn with_unclear_names(&self) -> Self {
        Self {
            reads_unclear_names: true,
            ..self.clone()
        }
    }

    fn sort(&self, line: &ConceptName, is_cash_out: bool) -> LineSort {
        if self.investments.contains(line) {
            return LineSort::NotCounted;
        }
        let words = &self.rule.words;
        let name = line.local_name();
        match words.sort_labeled(name, self.labels.of(line), is_cash_out) {
            LineSort::Unclear if self.reads_unclear_names => {
                words.sort_unclear(name, self.labels.of(line), is_cash_out)
            }
            sort => sort,
        }
    }

    /// Returns `true` if the filer itself calls `line` the standard concept.
    fn is_own_total(&self, line: &ConceptName) -> bool {
        self.rule.words.is_own_total(self.labels.of(line))
    }

    /// Returns `true` if `candidate` has inputs, and each one counts by its name, but `sort` does not count it.
    fn rules_out(&self, candidate: &Candidate) -> bool {
        let counts_by_name =
            |line: &ConceptName| self.rule.words.sort(line.local_name(), true) == LineSort::Counted;
        !candidate.inputs.is_empty()
            && candidate.inputs.iter().all(|input| {
                counts_by_name(&input.concept)
                    && self.sort(&input.concept, true) == LineSort::NotCounted
            })
    }
}

/// The sums of one role: per parent, each child with its weight.
pub(super) type SumsOfRole<'a> = BTreeMap<&'a ConceptName, Vec<&'a CalculationArc>>;

/// The sums of the linkbase by role.
pub(super) struct FiledSums<'a> {
    pub(super) by_role: BTreeMap<&'a str, SumsOfRole<'a>>,
}

impl<'a> FiledSums<'a> {
    pub(super) fn new(arcs: &'a [CalculationArc]) -> Self {
        let mut by_role: BTreeMap<&str, SumsOfRole<'_>> = BTreeMap::new();
        for arc in arcs {
            by_role
                .entry(&arc.role)
                .or_default()
                .entry(&arc.parent)
                .or_default()
                .push(arc);
        }
        Self { by_role }
    }

    /// Returns the lines of each sum whose parent `is_root` accepts, if the lines give the filed value of
    /// the parent.
    fn proven<'v>(
        &self,
        sorter: &LineSorter<'_>,
        values: &Values<'v>,
        is_root: impl Fn(&ConceptName, &[&CalculationArc]) -> bool,
    ) -> Vec<Vec<Line<'v>>> {
        self.by_role
            .values()
            .flat_map(|sums| sums.iter().map(move |(parent, arcs)| (sums, *parent, arcs)))
            .filter(|(_, parent, arcs)| is_root(parent, arcs) && adds_up(parent, arcs, values))
            .map(|(sums, parent, _)| lines_below(parent, sums, values, sorter))
            .collect()
    }

    /// Returns `true` if the lines of a section total of the rule give its filed value. A sum with another section total
    /// as a line does not count, because it says nothing about the lines of that total.
    fn prove_a_section(&self, sorter: &LineSorter<'_>, values: &Values<'_>) -> bool {
        let is_section = |concept: &ConceptName| sorter.rule.section_totals.contains(concept);
        self.proven(sorter, values, |parent, _| is_section(parent))
            .iter()
            .any(|lines| !lines.is_empty() && !lines.iter().any(|line| is_section(line.concept)))
    }

    /// Returns `true` if a counted line that is cash out or has a conflict stands below a sum that `is_root`
    /// accepts, also if the sum does not add up.
    fn name_a_counted_line(
        &self,
        sorter: &LineSorter<'_>,
        values: &Values<'_>,
        is_root: impl Fn(&ConceptName, &[&CalculationArc]) -> bool,
    ) -> bool {
        self.by_role
            .values()
            .flat_map(|sums| sums.iter().map(move |(parent, arcs)| (sums, *parent, arcs)))
            .filter(|(_, parent, arcs)| is_root(parent, arcs))
            .any(|(sums, parent, _)| has_counted_line_below(parent, sums, values, sorter))
    }

    /// Returns `true` if the filing has a value other than zero in the period of `key` that speaks against a statement
    /// without the section of `sorter`. A value that only a member has counts too. These values speak against it:
    ///
    /// - A total of the section, or a line below one at any depth.
    /// - A line of the whole statement that can count, at any depth. The lines of the other sections do not count.
    /// - An element with the name of a counted payment.
    fn show_a_section(
        &self,
        sorter: &LineSorter<'_>,
        key: &PeriodKey,
        copies: &Copies<'_>,
    ) -> bool {
        let rule = sorter.rule;
        let section: BTreeSet<&ConceptName> = self
            .by_role
            .values()
            .flat_map(|sums| {
                rule.section_totals
                    .iter()
                    .chain([&rule.discontinued_total])
                    .flat_map(move |total| names_below(total, sums))
            })
            .chain(&rule.section_totals)
            .chain([&rule.discontinued_total])
            .collect();
        let statement: BTreeSet<&ConceptName> = self
            .by_role
            .values()
            .flat_map(|sums| statement_lines(rule, sums))
            .collect();
        copies
            .facts
            .iter()
            .chain(copies.conflicts.iter().flatten())
            .filter(|fact| {
                matches!(&fact.value, FactValue::Numeric(value) if !value.is_zero())
                    && PeriodKey::whole_of(fact).as_ref() == Some(key)
            })
            .map(|fact| &fact.concept)
            .any(|concept| {
                section.contains(concept)
                    || (statement.contains(concept)
                        && sorter.sort(concept, true) != LineSort::NotCounted)
                    || rule.words.names_a_counted_payment(concept.local_name())
            })
    }

    /// Returns `true` if a sum whose parent `is_root` accepts has a line that is not zero.
    fn have_a_line(&self, values: &Values<'_>, is_root: impl Fn(&ConceptName) -> bool) -> bool {
        self.by_role
            .values()
            .flatten()
            .filter(|(parent, _)| is_root(parent))
            .flat_map(|(_, arcs)| arcs)
            .any(|arc| is_not_zero(&arc.child, values))
    }
}

/// Returns each plug-in that resolves a concept of `sums` and has filed sum rules, once.
fn plugins_of<'a>(sums: &[CalculationArc], registry: &Registry<'a>) -> Vec<&'a dyn FiledSumRules> {
    let mut families = BTreeSet::new();
    let mut releases = BTreeSet::new();
    sums.iter()
        .flat_map(|arc| [arc.parent.family(), arc.child.family()])
        .filter(|family| families.insert(*family))
        .filter_map(|family| registry.filed_sum_rules(family))
        .filter(|plugin| releases.insert(&plugin.release().id))
        .collect()
}

/// Returns the values without dimensions of each duration.
pub(super) fn values_by_period<'a>(copies: &Copies<'a>) -> BTreeMap<PeriodKey, Values<'a>> {
    values_in(copies, |period| matches!(period, Period::Duration(_)))
}

/// Returns the values without dimensions of each instant.
pub(super) fn instant_values<'a>(copies: &Copies<'a>) -> BTreeMap<PeriodKey, Values<'a>> {
    values_in(copies, |period| matches!(period, Period::Instant { .. }))
}

fn values_in<'a>(
    copies: &Copies<'a>,
    is_wanted: impl Fn(Period) -> bool,
) -> BTreeMap<PeriodKey, Values<'a>> {
    let key_of = |fact: &AsIsFact| PeriodKey::of(fact).filter(|key| is_wanted(key.period));
    let mut periods: BTreeMap<PeriodKey, Values<'a>> = BTreeMap::new();
    for fact in copies.facts.iter().copied() {
        if let (Some(key), FactValue::Numeric(value)) = (key_of(fact), &fact.value) {
            periods.entry(key).or_default().insert(
                &fact.concept,
                Some(Reported {
                    fact,
                    more: &[],
                    value,
                }),
            );
        }
    }
    for ranks in &copies.conflicts {
        if let Some(key) = key_of(ranks[0]) {
            periods
                .entry(key)
                .or_default()
                .insert(&ranks[0].concept, None);
        }
    }
    periods
}

/// Returns `values` with the value of each section total of `rule` also for its only line, if the filing gives no value for
/// that line and the lines below it give this value.
fn with_only_lines<'v>(
    rule: &FiledSumRule,
    sums: &FiledSums<'v>,
    values: &Values<'v>,
) -> Values<'v> {
    let mut filled = values.clone();
    for sums in sums.by_role.values() {
        for total in &rule.section_totals {
            if let (Some([line]), Some(value)) =
                (sums.get(total).map(Vec::as_slice), values.get(total))
                && line.weight.is_one()
                && let Some(arcs) = sums.get(&line.child)
            {
                let mut with_line = filled.clone();
                with_line.entry(&line.child).or_insert(*value);
                if adds_up(&line.child, arcs, &with_line) {
                    filled = with_line;
                }
            }
        }
    }
    filled
}

/// Returns `values` with the total of `totals` for each concept without a value. The totals of the statement get none.
fn with_member_lines<'v>(
    rule: &FiledSumRule,
    sums: &FiledSums<'_>,
    values: &Values<'v>,
    totals: &'v TotalsOfAxis<'v>,
) -> Values<'v> {
    let is_total = |concept: &ConceptName| {
        rule.section_totals.contains(concept)
            || rule.statement_marks.contains(concept)
            || sums
                .by_role
                .values()
                .filter_map(|sums| sums.get(concept))
                .any(|arcs| is_statement(rule, concept, arcs))
    };
    let mut filled = values.clone();
    for (concept, total) in totals {
        if !is_total(concept) {
            filled.entry(concept).or_insert_with(|| total.reported());
        }
    }
    filled
}

/// Returns `true` if `arcs` are the lines of the whole statement: `parent` is no statement mark, and one line is.
fn is_statement(rule: &FiledSumRule, parent: &ConceptName, arcs: &[&CalculationArc]) -> bool {
    !rule.statement_marks.contains(parent)
        && arcs
            .iter()
            .any(|arc| rule.statement_marks.contains(&arc.child))
}

/// Returns the counted lines of the statement, empty if it has none, or `None` if the filing does not prove
/// it.
fn counted_lines<'v>(
    sorter: &LineSorter<'_>,
    sums: &FiledSums<'_>,
    values: &Values<'v>,
) -> Option<Vec<Line<'v>>> {
    let rule = sorter.rule;
    let is_section = |parent: &ConceptName| rule.section_totals.contains(parent);
    let is_statement =
        |parent: &ConceptName, arcs: &[&CalculationArc]| is_statement(rule, parent, arcs);
    let mut proven = sums.proven(sorter, values, |parent, _| is_section(parent));
    // A total of zero without a line proves nothing about the rest of the statement.
    proven.retain(|lines| !lines.is_empty());
    if proven.is_empty() {
        let has_section = rule
            .section_totals
            .iter()
            .any(|total| is_not_zero(total, values))
            || sums.have_a_line(values, is_section);
        if has_section {
            return None;
        }
        proven = sums.proven(sorter, values, is_statement);
    }
    let longest = proven.iter().max_by_key(|lines| lines.len())?;
    let counted: Vec<Line<'v>> = counted_cash_out(sorter, longest).cloned().collect();
    if !counted.is_empty() {
        return Some(counted);
    }
    let is_clear = longest
        .iter()
        .all(|line| line.sort(sorter) == LineSort::NotCounted);
    let names_a_counted_line = sums.name_a_counted_line(sorter, values, |parent, arcs| {
        is_section(parent) || is_statement(parent, arcs)
    });
    (is_clear && !names_a_counted_line).then(Vec::new)
}

/// Returns the counted lines of `lines` that are cash out.
fn counted_cash_out<'l, 'v>(
    sorter: &'l LineSorter<'l>,
    lines: &'l [Line<'v>],
) -> impl Iterator<Item = &'l Line<'v>> {
    lines
        .iter()
        .filter(move |line| line.cash.is_negative() && line.sort(sorter) == LineSort::Counted)
}

/// Returns `true` if the filing reports `parent` and at least one of its lines, and the values of `arcs` give its
/// value within the rounding of the values.
pub(super) fn adds_up(parent: &ConceptName, arcs: &[&CalculationArc], values: &Values<'_>) -> bool {
    let Some(Some(total)) = values.get(parent) else {
        return false;
    };
    if !arcs.iter().any(|arc| values.contains_key(&arc.child)) {
        return false;
    }
    let mut sum = BigDecimal::zero();
    let mut rounding = half_unit(total.fact.decimals);
    for arc in arcs {
        match values.get(&arc.child) {
            None => {}
            Some(None) => return false,
            Some(Some(line)) => {
                sum += &arc.weight * line.value;
                rounding += std::iter::once(&line.fact)
                    .chain(line.more)
                    .map(|fact| half_unit(fact.decimals))
                    .sum::<BigDecimal>();
            }
        }
    }
    (sum - total.value).abs() <= rounding
}

/// Returns half of the last place that `decimals` gives, or zero if the value is exact or states no precision.
pub(super) fn half_unit(decimals: Option<Decimals>) -> BigDecimal {
    match decimals {
        Some(Decimals::Finite(places)) => BigDecimal::new(5.into(), i64::from(places) + 1),
        Some(Decimals::Infinite) | None => BigDecimal::zero(),
    }
}

/// Returns the name of each line below `root` in `sums`, at any depth.
fn names_below<'a>(root: &ConceptName, sums: &SumsOfRole<'a>) -> BTreeSet<&'a ConceptName> {
    let mut names = BTreeSet::new();
    let mut open: Vec<&CalculationArc> = sums.get(root).into_iter().flatten().copied().collect();
    while let Some(arc) = open.pop() {
        if names.insert(&arc.child) {
            open.extend(sums.get(&arc.child).into_iter().flatten().copied());
        }
    }
    names
}

/// Returns the name of each line of a whole statement in `sums`, at any depth, without the other sections and their lines.
fn statement_lines<'a>(rule: &FiledSumRule, sums: &SumsOfRole<'a>) -> BTreeSet<&'a ConceptName> {
    let mut names = BTreeSet::new();
    let mut open: Vec<&CalculationArc> = sums
        .iter()
        .filter(|(parent, arcs)| is_statement(rule, parent, arcs))
        .flat_map(|(_, arcs)| arcs.iter().copied())
        .collect();
    while let Some(arc) = open.pop() {
        if !rule.words.is_other_section(arc.child.local_name()) && names.insert(&arc.child) {
            open.extend(sums.get(&arc.child).into_iter().flatten().copied());
        }
    }
    names
}

/// Returns each line below `root` that is not zero, as step 2 of [`add_filed_sums`] defines it.
fn lines_below<'v>(
    root: &ConceptName,
    sums: &BTreeMap<&ConceptName, Vec<&CalculationArc>>,
    values: &Values<'v>,
    sorter: &LineSorter<'_>,
) -> Vec<Line<'v>> {
    let mut lines = Vec::new();
    let mut seen = BTreeSet::from([root]);
    let mut open = vec![(root, BigDecimal::from(1))];
    while let Some((parent, weight)) = open.pop() {
        for arc in sums.get(parent).into_iter().flatten() {
            if !seen.insert(&arc.child) {
                continue;
            }
            let Some((concept, Some(line))) = values.get_key_value(&arc.child) else {
                continue;
            };
            if sorter.rule.words.is_other_section(arc.child.local_name()) {
                continue;
            }
            let weight = &weight * &arc.weight;
            let cash = &weight * line.value;
            let sort = sorter.sort(&arc.child, cash.is_negative());
            let gives_way = sums.get(&arc.child).is_some_and(|arcs| {
                adds_up(&arc.child, arcs, values)
                    && (sort != LineSort::Counted
                        || splits_a_purchase(sorter, &weight, arcs, values))
            });
            if gives_way {
                open.push((&arc.child, weight));
            } else if !line.value.is_zero() {
                lines.push(Line {
                    concept,
                    reported: *line,
                    cash,
                });
            }
        }
    }
    lines
}

/// Returns `true` if `arcs` split a line into a counted purchase and lines that do not count. `weight` is the weight
/// of the parent of `arcs` in the statement.
///
/// Proceeds always split the line. Another purchase splits it only if every line is clear. A line that is cash in
/// without a name of cash in is unclear, because it can be a debt that the buyer assumed.
fn splits_a_purchase(
    sorter: &LineSorter<'_>,
    weight: &BigDecimal,
    arcs: &[&CalculationArc],
    values: &Values<'_>,
) -> bool {
    let mut has_counted_line = false;
    let mut has_proceeds = false;
    let mut has_other_purchase = false;
    let mut is_clear = true;
    for arc in arcs {
        let Some(Some(line)) = values.get(&arc.child) else {
            continue;
        };
        let cash = weight * &arc.weight * line.value;
        if cash.is_negative() {
            match sorter.sort(&arc.child, true) {
                LineSort::Counted => has_counted_line = true,
                LineSort::NotCounted => has_other_purchase = true,
                LineSort::Unclear => is_clear = false,
            }
        } else if cash.is_positive() {
            if sorter.rule.words.names_cash_in(arc.child.local_name()) {
                has_proceeds = true;
            } else {
                is_clear = false;
            }
        }
    }
    has_counted_line && (has_proceeds || (has_other_purchase && is_clear))
}

/// Returns `true` if a counted line that is cash out or has a conflict stands below `root`. The lines of the
/// other sections do not count.
fn has_counted_line_below(
    root: &ConceptName,
    sums: &BTreeMap<&ConceptName, Vec<&CalculationArc>>,
    values: &Values<'_>,
    sorter: &LineSorter<'_>,
) -> bool {
    let mut seen = BTreeSet::from([root]);
    let mut open = vec![(root, BigDecimal::from(1))];
    while let Some((parent, weight)) = open.pop() {
        for arc in sums.get(parent).into_iter().flatten() {
            if sorter.rule.words.is_other_section(arc.child.local_name())
                || !seen.insert(&arc.child)
            {
                continue;
            }
            let weight = &weight * &arc.weight;
            let is_cash_out = match values.get(&arc.child) {
                None => false,
                Some(None) => true,
                Some(Some(line)) => (&weight * line.value).is_negative(),
            };
            if is_cash_out && sorter.sort(&arc.child, true) == LineSort::Counted {
                return true;
            }
            open.push((&arc.child, weight));
        }
    }
    false
}

/// Returns `true` if the filing reports `concept` with a value other than zero or with a conflict.
pub(super) fn is_not_zero(concept: &ConceptName, values: &Values<'_>) -> bool {
    values
        .get(concept)
        .is_some_and(|value| value.is_none_or(|reported| !reported.value.is_zero()))
}

/// Returns the candidate of `lines`: their sum, or zero if there are none.
fn candidate(
    rule: &FiledSumRule,
    plugin: &dyn FiledSumRules,
    key: &PeriodKey,
    values: &Values<'_>,
    lines: &[Line<'_>],
) -> Candidate {
    let source = values
        .values()
        .flatten()
        .next()
        .map(|reported| reported.fact.source.clone())
        .expect(
            "Given a proven sum or a reported cash flow, the period should always hold a value",
        );
    let rule_id: &RuleId = if lines.is_empty() {
        &rule.none_rule
    } else {
        &rule.sum_rule
    };
    let decimals: Option<Vec<Decimals>> = lines
        .iter()
        .map(|line| line.reported.fact.decimals)
        .collect();
    Candidate {
        source,
        entity: key.entity.clone(),
        concept: rule.element,
        period: key.period,
        unit: key.unit.clone(),
        dimensions: Dimensions::default(),
        value: CandidateValue::Reported {
            value: -lines.iter().map(|line| &line.cash).sum::<BigDecimal>(),
            decimals: decimals.and_then(|decimals| decimals.into_iter().min()),
            confidence: Confidence::Computed,
        },
        rule: rule_id.clone(),
        release: plugin.release().clone(),
        inputs: lines
            .iter()
            .flat_map(|line| std::iter::once(&line.reported.fact).chain(line.reported.more))
            .map(|fact| fact.key())
            .collect(),
        scope: None,
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::alias::resolve_aliases;
    use crate::core::concept::NamespaceFamily;
    use crate::core::dedup::more_precise;
    use crate::core::elements::CashFlowConcept;
    use crate::core::fact::FactKey;
    use crate::tests::fixtures::sample_fact::{date, fact, source};
    use crate::us_gaap::UsGaap;

    const INVESTING: &str = "NetCashProvidedByUsedInInvestingActivities";
    const CONTINUING: &str = "NetCashProvidedByUsedInInvestingActivitiesContinuingOperations";
    const OPERATING: &str = "NetCashProvidedByUsedInOperatingActivities";
    const FINANCING: &str = "NetCashProvidedByUsedInFinancingActivities";
    const CHANGE_IN_CASH: &str = "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsPeriodIncreaseDecreaseIncludingExchangeRateEffect";
    const PROPERTY: &str = "PaymentsToAcquirePropertyPlantAndEquipment";
    const PRODUCTIVE_ASSETS: &str = "PaymentsToAcquireProductiveAssets";
    const REAL_ESTATE: &str = "PaymentsToAcquireRealEstate";
    const IMPROVEMENTS: &str = "PaymentsForCapitalImprovements";
    const SECURITIES: &str = "PaymentsToAcquireMarketableSecurities";
    const OTHER: &str = "PaymentsForProceedsFromOtherInvestingActivities";

    /// One arc: the role, the parent, the child, and the weight. A concept with a prefix is an element of
    /// the filer.
    type Arc<'a> = (&'a str, &'a str, &'a str, i64);

    fn concept(name: &str) -> ConceptName {
        let (prefix, name) = name.split_once(':').unwrap_or(("us-gaap", name));
        let family = NamespaceFamily::new(prefix)
            .expect("Given a hardcoded prefix, the creation should always succeed");
        ConceptName::new(family, name)
            .expect("Given a hardcoded local name, the creation should always succeed")
    }

    fn arcs(rows: &[Arc<'_>]) -> Vec<CalculationArc> {
        rows.iter()
            .map(|(role, parent, child, weight)| CalculationArc {
                role: (*role).to_string(),
                parent: concept(parent),
                child: concept(child),
                weight: BigDecimal::from(*weight),
            })
            .collect()
    }

    /// Returns one fact per pair of concept and value in million USD, for one fiscal year.
    fn facts(rows: &[(&str, i64)]) -> Vec<AsIsFact> {
        let filing = source("0001193125-26-083899", date(2026, 3, 2));
        rows.iter()
            .map(|(name, value)| {
                let mut row = fact(&filing, "Revenues", &format!("{value}000000"));
                row.concept = concept(name);
                row
            })
            .collect()
    }

    fn capital_expenditures_of(facts: &[AsIsFact], sums: &[Arc<'_>]) -> Vec<Candidate> {
        labeled_capital_expenditures_of(facts, sums, &[])
    }

    /// Returns the candidates for the capital expenditures. `labels` gives pairs of a concept and its label.
    fn labeled_capital_expenditures_of(
        facts: &[AsIsFact],
        sums: &[Arc<'_>],
        labels: &[(&str, &str)],
    ) -> Vec<Candidate> {
        let labels = labels
            .iter()
            .map(|(name, label)| (concept(name), (*label).to_string()))
            .collect();
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in, the creation should always succeed")
            .with_filed_sum_rules(&us_gaap)
            .expect("Given the rules of the one plug-in, the registry should always take them");
        let copies = more_precise(facts);
        let resolved = resolve_aliases(&copies, &registry);
        add_filed_sums(resolved, &copies, &arcs(sums), &labels, &registry)
            .candidates
            .into_iter()
            .filter(|candidate| candidate.concept == CashFlowConcept::CapitalExpenditures.element())
            .collect()
    }

    /// Returns the value in million USD and the rule of each candidate for the capital expenditures.
    fn values(rows: &[(&str, i64)], sums: &[Arc<'_>]) -> Vec<(BigDecimal, String)> {
        labeled_values(rows, sums, &[])
    }

    /// Returns what [`values`] returns, for lines with labels.
    fn labeled_values(
        rows: &[(&str, i64)],
        sums: &[Arc<'_>],
        labels: &[(&str, &str)],
    ) -> Vec<(BigDecimal, String)> {
        labeled_capital_expenditures_of(&facts(rows), sums, labels)
            .into_iter()
            .map(|candidate| match candidate.value {
                CandidateValue::Reported { value, .. } => {
                    (value / 1_000_000, candidate.rule.to_string())
                }
                CandidateValue::Blocked => (BigDecimal::from(-1), "blocked".to_string()),
            })
            .collect()
    }

    fn sum_of(value: i64) -> Vec<(BigDecimal, String)> {
        vec![(
            BigDecimal::from(value),
            "us-gaap/filed-sum/capital-expenditures@1".to_string(),
        )]
    }

    fn none_reported() -> Vec<(BigDecimal, String)> {
        vec![(
            BigDecimal::zero(),
            "us-gaap/none-reported/capital-expenditures@1".to_string(),
        )]
    }

    #[test]
    fn should_add_the_property_lines_when_the_investing_sum_gives_the_filed_total() {
        let rows = [
            (INVESTING, -160),
            (REAL_ESTATE, 100),
            (IMPROVEMENTS, 40),
            (SECURITIES, 20),
        ];
        let sums = [
            ("cash", INVESTING, REAL_ESTATE, -1),
            ("cash", INVESTING, IMPROVEMENTS, -1),
            ("cash", INVESTING, SECURITIES, -1),
        ];

        let expected_result = sum_of(140);

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    /// Some lines of the filing 0000753308-26-000015. The total fits these lines.
    #[test]
    fn should_add_the_investments_in_power_plants_when_they_stand_next_to_other_capital_expenditures()
     {
        let rows = [
            (INVESTING, -23491),
            ("nee:CapitalExpendituresOfFPL", 8719),
            ("nee:IndependentPowerInvestments", 15332),
            ("PaymentsForProceedsFromNuclearFuel", 553),
            ("nee:OtherCapitalExpenditures", 2),
            ("nee:ProceedsfromSaleofIndependentPowerInvestments", 1115),
        ];
        let sums = [
            ("cash", INVESTING, "nee:CapitalExpendituresOfFPL", -1),
            ("cash", INVESTING, "nee:IndependentPowerInvestments", -1),
            ("cash", INVESTING, "PaymentsForProceedsFromNuclearFuel", -1),
            ("cash", INVESTING, "nee:OtherCapitalExpenditures", -1),
            (
                "cash",
                INVESTING,
                "nee:ProceedsfromSaleofIndependentPowerInvestments",
                1,
            ),
        ];

        let expected_result = sum_of(24606);

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    /// The lines of the filing 0000063908-26-000035, with other amounts.
    #[test]
    fn should_leave_out_a_general_line_when_its_label_names_the_purchase_of_businesses() {
        let rows = [(INVESTING, -120), (PROPERTY, 100), (PRODUCTIVE_ASSETS, 20)];
        let sums = [
            ("cash", INVESTING, PROPERTY, -1),
            ("cash", INVESTING, PRODUCTIVE_ASSETS, -1),
        ];
        let labels = [(PRODUCTIVE_ASSETS, "Purchases of restaurant businesses")];

        let expected_result = sum_of(100);

        let result = labeled_values(&rows, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    /// The lines of the filing 0001138118-26-000005, with other amounts.
    #[test]
    fn should_leave_out_real_estate_when_the_filer_has_a_line_of_capital_expenditures() {
        let rows = [
            (INVESTING, -120),
            (PRODUCTIVE_ASSETS, 100),
            (REAL_ESTATE, 20),
        ];
        let sums = [
            ("cash", INVESTING, PRODUCTIVE_ASSETS, -1),
            ("cash", INVESTING, REAL_ESTATE, -1),
        ];
        let labels = [(PRODUCTIVE_ASSETS, "Capital expenditures")];

        let expected_result = vec![(
            BigDecimal::from(100),
            "us-gaap/confirmed-alias/capital-expenditures@1".to_string(),
        )];

        let result = labeled_values(&rows, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_real_estate_when_the_label_names_only_a_part_of_the_capital_expenditures() {
        let rows = [
            (INVESTING, -120),
            (PRODUCTIVE_ASSETS, 100),
            (REAL_ESTATE, 20),
        ];
        let sums = [
            ("cash", INVESTING, PRODUCTIVE_ASSETS, -1),
            ("cash", INVESTING, REAL_ESTATE, -1),
        ];
        let labels = [(
            PRODUCTIVE_ASSETS,
            "Capital expenditures - non-real estate assets",
        )];

        let expected_result = sum_of(120);

        let result = labeled_values(&rows, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_zero_when_the_own_line_of_the_filer_is_zero_and_real_estate_is_next_to_it() {
        let rows = [(INVESTING, -20), (PRODUCTIVE_ASSETS, 0), (REAL_ESTATE, 20)];
        let sums = [
            ("cash", INVESTING, PRODUCTIVE_ASSETS, -1),
            ("cash", INVESTING, REAL_ESTATE, -1),
        ];
        let labels = [(PRODUCTIVE_ASSETS, "Capital expenditures")];

        let expected_result = vec![(
            BigDecimal::zero(),
            "us-gaap/alias/capital-expenditures@1".to_string(),
        )];

        let result = labeled_values(&rows, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_zero_when_the_own_line_of_the_filer_has_no_value_and_real_estate_is_next_to_it()
    {
        let rows = [(INVESTING, -20), (REAL_ESTATE, 20)];
        let sums = [
            ("cash", INVESTING, PRODUCTIVE_ASSETS, -1),
            ("cash", INVESTING, REAL_ESTATE, -1),
        ];
        let labels = [(PRODUCTIVE_ASSETS, "Capital expenditures")];

        let expected_result = none_reported();

        let result = labeled_values(&rows, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_real_estate_when_the_filer_calls_it_capital_expenditures() {
        let rows = [(INVESTING, -120), (REAL_ESTATE, 100), (SECURITIES, 20)];
        let sums = [
            ("cash", INVESTING, REAL_ESTATE, -1),
            ("cash", INVESTING, SECURITIES, -1),
        ];
        let labels = [(REAL_ESTATE, "Capital expenditures, net")];

        let expected_result = sum_of(100);

        let result = labeled_values(&rows, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_real_estate_when_it_stands_below_the_own_line_of_the_filer() {
        let rows = [
            (INVESTING, -120),
            (PRODUCTIVE_ASSETS, 120),
            (PROPERTY, 130),
            (REAL_ESTATE, 20),
            ("ProceedsFromSaleOfPropertyPlantAndEquipment", 30),
        ];
        let sums = [
            ("cash", INVESTING, PRODUCTIVE_ASSETS, -1),
            ("cash", PRODUCTIVE_ASSETS, PROPERTY, 1),
            ("cash", PRODUCTIVE_ASSETS, REAL_ESTATE, 1),
            (
                "cash",
                PRODUCTIVE_ASSETS,
                "ProceedsFromSaleOfPropertyPlantAndEquipment",
                -1,
            ),
        ];
        let labels = [(PRODUCTIVE_ASSETS, "Capital expenditures")];

        let expected_result = sum_of(150);

        let result = labeled_values(&rows, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_out_the_lines_below_real_estate_when_the_filer_has_its_own_line() {
        let rows = [
            (INVESTING, -150),
            (PRODUCTIVE_ASSETS, 100),
            (REAL_ESTATE, 50),
            ("PaymentsToAcquireLand", 30),
            ("PaymentsForConstructionInProcess", 20),
        ];
        let sums = [
            ("cash", INVESTING, PRODUCTIVE_ASSETS, -1),
            ("cash", INVESTING, REAL_ESTATE, -1),
            ("cash", REAL_ESTATE, "PaymentsToAcquireLand", 1),
            ("cash", REAL_ESTATE, "PaymentsForConstructionInProcess", 1),
        ];
        let labels = [(PRODUCTIVE_ASSETS, "Capital expenditures")];

        let expected_result = vec![(
            BigDecimal::from(100),
            "us-gaap/confirmed-alias/capital-expenditures@1".to_string(),
        )];

        let result = labeled_values(&rows, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_zero_when_the_own_line_has_no_value_and_real_estate_has_its_own_lines() {
        let rows = [
            (INVESTING, -50),
            (REAL_ESTATE, 50),
            ("PaymentsToAcquireLand", 30),
            ("PaymentsForConstructionInProcess", 20),
        ];
        let sums = [
            ("cash", INVESTING, PRODUCTIVE_ASSETS, -1),
            ("cash", INVESTING, REAL_ESTATE, -1),
            ("cash", REAL_ESTATE, "PaymentsToAcquireLand", 1),
            ("cash", REAL_ESTATE, "PaymentsForConstructionInProcess", 1),
        ];
        let labels = [(PRODUCTIVE_ASSETS, "Capital expenditures")];

        let expected_result = none_reported();

        let result = labeled_values(&rows, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_zero_when_the_only_property_line_stands_below_real_estate() {
        let rows = [
            (INVESTING, -50),
            (REAL_ESTATE, 50),
            (PROPERTY, 30),
            ("PaymentsToAcquireLand", 20),
        ];
        let sums = [
            ("cash", INVESTING, PRODUCTIVE_ASSETS, -1),
            ("cash", INVESTING, REAL_ESTATE, -1),
            ("cash", REAL_ESTATE, PROPERTY, 1),
            ("cash", REAL_ESTATE, "PaymentsToAcquireLand", 1),
        ];
        let labels = [(PRODUCTIVE_ASSETS, "Capital expenditures")];

        let expected_result = none_reported();

        let result = labeled_values(&rows, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_real_estate_when_it_stands_two_levels_below_the_own_line_of_the_filer() {
        let rows = [
            (INVESTING, -120),
            (PRODUCTIVE_ASSETS, 120),
            (PROPERTY, 150),
            (IMPROVEMENTS, 130),
            (REAL_ESTATE, 20),
            ("ProceedsFromSaleOfPropertyPlantAndEquipment", 30),
        ];
        let sums = [
            ("cash", INVESTING, PRODUCTIVE_ASSETS, -1),
            ("cash", PRODUCTIVE_ASSETS, PROPERTY, 1),
            (
                "cash",
                PRODUCTIVE_ASSETS,
                "ProceedsFromSaleOfPropertyPlantAndEquipment",
                -1,
            ),
            ("cash", PROPERTY, IMPROVEMENTS, 1),
            ("cash", PROPERTY, REAL_ESTATE, 1),
        ];
        let labels = [(PRODUCTIVE_ASSETS, "Capital expenditures")];

        let expected_result = sum_of(150);

        let result = labeled_values(&rows, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_the_own_line_of_the_filer_when_it_stands_below_real_estate() {
        let rows = [
            (INVESTING, -120),
            ("filer:RealEstateInvestments", 120),
            (PRODUCTIVE_ASSETS, 100),
            (REAL_ESTATE, 20),
        ];
        let sums = [
            ("cash", INVESTING, "filer:RealEstateInvestments", -1),
            ("cash", "filer:RealEstateInvestments", PRODUCTIVE_ASSETS, 1),
            ("cash", "filer:RealEstateInvestments", REAL_ESTATE, 1),
        ];
        let labels = [(PRODUCTIVE_ASSETS, "Capital expenditures")];

        let expected_result = vec![(
            BigDecimal::from(100),
            "us-gaap/confirmed-alias/capital-expenditures@1".to_string(),
        )];

        let result = labeled_values(&rows, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_out_real_estate_when_other_real_estate_stands_below_the_own_line() {
        let rows = [
            (INVESTING, -200),
            (PRODUCTIVE_ASSETS, 120),
            (PROPERTY, 100),
            (REAL_ESTATE, 20),
            ("filer:AcquisitionOfRealEstateProperties", 80),
        ];
        let sums = [
            ("cash", INVESTING, PRODUCTIVE_ASSETS, -1),
            (
                "cash",
                INVESTING,
                "filer:AcquisitionOfRealEstateProperties",
                -1,
            ),
            ("cash", PRODUCTIVE_ASSETS, PROPERTY, 1),
            ("cash", PRODUCTIVE_ASSETS, REAL_ESTATE, 1),
        ];
        let labels = [(PRODUCTIVE_ASSETS, "Capital expenditures")];

        let expected_result = vec![(
            BigDecimal::from(120),
            "us-gaap/confirmed-alias/capital-expenditures@1".to_string(),
        )];

        let result = labeled_values(&rows, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_out_real_estate_when_its_name_also_says_properties() {
        let rows = [
            (INVESTING, -120),
            (PRODUCTIVE_ASSETS, 100),
            ("filer:AcquisitionOfRealEstateProperties", 20),
        ];
        let sums = [
            ("cash", INVESTING, PRODUCTIVE_ASSETS, -1),
            (
                "cash",
                INVESTING,
                "filer:AcquisitionOfRealEstateProperties",
                -1,
            ),
        ];
        let labels = [(PRODUCTIVE_ASSETS, "Capital expenditures")];

        let expected_result = vec![(
            BigDecimal::from(100),
            "us-gaap/confirmed-alias/capital-expenditures@1".to_string(),
        )];

        let result = labeled_values(&rows, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_a_general_line_when_its_label_names_no_other_purchase() {
        let rows = [(INVESTING, -120), (PROPERTY, 100), (PRODUCTIVE_ASSETS, 20)];
        let sums = [
            ("cash", INVESTING, PROPERTY, -1),
            ("cash", INVESTING, PRODUCTIVE_ASSETS, -1),
        ];
        let labels = [(PRODUCTIVE_ASSETS, "Renewals and replacements")];

        let expected_result = sum_of(120);

        let result = labeled_values(&rows, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_zero_when_the_label_of_an_unclear_line_names_another_asset() {
        let rows = [(INVESTING, -50), (OTHER, 50)];
        let sums = [("cash", INVESTING, OTHER, -1)];
        let labels = [(OTHER, "Cash placed in Trust Account")];

        let expected_result = none_reported();

        let result = labeled_values(&rows, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_line_when_the_label_of_an_unclear_line_names_property() {
        let rows = [(INVESTING, -50), (OTHER, 50)];
        let sums = [("cash", INVESTING, OTHER, -1)];
        let labels = [(OTHER, "Purchases of equipment")];

        let expected_result = sum_of(50);

        let result = labeled_values(&rows, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_proven_value_when_the_label_of_an_unclear_line_also_names_property() {
        let rows = [
            (INVESTING, -80),
            ("filer:PurchaseOfMachinery", 30),
            (OTHER, 50),
        ];
        let sums = [
            ("cash", INVESTING, "filer:PurchaseOfMachinery", -1),
            ("cash", INVESTING, OTHER, -1),
        ];
        let labels = [(OTHER, "Purchases of equipment")];

        let expected_result = sum_of(30);

        let result = labeled_values(&rows, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_zero_when_only_the_label_of_an_unclear_line_names_property() {
        let rows = [(INVESTING, -50), (PROPERTY, 0), (OTHER, 50)];
        let sums = [
            ("cash", INVESTING, PROPERTY, -1),
            ("cash", INVESTING, OTHER, -1),
        ];
        let labels = [(OTHER, "Purchases of equipment")];

        let expected_result = vec![(
            BigDecimal::zero(),
            "us-gaap/total/capital-expenditures@1".to_string(),
        )];

        let result = labeled_values(&rows, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_replace_the_alias_by_zero_when_its_label_names_the_only_line_as_another_purchase() {
        let rows = [(INVESTING, -20), (PRODUCTIVE_ASSETS, 20)];
        let sums = [("cash", INVESTING, PRODUCTIVE_ASSETS, -1)];
        let labels = [(PRODUCTIVE_ASSETS, "Asset acquisitions")];

        let expected_result = none_reported();

        let result = labeled_values(&rows, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    /// Returns the facts of `rows`, and one fact per tuple of concept, axis, member, and value in million USD.
    fn facts_with_members(
        rows: &[(&str, i64)],
        members: &[(&str, &str, &str, i64)],
    ) -> Vec<AsIsFact> {
        let mut all = facts(rows);
        for (name, axis, member, value) in members {
            let mut line = facts(&[(name, *value)]);
            line[0].context.dimensions = Dimensions::new([(*axis, *member)])
                .expect("Given one hardcoded pair, the creation should always succeed");
            all.append(&mut line);
        }
        all
    }

    /// The sums of a statement whose investing total has one line only, the total of the continuing operations.
    const CONTINUING_SUMS: [Arc<'_>; 3] = [
        ("cash", INVESTING, CONTINUING, 1),
        ("cash", CONTINUING, REAL_ESTATE, -1),
        ("cash", CONTINUING, SECURITIES, -1),
    ];

    #[test]
    fn should_add_the_lines_when_the_only_line_of_the_total_has_no_value() {
        let rows = [(INVESTING, -100), (REAL_ESTATE, 70), (SECURITIES, 30)];

        let expected_result = sum_of(70);

        let result = values(&rows, &CONTINUING_SUMS);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_lines_do_not_give_the_only_line_of_the_total() {
        let rows = [(INVESTING, -100), (REAL_ESTATE, 70), (SECURITIES, 20)];

        let expected_result: Vec<(BigDecimal, String)> = Vec::new();

        let result = values(&rows, &CONTINUING_SUMS);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_lines_of_a_clear_subtotal_do_not_give_the_total() {
        let subtotal = "filer:NetCashUsedInInvestingActivitiesBeforeDiscontinuedOperations";
        let rows = [(INVESTING, -100), (SECURITIES, 20)];
        let sums = [
            ("cash", INVESTING, subtotal, 1),
            ("cash", subtotal, SECURITIES, -1),
            ("cash", subtotal, REAL_ESTATE, -1),
        ];

        let expected_result: Vec<(BigDecimal, String)> = Vec::new();

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_prove_the_statement_when_another_role_gives_the_total_one_line_without_a_value() {
        let rows = [(INVESTING, -100), (REAL_ESTATE, 70), (SECURITIES, 30)];
        let sums = [
            ("cash", INVESTING, REAL_ESTATE, -1),
            ("cash", INVESTING, SECURITIES, -1),
            ("cash", INVESTING, OTHER, 1),
            ("parent company", INVESTING, OTHER, 1),
        ];

        let expected_result = sum_of(70);

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_prove_the_statement_when_its_line_is_an_empty_subtotal_of_another_role() {
        let rows = [(INVESTING, -100), (REAL_ESTATE, 70), (SECURITIES, 30)];
        let sums = [
            ("cash", INVESTING, REAL_ESTATE, -1),
            ("cash", INVESTING, SECURITIES, -1),
            ("cash", INVESTING, OTHER, 1),
            ("parent company", INVESTING, OTHER, 1),
            ("parent company", OTHER, IMPROVEMENTS, -1),
        ];

        let expected_result = sum_of(70);

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_total_deducts_its_only_line() {
        let rows = [(INVESTING, -100), (REAL_ESTATE, 70), (SECURITIES, 30)];
        let sums = [
            ("cash", INVESTING, CONTINUING, -1),
            ("cash", CONTINUING, REAL_ESTATE, -1),
            ("cash", CONTINUING, SECURITIES, -1),
        ];

        let expected_result: Vec<(BigDecimal, String)> = Vec::new();

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    /// Returns the values of the candidates in million USD, for an investing total of -100 with the lines property and
    /// securities.
    fn values_with_members(
        rows: &[(&str, i64)],
        members: &[(&str, &str, &str, i64)],
    ) -> Vec<BigDecimal> {
        let sums = [
            ("cash", INVESTING, PROPERTY, -1),
            ("cash", INVESTING, SECURITIES, -1),
        ];
        capital_expenditures_of(&facts_with_members(rows, members), &sums)
            .into_iter()
            .filter_map(|candidate| match candidate.value {
                CandidateValue::Reported { value, .. } => Some(value / 1_000_000),
                CandidateValue::Blocked => None,
            })
            .collect()
    }

    #[test]
    fn should_add_the_members_when_the_statement_gives_the_line_only_by_member() {
        let rows = [(INVESTING, -100), (SECURITIES, 30)];
        let members = [
            (PROPERTY, "ConsolidatedEntities", "Parent", 50),
            (PROPERTY, "ConsolidatedEntities", "Venture", 20),
        ];

        let expected_result = vec![BigDecimal::from(70)];

        let result = values_with_members(&rows, &members);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_members_do_not_close_the_sum() {
        let rows = [(INVESTING, -100), (SECURITIES, 30)];
        let members = [(PROPERTY, "ConsolidatedEntities", "Parent", 50)];

        let expected_result: Vec<BigDecimal> = Vec::new();

        let result = values_with_members(&rows, &members);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_one_member_has_two_values() {
        let rows = [(INVESTING, -100), (SECURITIES, 30)];
        let members = [
            (PROPERTY, "ConsolidatedEntities", "Parent", 70),
            (PROPERTY, "ConsolidatedEntities", "Venture", 5),
            (PROPERTY, "ConsolidatedEntities", "Venture", 8),
        ];

        let expected_result: Vec<BigDecimal> = Vec::new();

        let result = values_with_members(&rows, &members);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_value_of_the_line_when_its_members_give_another_sum() {
        let rows = [(INVESTING, -100), (SECURITIES, 30), (PROPERTY, 70)];
        let members = [(PROPERTY, "ConsolidatedEntities", "Parent", 50)];

        let expected_result = vec![BigDecimal::from(70)];

        let result = values_with_members(&rows, &members);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_only_the_members_of_two_axes_close_the_sum() {
        let rows = [(INVESTING, -100)];
        let members = [
            (PROPERTY, "ConsolidatedEntities", "Parent", 70),
            (SECURITIES, "RelatedParty", "Owner", 30),
        ];

        let expected_result: Vec<BigDecimal> = Vec::new();

        let result = values_with_members(&rows, &members);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_filing_reports_the_total_only_by_member() {
        let members = [
            (INVESTING, "LegalEntity", "Subsidiary", -70),
            (PROPERTY, "LegalEntity", "Subsidiary", 70),
        ];
        let rows = [(OPERATING, 5)];

        let expected_result: Vec<BigDecimal> = Vec::new();

        let result = values_with_members(&rows, &members);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_filing_reports_the_change_in_cash_only_by_member() {
        let facts = facts_with_members(
            &[(SECURITIES, 0)],
            &[
                (CHANGE_IN_CASH, "LegalEntity", "Subsidiary", -7),
                (PROPERTY, "LegalEntity", "Subsidiary", 7),
            ],
        );
        let sums = [
            ("cash", CHANGE_IN_CASH, OPERATING, 1),
            ("cash", CHANGE_IN_CASH, PROPERTY, -1),
        ];

        let expected_result: Vec<Candidate> = Vec::new();

        let result = capital_expenditures_of(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fill_the_empty_subtotal_when_one_of_its_lines_has_only_members() {
        let facts = facts_with_members(
            &[(INVESTING, -100), (SECURITIES, 30)],
            &[
                (REAL_ESTATE, "LegalEntity", "Parent", 50),
                (REAL_ESTATE, "LegalEntity", "Venture", 20),
            ],
        );

        let expected_result = vec![facts[2].key(), facts[3].key()];

        let result: Vec<FactKey> = capital_expenditures_of(&facts, &CONTINUING_SUMS)
            .into_iter()
            .flat_map(|candidate| candidate.inputs)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_the_members_when_the_total_differs_by_the_rounding_of_each_member() {
        let rows = [(INVESTING, -98)];
        let members = [
            (PROPERTY, "Segments", "Retail", 25),
            (PROPERTY, "Segments", "Energy", 25),
            (PROPERTY, "Segments", "Mining", 25),
            (PROPERTY, "Segments", "Water", 25),
        ];

        let expected_result = vec![BigDecimal::from(100)];

        let result = values_with_members(&rows, &members);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_each_member_as_an_input_when_the_members_give_the_line() {
        let facts = facts_with_members(
            &[(INVESTING, -70)],
            &[
                (PROPERTY, "ConsolidatedEntities", "Parent", 50),
                (PROPERTY, "ConsolidatedEntities", "Venture", 20),
            ],
        );
        let sums = [("cash", INVESTING, PROPERTY, -1)];

        let expected_result = vec![facts[1].key(), facts[2].key()];

        let result: Vec<FactKey> = capital_expenditures_of(&facts, &sums)
            .into_iter()
            .flat_map(|candidate| candidate.inputs)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_an_element_of_the_filer_when_its_name_has_a_counted_word() {
        let rows = [(INVESTING, -30), ("filer:PurchaseOfRentalEquipment", 30)];
        let sums = [("cash", INVESTING, "filer:PurchaseOfRentalEquipment", -1)];

        let expected_result = sum_of(30);

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_a_positive_value_when_the_filer_reports_the_purchase_as_a_negative_cash_flow() {
        let rows = [(INVESTING, -30), ("filer:AdditionsToRealEstate", -30)];
        let sums = [("cash", INVESTING, "filer:AdditionsToRealEstate", 1)];

        let expected_result = sum_of(30);

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    const ACQUISITIONS: &str = "PaymentsToAcquireBusinessesNetOfCashAcquired";
    const PROPERTY_SALE: &str = "ProceedsFromSaleOfPropertyPlantAndEquipment";

    /// The investing section of Sonic Automotive. The linkbase subtracts the purchases.
    const SONIC: [Arc<'_>; 3] = [
        ("cash", INVESTING, PROPERTY, -1),
        ("cash", INVESTING, ACQUISITIONS, -1),
        ("cash", INVESTING, PROPERTY_SALE, 1),
    ];

    #[test]
    fn should_give_a_positive_value_when_the_filer_reports_each_purchase_below_zero() {
        // 0001628280-26-010570, year 2025.
        let rows = [
            (INVESTING, -508),
            (PROPERTY, -150),
            (ACQUISITIONS, -440),
            (PROPERTY_SALE, 82),
        ];

        let expected_result = sum_of(150);

        let result = values(&rows, &SONIC);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_line_total_when_the_lines_add_up_neither_with_nor_without_their_weights() {
        let rows = [
            (INVESTING, -400),
            (PROPERTY, -150),
            (ACQUISITIONS, -440),
            (PROPERTY_SALE, 82),
        ];

        let expected_result = vec![(
            BigDecimal::from(-150),
            "us-gaap/total/capital-expenditures@1".to_string(),
        )];

        let result = values(&rows, &SONIC);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_confirm_the_value_when_only_another_cash_out_is_below_zero() {
        let rows = [
            (INVESTING, -508),
            (PROPERTY, 150),
            (ACQUISITIONS, -440),
            (PROPERTY_SALE, 82),
        ];

        let expected_result = vec![(
            BigDecimal::from(150),
            "us-gaap/confirmed-total/capital-expenditures@1".to_string(),
        )];

        let result = values(&rows, &SONIC);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_lines_with_mixed_signs_hold_no_purchase_of_property() {
        let rows = [
            (INVESTING, -390),
            (ACQUISITIONS, -440),
            ("PaymentsToAcquireInvestments", 32),
            (PROPERTY_SALE, 82),
        ];
        let sums = [
            ("cash", INVESTING, PROPERTY, -1),
            ("cash", INVESTING, ACQUISITIONS, -1),
            ("cash", INVESTING, "PaymentsToAcquireInvestments", -1),
            ("cash", INVESTING, PROPERTY_SALE, 1),
        ];

        let expected_result = Vec::new();

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_value_when_a_refund_stands_next_to_a_cash_out_below_zero() {
        // The third sum counts the refund of 40 as cash out, so it misses the total.
        let rows = [
            (INVESTING, -468),
            (PROPERTY, 150),
            (ACQUISITIONS, -440),
            ("PaymentsToAcquireInvestments", -40),
            (PROPERTY_SALE, 82),
        ];
        let sums = [
            ("cash", INVESTING, PROPERTY, -1),
            ("cash", INVESTING, ACQUISITIONS, -1),
            ("cash", INVESTING, "PaymentsToAcquireInvestments", -1),
            ("cash", INVESTING, PROPERTY_SALE, 1),
        ];

        let expected_result = vec![(
            BigDecimal::from(150),
            "us-gaap/total/capital-expenditures@1".to_string(),
        )];

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_a_positive_value_when_only_the_purchase_of_property_is_below_zero() {
        let rows = [
            (INVESTING, -508),
            (PROPERTY, -150),
            (ACQUISITIONS, 440),
            (PROPERTY_SALE, 82),
        ];

        let expected_result = sum_of(150);

        let result = values(&rows, &SONIC);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_split_a_net_line_that_adds_up_when_another_cash_out_is_below_zero() {
        // The net line of -120 adds up with its weights: a purchase of 150 and a sale of 30.
        let rows = [
            (INVESTING, -560),
            (PRODUCTIVE_ASSETS, -120),
            (PROPERTY, -150),
            (PROPERTY_SALE, -30),
            (ACQUISITIONS, 440),
        ];
        let sums = [
            ("cash", INVESTING, PRODUCTIVE_ASSETS, -1),
            ("cash", INVESTING, ACQUISITIONS, -1),
            ("cash", PRODUCTIVE_ASSETS, PROPERTY, 1),
            ("cash", PRODUCTIVE_ASSETS, PROPERTY_SALE, -1),
        ];

        let expected_result = sum_of(150);

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_confirm_the_value_when_the_lines_with_mixed_signs_stand_below_a_subtotal() {
        let rows = [
            (INVESTING, -508),
            (CONTINUING, -508),
            (PROPERTY, 150),
            (ACQUISITIONS, -440),
            (PROPERTY_SALE, 82),
        ];
        let sums = [
            ("cash", INVESTING, CONTINUING, 1),
            ("cash", CONTINUING, PROPERTY, -1),
            ("cash", CONTINUING, ACQUISITIONS, -1),
            ("cash", CONTINUING, PROPERTY_SALE, 1),
        ];

        let expected_result = vec![(
            BigDecimal::from(150),
            "us-gaap/confirmed-total/capital-expenditures@1".to_string(),
        )];

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_a_value_when_only_a_third_sum_proves_a_purchase_of_the_filer() {
        let rows = [
            (INVESTING, -470),
            ("filer:PurchaseOfMachinery", 30),
            (ACQUISITIONS, -440),
        ];
        let sums = [
            ("cash", INVESTING, "filer:PurchaseOfMachinery", -1),
            ("cash", INVESTING, ACQUISITIONS, -1),
        ];

        let expected_result = sum_of(30);

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_both_purchases_when_only_one_of_them_is_below_zero() {
        let rows = [(INVESTING, -150), (PROPERTY, 50), (REAL_ESTATE, -100)];
        let sums = [
            ("cash", INVESTING, PROPERTY, -1),
            ("cash", INVESTING, REAL_ESTATE, -1),
        ];

        let expected_result = sum_of(150);

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_value_below_zero_when_the_lines_add_up_with_their_weights() {
        // Tango Therapeutics, 0001193125-26-343424: a refund of 22 thousand USD.
        let rows = [(INVESTING, 22), (PROPERTY, -22)];
        let sums = [("cash", INVESTING, PROPERTY, -1)];

        let expected_result = vec![(
            BigDecimal::from(-22),
            "us-gaap/total/capital-expenditures@1".to_string(),
        )];

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_value_below_zero_when_the_lines_add_up_with_and_without_their_weights() {
        let rows = [
            (INVESTING, 100),
            (PROPERTY_SALE, 100),
            (PROPERTY, -22),
            (ACQUISITIONS, 22),
        ];

        let expected_result = vec![(
            BigDecimal::from(-22),
            "us-gaap/total/capital-expenditures@1".to_string(),
        )];

        let result = values(&rows, &SONIC);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_a_positive_value_when_the_purchases_below_zero_stand_below_a_subtotal() {
        let rows = [
            (INVESTING, -508),
            (CONTINUING, -508),
            (PROPERTY, -150),
            (ACQUISITIONS, -440),
            (PROPERTY_SALE, 82),
        ];
        let sums = [
            ("cash", INVESTING, CONTINUING, 1),
            ("cash", CONTINUING, PROPERTY, -1),
            ("cash", CONTINUING, ACQUISITIONS, -1),
            ("cash", CONTINUING, PROPERTY_SALE, 1),
        ];

        let expected_result = sum_of(150);

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_value_below_zero_when_the_filing_has_no_investing_total() {
        let rows = [
            (CHANGE_IN_CASH, -90),
            (OPERATING, 500),
            (PROPERTY, -150),
            (ACQUISITIONS, -440),
        ];
        let sums = [
            ("cash", CHANGE_IN_CASH, OPERATING, 1),
            ("cash", CHANGE_IN_CASH, PROPERTY, -1),
            ("cash", CHANGE_IN_CASH, ACQUISITIONS, -1),
        ];

        let expected_result = vec![(
            BigDecimal::from(-150),
            "us-gaap/total/capital-expenditures@1".to_string(),
        )];

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_lines_without_weights_hold_no_purchase_of_property() {
        let rows = [(INVESTING, -440), (ACQUISITIONS, -440)];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = values(&rows, &SONIC);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_replace_the_line_total_when_the_statement_has_another_purchase() {
        let rows = [(INVESTING, -150), (PROPERTY, 50), (REAL_ESTATE, 100)];
        let sums = [
            ("cash", INVESTING, PROPERTY, -1),
            ("cash", INVESTING, REAL_ESTATE, -1),
        ];

        let expected_result = sum_of(150);

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_confirm_the_line_total_when_the_filed_sum_gives_the_same_value() {
        let rows = [(INVESTING, -70), (PROPERTY, 50), (SECURITIES, 20)];
        let sums = [
            ("cash", INVESTING, PROPERTY, -1),
            ("cash", INVESTING, SECURITIES, -1),
        ];

        let expected_result = vec![(
            BigDecimal::from(50),
            "us-gaap/confirmed-total/capital-expenditures@1".to_string(),
        )];

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_replace_the_blocked_line_total_when_its_line_stands_outside_the_statement() {
        let rows = [
            (INVESTING, -100),
            (REAL_ESTATE, 100),
            (PROPERTY, 50),
            (PROPERTY, 60),
        ];
        let sums = [("cash", INVESTING, REAL_ESTATE, -1)];

        let expected_result = sum_of(100);

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_replace_the_higher_value_when_a_line_of_cash_out_is_unclear() {
        let rows = [
            (INVESTING, -120),
            (PROPERTY, 150),
            (REAL_ESTATE, 100),
            (OTHER, 20),
        ];
        let sums = [
            ("cash", INVESTING, REAL_ESTATE, -1),
            ("cash", INVESTING, OTHER, -1),
        ];

        let expected_result = sum_of(100);

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_line_total_when_the_statement_names_no_purchase() {
        let rows = [(INVESTING, -20), (PROPERTY, 50), (SECURITIES, 20)];
        let sums = [("cash", INVESTING, SECURITIES, -1)];

        let expected_result = vec![(
            BigDecimal::from(50),
            "us-gaap/total/capital-expenditures@1".to_string(),
        )];

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_line_total_when_the_lines_do_not_give_the_filed_total() {
        let rows = [(INVESTING, -160), (PROPERTY, 50), (REAL_ESTATE, 100)];
        let sums = [
            ("cash", INVESTING, PROPERTY, -1),
            ("cash", INVESTING, REAL_ESTATE, -1),
        ];

        let expected_result = vec![(
            BigDecimal::from(50),
            "us-gaap/total/capital-expenditures@1".to_string(),
        )];

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_lines_do_not_give_the_filed_total() {
        let rows = [(INVESTING, -160), (REAL_ESTATE, 100)];
        let sums = [
            ("cash", INVESTING, REAL_ESTATE, -1),
            ("cash", INVESTING, SECURITIES, -1),
        ];

        let expected_result = Vec::new();

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_the_lines_when_the_total_differs_by_the_rounding_of_the_values() {
        let rows = [(INVESTING, -141), (REAL_ESTATE, 100), (IMPROVEMENTS, 40)];
        let sums = [
            ("cash", INVESTING, REAL_ESTATE, -1),
            ("cash", INVESTING, IMPROVEMENTS, -1),
        ];

        let expected_result = sum_of(140);

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_zero_when_the_complete_section_has_no_property_line() {
        let rows = [(INVESTING, -20), (SECURITIES, 20)];
        let sums = [
            ("cash", INVESTING, SECURITIES, -1),
            ("cash", INVESTING, REAL_ESTATE, -1),
        ];

        let expected_result = none_reported();

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_no_inputs_when_the_value_is_zero() {
        let facts = facts(&[(INVESTING, -20), (SECURITIES, 20)]);
        let sums = [("cash", INVESTING, SECURITIES, -1)];

        let expected_result = vec![0];

        let result: Vec<usize> = capital_expenditures_of(&facts, &sums)
            .iter()
            .map(|candidate| candidate.inputs.len())
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_an_other_line_can_hide_a_purchase() {
        let rows = [(INVESTING, -25), (SECURITIES, 20), (OTHER, 5)];
        let sums = [
            ("cash", INVESTING, SECURITIES, -1),
            ("cash", INVESTING, OTHER, -1),
        ];

        let expected_result = Vec::new();

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_only_property_line_is_a_net_sale() {
        let net_line = "PaymentsForProceedsFromProductiveAssets";
        let rows = [(INVESTING, 5), (net_line, -5)];
        let sums = [("cash", INVESTING, net_line, -1)];

        let expected_result = Vec::new();

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_another_investing_sum_names_a_purchase() {
        let rows = [(INVESTING, -20), (SECURITIES, 20), (REAL_ESTATE, 7)];
        let sums = [
            ("cash", INVESTING, SECURITIES, -1),
            ("detail", INVESTING, REAL_ESTATE, -1),
        ];

        let expected_result = Vec::new();

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_read_the_lines_of_a_subtotal_when_they_give_its_value() {
        let subtotal = "NetCashProvidedByUsedInInvestingActivitiesContinuingOperations";
        let rows = [
            (INVESTING, -50),
            (subtotal, -50),
            ("PaymentsToAcquireLand", 30),
            (SECURITIES, 20),
        ];
        let sums = [
            ("cash", INVESTING, subtotal, 1),
            ("cash", subtotal, "PaymentsToAcquireLand", -1),
            ("cash", subtotal, SECURITIES, -1),
        ];

        let expected_result = sum_of(30);

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_the_purchase_when_the_line_above_it_nets_purchases_and_sales() {
        let net = "PaymentsForProceedsFromRealEstateHeldforinvestment";
        let purchase = "PaymentsToAcquireRealEstateHeldForInvestment";
        let sale = "ProceedsFromSaleOfRealEstateHeldforinvestment";
        let rows = [
            (INVESTING, -60),
            (net, 40),
            (SECURITIES, 20),
            (purchase, 100),
            (sale, 60),
        ];
        let sums = [
            ("cash", INVESTING, net, -1),
            ("cash", INVESTING, SECURITIES, -1),
            ("cash", net, purchase, 1),
            ("cash", net, sale, -1),
        ];

        let expected_result = sum_of(100);

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_the_cash_paid_when_the_lines_below_it_deduct_assumed_debts() {
        let purchase = "PaymentsToAcquireBuildings";
        let acquired = "ReconciliationAcquisitionOfProperties";
        let assumed = "AssumptionsOfOtherAssetsAndLiabilities";
        let rows = [
            (INVESTING, -120),
            (purchase, 100),
            (SECURITIES, 20),
            (acquired, 110),
            (assumed, 10),
        ];
        let sums = [
            ("cash", INVESTING, purchase, -1),
            ("cash", INVESTING, SECURITIES, -1),
            ("cash", purchase, acquired, 1),
            ("cash", purchase, assumed, -1),
        ];

        let expected_result = sum_of(100);

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_a_net_line_when_the_name_of_its_purchase_is_unclear() {
        let net = "PaymentsForProceedsFromVessels";
        let real_estate = "PaymentsToAcquireRealEstate";
        let ships = "AcquisitionOfShips";
        let sale = "ProceedsFromSaleOfVessels";
        let rows = [
            (INVESTING, -70),
            (net, 40),
            (real_estate, 10),
            (SECURITIES, 20),
            (ships, 100),
            (sale, 60),
        ];
        let sums = [
            ("cash", INVESTING, net, -1),
            ("cash", INVESTING, real_estate, -1),
            ("cash", INVESTING, SECURITIES, -1),
            ("cash", net, ships, 1),
            ("cash", net, sale, -1),
        ];

        let expected_result = sum_of(50);

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_only_the_property_when_the_line_above_it_also_holds_intangible_assets() {
        let mixed = "AcquisitionOfRealEstateAndIntangibleAssets";
        let real_estate = "PaymentsToAcquireRealEstate";
        let intangibles = "PaymentsToAcquireIntangibleAssets";
        let rows = [
            (INVESTING, -120),
            (mixed, 100),
            (SECURITIES, 20),
            (real_estate, 90),
            (intangibles, 10),
        ];
        let sums = [
            ("cash", INVESTING, mixed, -1),
            ("cash", INVESTING, SECURITIES, -1),
            ("cash", mixed, real_estate, 1),
            ("cash", mixed, intangibles, 1),
        ];

        let expected_result = sum_of(90);

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_a_mixed_line_when_one_of_its_own_lines_is_an_assumed_debt() {
        let purchase = "PaymentsToAcquireBuildings";
        let acquired = "ReconciliationAcquisitionOfProperties";
        let intangibles = "PaymentsToAcquireIntangibleAssets";
        let assumed = "MortgageDebtAssumed";
        let rows = [
            (INVESTING, -120),
            (purchase, 100),
            (SECURITIES, 20),
            (acquired, 110),
            (intangibles, 10),
            (assumed, 20),
        ];
        let sums = [
            ("cash", INVESTING, purchase, -1),
            ("cash", INVESTING, SECURITIES, -1),
            ("cash", purchase, acquired, 1),
            ("cash", purchase, intangibles, 1),
            ("cash", purchase, assumed, -1),
        ];

        let expected_result = sum_of(100);

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_a_mixed_line_when_one_of_its_own_lines_is_unclear() {
        let mixed = "AcquisitionOfRealEstateAndIntangibleAssets";
        let real_estate = "PaymentsToAcquireRealEstate";
        let intangibles = "PaymentsToAcquireIntangibleAssets";
        let ships = "AcquisitionOfShips";
        let rows = [
            (INVESTING, -120),
            (mixed, 100),
            (SECURITIES, 20),
            (real_estate, 60),
            (intangibles, 10),
            (ships, 30),
        ];
        let sums = [
            ("cash", INVESTING, mixed, -1),
            ("cash", INVESTING, SECURITIES, -1),
            ("cash", mixed, real_estate, 1),
            ("cash", mixed, intangibles, 1),
            ("cash", mixed, ships, 1),
        ];

        let expected_result = sum_of(100);

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_only_the_clear_purchase_when_a_net_line_also_holds_an_unclear_one() {
        let net = "PaymentsForProceedsFromRealEstateHeldforinvestment";
        let purchase = "PaymentsToAcquireRealEstateHeldForInvestment";
        let ships = "AcquisitionOfShips";
        let sale = "ProceedsFromSaleOfRealEstateHeldforinvestment";
        let rows = [
            (INVESTING, -60),
            (net, 40),
            (SECURITIES, 20),
            (purchase, 10),
            (ships, 90),
            (sale, 60),
        ];
        let sums = [
            ("cash", INVESTING, net, -1),
            ("cash", INVESTING, SECURITIES, -1),
            ("cash", net, purchase, 1),
            ("cash", net, ships, 1),
            ("cash", net, sale, -1),
        ];

        let expected_result = sum_of(10);

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_the_purchase_when_the_line_above_it_is_a_net_sale() {
        let net = "PaymentsForProceedsFromRealEstateHeldforinvestment";
        let purchase = "PaymentsToAcquireRealEstateHeldForInvestment";
        let sale = "ProceedsFromSaleOfRealEstateHeldforinvestment";
        let rows = [
            (INVESTING, -15),
            (net, -5),
            (SECURITIES, 20),
            (purchase, 10),
            (sale, 15),
        ];
        let sums = [
            ("cash", INVESTING, net, -1),
            ("cash", INVESTING, SECURITIES, -1),
            ("cash", net, purchase, 1),
            ("cash", net, sale, -1),
        ];

        let expected_result = sum_of(10);

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_zero_when_the_whole_statement_adds_up_without_an_investing_section() {
        let rows = [(CHANGE_IN_CASH, 5), (OPERATING, -10), (FINANCING, 15)];
        let sums = [
            ("cash", CHANGE_IN_CASH, OPERATING, 1),
            ("cash", CHANGE_IN_CASH, FINANCING, 1),
        ];

        let expected_result = none_reported();

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_ignore_the_lines_of_the_operating_cash_flow_when_the_whole_statement_adds_up() {
        let operating_line = "IncreaseDecreaseInRealEstate";
        let rows = [
            (CHANGE_IN_CASH, 5),
            (OPERATING, -10),
            (operating_line, 10),
            (FINANCING, 15),
        ];
        let sums = [
            ("cash", CHANGE_IN_CASH, OPERATING, 1),
            ("cash", CHANGE_IN_CASH, FINANCING, 1),
            ("cash", OPERATING, operating_line, -1),
        ];

        let expected_result = none_reported();

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_no_sum_names_the_filed_investing_total() {
        let rows = [
            (CHANGE_IN_CASH, 5),
            (OPERATING, -10),
            (FINANCING, 15),
            (INVESTING, -20),
        ];
        let sums = [
            ("cash", CHANGE_IN_CASH, OPERATING, 1),
            ("cash", CHANGE_IN_CASH, FINANCING, 1),
        ];

        let expected_result = Vec::new();

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_a_purchase_that_stands_directly_under_the_change_in_cash() {
        let rows = [(CHANGE_IN_CASH, 5), (OPERATING, 12), (REAL_ESTATE, 7)];
        let sums = [
            ("cash", CHANGE_IN_CASH, OPERATING, 1),
            ("cash", CHANGE_IN_CASH, REAL_ESTATE, -1),
        ];

        let expected_result = sum_of(7);

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_only_a_line_with_a_conflict_is_missing_from_the_total() {
        let mut facts = facts(&[
            (INVESTING, -20),
            (SECURITIES, 20),
            ("PaymentsToAcquireInvestments", 3),
            ("PaymentsToAcquireInvestments", 5),
        ]);
        facts[3].copy_rank = 1;
        let sums = [
            ("cash", INVESTING, SECURITIES, -1),
            ("cash", INVESTING, "PaymentsToAcquireInvestments", -1),
        ];

        let expected_result: Vec<Candidate> = Vec::new();

        let result = capital_expenditures_of(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_only_the_sum_of_the_operating_cash_flow_adds_up() {
        let continuing = "NetCashProvidedByUsedInOperatingActivitiesContinuingOperations";
        let rows = [
            (CHANGE_IN_CASH, 5),
            (OPERATING, 10),
            (continuing, 10),
            (REAL_ESTATE, 20),
        ];
        let sums = [
            ("cash", CHANGE_IN_CASH, OPERATING, 1),
            ("cash", CHANGE_IN_CASH, REAL_ESTATE, -1),
            ("cash", OPERATING, continuing, 1),
        ];

        let expected_result = Vec::new();

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_a_subtotal_of_payments_names_a_purchase_and_does_not_add_up() {
        let subtotal = "filer:PaymentsForBusinessesAndInvestments";
        let rows = [
            (INVESTING, -100),
            (subtotal, 100),
            (REAL_ESTATE, 60),
            (SECURITIES, 20),
        ];
        let sums = [
            ("cash", INVESTING, subtotal, -1),
            ("cash", subtotal, REAL_ESTATE, 1),
            ("cash", subtotal, SECURITIES, 1),
        ];

        let expected_result = Vec::new();

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_zero_when_only_the_operating_cash_flow_names_real_estate() {
        let operating_line = "IncreaseDecreaseInRealEstate";
        let rows = [
            (INVESTING, -20),
            (SECURITIES, 20),
            (OPERATING, -10),
            (operating_line, 10),
        ];
        let sums = [
            ("cash", INVESTING, SECURITIES, -1),
            ("cash", OPERATING, operating_line, -1),
        ];

        let expected_result = none_reported();

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_investing_total_is_zero_and_its_lines_do_not_add_up() {
        let rows = [
            (CHANGE_IN_CASH, 5),
            (OPERATING, 5),
            (INVESTING, 0),
            (OTHER, 7),
        ];
        let sums = [
            ("cash", CHANGE_IN_CASH, OPERATING, 1),
            ("cash", CHANGE_IN_CASH, INVESTING, 1),
            ("cash", INVESTING, OTHER, -1),
        ];

        let expected_result = Vec::new();

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_an_unclear_line_stands_outside_an_investing_total_of_zero() {
        let rows = [
            (CHANGE_IN_CASH, 5),
            (OPERATING, 12),
            (INVESTING, 0),
            (SECURITIES, 0),
            (OTHER, 7),
        ];
        let sums = [
            ("cash", CHANGE_IN_CASH, OPERATING, 1),
            ("cash", CHANGE_IN_CASH, INVESTING, 1),
            ("cash", CHANGE_IN_CASH, OTHER, -1),
            ("cash", INVESTING, SECURITIES, -1),
        ];

        let expected_result = Vec::new();

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_a_purchase_that_stands_outside_an_investing_total_of_zero() {
        let rows = [
            (CHANGE_IN_CASH, 5),
            (OPERATING, 12),
            (INVESTING, 0),
            (SECURITIES, 0),
            (REAL_ESTATE, 7),
        ];
        let sums = [
            ("cash", CHANGE_IN_CASH, OPERATING, 1),
            ("cash", CHANGE_IN_CASH, INVESTING, 1),
            ("cash", CHANGE_IN_CASH, REAL_ESTATE, -1),
            ("cash", INVESTING, SECURITIES, -1),
        ];

        let expected_result = sum_of(7);

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_period_has_only_a_change_in_cash_of_zero() {
        let rows = [(CHANGE_IN_CASH, 0)];
        let sums = [
            ("cash", CHANGE_IN_CASH, OPERATING, 1),
            ("cash", CHANGE_IN_CASH, FINANCING, 1),
        ];

        let expected_result = Vec::new();

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_zero_when_the_other_flows_give_the_change_in_cash_and_the_filing_has_no_investing_line()
     {
        let rows = [(OPERATING, -30), (FINANCING, 40), (CHANGE_IN_CASH, 10)];
        let sums = [("cash", FINANCING, "ProceedsFromRelatedPartyDebt", 1)];

        let expected_result = none_reported();

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_a_filing_without_investing_lines_names_a_purchase_of_property() {
        let rows = [
            (OPERATING, -30),
            (FINANCING, 40),
            (CHANGE_IN_CASH, 10),
            ("filer:PurchaseOfMachinery", 5),
        ];
        let sums = [("cash", FINANCING, "ProceedsFromRelatedPartyDebt", 1)];

        let expected_result = Vec::new();

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_only_a_member_has_an_investing_total() {
        let rows = [(OPERATING, -30), (FINANCING, 40), (CHANGE_IN_CASH, 10)];
        let members = [(INVESTING, "ConsolidatedEntities", "Parent", -5)];
        let facts = facts_with_members(&rows, &members);
        let sums = [("cash", FINANCING, "ProceedsFromRelatedPartyDebt", 1)];

        let expected_result = Vec::new();

        let result = capital_expenditures_of(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_only_a_member_of_a_filing_without_investing_lines_has_a_purchase() {
        let rows = [(OPERATING, -30), (FINANCING, 40), (CHANGE_IN_CASH, 10)];
        let members = [(PROPERTY, "ConsolidatedEntities", "Parent", 5)];
        let facts = facts_with_members(&rows, &members);
        let sums = [("cash", FINANCING, "ProceedsFromRelatedPartyDebt", 1)];

        let expected_result = Vec::new();

        let result = capital_expenditures_of(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_zero_when_the_other_flows_give_the_change_in_cash_and_the_investing_total_is_zero()
     {
        let rows = [
            (OPERATING, -30),
            (FINANCING, 40),
            (CHANGE_IN_CASH, 10),
            (INVESTING, 0),
        ];
        let sums = [("cash", FINANCING, "ProceedsFromRelatedPartyDebt", 1)];

        let expected_result = none_reported();

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_lines_of_an_investing_total_of_zero_lack_a_purchase() {
        let rows = [
            (OPERATING, 5),
            (CHANGE_IN_CASH, 5),
            (INVESTING, 0),
            ("ProceedsFromSaleOfAvailableForSaleSecurities", 20),
            ("filer:PurchaseOfAssets", 20),
        ];
        let sums = [(
            "cash",
            INVESTING,
            "ProceedsFromSaleOfAvailableForSaleSecurities",
            1,
        )];

        let expected_result = Vec::new();

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_discontinued_flow_cancels_the_continuing_investing_flow() {
        let rows = [
            (OPERATING, 5),
            (CHANGE_IN_CASH, 5),
            (CONTINUING, -10),
            (
                "CashProvidedByUsedInInvestingActivitiesDiscontinuedOperations",
                10,
            ),
            ("filer:PurchaseOfAssets", 10),
        ];
        let sums = [("cash", FINANCING, "ProceedsFromRelatedPartyDebt", 1)];

        let expected_result = Vec::new();

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_a_line_stands_below_a_subtotal_without_a_value() {
        let rows = [
            (OPERATING, 5),
            (CHANGE_IN_CASH, 5),
            (INVESTING, 0),
            ("ProceedsFromSaleOfAvailableForSaleSecurities", 20),
            ("filer:PurchaseOfAssets", 20),
        ];
        let sums = [
            ("cash", INVESTING, "filer:NetSecurities", 1),
            (
                "cash",
                "filer:NetSecurities",
                "ProceedsFromSaleOfAvailableForSaleSecurities",
                1,
            ),
        ];

        let expected_result = Vec::new();

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_only_the_discontinued_operations_have_an_investing_flow() {
        let rows = [
            (OPERATING, 5),
            (CHANGE_IN_CASH, 5),
            (
                "CashProvidedByUsedInInvestingActivitiesDiscontinuedOperations",
                -10,
            ),
            (
                "CashProvidedByUsedInFinancingActivitiesDiscontinuedOperations",
                10,
            ),
        ];
        let sums = [("cash", FINANCING, "ProceedsFromRelatedPartyDebt", 1)];

        let expected_result = Vec::new();

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_an_unclear_line_stands_below_a_subtotal_of_the_whole_statement() {
        let rows = [
            (OPERATING, 5),
            (CHANGE_IN_CASH, 5),
            ("filer:NetCashFromInvestment", 0),
            ("filer:PurchaseOfAssets", 20),
            ("ProceedsFromSaleOfAvailableForSaleSecurities", 20),
        ];
        let sums = [
            ("cash", CHANGE_IN_CASH, OPERATING, 1),
            ("cash", CHANGE_IN_CASH, "filer:NetCashFromInvestment", 1),
            (
                "cash",
                "filer:NetCashFromInvestment",
                "filer:PurchaseOfAssets",
                -1,
            ),
            (
                "cash",
                "filer:NetCashFromInvestment",
                "ProceedsFromSaleOfAvailableForSaleSecurities",
                1,
            ),
        ];

        let expected_result = Vec::new();

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_a_line_stands_below_a_discontinued_total_of_zero() {
        let rows = [
            (OPERATING, 5),
            (CHANGE_IN_CASH, 5),
            (
                "CashProvidedByUsedInInvestingActivitiesDiscontinuedOperations",
                0,
            ),
            ("ProceedsFromSaleOfAvailableForSaleSecurities", 20),
        ];
        let sums = [(
            "cash",
            "CashProvidedByUsedInInvestingActivitiesDiscontinuedOperations",
            "ProceedsFromSaleOfAvailableForSaleSecurities",
            1,
        )];

        let expected_result = Vec::new();

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_zero_when_the_only_unclear_line_stands_below_the_operating_cash_flow() {
        let operating_line = "IncreaseDecreaseInOtherOperatingCapitalNet";
        let rows = [(OPERATING, -30), (operating_line, 5), (FINANCING, 30)];
        let sums = [
            ("cash", CHANGE_IN_CASH, OPERATING, 1),
            ("cash", CHANGE_IN_CASH, FINANCING, 1),
            ("cash", OPERATING, operating_line, -1),
        ];

        let expected_result = none_reported();

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_two_unclear_lines_of_the_whole_statement_cancel() {
        let rows = [
            (OPERATING, 5),
            (CHANGE_IN_CASH, 5),
            (OTHER, 7),
            ("filer:OtherCashReceived", 7),
        ];
        let sums = [
            ("cash", CHANGE_IN_CASH, OPERATING, 1),
            ("cash", CHANGE_IN_CASH, OTHER, -1),
            ("cash", CHANGE_IN_CASH, "filer:OtherCashReceived", 1),
            ("cash", CHANGE_IN_CASH, FINANCING, 1),
        ];

        let expected_result = Vec::new();

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_a_filing_without_investing_lines_has_a_purchase_with_a_conflict() {
        let mut facts = facts(&[
            (OPERATING, -30),
            (FINANCING, 40),
            (CHANGE_IN_CASH, 10),
            ("filer:PurchaseOfMachinery", 5),
            ("filer:PurchaseOfMachinery", 8),
        ]);
        facts[4].copy_rank = 1;
        let sums = [("cash", FINANCING, "ProceedsFromRelatedPartyDebt", 1)];

        let expected_result: Vec<Candidate> = Vec::new();

        let result = capital_expenditures_of(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_an_unclear_investing_line_has_no_total() {
        let rows = [
            (OPERATING, -30),
            (FINANCING, 40),
            (CHANGE_IN_CASH, 10),
            (OTHER, 5),
        ];
        let sums = [("cash", INVESTING, OTHER, -1)];

        let expected_result = Vec::new();

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_a_purchase_when_the_filer_names_it_as_proceeds() {
        let purchase = "filer:ProceedsFromAcquisitionOfPropertyAndEquipment";
        let rows = [(INVESTING, -30), (purchase, -30)];
        let sums = [("cash", INVESTING, purchase, 1)];

        let expected_result = sum_of(30);

        let result = values(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_filing_has_no_linkbase() {
        let rows = [(INVESTING, -100), (REAL_ESTATE, 100)];

        let expected_result = Vec::new();

        let result = values(&rows, &[]);

        assert_eq!(result, expected_result);
    }
}

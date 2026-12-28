//! # Flow Part
//!
//! Provides [`add_flow_parts`], which gives a cash flow total to a filing that reports only its two parts: the
//! flow of the continuing and the flow of the discontinued operations. It also corrects a total that holds only the
//! continuing operations.
//!
//! The rules come from [`FlowPartRules::flow_part_rules`], so this module names no concept of a taxonomy.

use std::collections::{BTreeMap, BTreeSet};

use bigdecimal::{BigDecimal, One, Zero};

use super::alias::FilingCandidates;
use super::candidate::{Candidate, CandidateValue};
use super::concept::ConceptName;
use super::confidence::Confidence;
use super::dedup::Copies;
use super::elements::{CanonicalElementKind, CashFlowConcept};
use super::fact::Dimensions;
use super::filed_sum::{FiledSums, PeriodKey, Reported, Values, half_unit, values_by_period};
use super::line_labels::LineLabels;
use super::proven_part::words_of;
use super::taxonomy::flow_part::{FlowPartRule, FlowPartRules};
use super::taxonomy::reference::CalculationArc;
use super::taxonomy::registry::Registry;

/// The words that a label of a discontinued flow can have next to the word of its activity. A label with another word, such as
/// `other` or `continuing`, can name another amount.
const DISCONTINUED_FLOW_WORDS: [&str; 22] = [
    "activities",
    "activity",
    "attributable",
    "by",
    "cash",
    "consumed",
    "discontinued",
    "flow",
    "flows",
    "for",
    "from",
    "generated",
    "in",
    "net",
    "of",
    "operation",
    "operations",
    "provided",
    "the",
    "to",
    "total",
    "used",
];

/// Adds one candidate for each cash flow total that `resolved` lacks, if the filing reports both parts of it and
/// proves how they relate.
///
/// It also corrects a filed total that holds only the continuing operations.
///
/// A total with a candidate without dimensions, blocked or not, gets no other one, except as "Totals of the Continuing
/// Operations" says. Only values without dimensions count, and the flow of the discontinued operations must not be zero.
///
/// A filer can put the discontinued operations next to the flow of the continuing operations, or inside it. So
/// the filing must say which of the two it does:
///
/// 1. **Linkbase.** If `sums`, the calculation linkbase of the filer, places the discontinued flow below
///    the continuing flow, the continuing flow is the total. If it adds both flows up to one parent, their sum
///    is the total. Each flow must have the weight 1 in that sum. If two roles say different things, the linkbase
///    proves nothing.
/// 2. **Change in cash.** For each total that the linkbase leaves open, the flows and the effect of exchange rates must
///    give the net change in cash, within the rounding of the values. If they match it only with the
///    discontinued flows, the sum is the total. A total or an effect without a candidate counts as zero.
///
/// If the flows give the net change in cash only without the discontinued flows, this proves nothing. The
/// filer can reconcile only the cash of the continuing operations, and list the discontinued flows apart from it.
///
/// If the linkbase places the discontinued flow below the continuing flow, but the flows match the net change in cash
/// only with both, the two proofs contradict each other. The total then gets no candidate, as for a filing
/// without a proof.
///
/// # Totals of the Continuing Operations
///
/// Some filers give the flow of the continuing operations the element of the total. This function replaces such a
/// candidate with the sum of the filed value and the discontinued flow, under these conditions:
///
/// - Each discontinued flow other than zero has a filed total, and no conflict blocks it. Otherwise the filed totals of
///   the period stay.
/// - The totals, the effect of exchange rates, and all discontinued flows give the net change in cash, within the
///   rounding of the values.
/// - No selection of the discontinued flows without the flow of this total also gives the net change in cash. If the linkbase
///   adds a total and its discontinued flow up to one parent, only the selections with this flow count.
/// - No role of the linkbase places a discontinued flow below its total.
///
/// # Discontinued Flows of the Filer
///
/// Some filers report a discontinued flow with another element, and only `labels` says what the line is. The line stands for the
/// discontinued flow of its activity under these conditions:
///
/// - The filing does not report the discontinued flow with the element of the rule.
/// - A label of the line names the activity and the discontinued operations, and holds no word that can name another
///   amount.
/// - The line gives no cash flow total of `resolved`.
/// - No label of the line says this for another activity, and no other line has such a label for this activity.
///
/// The line then needs the same proof as the element of the rule. If the filing reports no total, the part rule can already give
/// the continuing flow as the total. Then only the change in cash can correct it. An element of
/// [`PartAliases::other_part_totals`](super::taxonomy::reference::PartAliases::other_part_totals) stops the part rule, so
/// the linkbase can also prove its sum.
///
/// Every other candidate of `resolved` stays as it is.
#[must_use]
pub fn add_flow_parts(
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
    let filed_sums = FiledSums::new(sums);
    let mut added = Vec::new();
    let mut replaced = BTreeSet::new();
    for plugin in plugins_of(copies, registry) {
        let rules = &rules_of_filing(plugin.flow_part_rules(), copies, labels, &candidates);
        let relations: Vec<Option<Relation>> = rules
            .iter()
            .map(|rule| relation_in_linkbase(rule, &filed_sums))
            .collect();
        let without_inside: Vec<Option<Relation>> = relations
            .iter()
            .map(|relation| relation.filter(|relation| *relation == Relation::Separate))
            .collect();
        let totals = totals_by_period(&candidates);
        for (key, values) in &values_by_period(copies) {
            let period = PeriodFlows {
                totals: totals.get(key),
                values,
            };
            if rules.iter().all(|rule| period.open_parts(rule).is_none()) {
                for (rule, parts) in period.totals_without_discontinued(rules, &filed_sums) {
                    replaced.insert((key.clone(), rule.total));
                    added.push(candidate(rule, plugin, key, &parts, Relation::Separate));
                }
                continue;
            }
            let by_cash = period
                .has_separate_flows(rules, &relations)
                .then_some(Relation::Separate);
            let contradicts_inside =
                by_cash.is_none() && period.has_separate_flows(rules, &without_inside);
            for (rule, by_linkbase) in rules.iter().zip(&relations) {
                let relation = match by_linkbase {
                    Some(Relation::Inside) if contradicts_inside => None,
                    _ => by_linkbase.or(by_cash),
                };
                if let (Some(parts), Some(relation)) = (period.open_parts(rule), relation) {
                    added.push(candidate(rule, plugin, key, &parts, relation));
                }
            }
        }
    }
    candidates.retain(|candidate| {
        !candidate.dimensions.is_empty()
            || !replaced.contains(&(PeriodKey::of_candidate(candidate), candidate.concept))
    });
    candidates.extend(added);
    FilingCandidates {
        candidates,
        findings,
    }
}

/// Returns `rules` with the line that the filer labels as the discontinued flow, for each rule whose own element the filing does
/// not report. A line that already gives a cash flow total of `candidates` is no such line.
fn rules_of_filing(
    rules: &[FlowPartRule],
    copies: &Copies<'_>,
    labels: &LineLabels,
    candidates: &[Candidate],
) -> Vec<FlowPartRule> {
    let lines: BTreeSet<&ConceptName> = copies
        .facts
        .iter()
        .chain(copies.conflicts.iter().filter_map(|ranks| ranks.first()))
        .map(|fact| &fact.concept)
        .collect();
    let totals: BTreeSet<&ConceptName> = candidates
        .iter()
        .filter(|candidate| rules.iter().any(|rule| rule.total == candidate.concept))
        .flat_map(|candidate| &candidate.inputs)
        .map(|input| &input.concept)
        .collect();
    let is_free = |line: &ConceptName| {
        !totals.contains(line)
            && rules
                .iter()
                .all(|rule| *line != rule.continuing && *line != rule.discontinued)
    };
    let labeled: Vec<(&ConceptName, &str)> = lines
        .iter()
        .filter(|line| is_free(line))
        .filter_map(|line| Some((*line, labeled_activity(line, labels, rules)?)))
        .collect();
    rules
        .iter()
        .map(|rule| {
            let mut own = labeled
                .iter()
                .filter(|(_, activity)| *activity == rule.activity);
            match (own.next(), own.next()) {
                (Some((line, _)), None) if !lines.contains(&rule.discontinued) => FlowPartRule {
                    discontinued: (*line).clone(),
                    ..rule.clone()
                },
                _ => rule.clone(),
            }
        })
        .collect()
}

/// Returns the activity whose discontinued flow the labels of `line` name, or `None` if they name none or more than one.
fn labeled_activity(
    line: &ConceptName,
    labels: &LineLabels,
    rules: &[FlowPartRule],
) -> Option<&'static str> {
    let mut activities = rules.iter().map(|rule| rule.activity).filter(|activity| {
        labels
            .of(line)
            .any(|label| names_discontinued_flow(label, activity))
    });
    let activity = activities.next()?;
    activities.next().is_none().then_some(activity)
}

/// Returns `true` if `label` names the discontinued flow of `activity` and nothing else.
fn names_discontinued_flow(label: &str, activity: &str) -> bool {
    let label = label.to_lowercase();
    let words = words_of(&label);
    words.contains(&activity)
        && words.contains(&"discontinued")
        && words
            .iter()
            .all(|word| *word == activity || DISCONTINUED_FLOW_WORDS.contains(word))
}

/// How the flow of the discontinued operations relates to the flow of the continuing operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Relation {
    /// The two flows are separate, so the total is their sum.
    Separate,
    /// The continuing flow already holds the discontinued one, so it is the total.
    Inside,
}

/// The two flows of one total in one period.
struct Parts<'a> {
    continuing: Reported<'a>,
    discontinued: Reported<'a>,
}

/// The candidates and the values of one period.
struct PeriodFlows<'a, 'v> {
    /// The candidates without dimensions. `None` if the period has none.
    totals: Option<&'a BTreeMap<CanonicalElementKind, &'a Candidate>>,
    values: &'a Values<'v>,
}

/// An amount and how far rounding can move it.
#[derive(Debug, Clone, Default)]
struct Rounded {
    value: BigDecimal,
    rounding: BigDecimal,
}

impl Rounded {
    fn add(&mut self, other: &Self) {
        self.value += &other.value;
        self.rounding += &other.rounding;
    }

    fn subtract(&mut self, other: &Self) {
        self.value -= &other.value;
        self.rounding += &other.rounding;
    }

    fn is_within_rounding(&self) -> bool {
        self.value.abs() <= self.rounding
    }

    fn of(reported: Reported<'_>) -> Self {
        Self {
            value: reported.value.clone(),
            rounding: half_unit(reported.fact.decimals),
        }
    }
}

impl<'v> PeriodFlows<'_, 'v> {
    fn candidate(&self, concept: CanonicalElementKind) -> Option<&CandidateValue> {
        Some(&self.totals?.get(&concept)?.value)
    }

    /// Returns the two flows of `rule` if the period lacks a candidate for the total and the discontinued
    /// flow is not zero.
    fn open_parts(&self, rule: &FlowPartRule) -> Option<Parts<'v>> {
        if self.candidate(rule.total).is_some() {
            return None;
        }
        let reported = |concept| self.values.get(concept).copied().flatten();
        let parts = Parts {
            continuing: reported(&rule.continuing)?,
            discontinued: reported(&rule.discontinued)?,
        };
        (!parts.discontinued.value.is_zero()).then_some(parts)
    }

    /// Returns the filed value of each total that leaves the discontinued operations out, with its discontinued
    /// flow. Returns nothing if the filing does not prove it.
    fn totals_without_discontinued<'r>(
        &self,
        rules: &'r [FlowPartRule],
        sums: &FiledSums<'_>,
    ) -> Vec<(&'r FlowPartRule, Parts<'v>)> {
        let totals: Vec<_> = rules
            .iter()
            .filter_map(|rule| Some((rule, self.filed_total_parts(rule)?)))
            .collect();
        let is_inside = |(rule, parts): &(&FlowPartRule, Parts<'_>)| {
            sums.by_role.values().any(|children| {
                weights_below(&parts.continuing.fact.concept, children)
                    .contains_key(&rule.discontinued)
            })
        };
        if totals.len() != self.discontinued_flows(rules) || totals.iter().any(is_inside) {
            return Vec::new();
        }
        let flows: Vec<_> = totals.iter().map(|(_, parts)| parts.discontinued).collect();
        let is_separate: Vec<_> = totals
            .iter()
            .map(|(rule, parts)| {
                let filed = FlowPartRule {
                    continuing: parts.continuing.fact.concept.clone(),
                    ..(*rule).clone()
                };
                relation_in_linkbase(&filed, sums) == Some(Relation::Separate)
            })
            .collect();
        let is_missing = self.missing_from_totals(rules, &flows, &is_separate);
        totals
            .into_iter()
            .zip(is_missing)
            .filter_map(|(total, is_missing)| is_missing.then_some(total))
            .collect()
    }

    /// Returns how many rules have a discontinued flow that is not zero, or that a conflict blocks.
    fn discontinued_flows(&self, rules: &[FlowPartRule]) -> usize {
        rules
            .iter()
            .filter_map(|rule| self.values.get(&rule.discontinued))
            .filter(|flow| flow.is_none_or(|flow| !flow.value.is_zero()))
            .count()
    }

    /// Returns the filed value of the total of `rule` as the continuing flow, with the discontinued flow. Returns `None`
    /// if the total is not one filed value, or the discontinued flow is missing, blocked, or zero.
    fn filed_total_parts(&self, rule: &FlowPartRule) -> Option<Parts<'v>> {
        let reported = |concept| self.values.get(concept).copied().flatten();
        let [input] = self.totals?.get(&rule.total)?.inputs.as_slice() else {
            return None;
        };
        let parts = Parts {
            continuing: reported(&input.concept)?,
            discontinued: reported(&rule.discontinued)?,
        };
        (!parts.discontinued.value.is_zero()).then_some(parts)
    }

    /// Returns for each flow of `discontinued` whether the filing proves that no total holds it.
    ///
    /// The totals must give the change in cash with all these flows. The change in cash tests the flows together, so
    /// the function also tests each other selection of them. A flow is proven only if each selection that gives the
    /// change in cash has it. `is_separate` says for each flow whether the linkbase already proves this. Then a selection
    /// without the flow does not count.
    fn missing_from_totals(
        &self,
        rules: &[FlowPartRule],
        discontinued: &[Reported<'_>],
        is_separate: &[bool],
    ) -> Vec<bool> {
        let unproven = vec![false; discontinued.len()];
        let relations = vec![None; rules.len()];
        let Some((mut rest, _)) = self.flows_with_and_without_open(rules, &relations) else {
            return unproven;
        };
        let flows: Vec<_> = discontinued.iter().copied().map(Rounded::of).collect();
        // Each selection takes the rounding of all flows, as in `flows_with_and_without_open`.
        for flow in &flows {
            rest.rounding += &flow.rounding;
        }
        let gives_change_in_cash = |selection: usize| {
            let mut rest = rest.clone();
            for (index, flow) in flows.iter().enumerate() {
                if is_selected(selection, index) {
                    rest.value -= &flow.value;
                }
            }
            rest.is_within_rounding()
        };
        let all = (1 << flows.len()) - 1;
        if !gives_change_in_cash(all) {
            return unproven;
        }
        let has_separate_flows = |selection: usize| {
            is_separate
                .iter()
                .enumerate()
                .all(|(index, is_separate)| !is_separate || is_selected(selection, index))
        };
        let selections: Vec<_> = (0..=all)
            .filter(|&bits| has_separate_flows(bits) && gives_change_in_cash(bits))
            .collect();
        (0..flows.len())
            .map(|index| selections.iter().all(|&bits| is_selected(bits, index)))
            .collect()
    }

    /// Returns the value of `concept`, zero if the period has no candidate for it, or `None` if a conflict blocks
    /// it.
    fn resolved_or_zero(&self, concept: CanonicalElementKind) -> Option<Rounded> {
        match self.candidate(concept) {
            None => Some(Rounded::default()),
            Some(CandidateValue::Blocked) => None,
            Some(CandidateValue::Reported {
                value, decimals, ..
            }) => Some(Rounded {
                value: value.clone(),
                rounding: half_unit(*decimals),
            }),
        }
    }

    /// Returns the value of `concept`, zero if the filing does not report it, or `None` if a conflict blocks it.
    fn reported_or_zero(&self, concept: &ConceptName) -> Option<Rounded> {
        match self.values.get(concept) {
            None => Some(Rounded::default()),
            Some(None) => None,
            Some(Some(reported)) => Some(Rounded::of(*reported)),
        }
    }

    /// Returns `true` if the net change in cash holds the discontinued flow of each total that `relations` leaves
    /// open.
    fn has_separate_flows(&self, rules: &[FlowPartRule], relations: &[Option<Relation>]) -> bool {
        self.flows_with_and_without_open(rules, relations)
            .is_some_and(|(with_open, without_open)| {
                with_open.is_within_rounding() && !without_open.is_within_rounding()
            })
    }

    /// Returns what the flows of the period leave of the net change in cash, first with and then without the
    /// discontinued flows that `relations` leaves open. Returns `None` if the period has no net change in cash, or a
    /// conflict blocks one of the values.
    fn flows_with_and_without_open(
        &self,
        rules: &[FlowPartRule],
        relations: &[Option<Relation>],
    ) -> Option<(Rounded, Rounded)> {
        self.candidate(CashFlowConcept::NetChangeInCash.element())?;
        let mut rest = self.resolved_or_zero(CashFlowConcept::NetChangeInCash.element())?;
        rest.subtract(&self.resolved_or_zero(CashFlowConcept::ExchangeRateEffect.element())?);
        let mut open = Rounded::default();
        for (rule, relation) in rules.iter().zip(relations) {
            if self.candidate(rule.total).is_some() {
                rest.subtract(&self.resolved_or_zero(rule.total)?);
                continue;
            }
            rest.subtract(&self.reported_or_zero(&rule.continuing)?);
            let discontinued = self.reported_or_zero(&rule.discontinued)?;
            match relation {
                Some(Relation::Separate) => rest.subtract(&discontinued),
                Some(Relation::Inside) => {}
                None => open.add(&discontinued),
            }
        }
        // Both sides take the rounding of the open flows. If their sum is within the rounding, it proves nothing.
        rest.rounding += &open.rounding;
        let mut with_open = rest.clone();
        with_open.value -= &open.value;
        Some((with_open, rest))
    }
}

/// Returns `true` if the bit of `index` is set in `selection`.
const fn is_selected(selection: usize, index: usize) -> bool {
    selection & (1 << index) != 0
}

/// Returns each plug-in that resolves a concept of the facts and has flow part rules, once.
fn plugins_of<'a>(copies: &Copies<'_>, registry: &Registry<'a>) -> Vec<&'a dyn FlowPartRules> {
    let mut families = BTreeSet::new();
    let mut releases = BTreeSet::new();
    copies
        .facts
        .iter()
        .map(|fact| fact.concept.family())
        .filter(|family| families.insert(*family))
        .filter_map(|family| registry.flow_part_rules(family))
        .filter(|plugin| releases.insert(&plugin.release().id))
        .collect()
}

/// Returns each candidate without dimensions by period and standard concept.
fn totals_by_period(
    candidates: &[Candidate],
) -> BTreeMap<PeriodKey, BTreeMap<CanonicalElementKind, &Candidate>> {
    let mut totals: BTreeMap<PeriodKey, BTreeMap<_, _>> = BTreeMap::new();
    for candidate in candidates.iter().filter(|row| row.dimensions.is_empty()) {
        totals
            .entry(PeriodKey::of_candidate(candidate))
            .or_default()
            .insert(candidate.concept, candidate);
    }
    totals
}

/// Returns the relation that each role of `sums` with both flows gives, or `None` if no role gives one or two
/// roles differ.
fn relation_in_linkbase(rule: &FlowPartRule, sums: &FiledSums<'_>) -> Option<Relation> {
    let mut relations = sums
        .by_role
        .values()
        .filter_map(|children| relation_in_role(rule, children));
    let first = relations.next()?;
    relations.all(|relation| relation == first).then_some(first)
}

/// Returns the relation of the two flows in one role, or `None` if the role does not add both up.
fn relation_in_role(
    rule: &FlowPartRule,
    children: &BTreeMap<&ConceptName, Vec<&CalculationArc>>,
) -> Option<Relation> {
    let is_added = |weights: &BTreeMap<&ConceptName, BigDecimal>, concept: &ConceptName| {
        weights.get(concept).is_some_and(One::is_one)
    };
    if is_added(
        &weights_below(&rule.continuing, children),
        &rule.discontinued,
    ) {
        return Some(Relation::Inside);
    }
    children
        .keys()
        .map(|parent| weights_below(parent, children))
        .any(|weights| {
            is_added(&weights, &rule.continuing) && is_added(&weights, &rule.discontinued)
        })
        .then_some(Relation::Separate)
}

/// Returns each concept below `root` with its weight in the sum of `root`.
fn weights_below<'a>(
    root: &ConceptName,
    children: &BTreeMap<&'a ConceptName, Vec<&'a CalculationArc>>,
) -> BTreeMap<&'a ConceptName, BigDecimal> {
    let mut weights: BTreeMap<&ConceptName, BigDecimal> = BTreeMap::new();
    let mut open = vec![(root, BigDecimal::one())];
    while let Some((parent, weight)) = open.pop() {
        for arc in children.get(parent).into_iter().flatten() {
            if &arc.child != root && !weights.contains_key(&arc.child) {
                let weight = &weight * &arc.weight;
                weights.insert(&arc.child, weight.clone());
                open.push((&arc.child, weight));
            }
        }
    }
    weights
}

/// Returns the candidate of the total that `relation` gives for `parts`.
fn candidate(
    rule: &FlowPartRule,
    plugin: &dyn FlowPartRules,
    key: &PeriodKey,
    parts: &Parts<'_>,
    relation: Relation,
) -> Candidate {
    let (counted, rule_id, confidence) = match relation {
        Relation::Separate => (
            vec![parts.continuing, parts.discontinued],
            &rule.sum_rule,
            Confidence::Computed,
        ),
        Relation::Inside => (vec![parts.continuing], &rule.part_rule, Confidence::Synonym),
    };
    let decimals: Option<Vec<_>> = counted.iter().map(|flow| flow.fact.decimals).collect();
    Candidate {
        source: parts.continuing.fact.source.clone(),
        entity: key.entity.clone(),
        concept: rule.total,
        period: key.period,
        unit: key.unit.clone(),
        dimensions: Dimensions::default(),
        value: CandidateValue::Reported {
            value: counted.iter().map(|flow| flow.value).sum(),
            decimals: decimals.and_then(|decimals| decimals.into_iter().min()),
            confidence,
        },
        rule: rule_id.clone(),
        release: plugin.release().clone(),
        inputs: counted.iter().map(|flow| flow.fact.key()).collect(),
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
    use crate::core::fact::{AsIsFact, Dimensions};
    use crate::tests::fixtures::sample_fact::{date, fact, source};
    use crate::us_gaap::UsGaap;

    const TOTAL: &str = "NetCashProvidedByUsedInOperatingActivities";
    const CONTINUING: &str = "NetCashProvidedByUsedInOperatingActivitiesContinuingOperations";
    const DISCONTINUED: &str = "CashProvidedByUsedInOperatingActivitiesDiscontinuedOperations";
    const INVESTING: &str = "NetCashProvidedByUsedInInvestingActivities";
    const INVESTING_CONTINUING: &str =
        "NetCashProvidedByUsedInInvestingActivitiesContinuingOperations";
    const INVESTING_DISCONTINUED: &str =
        "CashProvidedByUsedInInvestingActivitiesDiscontinuedOperations";
    const FINANCING: &str = "NetCashProvidedByUsedInFinancingActivities";
    const FINANCING_DISCONTINUED: &str =
        "CashProvidedByUsedInFinancingActivitiesDiscontinuedOperations";
    const ALL_DISCONTINUED: &str = "NetCashProvidedByUsedInDiscontinuedOperations";
    const EXCHANGE_RATES: &str = "EffectOfExchangeRateOnCashAndCashEquivalents";
    const CHANGE_IN_CASH: &str = "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsPeriodIncreaseDecreaseIncludingExchangeRateEffect";

    /// One arc: the role, the parent, the child, and the weight.
    type Arc<'a> = (&'a str, &'a str, &'a str, i64);

    /// Returns the concept of `name`. [`LINE`] is an element of the filer, and every other name is one of US GAAP.
    fn concept(name: &str) -> ConceptName {
        let prefix = if name == LINE {
            "sec:0000085961-26-000007"
        } else {
            "us-gaap"
        };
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
        let filing = source("0000732717-26-000206", date(2026, 7, 24));
        rows.iter()
            .map(|(name, value)| AsIsFact {
                concept: concept(name),
                ..fact(&filing, name, &format!("{value}000000"))
            })
            .collect()
    }

    fn candidates_of(facts: &[AsIsFact], sums: &[Arc<'_>]) -> Vec<Candidate> {
        labeled_candidates_of(facts, sums, &LineLabels::default())
    }

    fn labeled_candidates_of(
        facts: &[AsIsFact],
        sums: &[Arc<'_>],
        labels: &LineLabels,
    ) -> Vec<Candidate> {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in, the creation should always succeed")
            .with_flow_part_rules(&us_gaap)
            .expect("Given the rules of the one plug-in, the registry should always take them");
        let copies = more_precise(facts);
        let resolved = resolve_aliases(&copies, &registry);
        add_flow_parts(resolved, &copies, &arcs(sums), labels, &registry).candidates
    }

    /// Returns the value in million USD and the rule of each candidate of `total`.
    fn values_of(
        total: CashFlowConcept,
        facts: &[AsIsFact],
        sums: &[Arc<'_>],
    ) -> Vec<(BigDecimal, String)> {
        amounts_of(total, candidates_of(facts, sums))
    }

    /// Returns the value in million USD and the rule of each of `candidates` for `total`.
    fn amounts_of(total: CashFlowConcept, candidates: Vec<Candidate>) -> Vec<(BigDecimal, String)> {
        candidates
            .into_iter()
            .filter(|candidate| candidate.concept == total.element())
            .map(|candidate| match candidate.value {
                CandidateValue::Reported { value, .. } => {
                    (value / 1_000_000, candidate.rule.to_string())
                }
                CandidateValue::Blocked => (BigDecimal::from(-1), "blocked".to_string()),
            })
            .collect()
    }

    /// Returns what [`values_of`] returns for the operating cash flow of `rows`.
    fn operating(rows: &[(&str, i64)], sums: &[Arc<'_>]) -> Vec<(BigDecimal, String)> {
        values_of(CashFlowConcept::OperatingCashFlow, &facts(rows), sums)
    }

    fn one(value: i64, rule: &str) -> Vec<(BigDecimal, String)> {
        vec![(BigDecimal::from(value), rule.to_string())]
    }

    #[test]
    fn should_add_both_flows_when_the_linkbase_adds_them_up_to_one_parent() {
        let rows = [(CONTINUING, 7595), (DISCONTINUED, -38)];
        let sums = [
            ("cash", CHANGE_IN_CASH, CONTINUING, 1),
            ("cash", CHANGE_IN_CASH, ALL_DISCONTINUED, 1),
            ("cash", ALL_DISCONTINUED, DISCONTINUED, 1),
        ];

        let expected_result = one(7557, "us-gaap/proven-sum/operating-cash-flow@1");

        let result = operating(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_continuing_flow_when_the_linkbase_places_the_discontinued_flow_below_it() {
        let rows = [(CONTINUING, 500), (DISCONTINUED, -15)];
        let sums = [
            ("cash", CHANGE_IN_CASH, CONTINUING, 1),
            ("cash", CONTINUING, DISCONTINUED, 1),
        ];

        let expected_result = one(500, "us-gaap/proven-part/operating-cash-flow@1");

        let result = operating(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_two_roles_of_the_linkbase_differ() {
        let rows = [(CONTINUING, 500), (DISCONTINUED, -15)];
        let sums = [
            ("cash", CONTINUING, DISCONTINUED, 1),
            ("note", TOTAL, CONTINUING, 1),
            ("note", TOTAL, DISCONTINUED, 1),
        ];

        let expected_result = Vec::new();

        let result = operating(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_linkbase_subtracts_the_discontinued_flow() {
        let rows = [(CONTINUING, 500), (DISCONTINUED, -15)];
        let sums = [
            ("cash", CHANGE_IN_CASH, CONTINUING, 1),
            ("cash", CHANGE_IN_CASH, DISCONTINUED, -1),
        ];

        let expected_result = Vec::new();

        let result = operating(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_both_flows_when_only_their_sum_gives_the_change_in_cash() {
        let rows = [
            (CONTINUING, 500),
            (DISCONTINUED, -40),
            (INVESTING, -200),
            (FINANCING, -100),
            (EXCHANGE_RATES, 5),
            (CHANGE_IN_CASH, 165),
        ];

        let expected_result = one(460, "us-gaap/proven-sum/operating-cash-flow@1");

        let result = operating(&rows, &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_both_flows_when_the_change_in_cash_differs_by_the_rounding() {
        let rows = [
            (CONTINUING, 500),
            (DISCONTINUED, -40),
            (INVESTING, -200),
            (FINANCING, -100),
            (CHANGE_IN_CASH, 161),
        ];

        let expected_result = one(460, "us-gaap/proven-sum/operating-cash-flow@1");

        let result = operating(&rows, &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_only_the_continuing_flow_gives_the_change_in_cash() {
        let rows = [
            (CONTINUING, 500),
            (DISCONTINUED, -40),
            (INVESTING, -200),
            (FINANCING, -100),
            (CHANGE_IN_CASH, 200),
        ];

        let expected_result = Vec::new();

        let result = operating(&rows, &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_discontinued_flow_is_within_the_rounding() {
        let rows = [
            (CONTINUING, 500),
            (DISCONTINUED, -2),
            (INVESTING, -200),
            (CHANGE_IN_CASH, 298),
        ];

        let expected_result = Vec::new();

        let result = operating(&rows, &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_change_in_cash_contradicts_a_flow_below_the_continuing_flow() {
        let rows = [
            (CONTINUING, 500),
            (DISCONTINUED, -40),
            (INVESTING, -200),
            (FINANCING, -100),
            (CHANGE_IN_CASH, 160),
        ];
        let sums = [("cash", CONTINUING, DISCONTINUED, 1)];

        let expected_result = Vec::new();

        let result = operating(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_continuing_flow_when_the_change_in_cash_also_fits_with_the_flow_inside() {
        let rows = [
            (CONTINUING, 500),
            (DISCONTINUED, -1),
            (INVESTING_CONTINUING, -200),
            (INVESTING_DISCONTINUED, 30),
            (FINANCING, -100),
            (CHANGE_IN_CASH, 230),
        ];
        let sums = [("cash", CONTINUING, DISCONTINUED, 1)];

        let expected_result = one(500, "us-gaap/proven-part/operating-cash-flow@1");

        let result = operating(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_discontinued_flows_cancel_each_other() {
        let rows = [
            (CONTINUING, 500),
            (DISCONTINUED, -40),
            (INVESTING_CONTINUING, -200),
            (INVESTING_DISCONTINUED, 40),
            (FINANCING, -100),
            (CHANGE_IN_CASH, 200),
        ];

        let expected_result = Vec::new();

        let result = operating(&rows, &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_filing_reports_no_change_in_cash() {
        let rows = [(CONTINUING, 40), (DISCONTINUED, -40)];

        let expected_result = Vec::new();

        let result = operating(&rows, &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_a_conflict_blocks_another_flow() {
        let mut facts = facts(&[
            (CONTINUING, 500),
            (DISCONTINUED, -40),
            (FINANCING, -100),
            (CHANGE_IN_CASH, 360),
            (INVESTING, -200),
            (INVESTING, -300),
        ]);
        facts[5].copy_rank = 1;

        let expected_result = Vec::new();

        let result = values_of(CashFlowConcept::OperatingCashFlow, &facts, &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_the_investing_flows_when_the_change_in_cash_proves_them() {
        let facts = facts(&[
            (TOTAL, 500),
            (INVESTING_CONTINUING, -200),
            (INVESTING_DISCONTINUED, 30),
            (FINANCING, -100),
            (CHANGE_IN_CASH, 230),
        ]);

        let expected_result = one(-170, "us-gaap/proven-sum/investing-cash-flow@1");

        let result = values_of(CashFlowConcept::InvestingCashFlow, &facts, &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_use_the_relation_of_the_linkbase_when_the_change_in_cash_proves_another_flow() {
        let facts = facts(&[
            (CONTINUING, 500),
            (DISCONTINUED, -40),
            (INVESTING_CONTINUING, -200),
            (INVESTING_DISCONTINUED, 30),
            (FINANCING, -100),
            (CHANGE_IN_CASH, 230),
        ]);
        let sums = [("cash", CONTINUING, DISCONTINUED, 1)];

        let expected_result = one(-170, "us-gaap/proven-sum/investing-cash-flow@1");

        let result = values_of(CashFlowConcept::InvestingCashFlow, &facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_total_when_the_filing_reports_it_next_to_its_parts() {
        let rows = [(TOTAL, 470), (CONTINUING, 500), (DISCONTINUED, -30)];
        let sums = [
            ("cash", TOTAL, CONTINUING, 1),
            ("cash", TOTAL, DISCONTINUED, 1),
        ];

        let expected_result = one(470, "us-gaap/alias/operating-cash-flow@1");

        let result = operating(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_part_rule_when_the_discontinued_flow_is_zero() {
        let rows = [(CONTINUING, 500), (DISCONTINUED, 0)];
        let sums = [
            ("cash", TOTAL, CONTINUING, 1),
            ("cash", TOTAL, DISCONTINUED, 1),
        ];

        let expected_result = one(500, "us-gaap/part/operating-cash-flow@1");

        let result = operating(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_only_a_segment_reports_the_two_flows() {
        let mut facts = facts(&[(CONTINUING, 500), (DISCONTINUED, -30)]);
        for fact in &mut facts {
            fact.context.dimensions = Dimensions::new([("BusinessSegments", "Cloud")])
                .expect("Given one hardcoded axis and member, the creation should always succeed");
        }
        let sums = [
            ("cash", TOTAL, CONTINUING, 1),
            ("cash", TOTAL, DISCONTINUED, 1),
        ];

        let expected_result = Vec::new();

        let result = values_of(CashFlowConcept::OperatingCashFlow, &facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_both_flows_as_inputs_when_their_sum_is_the_total() {
        let facts = facts(&[(CONTINUING, 500), (DISCONTINUED, -30)]);
        let sums = [
            ("cash", TOTAL, CONTINUING, 1),
            ("cash", TOTAL, DISCONTINUED, 1),
        ];

        let expected_result = vec![vec![facts[0].key(), facts[1].key()]];

        let result: Vec<_> = candidates_of(&facts, &sums)
            .into_iter()
            .map(|candidate| candidate.inputs)
            .collect();

        assert_eq!(result, expected_result);
    }

    /// The cash flow statement of Restaurant Brands for 2025 (0001618755-26-000009). Its continuing flows have the
    /// concepts of the totals.
    const RESTAURANT_BRANDS: [(&str, i64); 8] = [
        (TOTAL, 1714),
        (DISCONTINUED, -100),
        (INVESTING, -318),
        (INVESTING_DISCONTINUED, -6),
        (FINANCING, -1436),
        (FINANCING_DISCONTINUED, 25),
        (EXCHANGE_RATES, 16),
        (CHANGE_IN_CASH, -105),
    ];

    #[test]
    fn should_add_the_discontinued_flow_to_the_total_when_only_their_sum_gives_the_change_in_cash()
    {
        let rows = RESTAURANT_BRANDS;

        let expected_result = one(1614, "us-gaap/proven-sum/operating-cash-flow@1");

        let result = operating(&rows, &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_also_correct_the_financing_total_when_the_change_in_cash_proves_the_sum() {
        let facts = facts(&RESTAURANT_BRANDS);

        let expected_result = one(-1411, "us-gaap/proven-sum/financing-cash-flow@1");

        let result = values_of(CashFlowConcept::FinancingCashFlow, &facts, &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_total_when_it_gives_the_change_in_cash_alone() {
        let mut rows = RESTAURANT_BRANDS;
        rows[7] = (CHANGE_IN_CASH, -24);

        let expected_result = one(1714, "us-gaap/alias/operating-cash-flow@1");

        let result = operating(&rows, &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_total_when_nothing_gives_the_change_in_cash() {
        let mut rows = RESTAURANT_BRANDS;
        rows[7] = (CHANGE_IN_CASH, 300);

        let expected_result = one(1714, "us-gaap/alias/operating-cash-flow@1");

        let result = operating(&rows, &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_total_when_the_filing_reports_no_change_in_cash() {
        let rows = &RESTAURANT_BRANDS[..7];

        let expected_result = one(1714, "us-gaap/alias/operating-cash-flow@1");

        let result = operating(rows, &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_total_when_the_linkbase_places_the_discontinued_flow_below_it() {
        let rows = RESTAURANT_BRANDS;
        let sums = [("cash", TOTAL, DISCONTINUED, 1)];

        let expected_result = one(1714, "us-gaap/alias/operating-cash-flow@1");

        let result = operating(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_every_filed_total_when_the_linkbase_places_one_flow_below_its_total() {
        let rows = RESTAURANT_BRANDS;
        let sums = [("cash", INVESTING, INVESTING_DISCONTINUED, 1)];

        let expected_result = one(1714, "us-gaap/alias/operating-cash-flow@1");

        let result = operating(&rows, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_total_when_another_discontinued_flow_has_no_total() {
        let rows = [
            (TOTAL, 500),
            (DISCONTINUED, -40),
            (INVESTING_DISCONTINUED, 40),
            (FINANCING, -100),
            (CHANGE_IN_CASH, 400),
        ];

        let expected_result = one(500, "us-gaap/alias/operating-cash-flow@1");

        let result = operating(&rows, &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_total_when_a_conflict_blocks_another_discontinued_flow() {
        let mut facts = facts(&[
            (TOTAL, 500),
            (DISCONTINUED, -40),
            (INVESTING, -200),
            (FINANCING, -100),
            (CHANGE_IN_CASH, 160),
            (INVESTING_DISCONTINUED, 30),
            (INVESTING_DISCONTINUED, 35),
        ]);
        facts[6].copy_rank = 1;

        let expected_result = one(500, "us-gaap/alias/operating-cash-flow@1");

        let result = values_of(CashFlowConcept::OperatingCashFlow, &facts, &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_total_when_the_filing_gives_only_the_two_parts_of_another_flow() {
        let facts = facts(&[
            (TOTAL, 500),
            (DISCONTINUED, -40),
            (INVESTING_CONTINUING, -200),
            (INVESTING_DISCONTINUED, 30),
            (FINANCING, -100),
            (CHANGE_IN_CASH, 190),
        ]);

        let expected_result = one(500, "us-gaap/alias/operating-cash-flow@1");

        let result = values_of(CashFlowConcept::OperatingCashFlow, &facts, &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_correct_the_investing_total_when_its_discontinued_flow_is_the_smallest() {
        let facts = facts(&RESTAURANT_BRANDS);

        let expected_result = one(-324, "us-gaap/proven-sum/investing-cash-flow@1");

        let result = values_of(CashFlowConcept::InvestingCashFlow, &facts, &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_correct_the_investing_total_when_the_linkbase_separates_the_flow_that_cancels_its_own()
     {
        let facts = facts(&[
            (TOTAL, 500),
            (DISCONTINUED, -30),
            (INVESTING, -200),
            (INVESTING_DISCONTINUED, 30),
            (CHANGE_IN_CASH, 300),
        ]);
        let sums = [
            ("cash", CHANGE_IN_CASH, TOTAL, 1),
            ("cash", CHANGE_IN_CASH, DISCONTINUED, 1),
        ];

        let expected_result = one(-170, "us-gaap/proven-sum/investing-cash-flow@1");

        let result = values_of(CashFlowConcept::InvestingCashFlow, &facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_total_when_the_filing_gives_no_discontinued_flow_of_the_activity() {
        let mut rows = RESTAURANT_BRANDS;
        rows[1] = (ALL_DISCONTINUED, -81);

        let expected_result = one(1714, "us-gaap/alias/operating-cash-flow@1");

        let result = operating(&rows, &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_total_when_the_discontinued_flows_are_within_the_rounding() {
        let rows = [
            (TOTAL, 500),
            (DISCONTINUED, -1),
            (INVESTING, -200),
            (FINANCING, -100),
            (CHANGE_IN_CASH, 199),
        ];

        let expected_result = one(500, "us-gaap/alias/operating-cash-flow@1");

        let result = operating(&rows, &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_total_when_the_change_in_cash_also_fits_without_its_discontinued_flow()
    {
        let rows = [
            (TOTAL, 500),
            (DISCONTINUED, -1),
            (INVESTING, -200),
            (INVESTING_DISCONTINUED, 30),
            (FINANCING, -100),
            (CHANGE_IN_CASH, 229),
        ];

        let expected_result = one(500, "us-gaap/alias/operating-cash-flow@1");

        let result = operating(&rows, &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_correct_the_total_when_only_the_flow_of_another_total_is_within_the_rounding() {
        let facts = facts(&[
            (TOTAL, 500),
            (DISCONTINUED, -1),
            (INVESTING, -200),
            (INVESTING_DISCONTINUED, 30),
            (FINANCING, -100),
            (CHANGE_IN_CASH, 229),
        ]);

        let expected_result = one(-170, "us-gaap/proven-sum/investing-cash-flow@1");

        let result = values_of(CashFlowConcept::InvestingCashFlow, &facts, &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_value_of_a_segment_when_the_total_of_the_company_changes() {
        let facts = facts(&RESTAURANT_BRANDS);
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in, the creation should always succeed")
            .with_flow_part_rules(&us_gaap)
            .expect("Given the rules of the one plug-in, the registry should always take them");
        let copies = more_precise(&facts);
        let mut resolved = resolve_aliases(&copies, &registry);
        let mut segment = resolved
            .candidates
            .iter()
            .find(|candidate| candidate.concept == CashFlowConcept::OperatingCashFlow.element())
            .cloned()
            .expect(
                "Given a filing with an operating cash flow, it should always have a candidate",
            );
        segment.dimensions = Dimensions::new([("BusinessSegments", "Cloud")])
            .expect("Given one hardcoded axis and member, the creation should always succeed");
        resolved.candidates.push(segment.clone());

        let expected_result = vec![segment];

        let result: Vec<_> =
            add_flow_parts(resolved, &copies, &[], &LineLabels::default(), &registry)
                .candidates
                .into_iter()
                .filter(|candidate| !candidate.dimensions.is_empty())
                .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_filed_total_and_the_discontinued_flow_as_inputs_of_the_corrected_total() {
        let facts = facts(&RESTAURANT_BRANDS);

        let expected_result = vec![vec![facts[0].key(), facts[1].key()]];

        let result: Vec<_> = candidates_of(&facts, &[])
            .into_iter()
            .filter(|candidate| candidate.concept == CashFlowConcept::OperatingCashFlow.element())
            .map(|candidate| candidate.inputs)
            .collect();

        assert_eq!(result, expected_result);
    }

    /// The line of Ryder for its discontinued operating flow. Only its label names the activity.
    const LINE: &str = "CashPeriodIncreaseDecreaseDiscontinuedOperations";
    const LINE_LABEL: &str = "Net cash used by operating activities from discontinued operations";

    /// The cash flow statement of Ryder for 2025 (0000085961-26-000007). The discontinued flow is within the rounding.
    const RYDER: [(&str, i64); 6] = [
        (TOTAL, 2594),
        (LINE, -1),
        (INVESTING, -1650),
        (FINANCING, -912),
        (EXCHANGE_RATES, 13),
        (CHANGE_IN_CASH, 44),
    ];

    /// The arcs of Ryder, which add the total and the discontinued flow up to the change in cash.
    const RYDER_SUMS: [Arc<'_>; 2] = [
        ("cash", CHANGE_IN_CASH, TOTAL, 1),
        ("cash", CHANGE_IN_CASH, LINE, 1),
    ];

    /// Returns the value in million USD and the rule of the operating cash flow of `rows`, with one label per pair of line
    /// and label.
    fn labeled_operating(
        rows: &[(&str, i64)],
        sums: &[Arc<'_>],
        labels: &[(&str, &str)],
    ) -> Vec<(BigDecimal, String)> {
        let labels = labels
            .iter()
            .map(|(line, label)| (concept(line), (*label).to_owned()))
            .collect();
        amounts_of(
            CashFlowConcept::OperatingCashFlow,
            labeled_candidates_of(&facts(rows), sums, &labels),
        )
    }

    #[test]
    fn should_add_the_labeled_flow_to_the_total_when_the_linkbase_adds_both_up() {
        let rows = RYDER;
        let sums = RYDER_SUMS;
        let labels = [(LINE, LINE_LABEL)];

        let expected_result = one(2593, "us-gaap/proven-sum/operating-cash-flow@1");

        let result = labeled_operating(&rows, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_total_when_the_labeled_flow_is_within_the_rounding_and_no_linkbase_adds_it()
     {
        let rows = RYDER;
        let sums = [];
        let labels = [(LINE, LINE_LABEL)];

        let expected_result = one(2594, "us-gaap/alias/operating-cash-flow@1");

        let result = labeled_operating(&rows, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_total_when_the_linkbase_adds_both_up_but_the_change_in_cash_does_not_fit()
     {
        let mut rows = RYDER;
        rows[5] = (CHANGE_IN_CASH, 300);
        let sums = RYDER_SUMS;
        let labels = [(LINE, LINE_LABEL)];

        let expected_result = one(2594, "us-gaap/alias/operating-cash-flow@1");

        let result = labeled_operating(&rows, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_total_when_the_line_has_no_label() {
        let rows = RYDER;
        let sums = RYDER_SUMS;
        let labels = [];

        let expected_result = one(2594, "us-gaap/alias/operating-cash-flow@1");

        let result = labeled_operating(&rows, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_the_labeled_flow_to_the_total_when_only_the_change_in_cash_proves_it() {
        let mut rows = RESTAURANT_BRANDS;
        rows[1] = (LINE, -100);
        let sums = [];
        let labels = [(LINE, LINE_LABEL)];

        let expected_result = one(1614, "us-gaap/proven-sum/operating-cash-flow@1");

        let result = labeled_operating(&rows, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_investing_total_when_a_conflict_blocks_the_labeled_line() {
        let mut facts = facts(&[
            (TOTAL, 500),
            (INVESTING, -200),
            (INVESTING_DISCONTINUED, -40),
            (CHANGE_IN_CASH, 260),
            (LINE, -30),
            (LINE, -35),
        ]);
        facts[5].copy_rank = 1;
        let labels = LineLabels::from_iter([(concept(LINE), LINE_LABEL.to_owned())]);

        let expected_result = one(-200, "us-gaap/alias/investing-cash-flow@1");

        let result = amounts_of(
            CashFlowConcept::InvestingCashFlow,
            labeled_candidates_of(&facts, &[], &labels),
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_the_labeled_flow_to_the_continuing_flow_when_the_filing_reports_no_total() {
        let rows = [
            (CONTINUING, 500),
            (ALL_DISCONTINUED, -30),
            (CHANGE_IN_CASH, 470),
        ];
        let sums = [];
        let labels = [(ALL_DISCONTINUED, LINE_LABEL)];

        let expected_result = one(470, "us-gaap/proven-sum/operating-cash-flow@1");

        let result = labeled_operating(&rows, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_total_when_the_label_has_a_word_of_another_amount() {
        let mut rows = RESTAURANT_BRANDS;
        rows[1] = (LINE, -100);
        let sums = [];
        let labels = [(
            LINE,
            "Other operating activities of discontinued operations",
        )];

        let expected_result = one(1714, "us-gaap/alias/operating-cash-flow@1");

        let result = labeled_operating(&rows, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_total_when_two_lines_have_the_label() {
        let rows = [
            (TOTAL, 500),
            (LINE, -40),
            ("SecondLine", -10),
            (CHANGE_IN_CASH, 460),
        ];
        let sums = [];
        let labels = [(LINE, LINE_LABEL), ("SecondLine", LINE_LABEL)];

        let expected_result = one(500, "us-gaap/alias/operating-cash-flow@1");

        let result = labeled_operating(&rows, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_total_when_the_labels_of_the_line_name_two_activities() {
        let mut rows = RESTAURANT_BRANDS;
        rows[1] = (LINE, -100);
        let sums = [];
        let labels = [
            (LINE, LINE_LABEL),
            (LINE, "Investing activities of discontinued operations"),
        ];

        let expected_result = one(1714, "us-gaap/alias/operating-cash-flow@1");

        let result = labeled_operating(&rows, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_flow_of_the_rule_when_the_filing_also_labels_another_line() {
        let rows = [
            (TOTAL, 500),
            (DISCONTINUED, -40),
            (LINE, -70),
            (CHANGE_IN_CASH, 460),
        ];
        let sums = [];
        let labels = [(LINE, LINE_LABEL)];

        let expected_result = one(460, "us-gaap/proven-sum/operating-cash-flow@1");

        let result = labeled_operating(&rows, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_correct_the_investing_total_when_its_discontinued_flow_has_the_label_of_another_activity()
     {
        let facts = facts(&[
            (TOTAL, 500),
            (INVESTING, -200),
            (INVESTING_DISCONTINUED, -40),
            (CHANGE_IN_CASH, 260),
        ]);
        let labels =
            LineLabels::from_iter([(concept(INVESTING_DISCONTINUED), LINE_LABEL.to_owned())]);

        let expected_result = one(-240, "us-gaap/proven-sum/investing-cash-flow@1");

        let result = amounts_of(
            CashFlowConcept::InvestingCashFlow,
            labeled_candidates_of(&facts, &[], &labels),
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_correct_the_investing_total_when_a_label_of_the_operating_total_names_its_discontinued_flow()
     {
        let facts = facts(&[
            (TOTAL, 500),
            (INVESTING, -200),
            (INVESTING_DISCONTINUED, -40),
            (CHANGE_IN_CASH, 260),
        ]);
        let labels = LineLabels::from_iter([(concept(TOTAL), LINE_LABEL.to_owned())]);

        let expected_result = one(-240, "us-gaap/proven-sum/investing-cash-flow@1");

        let result = amounts_of(
            CashFlowConcept::InvestingCashFlow,
            labeled_candidates_of(&facts, &[], &labels),
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_the_labeled_flow_to_the_continuing_flow_when_only_the_linkbase_proves_it() {
        let rows = [(CONTINUING, 500), (ALL_DISCONTINUED, -30)];
        let sums = [
            ("cash", CHANGE_IN_CASH, CONTINUING, 1),
            ("cash", CHANGE_IN_CASH, ALL_DISCONTINUED, 1),
        ];
        let labels = [(ALL_DISCONTINUED, LINE_LABEL)];

        let expected_result = one(470, "us-gaap/proven-sum/operating-cash-flow@1");

        let result = labeled_operating(&rows, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_correct_the_total_when_the_linkbase_separates_only_the_flow_within_the_rounding() {
        let rows = [
            (TOTAL, 500),
            (DISCONTINUED, -1),
            (INVESTING, -200),
            (INVESTING_DISCONTINUED, 30),
            (FINANCING, -100),
            (CHANGE_IN_CASH, 229),
        ];
        let sums = [
            ("cash", CHANGE_IN_CASH, TOTAL, 1),
            ("cash", CHANGE_IN_CASH, DISCONTINUED, 1),
        ];

        let expected_result = one(499, "us-gaap/proven-sum/operating-cash-flow@1");

        let result = operating(&rows, &sums);

        assert_eq!(result, expected_result);
    }
}

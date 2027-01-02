//! # Proven Part
//!
//! Provides [`add_proven_parts`], which finds a part that is the whole of its standard concept in the
//! calculation linkbase of the filer.
//!
//! The part rule of [`resolve_aliases`](super::alias::resolve_aliases) stops at each other part, also if the
//! filing reports that other part only as a detail inside the first one. The calculation of the filer tells the
//! two cases apart. It also shows that a filed total is not the total of the income statement, or that a part is only
//! one line of a larger part.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};

use bigdecimal::{One, Signed};

use super::alias::{FilingCandidates, plugins};
use super::candidate::{Candidate, CandidateValue, SeriesKey};
use super::concept::ConceptName;
use super::confidence::Confidence;
use super::dedup::{Copies, numbers_agree};
use super::elements::{CanonicalElementKind, CashFlowConcept, IncomeStatementConcept};
use super::fact::Dimensions;
use super::filed_sum::{
    FiledSums, PeriodKey, Reported, SumsOfRole, Values, adds_up, is_not_zero, values_by_period,
};
use super::line_labels::LineLabels;
use super::taxonomy::Taxonomy;
use super::taxonomy::reference::{CalculationArc, ConceptAliases, PartAliases};
use super::taxonomy::registry::Registry;

/// Each standard concept whose part a calculation can prove, with its proof.
const PROOFS: [(CanonicalElementKind, Proof); 4] = [
    (
        IncomeStatementConcept::Revenue.element(),
        Proof::LeadsTo(IncomeStatementConcept::OperatingIncome.element()),
    ),
    (
        IncomeStatementConcept::PretaxIncome.element(),
        Proof::Bears(IncomeStatementConcept::IncomeTaxExpense.element()),
    ),
    (
        IncomeStatementConcept::NetIncomeAttributableToParent.element(),
        Proof::LeftOf(IncomeStatementConcept::NetIncome.element()),
    ),
    (
        CashFlowConcept::ExchangeRateEffect.element(),
        Proof::OnlyEffectOf(CashFlowConcept::NetChangeInCash.element()),
    ),
];

/// The texts in the name or the label of a line that say that the amount belongs to the owners of a subsidiary, in
/// lowercase.
const OTHER_OWNERS: [&str; 4] = ["noncontrolling", "non-controlling", "minority", "subsidiar"];

/// The texts of [`OTHER_OWNERS`] that name the owners themselves, in lowercase.
const NONCONTROLLING_OWNERS: [&str; 3] = ["noncontrolling", "non-controlling", "minority"];

/// The texts in the name or the label of a line that name temporary equity, in lowercase. The parent can also have such equity,
/// such as the redeemable shares of a blank check company.
const TEMPORARY_EQUITY: [&str; 2] = ["temporaryequity", "temporary equity"];

/// The texts in the name or the label of a line that say that the amount is no share of the net income, or that the
/// shareholders of the parent also hold a part of it, in lowercase. The text `deemed` also stops a line that names redeemed
/// interests, so this rule then gives no value. [`adjusts_a_redeemable_interest`] holds the exception.
const NO_SHARE_OF_OTHERS: [&str; 7] = [
    "accretion",
    "redemption",
    "adjustment",
    "repurchase",
    "deemed",
    "participating",
    "dilut",
];

/// The texts in the name or the label of a line that stop an adjustment of a redeemable interest, in lowercase. They say that the
/// amount is another kind of adjustment, or that the shares of the parent have a part of it.
const NO_ADJUSTMENT_OF_OTHERS: [&str; 11] = [
    "repurchase",
    "deemed",
    "participating",
    "dilut",
    "prefer",
    "ordinary",
    "common",
    "classa",
    "class a",
    "possibleredemption",
    "possible redemption",
];

/// The texts in the name or the label of a line that say that an interest is redeemable, in lowercase.
const REDEEMABLE: [&str; 2] = ["redeemable", "redemption"];

/// The start of the name of an element of the filer that holds a net income, in lowercase.
const NET_INCOME_NAME: &str = "netincome";

/// The text in the name of an element of the filer that says that a net income covers only the continuing or only the
/// discontinued operations, in lowercase.
const ONE_KIND_OF_OPERATIONS: &str = "continu";

/// The text in the name of an element of the filer that says that the line is the income before the income tax.
/// A name that puts other income between the two words, such as `BeforeEquityMethodInvestmentsIncomeTaxes`,
/// does not hold it.
const PRETAX_NAME: &str = "BeforeIncomeTaxes";

/// The words of a label that name the income tax, in lowercase.
const TAX_WORDS: [&str; 2] = ["tax", "taxes"];

/// The other words that a label can hold after `before`, in lowercase, so that the line is the income before the income tax. Any
/// other word can name income that the line leaves out, such as `before income taxes and other items`.
const PRETAX_LABEL_WORDS: [&str; 21] = [
    "and",
    "benefit",
    "benefits",
    "controlling",
    "credit",
    "expense",
    "expenses",
    "federal",
    "for",
    "from",
    "income",
    "minority",
    "non",
    "noncontrolling",
    "of",
    "on",
    "or",
    "provision",
    "provisions",
    "state",
    "total",
];

/// What a calculation must show so that a part is the whole of its standard concept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Proof {
    /// The part leads to this income, and nothing else adds to it on the way.
    LeadsTo(CanonicalElementKind),
    /// The filer subtracts this expense from the part itself.
    Bears(CanonicalElementKind),
    /// The part is this income after the amounts of the other owners, and nothing else.
    LeftOf(CanonicalElementKind),
    /// The part is the only effect of exchange rates that the filer adds to this change in cash.
    OnlyEffectOf(CanonicalElementKind),
}

impl Proof {
    /// Returns the concept that the proof looks for in the calculation.
    const fn target(self) -> CanonicalElementKind {
        match self {
            Self::LeadsTo(element)
            | Self::Bears(element)
            | Self::LeftOf(element)
            | Self::OnlyEffectOf(element) => element,
        }
    }
}

/// Adds each proven part of a standard concept as a candidate, or puts it in place of a present candidate.
///
/// A part takes the place of four candidates: a stray total, a smaller part, a pretax income that only a note shows, and a net
/// income of the parent that holds the net income of all owners.
///
/// The concepts are the revenue, the pretax income, the net income of the parent, and the effect of exchange rates on
/// cash. `sums` is the calculation linkbase of the filer. It proves that the part is the whole. `labels` holds the labels
/// of its totals and lines.
///
/// Only durations without dimensions count. A period with a candidate of the standard concept, blocked or not,
/// stays as it is, apart from these four cases. The parts are tried in their order, then the parts of
/// [`PartAliases::parts_only_proven`](super::taxonomy::reference::PartAliases::parts_only_proven).
///
/// A part of the revenue is proven if one role of the linkbase holds a chain of sums from the part to the
/// operating income, and each sum of the chain passes three tests:
///
/// 1. The weight of the part, or of the sum below, is 1.
/// 2. No other line with a weight above zero has a value other than zero or a conflict. The exceptions are a gain
///    and other operating income in the sum of the operating income. The name of a gain holds the word `Gain`. The
///    name of other operating income starts with `OtherOperatingIncomeExpense`. Neither name holds the word `Revenue`. The
///    line stands after a cost line with a value other than zero, in the order of the linkbase. For example, Air T
///    adds the gain on the sale of an aircraft after its operating expenses. The rule does not see a second revenue
///    that a cost line nets, or that a cost line holds as a negative value.
/// 3. The lines give the filed value of the sum, within the rounding of the values. A line without a value counts
///    as zero.
///
/// A **stray total** is a revenue that the alias rule took from the filing, but that the income statement does not
/// use. For example, Burlington Northern Santa Fe reports `Revenues` of 105 million USD as a side amount, next to a revenue
/// of 23,421 million USD in the income statement. The proven part replaces the total if both values differ by more
/// than the rounding, and if neither of these holds for a total of the period:
///
/// - A chain of sums with the three tests leads from it to the operating income or to the pretax income.
/// - Sums add it to one of these incomes with the weight 1, directly or through subtotals, whatever else they add.
///   They can fail test 3. A chain through the proven part does not count, because the total is then one line of the
///   part. A sum of an income with another income as a line does not count, because a side amount can stand there.
///
/// Without a proven part, the total stays.
///
/// A **smaller part** is a revenue that the part rule took, but that is only one line of the proven part. For example,
/// `NiSource` adds other revenue of 119.4 million USD to its contract revenue of 6,522.8 million. The result is its
/// `RegulatedOperatingRevenue`. The proven part replaces the smaller part if one sum adds it with the weight 1. No line of
/// the sum with a value has a weight below zero, and the lines give the value of the proven part. Another line can have a
/// negative value, so the proven part can also be lower. Both lines are parts of the revenue in the taxonomy, so a sum
/// of the filer with other income does not count.
///
/// The first part of the pretax income is proven if one sum adds it with the weight 1, subtracts the income tax
/// with the weight -1, and passes test 3. The filer then taxes the part itself. In each such sum, no other line with
/// a value stands before the tax, in the order of the linkbase. So a filer that adds the income of equity method
/// investments before the tax gets no value. Two cases need no order, because some filers list the tax first. Either no other
/// line of the sum has a value, or each label of the filer with the word `before` names the tax first, such as "Income before
/// income taxes and equity in earnings of affiliates".
///
/// This part also replaces a filed total with another value, because the income statement then shows the part, and only a note
/// shows the total. The total stays if a sum subtracts the income tax from a total of the pretax income, also if the sum
/// fails test 3. For example, Advanced Micro Devices reports 4,166 million USD for 2025 in its tax note, with the income of
/// equity method investments. Its income statement shows 4,140 million.
///
/// If the filing does not prove this part, a line that the filer named itself can take its place. It must pass the same
/// tests. If two such lines pass, neither counts. The name of the one line must hold `BeforeIncomeTaxes` and name no
/// gain or loss after it. A sum that also holds a gain or a loss with a value stops the line too, because the line can
/// then leave that amount out.
///
/// If no such line counts, a standard element with another meaning can take the place. It must be the only line of the filing that
/// passes the same tests, without a gain or a loss in the sum. Each label of the filer with the word `before` must
/// say that it is the income before the income tax, and name nothing else that the line leaves out. For example, Broadridge reports
/// `IncomeLossAttributableToParent` with the label "Earnings before income taxes".
///
/// The net income available to common shareholders is the net income of the parent if one sum gives it from the net income
/// with the weight 1, and passes test 3. Each other line with a value must be a share of the owners of a subsidiary, by
/// its name or by one of its labels. If one of these texts names preferred stock, one of them must name a subsidiary. For example, WEC
/// Energy subtracts "Preferred stock dividends of subsidiary". A preferred dividend of the parent stops the rule. So
/// does a line that is no share of the net income, such as a deemed dividend.
///
/// The adjustment of a redeemable noncontrolling interest to its redemption value also counts. The
/// net income of the parent is the amount after this adjustment. For example, `FirstService` subtracts a "Non-controlling interest
/// redemption increment" from its net earnings.
///
/// `NetIncomeLossAttributableToParentDiluted` counts with the same proof. So does the only line that the filer named
/// itself, if its name starts with `NetIncome` and the sum subtracts an amount of other owners. Its name must not
/// limit it to the continuing or the discontinued operations. A line whose name says diluted and not basic also needs a sum that
/// adds no line to the net income. So does a line of the filer if the period has no value for the net income of all owners.
///
/// It also replaces a filed net income of the parent that is the net income of all owners. That is so if the net income
/// has exactly the same value, or if the filing has no value for it and the sum starts from the filed amount. For example, Olin reports
/// 452.0 million USD for 2023 with both elements, and "Net (loss) income attributable to Olin Corporation" of 460.2 million.
/// The rule then has the kind [`RuleId::REPLACED_TOTAL_KIND`](super::rule::RuleId::REPLACED_TOTAL_KIND). If the net income of all
/// owners has no candidate, the filed amount becomes its candidate.
///
/// The effect of exchange rates is proven if one sum adds it to the change in cash with the weight 1 and passes test 3.
/// No sum of the filer adds another part of the effect that has a value. No other line of the sum with a value is or
/// holds an effect, by its name or by the sums of the filer below it. For example, Restaurant Brands International Limited
/// Partnership reports the effect of 16 million USD in its cash flow statement. It repeats the amount in a note as the
/// effect on disposal groups.
///
/// The candidate has the value of the part and the confidence [`Confidence::Synonym`]. Its rule is the part rule with
/// the kind [`RuleId::PROVEN_PART_KIND`](super::rule::RuleId::PROVEN_PART_KIND).
#[must_use]
pub fn add_proven_parts(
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
        let mut taken: BTreeMap<SeriesKey, usize> = candidates
            .iter()
            .enumerate()
            .map(|(position, candidate)| (candidate.series_key(), position))
            .collect();
        let sums = FiledSums::new(sums);
        let periods = values_by_period(copies);
        for plugin in plugins(copies, registry) {
            for (whole, proof) in PROOFS {
                let (Some(whole), Some(target)) = (
                    aliases_of(plugin, whole),
                    aliases_of(plugin, proof.target()),
                ) else {
                    continue;
                };
                let targets = &target.concepts;
                let incomes = incomes_of(plugin);
                for (key, values) in &periods {
                    let proven = match proof {
                        Proof::LeadsTo(_) => first_part(whole, values, |part| {
                            leads_any([part], targets, &sums, values)
                        }),
                        Proof::Bears(_) => first_part(whole, values, |part| {
                            is_first_part(part, whole)
                                && (bears(part, targets, &sums, values)
                                    || (is_taxed(part, targets, &sums, values)
                                        && says_the_tax_comes_first(part, labels, plugin)))
                        })
                        .or_else(|| {
                            own_line(registry, values, |line| bears(line, targets, &sums, values))
                                .filter(|(line, _)| {
                                    names_the_pretax_income(line)
                                        && !leaves_out_a_gain_or_loss(line, targets, &sums, values)
                                })
                        })
                        .or_else(|| {
                            only_line(values, |line| bears(line, targets, &sums, values)).filter(
                                |(line, _)| {
                                    registry.resolver(line.family()).is_some()
                                        && !is_another_income(line)
                                        && says_before_the_income_tax(line, labels, plugin)
                                        && !leaves_out_a_gain_or_loss(line, targets, &sums, values)
                                },
                            )
                        }),
                        Proof::LeftOf(_) => {
                            income_left_of(whole, targets, &sums, values, labels, registry)
                        }
                        Proof::OnlyEffectOf(_) => first_part(whole, values, |part| {
                            is_only_effect_of(part, whole, targets, &sums, values)
                        }),
                    };
                    let Some(candidate) = proven
                        .and_then(|(part, reported)| candidate(plugin, whole, key, part, reported))
                    else {
                        continue;
                    };
                    match taken.get(&candidate.series_key()).copied() {
                        None => add_if_missing(candidate, &mut candidates, &mut taken),
                        Some(position) => {
                            let present = &mut candidates[position];
                            let gives_way = match proof {
                                Proof::LeadsTo(_) => is_stray_total_or_line(
                                    present, &candidate, whole, &incomes, &sums, values,
                                ),
                                Proof::Bears(_) => is_total_without_the_tax(
                                    present, &candidate, whole, targets, &sums,
                                ),
                                Proof::LeftOf(_) | Proof::OnlyEffectOf(_) => false,
                            };
                            if gives_way {
                                *present = candidate;
                            } else if matches!(proof, Proof::LeftOf(_))
                                && is_other_total(present, &candidate, whole)
                                && let Some((line, reported)) =
                                    income_of_all_owners(whole, targets, values)
                            {
                                *present = as_replacement(candidate, whole);
                                if let Some(total) =
                                    self::candidate(plugin, target, key, line, reported)
                                {
                                    add_if_missing(total, &mut candidates, &mut taken);
                                }
                            }
                        }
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

/// Returns the concepts of the operating income and of the pretax income, with the parts of the pretax income.
pub(super) fn incomes_of(plugin: &dyn Taxonomy) -> Vec<ConceptName> {
    [
        IncomeStatementConcept::OperatingIncome,
        IncomeStatementConcept::PretaxIncome,
    ]
    .into_iter()
    .filter_map(|income| aliases_of(plugin, income.element()))
    .flat_map(|aliases| {
        let parts = aliases.parts.iter().flat_map(|parts| &parts.parts);
        aliases.concepts.iter().chain(parts).cloned()
    })
    .collect()
}

/// Returns `candidate` with the rule that says that it takes the place of a filed total of `whole`.
fn as_replacement(candidate: Candidate, whole: &ConceptAliases) -> Candidate {
    let rule = whole
        .parts
        .as_ref()
        .map_or_else(|| candidate.rule.clone(), PartAliases::replaced_rule);
    Candidate { rule, ..candidate }
}

/// Adds `candidate` to `candidates` if `taken`, the position of each series, has no candidate of its series.
fn add_if_missing(
    candidate: Candidate,
    candidates: &mut Vec<Candidate>,
    taken: &mut BTreeMap<SeriesKey, usize>,
) {
    if let Entry::Vacant(entry) = taken.entry(candidate.series_key()) {
        entry.insert(candidates.len());
        candidates.push(candidate);
    }
}

/// Returns `true` if `present` gives way to `proven`, the part that leads to one of `incomes`. It does if it is a filed total
/// that no income uses, or a line of `proven`.
fn is_stray_total_or_line(
    present: &Candidate,
    proven: &Candidate,
    whole: &ConceptAliases,
    incomes: &[ConceptName],
    sums: &FiledSums<'_>,
    values: &Values<'_>,
) -> bool {
    let is_stray_total = is_other_total(present, proven, whole)
        && !leads_any(&whole.concepts, incomes, sums, values)
        && !uses_a_total(whole, proven, incomes, sums, values);
    is_stray_total || is_line_of(present, proven, whole, sums, values)
}

/// Returns `true` if `proven`, the first part of `whole`, replaces `present`, a filed total with another value. It does if no
/// sum subtracts one of `expenses` from a total of `whole`. The filer then takes its tax from the part, and the total stands
/// only in a note.
fn is_total_without_the_tax(
    present: &Candidate,
    proven: &Candidate,
    whole: &ConceptAliases,
    expenses: &[ConceptName],
    sums: &FiledSums<'_>,
) -> bool {
    is_other_total(present, proven, whole)
        && proven
            .inputs
            .iter()
            .all(|input| is_first_part(&input.concept, whole))
        && !whole.concepts.iter().any(|total| {
            sums.by_role
                .values()
                .flat_map(BTreeMap::values)
                .any(|arcs| subtracts_from(total, expenses, arcs))
        })
}

/// Returns `true` if `present` is a filed total of `whole` with another value than `proven`. Two values that agree
/// after rounding are one value.
fn is_other_total(present: &Candidate, proven: &Candidate, whole: &ConceptAliases) -> bool {
    match (&present.value, &proven.value) {
        (
            CandidateValue::Reported {
                value: total,
                decimals: total_decimals,
                ..
            },
            CandidateValue::Reported {
                value: part,
                decimals: part_decimals,
                ..
            },
        ) => {
            present.rule == whole.rule
                && !numbers_agree(total, *total_decimals, part, *part_decimals)
        }
        _ => false,
    }
}

/// Returns `true` if `present` comes from the part rule of `whole`, and a sum of the filer adds its line to the line of
/// `proven`. The lines of the sum must give the value of `proven`, and no line with a value has a weight below zero. A
/// line with a negative value passes, so `proven` can be lower than `present`.
fn is_line_of(
    present: &Candidate,
    proven: &Candidate,
    whole: &ConceptAliases,
    sums: &FiledSums<'_>,
    values: &Values<'_>,
) -> bool {
    let is_part = whole
        .parts
        .as_ref()
        .is_some_and(|parts| present.rule == parts.rule);
    let ([line], [total]) = (present.inputs.as_slice(), proven.inputs.as_slice()) else {
        return false;
    };
    is_part
        && sums
            .by_role
            .values()
            .filter_map(|role| role.get(&total.concept))
            .any(|arcs| {
                has_whole_value(&line.concept, arcs)
                    && arcs
                        .iter()
                        .all(|arc| arc.weight.is_positive() || !is_not_zero(&arc.child, values))
                    && adds_up(&total.concept, arcs, values)
            })
}

/// Returns the alias list of `element`.
pub(super) fn aliases_of(
    plugin: &dyn Taxonomy,
    element: CanonicalElementKind,
) -> Option<&ConceptAliases> {
    plugin
        .aliases()
        .iter()
        .find(|aliases| aliases.element == element)
}

/// Returns the first part of `whole` that `is_proven` accepts, with its value.
fn first_part<'a>(
    whole: &'a ConceptAliases,
    values: &Values<'a>,
    is_proven: impl Fn(&ConceptName) -> bool,
) -> Option<(&'a ConceptName, Reported<'a>)> {
    let parts = whole.parts.as_ref()?;
    parts
        .parts
        .iter()
        .chain(&parts.parts_only_proven)
        .filter_map(|part| Some((part, (*values.get(part)?)?)))
        .find(|(part, _)| is_proven(part))
}

/// Returns the only line that the filer named itself and that `is_proven` accepts, with its
/// value. A concept is one of the filer if no plug-in resolves its family.
pub(super) fn own_line<'a>(
    registry: &Registry<'_>,
    values: &Values<'a>,
    is_proven: impl Fn(&ConceptName) -> bool,
) -> Option<(&'a ConceptName, Reported<'a>)> {
    only_line(values, |line| {
        registry.resolver(line.family()).is_none() && is_proven(line)
    })
}

/// Returns the only line with a value that `is_proven` accepts, with its value.
fn only_line<'a>(
    values: &Values<'a>,
    is_proven: impl Fn(&ConceptName) -> bool,
) -> Option<(&'a ConceptName, Reported<'a>)> {
    let mut lines = values
        .iter()
        .filter_map(|(line, reported)| Some((*line, (*reported)?)))
        .filter(|(line, _)| is_proven(line));
    lines.next().filter(|_| lines.next().is_none())
}

/// Returns the candidate of `whole` with the value of `part`.
pub(super) fn candidate(
    plugin: &dyn Taxonomy,
    whole: &ConceptAliases,
    key: &PeriodKey,
    part: &ConceptName,
    reported: Reported<'_>,
) -> Option<Candidate> {
    let Reported { fact, value, .. } = reported;
    Some(Candidate {
        source: fact.source.clone(),
        entity: key.entity.clone(),
        concept: whole.element,
        period: key.period,
        unit: key.unit.clone(),
        dimensions: Dimensions::default(),
        value: CandidateValue::Reported {
            value: value.clone(),
            decimals: fact.decimals,
            confidence: Confidence::Synonym,
        },
        rule: whole.parts.as_ref()?.proven_rule(),
        release: plugin.release().clone(),
        inputs: vec![fact.key()],
        scope: whole.scope_of(part),
    })
}

/// Returns `true` if `part` is the first part of `whole`. The first part of the pretax income leaves out only the
/// income of equity method investments. The second one also leaves out the foreign income.
fn is_first_part(part: &ConceptName, whole: &ConceptAliases) -> bool {
    whole
        .parts
        .as_ref()
        .is_some_and(|parts| parts.parts.first() == Some(part))
}

/// Returns `true` if one role of `sums` leads from one of `lines` to one of `incomes`, as [`leads_to`] says.
fn leads_any<'a>(
    lines: impl IntoIterator<Item = &'a ConceptName>,
    incomes: &[ConceptName],
    sums: &'a FiledSums<'_>,
    values: &Values<'_>,
) -> bool {
    lines.into_iter().any(|line| {
        sums.by_role
            .values()
            .any(|role| leads_to(line, incomes, role, values, &mut BTreeSet::new()))
    })
}

/// Returns `true` if one role of `sums` adds a filed total of `whole` other than zero to one of `incomes`, as
/// [`adds_to_an_income`] says.
fn uses_a_total<'a>(
    whole: &'a ConceptAliases,
    proven: &Candidate,
    incomes: &[ConceptName],
    sums: &'a FiledSums<'_>,
    values: &Values<'_>,
) -> bool {
    let is_part = |sum: &ConceptName| proven.inputs.iter().any(|input| input.concept == *sum);
    whole
        .concepts
        .iter()
        .filter(|total| is_not_zero(total, values))
        .any(|total| {
            sums.by_role
                .values()
                .any(|role| adds_to_an_income(total, &is_part, incomes, role, &mut BTreeSet::new()))
        })
}

/// Returns `true` if sums of `role` add `line` to one of `incomes` with its whole value, whatever else they add, and
/// also if they do not add up. A chain through the proven part does not count, because the line is then only a piece
/// of the part. An income sum with another income as a line does not count, because a side amount can stand there.
/// `seen` holds the lines of the chain, so a circle in the linkbase ends.
fn adds_to_an_income<'a>(
    line: &'a ConceptName,
    is_part: &impl Fn(&ConceptName) -> bool,
    incomes: &[ConceptName],
    role: &SumsOfRole<'a>,
    seen: &mut BTreeSet<&'a ConceptName>,
) -> bool {
    seen.insert(line)
        && role
            .iter()
            .filter(|(sum, arcs)| !is_part(sum) && has_whole_value(line, arcs))
            .any(|(sum, arcs)| {
                if incomes.contains(sum) {
                    !arcs.iter().any(|arc| incomes.contains(&arc.child))
                } else {
                    adds_to_an_income(sum, is_part, incomes, role, seen)
                }
            })
}

/// Returns `true` if a chain of sums of `role` leads from `line` to one of `incomes`, and `line` is the only
/// line that adds to each of them. Only a sum of `incomes` can also add gains and other operating income. `seen` holds
/// the lines of the chain, so a circle in the linkbase ends.
fn leads_to<'a>(
    line: &'a ConceptName,
    incomes: &[ConceptName],
    role: &SumsOfRole<'a>,
    values: &Values<'_>,
    seen: &mut BTreeSet<&'a ConceptName>,
) -> bool {
    if !seen.insert(line) {
        return false;
    }
    role.iter()
        .filter(|(sum, arcs)| {
            let is_proven = if incomes.contains(sum) {
                is_only_revenue(line, arcs, values)
            } else {
                is_only_addition(line, arcs, values)
            };
            is_proven && adds_up(sum, arcs, values)
        })
        .any(|(sum, _)| incomes.contains(sum) || leads_to(sum, incomes, role, values, seen))
}

/// Returns `true` if [`is_taxed`] accepts `line` and no other line with a value stands before the expense. Each sum that
/// subtracts one of `expenses` from `line` must show this, by its order or because it has no other line with a value.
fn bears(
    line: &ConceptName,
    expenses: &[ConceptName],
    sums: &FiledSums<'_>,
    values: &Values<'_>,
) -> bool {
    is_taxed(line, expenses, sums, values)
        && sums
            .by_role
            .values()
            .flatten()
            .filter(|(_, arcs)| subtracts_from(line, expenses, arcs))
            .all(|(_, arcs)| {
                is_alone_before(line, expenses, arcs, values)
                    || is_alone_with(line, expenses, arcs, values)
            })
}

/// Returns `true` if a sum of `sums` subtracts one of `expenses` from `line`, and the lines give its filed value.
fn is_taxed(
    line: &ConceptName,
    expenses: &[ConceptName],
    sums: &FiledSums<'_>,
    values: &Values<'_>,
) -> bool {
    sums.by_role
        .values()
        .flatten()
        .any(|(sum, arcs)| subtracts_from(line, expenses, arcs) && adds_up(sum, arcs, values))
}

/// Returns the first part of `whole`, the net income of the parent, that a sum gives from the net income of all owners less the
/// amounts of the other owners, with its value. The sum starts from one of `totals`, or from a concept of `whole` that
/// holds the net income of all owners. Without such a part, returns the only line that the filer named itself and that
/// passes [`is_own_income_of_the_parent`]. A diluted line never counts if its sum adds a line to the income.
///
/// If no concept of `totals` has a value, the filed income can already be the income of the parent. A line of the filer then
/// never counts if its sum adds a line to the income.
fn income_left_of<'a>(
    whole: &'a ConceptAliases,
    totals: &[ConceptName],
    sums: &FiledSums<'_>,
    values: &Values<'a>,
    labels: &LineLabels,
    registry: &Registry<'_>,
) -> Option<(&'a ConceptName, Reported<'a>)> {
    let filed_as_parent = income_of_all_owners(whole, totals, values);
    let incomes: Vec<ConceptName> = totals
        .iter()
        .chain(filed_as_parent.map(|(line, _)| line))
        .cloned()
        .collect();
    let can_be_left =
        |line: &ConceptName| !is_diluted_only(line) || !adds_to_the_income(line, &incomes, sums);
    let has_total = totals
        .iter()
        .any(|total| values.get(total).is_some_and(Option::is_some));
    let can_be_own = |line: &ConceptName| has_total || !adds_to_the_income(line, &incomes, sums);
    first_part(whole, values, |part| {
        can_be_left(part) && is_left_of(part, &incomes, sums, values, labels)
    })
    .or_else(|| {
        own_line(registry, values, |line| {
            can_be_left(line)
                && can_be_own(line)
                && is_own_income_of_the_parent(line, &incomes, sums, values, labels)
        })
    })
}

/// Returns `true` if the name of `line` says that it is an income after dilution, and not also the basic one.
fn is_diluted_only(line: &ConceptName) -> bool {
    let name = line.local_name().to_lowercase();
    name.contains("dilut") && !name.contains("basic")
}

/// Returns `true` if a sum of `line` in `sums` adds a line that is not one of `incomes`. The added line counts also without
/// a value in the period.
///
/// A dilution can add the share of partners who can convert their units. The sum is then no net income of the parent.
fn adds_to_the_income(line: &ConceptName, incomes: &[ConceptName], sums: &FiledSums<'_>) -> bool {
    sums.by_role
        .values()
        .filter_map(|role| role.get(line))
        .flatten()
        .any(|arc| !incomes.contains(&arc.child) && arc.weight.is_positive())
}

/// Returns `true` if `line`, an element of the filer, is the net income of the parent. Its name starts with
/// [`NET_INCOME_NAME`], names no single kind of operations, and no text of it names other owners. [`is_left_of`] accepts
/// it, and no income of `incomes` has its value. So the sum subtracts an amount of other owners.
fn is_own_income_of_the_parent(
    line: &ConceptName,
    incomes: &[ConceptName],
    sums: &FiledSums<'_>,
    values: &Values<'_>,
    labels: &LineLabels,
) -> bool {
    let name = line.local_name().to_lowercase();
    let value_of = |line| {
        values
            .get(line)
            .and_then(|reported| reported.as_ref())
            .map(|reported| reported.value)
    };
    name.starts_with(NET_INCOME_NAME)
        && !name.contains(ONE_KIND_OF_OPERATIONS)
        && !names_other_owners(line, labels)
        && incomes
            .iter()
            .all(|income| value_of(income) != value_of(line))
        && is_left_of(line, incomes, sums, values, labels)
}

/// Returns the first concept of `whole`, the net income of the parent, that holds the net income of all owners, with its
/// value. `totals` holds the concepts of the net income of all owners. [`holds_the_income_of_all_owners`] says when it does.
fn income_of_all_owners<'a>(
    whole: &'a ConceptAliases,
    totals: &[ConceptName],
    values: &Values<'a>,
) -> Option<(&'a ConceptName, Reported<'a>)> {
    whole
        .concepts
        .iter()
        .filter_map(|line| Some((line, (*values.get(line)?)?)))
        .find(|(line, _)| holds_the_income_of_all_owners(line, totals, values))
}

/// Returns `true` if `line` has a value, and no concept of `totals` has another value or a conflict.
fn holds_the_income_of_all_owners(
    line: &ConceptName,
    totals: &[ConceptName],
    values: &Values<'_>,
) -> bool {
    let Some(Some(income)) = values.get(line) else {
        return false;
    };
    totals
        .iter()
        .filter_map(|total| values.get(total))
        .all(|total| total.is_some_and(|total| total.value == income.value))
}

/// Returns `true` if a sum of `sums` gives `part` from one of `incomes`, and each other line with a value is a
/// share of other owners or an adjustment of their redeemable interest.
fn is_left_of(
    part: &ConceptName,
    incomes: &[ConceptName],
    sums: &FiledSums<'_>,
    values: &Values<'_>,
    labels: &LineLabels,
) -> bool {
    sums.by_role
        .values()
        .filter_map(|role| role.get(part))
        .any(|arcs| {
            incomes.iter().any(|income| has_whole_value(income, arcs))
                && arcs
                    .iter()
                    .map(|arc| &arc.child)
                    .filter(|line| !incomes.contains(line) && is_not_zero(line, values))
                    .all(|line| {
                        (belongs_to_other_owners(line, labels)
                            || adjusts_a_redeemable_interest(line, labels))
                            && !can_be_temporary_equity_of_the_parent(line, labels)
                    })
                && adds_up(part, arcs, values)
        })
}

/// Returns `true` if a sum of `sums` adds `part` to one of `changes`, the filed changes in cash, and the filer counts no
/// other effect of exchange rates. [`counts_another_effect`] and [`names_an_effect`] say what counts.
fn is_only_effect_of(
    part: &ConceptName,
    whole: &ConceptAliases,
    changes: &[ConceptName],
    sums: &FiledSums<'_>,
    values: &Values<'_>,
) -> bool {
    sums.by_role
        .values()
        .flatten()
        .filter(|(sum, arcs)| changes.contains(sum) && has_whole_value(part, arcs))
        .any(|(sum, arcs)| {
            let lines: BTreeSet<&ConceptName> = arcs
                .iter()
                .map(|arc| &arc.child)
                .filter(|line| is_not_zero(line, values))
                .collect();
            !lines
                .iter()
                .any(|line| *line != part && names_an_effect(line))
                && !counts_another_effect(part, whole, &lines, sums, values)
                && adds_up(sum, arcs, values)
        })
}

/// Returns `true` if the name of `line` says that the line is or holds an effect of exchange rates.
fn names_an_effect(line: &ConceptName) -> bool {
    let name = line.local_name();
    name.contains("ExchangeRate") && !name.contains("ExcludingExchangeRateEffect")
}

/// Returns `true` if a sum of `sums` adds an other part of `whole` that has a value, or if the other part stands below one
/// of `lines`, at any depth. In the second case, the other part can lack a value, because the filing can report it only
/// with a member.
fn counts_another_effect(
    part: &ConceptName,
    whole: &ConceptAliases,
    lines: &BTreeSet<&ConceptName>,
    sums: &FiledSums<'_>,
    values: &Values<'_>,
) -> bool {
    whole.parts.as_ref().is_some_and(|parts| {
        parts.other_parts_of(part).any(|other| {
            let above = sums_above(other, sums);
            !above.is_empty()
                && (is_not_zero(other, values) || above.iter().any(|sum| lines.contains(sum)))
        })
    })
}

/// Returns each sum of `sums` that adds `line`, directly or through the sums below it.
fn sums_above<'a>(line: &'a ConceptName, sums: &FiledSums<'a>) -> BTreeSet<&'a ConceptName> {
    let mut above = BTreeSet::new();
    let mut open = vec![line];
    while let Some(child) = open.pop() {
        for (parent, arcs) in sums.by_role.values().flatten() {
            if arcs.iter().any(|arc| arc.child == *child) && above.insert(*parent) {
                open.push(*parent);
            }
        }
    }
    above
}

/// Returns `true` if the name or a label of `line` holds a text of [`OTHER_OWNERS`], and none holds a text of
/// [`NO_SHARE_OF_OTHERS`]. If one of them names preferred stock, one of them must name a subsidiary, because the parent can
/// also have preferred stock.
pub(super) fn belongs_to_other_owners(line: &ConceptName, labels: &LineLabels) -> bool {
    names_one_of(line, labels, &OTHER_OWNERS)
        && !names_one_of(line, labels, &NO_SHARE_OF_OTHERS)
        && (!names_one_of(line, labels, &["prefer"]) || names_one_of(line, labels, &["subsidiar"]))
}

/// Returns `true` if `line` is an adjustment of a redeemable interest in a subsidiary to its redemption value, such as
/// "Accretion of redeemable noncontrolling interests". A text of the line names noncontrolling or minority owners, a text
/// holds a word of [`REDEEMABLE`], and none holds a word of [`NO_ADJUSTMENT_OF_OTHERS`].
fn adjusts_a_redeemable_interest(line: &ConceptName, labels: &LineLabels) -> bool {
    names_one_of(line, labels, &NONCONTROLLING_OWNERS)
        && names_one_of(line, labels, &REDEEMABLE)
        && !names_one_of(line, labels, &NO_ADJUSTMENT_OF_OTHERS)
}

/// Returns `true` if the name or a label of `line` holds a text of [`TEMPORARY_EQUITY`], and none holds a text of
/// [`NONCONTROLLING_OWNERS`]. For example, a blank check company files the accretion of its redeemable shares as
/// `TemporaryEquityInterestInSubsidiaryEarnings`.
fn can_be_temporary_equity_of_the_parent(line: &ConceptName, labels: &LineLabels) -> bool {
    names_one_of(line, labels, &TEMPORARY_EQUITY)
        && !names_one_of(line, labels, &NONCONTROLLING_OWNERS)
}

/// Returns `true` if the name or a label of `line` holds a text of [`OTHER_OWNERS`]. Unlike [`belongs_to_other_owners`],
/// it is also `true` if the owners of the parent can have a part of the amount.
pub(super) fn names_other_owners(line: &ConceptName, labels: &LineLabels) -> bool {
    names_one_of(line, labels, &OTHER_OWNERS)
}

/// Returns `true` if the name or a label of `line` holds a text of [`NONCONTROLLING_OWNERS`]. Unlike [`names_other_owners`], the
/// word subsidiary alone does not count.
pub(super) fn names_noncontrolling_owners(line: &ConceptName, labels: &LineLabels) -> bool {
    names_one_of(line, labels, &NONCONTROLLING_OWNERS)
}

/// Returns `true` if the name or a label of `line` holds a text of `words`.
fn names_one_of(line: &ConceptName, labels: &LineLabels, words: &[&str]) -> bool {
    std::iter::once(line.local_name())
        .chain(labels.of(line))
        .map(str::to_lowercase)
        .any(|text| words.iter().any(|word| text.contains(word)))
}

/// Returns `true` if the name of `line` holds [`PRETAX_NAME`] and names no gain or loss after it. For example,
/// `IncomeBeforeIncomeTaxesAndGainOnSaleOfRealEstate` leaves out the gain.
fn names_the_pretax_income(line: &ConceptName) -> bool {
    line.local_name()
        .split_once(PRETAX_NAME)
        .is_some_and(|(_, rest)| !rest.contains("Gain") && !names_a_loss(rest))
}

/// Returns `true` if each label of the filer for `line` with the word `before` passes [`names_income_before_the_tax`]. If the
/// filer has no label of its own, the label of the taxonomy decides. The filer then uses the element with its standard
/// meaning, as Energy Transfer does.
fn says_before_the_income_tax(
    line: &ConceptName,
    labels: &LineLabels,
    plugin: &dyn Taxonomy,
) -> bool {
    let (of_taxonomy, of_filer) = labels_by_owner(line, labels, plugin);
    let deciding = if of_filer.is_empty() {
        of_taxonomy
    } else {
        of_filer
    };
    each_with_before(&deciding, names_income_before_the_tax)
}

/// Returns `true` if the filer has a label for `line` with the word `before`, and each one passes [`names_the_tax_first`]. The
/// label of the taxonomy says nothing about the order of the filer, so it does not count.
fn says_the_tax_comes_first(
    line: &ConceptName,
    labels: &LineLabels,
    plugin: &dyn Taxonomy,
) -> bool {
    let (_, of_filer) = labels_by_owner(line, labels, plugin);
    each_with_before(&of_filer, names_the_tax_first)
}

/// Returns `true` if one of `labels` holds the word `before`, and `accepts` is `true` for each such label.
fn each_with_before(labels: &[&str], accepts: impl Fn(&str) -> bool) -> bool {
    let mut deciding = labels
        .iter()
        .filter(|label| label.to_lowercase().contains("before"))
        .peekable();
    deciding.peek().is_some() && deciding.all(|label| accepts(label))
}

/// Returns the labels of `line`: first the ones of the taxonomy, then the ones of the filer. A label file holds both, also if
/// the statements show only the label of the filer.
fn labels_by_owner<'a>(
    line: &ConceptName,
    labels: &'a LineLabels,
    plugin: &dyn Taxonomy,
) -> (Vec<&'a str>, Vec<&'a str>) {
    labels
        .of(line)
        .partition(|label| is_label_of_the_taxonomy(line, label, plugin))
}

/// Returns `true` if `label` is the standard label of `line` in the release of `plugin`, with or without `, Total` at the end.
/// If the standard label does not repeat the name of the element, a label that does counts too, because an older release can
/// have it.
fn is_label_of_the_taxonomy(line: &ConceptName, label: &str, plugin: &dyn Taxonomy) -> bool {
    let name = line.local_name().to_lowercase();
    let repeats_the_name = |text: &str| {
        let letters: String = text
            .to_lowercase()
            .chars()
            .filter(|letter| letter.is_alphabetic())
            .collect();
        letters.starts_with(&name)
    };
    let standard = plugin.element(line).map(|element| element.label.as_str());
    standard == Some(label.strip_suffix(", Total").unwrap_or(label))
        || (repeats_the_name(label) && !standard.is_some_and(repeats_the_name))
}

/// Returns `true` if `label` names an income before the income tax, for example `Income before income taxes`. After `before`,
/// it can hold only the tax, [`PRETAX_LABEL_WORDS`], and an interest of other owners. An investment income is no pretax income,
/// because a fund leaves the gains on its investments out of it. An income of discontinued operations is none either.
fn names_income_before_the_tax(label: &str) -> bool {
    let label = label.to_lowercase();
    let Some((income, rest)) = label.split_once("before") else {
        return false;
    };
    let words = words_of(rest);
    let is_interest_of_others = |position: usize| {
        matches!(words[position], "interest" | "interests")
            && position > 0
            && matches!(
                words[position - 1],
                "controlling" | "noncontrolling" | "minority"
            )
    };
    !income.contains("investment")
        && !income.contains("discontinued")
        && words.iter().any(|word| TAX_WORDS.contains(word))
        && words.iter().enumerate().all(|(position, word)| {
            TAX_WORDS.contains(word)
                || PRETAX_LABEL_WORDS.contains(word)
                || is_interest_of_others(position)
        })
}

/// Returns `true` if the first thing that `label` names after `before` is the income tax, for example `Income before income
/// taxes and equity in earnings of affiliates`. The income of the affiliates then stands after the tax.
fn names_the_tax_first(label: &str) -> bool {
    let label = label.to_lowercase();
    label.split_once("before").is_some_and(|(_, rest)| {
        words_of(rest)
            .into_iter()
            .find(|word| !PRETAX_LABEL_WORDS.contains(word))
            .is_some_and(|word| TAX_WORDS.contains(&word))
    })
}

/// Returns the words of `text`, without numbers and punctuation.
pub(super) fn words_of(text: &str) -> Vec<&str> {
    text.split(|letter: char| !letter.is_alphabetic())
        .filter(|word| !word.is_empty())
        .collect()
}

/// Returns `true` if the name of `line` says that it is an income of discontinued operations or another comprehensive income.
fn is_another_income(line: &ConceptName) -> bool {
    let name = line.local_name();
    name.contains("Discontinued") || name.contains("ComprehensiveIncome")
}

/// Returns `true` if a sum of `sums` that subtracts one of `expenses` from `line` also holds a gain or a loss with
/// a value.
fn leaves_out_a_gain_or_loss(
    line: &ConceptName,
    expenses: &[ConceptName],
    sums: &FiledSums<'_>,
    values: &Values<'_>,
) -> bool {
    sums.by_role
        .values()
        .flatten()
        .filter(|(_, arcs)| subtracts_from(line, expenses, arcs))
        .flat_map(|(_, arcs)| arcs)
        .map(|arc| &arc.child)
        .filter(|other| *other != line && is_not_zero(other, values))
        .any(|other| is_gain(other) || is_loss(other))
}

/// Returns `true` if `arcs` add `line` and subtract one of `expenses`, both with their whole value.
fn subtracts_from(line: &ConceptName, expenses: &[ConceptName], arcs: &[&CalculationArc]) -> bool {
    arcs.iter()
        .any(|arc| arc.child == *line && arc.weight.is_one())
        && arcs
            .iter()
            .any(|arc| expenses.contains(&arc.child) && (-&arc.weight).is_one())
}

/// Returns `true` if `arcs` hold no line with a value other than `line` and `expenses`. The order then says nothing, because
/// no other line can stand before the expense.
fn is_alone_with(
    line: &ConceptName,
    expenses: &[ConceptName],
    arcs: &[&CalculationArc],
    values: &Values<'_>,
) -> bool {
    arcs.iter()
        .map(|arc| &arc.child)
        .all(|child| child == line || expenses.contains(child) || !is_not_zero(child, values))
}

/// Returns `true` if `line` is the only line of `arcs` with a value before the first of `expenses`.
fn is_alone_before(
    line: &ConceptName,
    expenses: &[ConceptName],
    arcs: &[&CalculationArc],
    values: &Values<'_>,
) -> bool {
    let mut earlier = arcs
        .iter()
        .map(|arc| &arc.child)
        .take_while(|child| !expenses.contains(child))
        .filter(|child| *child == line || is_not_zero(child, values));
    earlier.next() == Some(line) && earlier.next().is_none()
}

/// Returns `true` if `line` counts with the weight 1 in `arcs`, and no other line with a weight above zero has a
/// value other than zero or a conflict.
pub(super) fn is_only_addition(
    line: &ConceptName,
    arcs: &[&CalculationArc],
    values: &Values<'_>,
) -> bool {
    has_whole_value(line, arcs) && other_additions(line, arcs, values).next().is_none()
}

/// Returns `true` if `line` counts with the weight 1 in `arcs`, and each other addition is a gain or other operating income
/// after a cost.
pub(super) fn is_only_revenue(
    line: &ConceptName,
    arcs: &[&CalculationArc],
    values: &Values<'_>,
) -> bool {
    let first_cost = arcs
        .iter()
        .position(|arc| arc.weight.is_negative() && is_not_zero(&arc.child, values));
    has_whole_value(line, arcs)
        && other_additions(line, arcs, values).all(|(position, addition)| {
            (is_gain(addition) || is_other_operating_income(addition))
                && first_cost.is_some_and(|cost| cost < position)
        })
}

/// Returns `true` if `line` counts with the weight 1 in `arcs`.
pub(super) fn has_whole_value(line: &ConceptName, arcs: &[&CalculationArc]) -> bool {
    arcs.iter()
        .any(|arc| arc.child == *line && arc.weight.is_one())
}

/// Returns each line of `arcs` other than `line` that has a weight above zero and a value other than zero or a
/// conflict, with its position in `arcs`.
fn other_additions<'a>(
    line: &'a ConceptName,
    arcs: &'a [&CalculationArc],
    values: &'a Values<'_>,
) -> impl Iterator<Item = (usize, &'a ConceptName)> {
    arcs.iter()
        .enumerate()
        .filter(move |(_, arc)| {
            arc.child != *line && arc.weight.is_positive() && is_not_zero(&arc.child, values)
        })
        .map(|(position, arc)| (position, &arc.child))
}

/// Returns `true` if the name of `concept` says that the line is a gain and no revenue, for example
/// `GainLossOnSaleOfPropertyPlantEquipment`.
fn is_gain(concept: &ConceptName) -> bool {
    let name = concept.local_name();
    name.contains("Gain") && !name.contains("Revenue")
}

/// Returns `true` if the name of `concept` says that the line is other operating income and no revenue, for example
/// `OtherOperatingIncomeExpenseNet`. The element `OtherOperatingIncome` does not count, because the calculation tree of US GAAP
/// adds it to the revenue.
fn is_other_operating_income(concept: &ConceptName) -> bool {
    let name = concept.local_name();
    name.starts_with("OtherOperatingIncomeExpense") && !name.contains("Revenue")
}

/// Returns `true` if the name of `concept` says that the line is a loss, for example `LossOnExtinguishmentOfDebt`.
fn is_loss(concept: &ConceptName) -> bool {
    names_a_loss(concept.local_name())
}

fn names_a_loss(name: &str) -> bool {
    name.contains("LossOn") || name.contains("LossesOn")
}

#[cfg(test)]
mod tests {
    use bigdecimal::BigDecimal;
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::alias::resolve_aliases;
    use crate::core::concept::NamespaceFamily;
    use crate::core::dedup::more_precise;
    use crate::core::fact::{AsIsFact, Decimals};
    use crate::core::finding::Finding;
    use crate::tests::fixtures::sample_fact::{date, fact, source};
    use crate::us_gaap::UsGaap;

    const CONTRACT: &str = "RevenueFromContractWithCustomerExcludingAssessedTax";
    const OTHER_REVENUE: &str = "RevenueNotFromContractWithCustomer";
    const REGULATED: &str = "RegulatedOperatingRevenue";
    const OTHER_REGULATED: &str = "RegulatedOperatingRevenueOther";
    const COSTS: &str = "CostsAndExpenses";
    const INCOME: &str = "OperatingIncomeLoss";
    const PRETAX_INCOME: &str = "IncomeLossFromContinuingOperationsBeforeIncomeTaxesExtraordinaryItemsNoncontrollingInterest";
    const NET_REVENUE: &str = "ice:RevenuesLessTransactionBasedExpenses";
    const TRANSACTION_COSTS: &str = "ice:TransactionBasedExpenses";

    const BEFORE_EQUITY_INCOME: &str = "IncomeLossFromContinuingOperationsBeforeIncomeTaxesMinorityInterestAndIncomeLossFromEquityMethodInvestments";
    const EQUITY_INCOME: &str = "IncomeLossFromEquityMethodInvestments";
    const DOMESTIC: &str = "IncomeLossFromContinuingOperationsBeforeIncomeTaxesDomestic";
    const FOREIGN: &str = "IncomeLossFromContinuingOperationsBeforeIncomeTaxesForeign";
    const TAX: &str = "IncomeTaxExpenseBenefit";

    /// The parent, the child, and the weight of one arc. A concept with a prefix is an element of the filer.
    type Arc<'a> = (&'a str, &'a str, i64);

    /// The calculation of Fiserv: the contract revenue less the costs is the operating income.
    const FISERV: [Arc<'_>; 2] = [(INCOME, CONTRACT, 1), (INCOME, COSTS, -1)];

    /// The calculation of Intercontinental Exchange, with a net revenue between the two.
    const EXCHANGE: [Arc<'_>; 4] = [
        (NET_REVENUE, CONTRACT, 1),
        (NET_REVENUE, TRANSACTION_COSTS, -1),
        (INCOME, NET_REVENUE, 1),
        (INCOME, "OperatingExpenses", -1),
    ];

    fn concept(name: &str) -> ConceptName {
        let (prefix, name) = name.split_once(':').unwrap_or(("us-gaap", name));
        let family = NamespaceFamily::new(prefix)
            .expect("Given a hardcoded prefix, the creation should always succeed");
        ConceptName::new(family, name)
            .expect("Given a hardcoded local name, the creation should always succeed")
    }

    fn arcs(rows: &[Arc<'_>]) -> Vec<CalculationArc> {
        rows.iter()
            .map(|(parent, child, weight)| CalculationArc {
                role: "IncomeStatement".to_string(),
                parent: concept(parent),
                child: concept(child),
                weight: BigDecimal::from(*weight),
            })
            .collect()
    }

    /// Returns the value in million USD and the rule of each candidate of the revenue, with all `sums` in one role.
    fn revenue(facts: &[(&str, i64)], sums: &[Arc<'_>]) -> Vec<(BigDecimal, String)> {
        candidates_of(IncomeStatementConcept::Revenue, facts, &arcs(sums))
    }

    /// Returns the value in million USD and the rule of each candidate of `element`. The facts are pairs of a
    /// concept and a value in million USD, all for one period. A blocked candidate has the value -1.
    fn candidates_of(
        element: IncomeStatementConcept,
        facts: &[(&str, i64)],
        sums: &[CalculationArc],
    ) -> Vec<(BigDecimal, String)> {
        labeled_candidates_of(element.element(), facts, sums, &LineLabels::default())
    }

    /// Returns the candidates as [`candidates_of`] does, for a filing with `labels`.
    fn labeled_candidates_of(
        element: CanonicalElementKind,
        facts: &[(&str, i64)],
        sums: &[CalculationArc],
        labels: &LineLabels,
    ) -> Vec<(BigDecimal, String)> {
        candidates_of_rows(element, &rows(facts), sums, labels)
    }

    /// Returns one fact for each pair of a concept and a value in million USD.
    fn rows(facts: &[(&str, i64)]) -> Vec<AsIsFact> {
        let filing = source("0000798354-26-000018", date(2026, 5, 5));
        facts
            .iter()
            .map(|(name, value)| {
                let mut row = fact(&filing, "Revenues", &format!("{value}000000"));
                row.concept = concept(name);
                row
            })
            .collect()
    }

    /// Returns the candidates as [`candidates_of`] does, for the facts `rows` of a filing with `labels`.
    fn candidates_of_rows(
        element: CanonicalElementKind,
        rows: &[AsIsFact],
        sums: &[CalculationArc],
        labels: &LineLabels,
    ) -> Vec<(BigDecimal, String)> {
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in, the creation should always succeed");
        let copies = more_precise(rows);
        let resolved = resolve_aliases(&copies, &registry);
        add_proven_parts(resolved, &copies, sums, labels, &registry)
            .candidates
            .into_iter()
            .filter(|candidate| candidate.concept == element)
            .map(|candidate| match candidate.value {
                CandidateValue::Reported { value, .. } => {
                    (value / 1_000_000, candidate.rule.to_string())
                }
                CandidateValue::Blocked => (BigDecimal::from(-1), "blocked".to_string()),
            })
            .collect()
    }

    fn filed_total(value: i64) -> Vec<(BigDecimal, String)> {
        vec![(
            BigDecimal::from(value),
            "us-gaap/alias/revenue@1".to_string(),
        )]
    }

    fn proven(value: i64) -> Vec<(BigDecimal, String)> {
        vec![(
            BigDecimal::from(value),
            "us-gaap/proven-part/revenue@2".to_string(),
        )]
    }

    #[test]
    fn should_take_the_contract_revenue_when_only_costs_stand_between_it_and_the_operating_income()
    {
        // Fiserv, third quarter of 2026: the note names 310 million USD of other revenue inside the total.
        let facts = [
            (CONTRACT, 5196),
            (OTHER_REVENUE, 310),
            (COSTS, 10690),
            (INCOME, -5494),
        ];

        let expected_result = proven(5196);

        let result = revenue(&facts, &FISERV);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_contract_revenue_when_a_net_revenue_of_the_filer_stands_between() {
        // Intercontinental Exchange, third quarter of 2026. The filing gives the other revenue as 38 and 28
        // million USD for two segments. The test gives their sum without dimensions.
        let facts = [
            (CONTRACT, 3630),
            (OTHER_REVENUE, 66),
            (TRANSACTION_COSTS, 865),
            (NET_REVENUE, 2765),
            ("OperatingExpenses", 1355),
            (INCOME, 1410),
        ];

        let expected_result = proven(3630);

        let result = revenue(&facts, &EXCHANGE);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_contract_revenue_when_a_gain_stands_after_the_costs() {
        // Air T, fiscal year 2026, 0000353184-26-000054.
        let facts = [
            (CONTRACT, 327),
            (OTHER_REVENUE, 20),
            ("OperatingExpenses", 345),
            ("airt:GainLossOnSaleOfAircraft", 7),
            (INCOME, -11),
        ];
        let sums = [
            (INCOME, CONTRACT, 1),
            (INCOME, "OperatingExpenses", -1),
            (INCOME, "airt:GainLossOnSaleOfAircraft", 1),
        ];

        let expected_result = proven(327);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_contract_revenue_when_the_costs_stand_before_it_and_a_gain_after_it() {
        let facts = [
            (CONTRACT, 900),
            (OTHER_REVENUE, 20),
            (COSTS, 700),
            ("GainLossOnSaleOfProperties", 100),
            (INCOME, 300),
        ];
        let sums = [
            (INCOME, COSTS, -1),
            (INCOME, CONTRACT, 1),
            (INCOME, "GainLossOnSaleOfProperties", 1),
        ];

        let expected_result = proven(900);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_a_gain_stands_before_the_costs() {
        let facts = [
            (CONTRACT, 900),
            (OTHER_REVENUE, 20),
            ("GainLossOnSaleOfProperties", 100),
            (COSTS, 700),
            (INCOME, 300),
        ];
        let sums = [
            (INCOME, CONTRACT, 1),
            (INCOME, "GainLossOnSaleOfProperties", 1),
            (INCOME, COSTS, -1),
        ];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_contract_revenue_when_a_subtotal_stands_before_the_gain() {
        let facts = [
            (CONTRACT, 900),
            (OTHER_REVENUE, 20),
            ("CostOfRevenue", 500),
            ("GrossProfit", 400),
            ("OperatingExpenses", 200),
            ("GainLossOnSaleOfProperties", 100),
            (INCOME, 300),
        ];
        let sums = [
            ("GrossProfit", CONTRACT, 1),
            ("GrossProfit", "CostOfRevenue", -1),
            (INCOME, "GrossProfit", 1),
            (INCOME, "OperatingExpenses", -1),
            (INCOME, "GainLossOnSaleOfProperties", 1),
        ];

        let expected_result = proven(900);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_a_gain_stands_inside_the_revenue_total_of_the_filer() {
        let facts = [
            (CONTRACT, 900),
            (OTHER_REVENUE, 20),
            ("RoyaltyExpense", 50),
            ("GainLossOnDerivatives", 100),
            ("abc:TotalNetRevenue", 950),
            (COSTS, 700),
            (INCOME, 250),
        ];
        let sums = [
            ("abc:TotalNetRevenue", CONTRACT, 1),
            ("abc:TotalNetRevenue", "RoyaltyExpense", -1),
            ("abc:TotalNetRevenue", "GainLossOnDerivatives", 1),
            (INCOME, "abc:TotalNetRevenue", 1),
            (INCOME, COSTS, -1),
        ];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_a_gain_stands_after_a_cost_line_without_a_value() {
        let facts = [
            (CONTRACT, 900),
            (OTHER_REVENUE, 20),
            ("GainLossOnSaleOfProperties", 100),
            (COSTS, 700),
            (INCOME, 300),
        ];
        let sums = [
            (INCOME, CONTRACT, 1),
            (INCOME, "RoyaltyExpense", -1),
            (INCOME, "GainLossOnSaleOfProperties", 1),
            (INCOME, COSTS, -1),
        ];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_name_of_the_gain_also_names_a_revenue() {
        let facts = [
            (CONTRACT, 900),
            (OTHER_REVENUE, 20),
            (COSTS, 700),
            ("abc:RoyaltyRevenueAndGainOnSale", 100),
            (INCOME, 300),
        ];
        let sums = [
            (INCOME, CONTRACT, 1),
            (INCOME, COSTS, -1),
            (INCOME, "abc:RoyaltyRevenueAndGainOnSale", 1),
        ];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_contract_revenue_when_other_operating_income_stands_after_the_costs() {
        // Ormat Technologies, 2025, 0001296445-26-000006, with rounded values.
        let facts = [
            (CONTRACT, 990),
            (OTHER_REVENUE, 20),
            ("OperatingExpenses", 820),
            ("OtherOperatingIncomeExpenseNet", 15),
            (INCOME, 185),
        ];
        let sums = [
            (INCOME, CONTRACT, 1),
            (INCOME, "OperatingExpenses", -1),
            (INCOME, "OtherOperatingIncomeExpenseNet", 1),
        ];

        let expected_result = proven(990);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_other_operating_income_stands_before_the_costs() {
        let facts = [
            (CONTRACT, 990),
            (OTHER_REVENUE, 20),
            ("OtherOperatingIncomeExpenseNet", 15),
            ("OperatingExpenses", 820),
            (INCOME, 185),
        ];
        let sums = [
            (INCOME, CONTRACT, 1),
            (INCOME, "OtherOperatingIncomeExpenseNet", 1),
            (INCOME, "OperatingExpenses", -1),
        ];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_name_of_the_other_operating_income_also_names_a_revenue() {
        let facts = [
            (CONTRACT, 990),
            (OTHER_REVENUE, 20),
            ("OperatingExpenses", 820),
            ("filer:OtherOperatingIncomeExpenseAndRevenue", 15),
            (INCOME, 185),
        ];
        let sums = [
            (INCOME, CONTRACT, 1),
            (INCOME, "OperatingExpenses", -1),
            (INCOME, "filer:OtherOperatingIncomeExpenseAndRevenue", 1),
        ];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_element_of_the_other_operating_income_belongs_to_the_revenue() {
        let facts = [
            (CONTRACT, 900),
            (OTHER_REVENUE, 20),
            ("OperatingExpenses", 700),
            ("OtherOperatingIncome", 100),
            (INCOME, 300),
        ];
        let sums = [
            (INCOME, CONTRACT, 1),
            (INCOME, "OperatingExpenses", -1),
            (INCOME, "OtherOperatingIncome", 1),
        ];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_other_operating_income_also_holds_royalties() {
        let facts = [
            (CONTRACT, 990),
            (OTHER_REVENUE, 20),
            ("OperatingExpenses", 820),
            ("filer:RoyaltiesAndOtherOperatingIncomeExpense", 15),
            (INCOME, 185),
        ];
        let sums = [
            (INCOME, CONTRACT, 1),
            (INCOME, "OperatingExpenses", -1),
            (INCOME, "filer:RoyaltiesAndOtherOperatingIncomeExpense", 1),
        ];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_replace_the_filed_total_when_other_operating_income_stands_after_the_costs() {
        // Autohome, 2025, 0001193125-26-155932, with rounded values. The filed total is the revenue from related parties.
        let facts = [
            ("Revenues", 326),
            (CONTRACT, 6452),
            (COSTS, 1784),
            ("GrossProfit", 4668),
            ("OperatingExpenses", 4100),
            ("OtherOperatingIncomeExpenseNet", 202),
            (INCOME, 770),
        ];
        let sums = [
            ("GrossProfit", CONTRACT, 1),
            ("GrossProfit", COSTS, -1),
            (INCOME, "GrossProfit", 1),
            (INCOME, "OperatingExpenses", -1),
            (INCOME, "OtherOperatingIncomeExpenseNet", 1),
        ];

        let expected_result = proven(6452);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_another_revenue_stands_after_the_costs() {
        let facts = [
            (CONTRACT, 900),
            (OTHER_REVENUE, 20),
            (COSTS, 700),
            ("LicensesRevenue", 100),
            (INCOME, 300),
        ];
        let sums = [
            (INCOME, CONTRACT, 1),
            (INCOME, COSTS, -1),
            (INCOME, "LicensesRevenue", 1),
        ];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_regulated_revenue_when_the_calculation_proves_it() {
        // Southwest Gas, second quarter of 2026, 0001692115-26-000112.
        let facts = [(REGULATED, 358), (COSTS, 274), (INCOME, 84)];
        let sums = [(INCOME, COSTS, -1), (INCOME, REGULATED, 1)];

        let expected_result = proven(358);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_contract_revenue_when_the_calculation_proves_both_parts() {
        let facts = [
            (CONTRACT, 900),
            (OTHER_REVENUE, 20),
            (REGULATED, 950),
            (COSTS, 700),
            (INCOME, 200),
            ("RoyaltyExpense", 50),
        ];
        let sums = [
            (CONTRACT, REGULATED, 1),
            (CONTRACT, "RoyaltyExpense", -1),
            (INCOME, CONTRACT, 1),
            (INCOME, COSTS, -1),
        ];

        let expected_result = proven(900);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_an_unregulated_revenue_adds_to_the_regulated_revenue() {
        let facts = [
            (REGULATED, 358),
            ("UnregulatedOperatingRevenue", 100),
            (COSTS, 274),
            (INCOME, 184),
        ];
        let sums = [
            (INCOME, REGULATED, 1),
            (INCOME, "UnregulatedOperatingRevenue", 1),
            (INCOME, COSTS, -1),
        ];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_revenue_in_the_conflict_when_the_regulated_revenue_has_two_values() {
        let filing = source("0001692115-26-000112", date(2026, 8, 5));
        let first = fact(&filing, REGULATED, "358000000");
        let mut second = fact(&filing, REGULATED, "300000000");
        second.copy_rank = 1;
        let facts = vec![first.clone(), second];
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in, the creation should always succeed");
        let copies = more_precise(&facts);

        let expected_result = vec![Finding::Conflict {
            entity: first.context.entity.clone(),
            key: first.key(),
            ranks: vec![1],
            standard_concept: Some(IncomeStatementConcept::Revenue.element()),
        }];

        let result = resolve_aliases(&copies, &registry).findings;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_for_the_regulated_revenue_without_a_linkbase() {
        let facts = [(REGULATED, 358), (COSTS, 274), (INCOME, 84)];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = revenue(&facts, &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_another_revenue_adds_to_the_same_sum() {
        let facts = [
            (CONTRACT, 900),
            (OTHER_REVENUE, 100),
            (COSTS, 700),
            (INCOME, 300),
        ];
        let sums = [
            (INCOME, CONTRACT, 1),
            (INCOME, OTHER_REVENUE, 1),
            (INCOME, COSTS, -1),
        ];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_part_adds_to_a_total_of_the_filer() {
        let facts = [
            (CONTRACT, 900),
            (OTHER_REVENUE, 100),
            ("abc:TotalNetRevenue", 1000),
            (COSTS, 700),
            (INCOME, 300),
        ];
        let sums = [
            ("abc:TotalNetRevenue", CONTRACT, 1),
            ("abc:TotalNetRevenue", OTHER_REVENUE, 1),
            (INCOME, "abc:TotalNetRevenue", 1),
            (INCOME, COSTS, -1),
        ];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_lines_do_not_give_the_operating_income() {
        let facts = [
            (CONTRACT, 900),
            (OTHER_REVENUE, 100),
            (COSTS, 700),
            (INCOME, 300),
        ];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = revenue(&facts, &FISERV);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_chain_ends_below_the_operating_income() {
        let facts = [
            (CONTRACT, 900),
            (OTHER_REVENUE, 100),
            ("CostOfRevenue", 700),
            ("GrossProfit", 200),
        ];
        let sums = [
            ("GrossProfit", CONTRACT, 1),
            ("GrossProfit", "CostOfRevenue", -1),
        ];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_linkbase_holds_a_circle() {
        let facts = [(CONTRACT, 900), (OTHER_REVENUE, 100), ("abc:First", 900)];
        let sums = [("abc:First", CONTRACT, 1), (CONTRACT, "abc:First", 1)];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_chain_needs_two_roles() {
        let facts = [
            (CONTRACT, 3630),
            (OTHER_REVENUE, 66),
            (TRANSACTION_COSTS, 865),
            (NET_REVENUE, 2765),
            ("OperatingExpenses", 1355),
            (INCOME, 1410),
        ];
        let mut sums = arcs(&EXCHANGE);
        for arc in sums.iter_mut().take(2) {
            arc.role = "Note".to_string();
        }

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = candidates_of(IncomeStatementConcept::Revenue, &facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_replace_the_filed_total_when_no_sum_of_the_filer_holds_it() {
        // Burlington Northern Santa Fe, fiscal year 2025, 0000934612-26-000004.
        let facts = [
            ("Revenues", 105),
            (CONTRACT, 23421),
            (COSTS, 15366),
            (INCOME, 8055),
        ];
        let sums = [(INCOME, CONTRACT, 1), (INCOME, COSTS, -1)];

        let expected_result = proven(23421);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_replace_the_filed_total_when_it_leads_to_no_income() {
        // Cannae, fiscal year 2019, 0001704720-20-000017.
        let facts = [
            ("Revenues", 1443),
            (CONTRACT, 1070),
            ("InvestmentIncomeNonoperating", 373),
            (COSTS, 1187),
            (INCOME, -117),
        ];
        let sums = [
            ("Revenues", CONTRACT, 1),
            ("Revenues", "InvestmentIncomeNonoperating", 1),
            (INCOME, CONTRACT, 1),
            (INCOME, COSTS, -1),
        ];

        let expected_result = proven(1070);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_total_when_it_leads_to_the_pretax_income() {
        // Apache, fiscal year 2019, 0001733037-20-000004.
        let facts = [
            ("Revenues", 6411),
            (CONTRACT, 6315),
            ("OtherSalesRevenueNet", 96),
            (COSTS, 9419),
            (PRETAX_INCOME, -3008),
            ("OperatingExpenses", 8501),
            (INCOME, -2186),
        ];
        let sums = [
            ("Revenues", CONTRACT, 1),
            ("Revenues", "OtherSalesRevenueNet", 1),
            (PRETAX_INCOME, "Revenues", 1),
            (PRETAX_INCOME, COSTS, -1),
            (INCOME, CONTRACT, 1),
            (INCOME, "OperatingExpenses", -1),
        ];

        let expected_result = filed_total(6411);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_total_when_another_income_stands_next_to_it_in_the_pretax_income() {
        let facts = [
            ("Revenues", 1000),
            ("OperatingExpenses", 800),
            (EQUITY_INCOME, 20),
            (PRETAX_INCOME, 220),
            (CONTRACT, 900),
            (COSTS, 700),
            (INCOME, 200),
        ];
        let sums = [
            (PRETAX_INCOME, "Revenues", 1),
            (PRETAX_INCOME, "OperatingExpenses", -1),
            (PRETAX_INCOME, EQUITY_INCOME, 1),
            (INCOME, CONTRACT, 1),
            (INCOME, COSTS, -1),
        ];

        let expected_result = filed_total(1000);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_total_when_a_subtotal_stands_between_it_and_the_pretax_income() {
        let facts = [
            ("Revenues", 1000),
            ("CostOfRevenue", 500),
            ("GrossProfit", 500),
            ("OperatingExpenses", 300),
            (EQUITY_INCOME, 20),
            (PRETAX_INCOME, 220),
            (CONTRACT, 900),
            (COSTS, 700),
            (INCOME, 200),
        ];
        let sums = [
            ("GrossProfit", "Revenues", 1),
            ("GrossProfit", "CostOfRevenue", -1),
            (PRETAX_INCOME, "GrossProfit", 1),
            (PRETAX_INCOME, "OperatingExpenses", -1),
            (PRETAX_INCOME, EQUITY_INCOME, 1),
            (INCOME, CONTRACT, 1),
            (INCOME, COSTS, -1),
        ];

        let expected_result = filed_total(1000);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_total_when_the_income_sum_that_adds_it_does_not_add_up() {
        let facts = [
            ("Revenues", 1000),
            ("OperatingExpenses", 500),
            (PRETAX_INCOME, 220),
            (CONTRACT, 900),
            (COSTS, 700),
            (INCOME, 200),
        ];
        let sums = [
            (PRETAX_INCOME, "Revenues", 1),
            (PRETAX_INCOME, "OperatingExpenses", -1),
            (INCOME, CONTRACT, 1),
            (INCOME, COSTS, -1),
        ];

        let expected_result = filed_total(1000);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    /// `NiSource`, year 2025, 0001111711-26-000027. The regulated revenue adds other revenue to the contract revenue.
    const NISOURCE_FACTS: [(&str, i64); 5] = [
        (CONTRACT, 6523),
        (OTHER_REGULATED, 119),
        (REGULATED, 6642),
        (COSTS, 4807),
        (INCOME, 1835),
    ];

    const NISOURCE: [Arc<'_>; 4] = [
        (REGULATED, CONTRACT, 1),
        (REGULATED, OTHER_REGULATED, 1),
        (INCOME, REGULATED, 1),
        (INCOME, COSTS, -1),
    ];

    /// Returns the value of the contract revenue, as the part rule gives it.
    fn from_part_rule(value: i64) -> Vec<(BigDecimal, String)> {
        vec![(
            BigDecimal::from(value),
            "us-gaap/part/revenue@2".to_string(),
        )]
    }

    #[test]
    fn should_replace_the_contract_revenue_when_a_proven_part_adds_it_to_other_revenue() {
        let facts = NISOURCE_FACTS;
        let sums = NISOURCE;

        let expected_result = proven(6642);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_contract_revenue_when_the_calculation_does_not_prove_the_sum() {
        let facts = [
            (CONTRACT, 6523),
            (OTHER_REGULATED, 119),
            (REGULATED, 6642),
            (COSTS, 4807),
            (INCOME, 1700),
        ];
        let sums = NISOURCE;

        let expected_result = from_part_rule(6523);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_contract_revenue_when_no_sum_adds_it_to_the_proven_part() {
        let own_line = "abc:ElectricAndGasRevenue";
        let facts = [
            (CONTRACT, 6500),
            (own_line, 6523),
            (OTHER_REGULATED, 119),
            (REGULATED, 6642),
            (COSTS, 4807),
            (INCOME, 1835),
        ];
        let sums = [
            (REGULATED, own_line, 1),
            (REGULATED, OTHER_REGULATED, 1),
            (INCOME, REGULATED, 1),
            (INCOME, COSTS, -1),
        ];

        let expected_result = from_part_rule(6500);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_replace_the_contract_revenue_when_the_other_revenue_is_negative() {
        let facts = [
            (CONTRACT, 6523),
            (OTHER_REGULATED, -50),
            (REGULATED, 6473),
            (COSTS, 4807),
            (INCOME, 1666),
        ];
        let sums = NISOURCE;

        let expected_result = proven(6473);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_contract_revenue_when_the_calculation_proves_it_and_the_sum_above_it() {
        let facts = [
            (CONTRACT, 6523),
            (OTHER_REGULATED, 119),
            (REGULATED, 6642),
            (COSTS, 4807),
            (INCOME, 1835),
            ("OperatingExpenses", 4688),
        ];
        let sums = [
            (REGULATED, CONTRACT, 1),
            (REGULATED, OTHER_REGULATED, 1),
            (INCOME, REGULATED, 1),
            (INCOME, COSTS, -1),
        ];
        let note = [(INCOME, CONTRACT, 1), (INCOME, "OperatingExpenses", -1)];
        let mut roles = arcs(&sums);
        roles.extend(arcs(&note).into_iter().map(|arc| CalculationArc {
            role: "Note".to_string(),
            ..arc
        }));

        let expected_result = from_part_rule(6523);

        let result = candidates_of(IncomeStatementConcept::Revenue, &facts, &roles);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_total_when_it_is_a_line_of_the_proven_part_and_gives_the_pretax_income()
     {
        let facts = [
            ("Revenues", 800),
            (OTHER_REVENUE, 100),
            (CONTRACT, 900),
            (COSTS, 700),
            (INCOME, 200),
            ("OperatingExpenses", 600),
            (PRETAX_INCOME, 200),
        ];
        let sums = [
            (CONTRACT, "Revenues", 1),
            (CONTRACT, OTHER_REVENUE, 1),
            (INCOME, CONTRACT, 1),
            (INCOME, COSTS, -1),
            (PRETAX_INCOME, "Revenues", 1),
            (PRETAX_INCOME, "OperatingExpenses", -1),
        ];

        let expected_result = filed_total(800);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_contract_revenue_when_the_lines_do_not_give_the_proven_part() {
        let facts = [
            (CONTRACT, 6523),
            (OTHER_REGULATED, 50),
            (REGULATED, 6642),
            (COSTS, 4807),
            (INCOME, 1835),
        ];
        let sums = NISOURCE;

        let expected_result = from_part_rule(6523);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_contract_revenue_when_the_sum_also_subtracts_a_line() {
        let refunds = "abc:RefundsToCustomers";
        let facts = [
            (CONTRACT, 6623),
            (OTHER_REGULATED, 119),
            (refunds, 100),
            (REGULATED, 6642),
            (COSTS, 4807),
            (INCOME, 1835),
        ];
        let sums = [
            (REGULATED, CONTRACT, 1),
            (REGULATED, OTHER_REGULATED, 1),
            (REGULATED, refunds, -1),
            (INCOME, REGULATED, 1),
            (INCOME, COSTS, -1),
        ];

        let expected_result = from_part_rule(6623);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_contract_revenue_when_a_total_of_the_filer_adds_other_income() {
        // The shape of Marathon Petroleum, first quarter of 2025, 0001510295-26-000042.
        let own_total = "mpc:TotalRevenuesAndOtherIncome";
        let facts = [
            (CONTRACT, 31517),
            (EQUITY_INCOME, 230),
            ("OtherOperatingIncome", 103),
            (own_total, 31850),
            (COSTS, 31000),
            (INCOME, 850),
        ];
        let sums = [
            (own_total, CONTRACT, 1),
            (own_total, EQUITY_INCOME, 1),
            (own_total, "OtherOperatingIncome", 1),
            (INCOME, own_total, 1),
            (INCOME, COSTS, -1),
        ];

        let expected_result = from_part_rule(31517);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_replace_the_filed_total_when_it_is_one_line_of_the_proven_part() {
        let facts = [
            ("Revenues", 800),
            (OTHER_REVENUE, 100),
            (CONTRACT, 900),
            (COSTS, 700),
            (INCOME, 200),
        ];
        let sums = [
            (CONTRACT, "Revenues", 1),
            (CONTRACT, OTHER_REVENUE, 1),
            (INCOME, CONTRACT, 1),
            (INCOME, COSTS, -1),
        ];

        let expected_result = proven(900);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_replace_the_filed_total_when_it_is_zero_in_the_sum_of_the_pretax_income() {
        let facts = [
            ("Revenues", 0),
            (PRETAX_INCOME, 200),
            (CONTRACT, 900),
            (COSTS, 700),
            (INCOME, 200),
        ];
        let sums = [
            (PRETAX_INCOME, "Revenues", 1),
            (INCOME, CONTRACT, 1),
            (INCOME, COSTS, -1),
        ];

        let expected_result = proven(900);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_total_when_it_leads_to_the_income_before_equity_method_investments() {
        let facts = [
            ("Revenues", 1000),
            ("OperatingExpenses", 800),
            (BEFORE_EQUITY_INCOME, 200),
            (CONTRACT, 900),
            (COSTS, 700),
            (INCOME, 200),
        ];
        let sums = [
            (BEFORE_EQUITY_INCOME, "Revenues", 1),
            (BEFORE_EQUITY_INCOME, "OperatingExpenses", -1),
            (INCOME, CONTRACT, 1),
            (INCOME, COSTS, -1),
        ];

        let expected_result = filed_total(1000);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_total_blocked_when_it_has_two_values() {
        let facts = [
            ("Revenues", 100),
            ("Revenues", 105),
            (CONTRACT, 900),
            (COSTS, 700),
            (INCOME, 200),
        ];
        let sums = [(INCOME, CONTRACT, 1), (INCOME, COSTS, -1)];

        let expected_result = vec![(BigDecimal::from(-1), "blocked".to_string())];

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_total_when_it_differs_from_the_proven_part_only_by_the_rounding() {
        let filing = source("0000798354-26-000018", date(2026, 5, 5));
        let row = |name: &str, value: &str| {
            let mut row = fact(&filing, "Revenues", value);
            row.concept = concept(name);
            row
        };
        let mut part = row(CONTRACT, "900400000");
        part.decimals = Some(Decimals::Finite(-5));
        let facts = vec![
            row("Revenues", "900000000"),
            part,
            row(COSTS, "700000000"),
            row(INCOME, "200000000"),
        ];
        let sums = arcs(&[(INCOME, CONTRACT, 1), (INCOME, COSTS, -1)]);
        let us_gaap = UsGaap::new();
        let registry = Registry::new(vec![&us_gaap])
            .expect("Given one plug-in, the creation should always succeed");
        let copies = more_precise(&facts);
        let resolved = resolve_aliases(&copies, &registry);

        let expected_result = vec!["us-gaap/alias/revenue@1".to_string()];

        let result: Vec<String> =
            add_proven_parts(resolved, &copies, &sums, &LineLabels::default(), &registry)
                .candidates
                .into_iter()
                .filter(|candidate| candidate.concept == IncomeStatementConcept::Revenue.element())
                .map(|candidate| candidate.rule.to_string())
                .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_part_when_the_calculation_proves_another_part() {
        let facts = [
            (CONTRACT, 900),
            (REGULATED, 950),
            (COSTS, 700),
            (INCOME, 250),
        ];
        let sums = [(INCOME, REGULATED, 1), (INCOME, COSTS, -1)];

        let expected_result = vec![(BigDecimal::from(900), "us-gaap/part/revenue@2".to_string())];

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_replace_the_filed_total_when_it_stands_next_to_the_operating_income() {
        let facts = [
            ("Revenues", 105),
            (CONTRACT, 900),
            (COSTS, 700),
            (INCOME, 200),
            (PRETAX_INCOME, 305),
        ];
        let sums = [
            (INCOME, CONTRACT, 1),
            (INCOME, COSTS, -1),
            (PRETAX_INCOME, INCOME, 1),
            (PRETAX_INCOME, "Revenues", 1),
        ];

        let expected_result = proven(900);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_total_when_it_also_leads_to_the_operating_income() {
        let facts = [
            ("Revenues", 1000),
            ("abc:ExciseTaxes", 100),
            (CONTRACT, 900),
            (COSTS, 700),
            (INCOME, 200),
        ];
        let sums = [
            (CONTRACT, "Revenues", 1),
            (CONTRACT, "abc:ExciseTaxes", -1),
            (INCOME, CONTRACT, 1),
            (INCOME, COSTS, -1),
        ];

        let expected_result = filed_total(1000);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_total_when_the_calculation_proves_no_part() {
        let facts = [
            ("Revenues", 1000),
            (CONTRACT, 900),
            (COSTS, 700),
            (INCOME, 250),
        ];
        let sums = [(INCOME, CONTRACT, 1), (INCOME, COSTS, -1)];

        let expected_result = filed_total(1000);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_total_when_the_proven_part_has_the_same_value() {
        let facts = [
            ("Revenues", 900),
            (CONTRACT, 900),
            (COSTS, 700),
            (INCOME, 200),
        ];
        let sums = [(INCOME, CONTRACT, 1), (INCOME, COSTS, -1)];

        let expected_result = filed_total(900);

        let result = revenue(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_nothing_when_the_filing_has_no_linkbase() {
        let facts = [
            (CONTRACT, 5196),
            (OTHER_REVENUE, 310),
            (COSTS, 10690),
            (INCOME, -5494),
        ];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = revenue(&facts, &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_income_before_equity_method_investments_when_the_filer_taxes_it() {
        // Uber, 2025, 0001543151-26-000015.
        let facts = [
            (BEFORE_EQUITY_INCOME, 5800),
            (TAX, -4346),
            (EQUITY_INCOME, -53),
            ("ProfitLoss", 10093),
        ];
        let sums = [
            ("ProfitLoss", BEFORE_EQUITY_INCOME, 1),
            ("ProfitLoss", TAX, -1),
            ("ProfitLoss", EQUITY_INCOME, 1),
        ];

        let expected_result = vec![(
            BigDecimal::from(5800),
            "us-gaap/proven-part/pretax-income@2".to_string(),
        )];

        let result = candidates_of(IncomeStatementConcept::PretaxIncome, &facts, &arcs(&sums));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_line_of_the_filer_when_the_filer_taxes_it() {
        // Oracle, 2026, 0001193125-26-277521.
        let line = "orcl:IncomeLossFromContinuingOperationsIncludingNoncontrollingInterestBeforeIncomeTaxesExtraordinaryItems";
        let facts = [
            (line, 19554),
            (TAX, 2467),
            ("NetIncomeLoss", 17087),
            (DOMESTIC, 9554),
            (FOREIGN, 10000),
        ];
        let sums = [("NetIncomeLoss", line, 1), ("NetIncomeLoss", TAX, -1)];

        let expected_result = vec![(
            BigDecimal::from(19554),
            "us-gaap/proven-part/pretax-income@2".to_string(),
        )];

        let result = candidates_of(IncomeStatementConcept::PretaxIncome, &facts, &arcs(&sums));

        assert_eq!(result, expected_result);
    }

    const PAYPAL: &str = "IncomeLossAttributableToParent";

    fn labels_of(line: &str, labels: &[&str]) -> LineLabels {
        labels
            .iter()
            .map(|label| (concept(line), (*label).to_owned()))
            .collect()
    }

    /// Returns the pretax income of a filing that taxes [`PAYPAL`] with `labels` and also has `facts` and `sums`.
    fn pretax_income_labeled(
        labels: &[&str],
        facts: &[(&str, i64)],
        sums: &[Arc<'_>],
    ) -> Vec<(BigDecimal, String)> {
        let labels = labels_of(PAYPAL, labels);
        let facts = [&[(PAYPAL, 100), (TAX, 25), ("NetIncomeLoss", 75)], facts].concat();
        let sums = [
            &[("NetIncomeLoss", PAYPAL, 1), ("NetIncomeLoss", TAX, -1)],
            sums,
        ]
        .concat();
        labeled_candidates_of(
            IncomeStatementConcept::PretaxIncome.element(),
            &facts,
            &arcs(&sums),
            &labels,
        )
    }

    fn proven_pretax_income(value: i64) -> Vec<(BigDecimal, String)> {
        vec![(
            BigDecimal::from(value),
            "us-gaap/proven-part/pretax-income@2".to_string(),
        )]
    }

    #[test]
    fn should_take_a_standard_element_when_its_label_says_income_before_income_taxes() {
        // PayPal, 0001633917-26-000024, with other amounts.
        let labels = ["Income before income taxes"];
        let expected_result = proven_pretax_income(100);

        let result = pretax_income_labeled(&labels, &[], &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_a_standard_element_when_its_label_also_names_noncontrolling_interests() {
        // Marriott Vacations Worldwide, 0001524358-26-000037.
        let labels = ["INCOME BEFORE INCOME TAXES AND NONCONTROLLING INTERESTS"];
        let expected_result = proven_pretax_income(100);

        let result = pretax_income_labeled(&labels, &[], &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_pretax_income_when_a_labeled_element_differs() {
        // Snap One, 0001856430-24-000016, reports both.
        let labels = ["Loss before income taxes"];
        let facts = [(PRETAX_INCOME, 99)];

        let expected_result = vec![(
            BigDecimal::from(99),
            "us-gaap/alias/pretax-income@1".to_string(),
        )];

        let result = pretax_income_labeled(&labels, &facts, &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_pretax_income_when_the_label_names_the_income_of_discontinued_operations() {
        let line = "DiscontinuedOperationIncomeLossFromDiscontinuedOperationBeforeIncomeTax";
        let labels = labels_of(line, &["Loss before income tax"]);
        let facts = [(line, 100), (TAX, 25), ("NetIncomeLoss", 75)];
        let sums = arcs(&[("NetIncomeLoss", line, 1), ("NetIncomeLoss", TAX, -1)]);

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = labeled_candidates_of(
            IncomeStatementConcept::PretaxIncome.element(),
            &facts,
            &sums,
            &labels,
        );

        assert_eq!(result, expected_result);
    }

    /// Returns the candidates of the pretax income for `facts` and `sums`, in million USD.
    fn pretax_income(facts: &[(&str, i64)], sums: &[Arc<'_>]) -> Vec<(BigDecimal, String)> {
        candidates_of(IncomeStatementConcept::PretaxIncome, facts, &arcs(sums))
    }

    /// Returns a filed pretax income of `value` million USD.
    fn filed_pretax_income(value: i64) -> Vec<(BigDecimal, String)> {
        vec![(
            BigDecimal::from(value),
            "us-gaap/alias/pretax-income@1".to_string(),
        )]
    }

    /// The calculation of Advanced Micro Devices. The income of equity method investments comes after the tax.
    const TAX_ON_THE_PART: [Arc<'_>; 3] = [
        ("ProfitLoss", BEFORE_EQUITY_INCOME, 1),
        ("ProfitLoss", TAX, -1),
        ("ProfitLoss", EQUITY_INCOME, 1),
    ];

    #[test]
    fn should_replace_the_filed_pretax_income_when_the_filer_takes_its_tax_from_the_part() {
        // Advanced Micro Devices, 2024, 0000002488-26-000018, with a simpler income after the tax.
        let facts = [
            (PRETAX_INCOME, 2022),
            (BEFORE_EQUITY_INCOME, 1989),
            (TAX, 381),
            (EQUITY_INCOME, 33),
            ("ProfitLoss", 1641),
        ];

        let expected_result = proven_pretax_income(1989);

        let result = pretax_income(&facts, &TAX_ON_THE_PART);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_pretax_income_when_a_sum_also_takes_the_tax_from_it() {
        let facts = [
            (PRETAX_INCOME, 2022),
            (BEFORE_EQUITY_INCOME, 1989),
            (TAX, 381),
            (EQUITY_INCOME, 33),
            ("ProfitLoss", 1641),
            ("NetIncomeLoss", 1641),
        ];
        let sums = [
            TAX_ON_THE_PART.as_slice(),
            &[
                ("NetIncomeLoss", PRETAX_INCOME, 1),
                ("NetIncomeLoss", TAX, -1),
            ],
        ]
        .concat();

        let expected_result = filed_pretax_income(2022);

        let result = pretax_income(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_pretax_income_when_the_sum_that_takes_the_tax_from_it_does_not_add_up()
    {
        let facts = [
            (PRETAX_INCOME, 2022),
            (BEFORE_EQUITY_INCOME, 1989),
            (TAX, 381),
            (EQUITY_INCOME, 33),
            ("ProfitLoss", 1641),
            ("NetIncomeLoss", 1600),
        ];
        let sums = [
            TAX_ON_THE_PART.as_slice(),
            &[
                ("NetIncomeLoss", PRETAX_INCOME, 1),
                ("NetIncomeLoss", TAX, -1),
            ],
        ]
        .concat();

        let expected_result = filed_pretax_income(2022);

        let result = pretax_income(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_pretax_income_when_the_part_has_the_same_value() {
        let facts = [
            (PRETAX_INCOME, 1989),
            (BEFORE_EQUITY_INCOME, 1989),
            (TAX, 381),
            ("ProfitLoss", 1608),
        ];

        let expected_result = filed_pretax_income(1989);

        let result = pretax_income(&facts, &TAX_ON_THE_PART);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_pretax_income_when_other_income_stands_before_the_tax() {
        let facts = [
            (PRETAX_INCOME, 2022),
            (BEFORE_EQUITY_INCOME, 1989),
            (TAX, 381),
            (EQUITY_INCOME, 33),
            ("ProfitLoss", 1641),
        ];
        let sums = [
            ("ProfitLoss", BEFORE_EQUITY_INCOME, 1),
            ("ProfitLoss", EQUITY_INCOME, 1),
            ("ProfitLoss", TAX, -1),
        ];

        let expected_result = filed_pretax_income(2022);

        let result = pretax_income(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_pretax_income_when_a_line_of_the_filer_differs() {
        let line = "abc:IncomeBeforeIncomeTaxes";
        let facts = [
            (PRETAX_INCOME, 2022),
            (line, 1989),
            (TAX, 381),
            ("ProfitLoss", 1608),
        ];
        let sums = [("ProfitLoss", line, 1), ("ProfitLoss", TAX, -1)];

        let expected_result = filed_pretax_income(2022);

        let result = pretax_income(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_part_when_the_calculation_names_the_tax_first_and_no_other_line() {
        // Caterpillar, 2025, 0000018230-26-000008.
        let subtotal = "cat:ProfitOfConsolidatedCompanies";
        let facts = [
            (BEFORE_EQUITY_INCOME, 11541),
            (TAX, 2768),
            (subtotal, 8773),
            (EQUITY_INCOME, 42),
        ];
        let sums = arcs(&[(subtotal, TAX, -1), (subtotal, BEFORE_EQUITY_INCOME, 1)]);

        let expected_result = proven_pretax_income(11541);

        let result = candidates_of(IncomeStatementConcept::PretaxIncome, &facts, &sums);

        assert_eq!(result, expected_result);
    }

    /// Returns the pretax income of Fiserv for 2025, 0000798354-26-000009, if the filer uses `labels`. The calculation lists the
    /// income of equity method investments first.
    fn pretax_income_of_fiserv(labels: &[&str]) -> Vec<(BigDecimal, String)> {
        labeled_candidates_of(
            IncomeStatementConcept::PretaxIncome.element(),
            &[
                (EQUITY_INCOME, 37),
                (BEFORE_EQUITY_INCOME, 4264),
                (TAX, 811),
                ("ProfitLoss", 3490),
            ],
            &arcs(&[
                ("ProfitLoss", EQUITY_INCOME, 1),
                ("ProfitLoss", BEFORE_EQUITY_INCOME, 1),
                ("ProfitLoss", TAX, -1),
            ]),
            &labels_of(BEFORE_EQUITY_INCOME, labels),
        )
    }

    #[test]
    fn should_take_the_part_when_its_label_names_the_tax_first() {
        let labels =
            ["Income before income taxes and income from investments in unconsolidated affiliates"];
        let expected_result = proven_pretax_income(4264);

        let result = pretax_income_of_fiserv(&labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_pretax_income_when_the_label_names_other_income_before_the_tax() {
        // First Industrial Realty Trust, 0000921825-26-000012, uses this label.
        let labels = [
            "Income from Operations Before Equity in Income of Joint Venture and Income Tax Provision",
        ];
        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = pretax_income_of_fiserv(&labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_pretax_income_when_only_the_label_of_the_taxonomy_names_the_tax_first() {
        let labels = [
            "Income (Loss) from Continuing Operations before Income Taxes, Minority Interest, and Income (Loss) from Equity Method Investments",
        ];
        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = pretax_income_of_fiserv(&labels);

        assert_eq!(result, expected_result);
    }

    /// The label of the taxonomy for [`PAYPAL`].
    const TAXONOMY_LABEL: &str = "Income (Loss) Attributable to Parent, before Tax";

    #[test]
    fn should_give_no_pretax_income_when_only_the_label_of_the_taxonomy_passes() {
        let labels = [TAXONOMY_LABEL, "Income before income taxes and other items"];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = pretax_income_labeled(&labels, &[], &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_element_when_the_filer_uses_only_the_label_of_the_taxonomy() {
        // Energy Transfer, 0001276187-26-000013, uses the label of its element.
        let labels = [TAXONOMY_LABEL];

        let expected_result = proven_pretax_income(100);

        let result = pretax_income_labeled(&labels, &[], &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_pretax_income_when_the_own_label_of_the_filer_does_not_name_the_tax() {
        let labels = [TAXONOMY_LABEL, "Income from operations"];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = pretax_income_labeled(&labels, &[], &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_part_when_the_filing_also_has_the_label_of_the_taxonomy() {
        // The label file of Fiserv, 0000798354-26-000009, holds both labels.
        let labels = [
            "Income (Loss) from Continuing Operations before Equity Method Investments, Income Taxes, Noncontrolling Interest",
            "Income before income taxes and income (loss) from investments in unconsolidated affiliates",
        ];

        let expected_result = proven_pretax_income(4264);

        let result = pretax_income_of_fiserv(&labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_part_when_the_filing_also_has_the_total_label_of_the_taxonomy() {
        let labels = [
            "Income (Loss) from Continuing Operations before Equity Method Investments, Income Taxes, Noncontrolling Interest, Total",
            "Income before income taxes and income (loss) from investments in unconsolidated affiliates",
        ];

        let expected_result = proven_pretax_income(4264);

        let result = pretax_income_of_fiserv(&labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_pretax_income_when_a_label_of_the_filer_starts_with_the_name_of_the_element()
    {
        let line = "OperatingIncomeLoss";
        let labels = labels_of(
            line,
            &[
                "Operating income (loss) before income taxes and other items",
                "Income before income taxes",
            ],
        );
        let facts = [(line, 100), (TAX, 25), ("NetIncomeLoss", 75)];
        let sums = arcs(&[("NetIncomeLoss", line, 1), ("NetIncomeLoss", TAX, -1)]);

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = labeled_candidates_of(
            IncomeStatementConcept::PretaxIncome.element(),
            &facts,
            &sums,
            &labels,
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_pretax_income_when_one_of_two_labels_names_other_income_before_the_tax() {
        let labels = [
            "Income before income taxes",
            "Income before equity in income of joint venture and income taxes",
        ];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = pretax_income_of_fiserv(&labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_pretax_income_when_the_label_names_discontinued_operations() {
        let labels = ["Income from discontinued operations before income taxes"];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = pretax_income_labeled(&labels, &[], &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_pretax_income_when_the_element_is_a_comprehensive_income() {
        let line = "OtherComprehensiveIncomeLossBeforeTax";
        let labels = labels_of(line, &["Other comprehensive income before income taxes"]);
        let facts = [(line, 100), (TAX, 25), ("NetIncomeLoss", 75)];
        let sums = arcs(&[("NetIncomeLoss", line, 1), ("NetIncomeLoss", TAX, -1)]);

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = labeled_candidates_of(
            IncomeStatementConcept::PretaxIncome.element(),
            &facts,
            &sums,
            &labels,
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_a_labeled_element_when_the_calculation_names_the_tax_first() {
        let labels = labels_of(PAYPAL, &["Income before income taxes"]);
        let facts = [(PAYPAL, 100), (TAX, 25), ("NetIncomeLoss", 75)];
        let sums = arcs(&[("NetIncomeLoss", TAX, -1), ("NetIncomeLoss", PAYPAL, 1)]);

        let expected_result = proven_pretax_income(100);

        let result = labeled_candidates_of(
            IncomeStatementConcept::PretaxIncome.element(),
            &facts,
            &sums,
            &labels,
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_own_line_when_the_calculation_names_the_tax_first() {
        let line = "abc:IncomeBeforeIncomeTaxes";
        let facts = [(line, 100), (TAX, 25), ("NetIncomeLoss", 75)];
        let sums = arcs(&[("NetIncomeLoss", TAX, -1), ("NetIncomeLoss", line, 1)]);

        let expected_result = proven_pretax_income(100);

        let result = candidates_of(IncomeStatementConcept::PretaxIncome, &facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_pretax_income_when_the_label_does_not_name_the_tax() {
        let labels = ["Income from operations"];
        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = pretax_income_labeled(&labels, &[], &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_pretax_income_when_the_label_leaves_out_other_items() {
        // Universal Corporation, 0001628280-26-006203, uses this label.
        let labels = ["Income (loss) before income taxes and other items"];
        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = pretax_income_labeled(&labels, &[], &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_pretax_income_when_the_label_leaves_out_the_interest() {
        let labels = ["Income before interest and income taxes"];
        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = pretax_income_labeled(&labels, &[], &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_pretax_income_when_the_label_names_an_investment_income() {
        // Rand Capital, 0000950170-24-025396. Its gains on investments come after the tax.
        let labels = ["Net investment income (loss) before income taxes"];
        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = pretax_income_labeled(&labels, &[], &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_pretax_income_when_a_gain_stands_after_the_tax_of_the_labeled_element() {
        let labels = ["Income before income taxes"];
        let gain = "GainLossOnSaleOfProperties";
        let facts = [(gain, 5), ("ProfitLoss", 80)];
        let sums = [
            ("ProfitLoss", PAYPAL, 1),
            ("ProfitLoss", TAX, -1),
            ("ProfitLoss", gain, 1),
        ];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = pretax_income_labeled(&labels, &facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_pretax_income_when_the_filer_also_taxes_another_element() {
        let labels = ["Income before income taxes"];
        let facts = [("OperatingIncomeLoss", 60), ("ProfitLoss", 35)];
        let sums = [
            ("ProfitLoss", "OperatingIncomeLoss", 1),
            ("ProfitLoss", TAX, -1),
        ];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = pretax_income_labeled(&labels, &facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_pretax_income_when_the_name_of_the_line_leaves_out_other_income() {
        // Arbor Realty Trust, 0001253986-26-000063.
        let line = "abr:IncomeBeforeEquityMethodInvestmentsExtinguishmentOfDebtSaleOfRealEstateIncomeTaxes";
        let facts = [(line, 100), (TAX, 25), ("ProfitLoss", 75)];
        let sums = [("ProfitLoss", line, 1), ("ProfitLoss", TAX, -1)];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = candidates_of(IncomeStatementConcept::PretaxIncome, &facts, &arcs(&sums));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_pretax_income_when_the_filer_taxes_two_lines_of_its_own() {
        let (first, second) = (
            "abc:IncomeBeforeIncomeTaxes",
            "abc:ParentIncomeBeforeIncomeTaxes",
        );
        let facts = [
            (first, 100),
            (second, 90),
            (TAX, 25),
            ("ProfitLoss", 75),
            ("NetIncomeLoss", 65),
        ];
        let sums = [
            ("ProfitLoss", first, 1),
            ("ProfitLoss", TAX, -1),
            ("NetIncomeLoss", second, 1),
            ("NetIncomeLoss", TAX, -1),
        ];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = candidates_of(IncomeStatementConcept::PretaxIncome, &facts, &arcs(&sums));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_pretax_income_when_the_filer_adds_a_gain_after_the_tax_of_its_own_line() {
        let line = "abc:IncomeBeforeIncomeTaxes";
        let gain = "abc:GainOnSaleOfRealEstate";
        let facts = [(line, 100), (TAX, 5), (gain, 50), ("ProfitLoss", 145)];
        let sums = [
            ("ProfitLoss", line, 1),
            ("ProfitLoss", TAX, -1),
            ("ProfitLoss", gain, 1),
        ];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = candidates_of(IncomeStatementConcept::PretaxIncome, &facts, &arcs(&sums));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_pretax_income_when_the_filer_subtracts_a_loss_after_the_tax_of_its_own_line()
    {
        let line = "abc:IncomeBeforeIncomeTaxes";
        let loss = "abc:LossOnExtinguishmentOfDebt";
        let facts = [(line, 100), (TAX, 5), (loss, 20), ("ProfitLoss", 75)];
        let sums = [
            ("ProfitLoss", line, 1),
            ("ProfitLoss", TAX, -1),
            ("ProfitLoss", loss, -1),
        ];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = candidates_of(IncomeStatementConcept::PretaxIncome, &facts, &arcs(&sums));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_pretax_income_when_one_of_two_lines_of_the_filer_leaves_out_a_gain() {
        let line = "abc:IncomeBeforeIncomeTaxesAndGainOnSaleOfRealEstate";
        let other_line = "abc:ParentIncomeBeforeIncomeTaxes";
        let gain = "abc:GainOnSaleOfRealEstate";
        let facts = [
            (line, 100),
            (other_line, 140),
            (TAX, 5),
            (gain, 50),
            ("ProfitLoss", 145),
            ("NetIncomeLoss", 135),
        ];
        let sums = [
            ("ProfitLoss", line, 1),
            ("ProfitLoss", TAX, -1),
            ("ProfitLoss", gain, 1),
            ("NetIncomeLoss", other_line, 1),
            ("NetIncomeLoss", TAX, -1),
        ];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = candidates_of(IncomeStatementConcept::PretaxIncome, &facts, &arcs(&sums));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_pretax_income_when_a_subtotal_stands_between_the_tax_and_the_gain() {
        let line = "abc:IncomeBeforeIncomeTaxesAndGainOnSaleOfRealEstate";
        let subtotal = "abc:IncomeBeforeGainOnSaleOfRealEstate";
        let gain = "abc:GainOnSaleOfRealEstate";
        let facts = [
            (line, 100),
            (TAX, 5),
            (subtotal, 95),
            (gain, 50),
            ("ProfitLoss", 145),
        ];
        let sums = [
            (subtotal, line, 1),
            (subtotal, TAX, -1),
            ("ProfitLoss", subtotal, 1),
            ("ProfitLoss", gain, 1),
        ];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = candidates_of(IncomeStatementConcept::PretaxIncome, &facts, &arcs(&sums));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_pretax_income_when_the_name_of_the_line_leaves_out_a_loss() {
        let line = "abc:IncomeBeforeIncomeTaxesAndLossOnExtinguishmentOfDebt";
        let subtotal = "abc:IncomeBeforeLossOnExtinguishmentOfDebt";
        let loss = "abc:LossOnExtinguishmentOfDebt";
        let facts = [
            (line, 100),
            (TAX, 5),
            (subtotal, 95),
            (loss, 20),
            ("ProfitLoss", 75),
        ];
        let sums = [
            (subtotal, line, 1),
            (subtotal, TAX, -1),
            ("ProfitLoss", subtotal, 1),
            ("ProfitLoss", loss, -1),
        ];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = candidates_of(IncomeStatementConcept::PretaxIncome, &facts, &arcs(&sums));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_pretax_income_when_only_one_of_two_lines_of_the_filer_has_the_name() {
        let line = "abc:IncomeBeforeTax";
        let other_line = "abc:ParentIncomeBeforeIncomeTaxes";
        let facts = [
            (line, 150),
            (other_line, 140),
            (TAX, 5),
            ("ProfitLoss", 145),
            ("NetIncomeLoss", 135),
        ];
        let sums = [
            ("ProfitLoss", line, 1),
            ("ProfitLoss", TAX, -1),
            ("NetIncomeLoss", other_line, 1),
            ("NetIncomeLoss", TAX, -1),
        ];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = candidates_of(IncomeStatementConcept::PretaxIncome, &facts, &arcs(&sums));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_line_of_the_filer_when_it_is_a_total_above_the_part() {
        let line = "abc:IncomeBeforeIncomeTaxes";
        let facts = [
            (BEFORE_EQUITY_INCOME, 90),
            (EQUITY_INCOME, 10),
            (line, 100),
            (TAX, 25),
            ("ProfitLoss", 75),
        ];
        let sums = [
            (line, BEFORE_EQUITY_INCOME, 1),
            (line, EQUITY_INCOME, 1),
            ("ProfitLoss", line, 1),
            ("ProfitLoss", TAX, -1),
        ];

        let expected_result = vec![(
            BigDecimal::from(100),
            "us-gaap/proven-part/pretax-income@2".to_string(),
        )];

        let result = candidates_of(IncomeStatementConcept::PretaxIncome, &facts, &arcs(&sums));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_part_when_the_filer_also_taxes_a_line_of_its_own() {
        let line = "abc:ParentIncomeBeforeIncomeTaxes";
        let facts = [
            (BEFORE_EQUITY_INCOME, 90),
            (EQUITY_INCOME, 10),
            (line, 80),
            (TAX, 25),
            ("ProfitLoss", 75),
            ("NetIncomeLoss", 55),
        ];
        let sums = [
            ("ProfitLoss", BEFORE_EQUITY_INCOME, 1),
            ("ProfitLoss", TAX, -1),
            ("ProfitLoss", EQUITY_INCOME, 1),
            ("NetIncomeLoss", line, 1),
            ("NetIncomeLoss", TAX, -1),
        ];

        let expected_result = vec![(
            BigDecimal::from(90),
            "us-gaap/proven-part/pretax-income@2".to_string(),
        )];

        let result = candidates_of(IncomeStatementConcept::PretaxIncome, &facts, &arcs(&sums));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_pretax_income_when_the_name_of_the_taxed_total_does_not_say_income_taxes() {
        let facts = [
            (BEFORE_EQUITY_INCOME, 90),
            (EQUITY_INCOME, 10),
            ("abc:IncomeBeforeTax", 100),
            (TAX, 25),
            ("ProfitLoss", 75),
        ];
        let sums = [
            ("abc:IncomeBeforeTax", BEFORE_EQUITY_INCOME, 1),
            ("abc:IncomeBeforeTax", EQUITY_INCOME, 1),
            ("ProfitLoss", "abc:IncomeBeforeTax", 1),
            ("ProfitLoss", TAX, -1),
        ];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = candidates_of(IncomeStatementConcept::PretaxIncome, &facts, &arcs(&sums));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_pretax_income_when_the_lines_do_not_give_the_net_income() {
        let facts = [
            (BEFORE_EQUITY_INCOME, 90),
            (EQUITY_INCOME, 10),
            (TAX, 25),
            ("ProfitLoss", 60),
        ];
        let sums = [
            ("ProfitLoss", BEFORE_EQUITY_INCOME, 1),
            ("ProfitLoss", TAX, -1),
            ("ProfitLoss", EQUITY_INCOME, 1),
        ];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = candidates_of(IncomeStatementConcept::PretaxIncome, &facts, &arcs(&sums));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_pretax_income_when_the_equity_income_stands_before_the_tax() {
        let facts = [
            (BEFORE_EQUITY_INCOME, 90),
            (EQUITY_INCOME, 10),
            (TAX, 25),
            ("ProfitLoss", 75),
        ];
        let sums = [
            ("ProfitLoss", BEFORE_EQUITY_INCOME, 1),
            ("ProfitLoss", EQUITY_INCOME, 1),
            ("ProfitLoss", TAX, -1),
        ];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = candidates_of(IncomeStatementConcept::PretaxIncome, &facts, &arcs(&sums));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_pretax_income_when_the_sum_subtracts_the_part() {
        let facts = [
            (BEFORE_EQUITY_INCOME, 90),
            (EQUITY_INCOME, 10),
            (TAX, 25),
            ("ProfitLoss", -105),
        ];
        let sums = [
            ("ProfitLoss", BEFORE_EQUITY_INCOME, -1),
            ("ProfitLoss", TAX, -1),
            ("ProfitLoss", EQUITY_INCOME, 1),
        ];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = candidates_of(IncomeStatementConcept::PretaxIncome, &facts, &arcs(&sums));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_pretax_income_when_the_calculation_names_the_tax_first() {
        let facts = [
            (BEFORE_EQUITY_INCOME, 90),
            (EQUITY_INCOME, 10),
            (TAX, 25),
            ("ProfitLoss", 75),
        ];
        let sums = [
            ("ProfitLoss", TAX, -1),
            ("ProfitLoss", EQUITY_INCOME, 1),
            ("ProfitLoss", BEFORE_EQUITY_INCOME, 1),
        ];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = candidates_of(IncomeStatementConcept::PretaxIncome, &facts, &arcs(&sums));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_pretax_income_when_the_filer_taxes_the_domestic_and_the_foreign_part() {
        let facts = [(DOMESTIC, 60), (FOREIGN, 40), (TAX, 25), ("ProfitLoss", 75)];
        let sums = [
            ("ProfitLoss", DOMESTIC, 1),
            ("ProfitLoss", TAX, -1),
            ("ProfitLoss", FOREIGN, 1),
        ];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = candidates_of(IncomeStatementConcept::PretaxIncome, &facts, &arcs(&sums));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_pretax_income_when_the_sum_adds_the_tax() {
        let facts = [
            (BEFORE_EQUITY_INCOME, 90),
            (EQUITY_INCOME, 10),
            (TAX, 25),
            ("ProfitLoss", 125),
        ];
        let sums = [
            ("ProfitLoss", BEFORE_EQUITY_INCOME, 1),
            ("ProfitLoss", TAX, 1),
            ("ProfitLoss", EQUITY_INCOME, 1),
        ];

        let expected_result: Vec<(BigDecimal, String)> = vec![];

        let result = candidates_of(IncomeStatementConcept::PretaxIncome, &facts, &arcs(&sums));

        assert_eq!(result, expected_result);
    }

    const FOR_COMMON: &str = "NetIncomeLossAvailableToCommonStockholdersBasic";
    const NONCONTROLLING: &str = "NetIncomeLossAttributableToNoncontrollingInterest";
    const PREFERRED: &str = "PreferredStockDividendsIncomeStatementImpact";

    fn labels(rows: &[(&str, &str)]) -> LineLabels {
        rows.iter()
            .map(|(line, label)| (concept(line), (*label).to_string()))
            .collect()
    }

    /// Returns the value in million USD and the rule of each candidate of the net income of the parent.
    fn parent_income(
        facts: &[(&str, i64)],
        sums: &[Arc<'_>],
        labels: &LineLabels,
    ) -> Vec<(BigDecimal, String)> {
        labeled_candidates_of(
            IncomeStatementConcept::NetIncomeAttributableToParent.element(),
            facts,
            &arcs(sums),
            labels,
        )
    }

    #[test]
    fn should_give_the_income_for_common_shareholders_when_the_preferred_stock_belongs_to_a_subsidiary()
     {
        let facts = [
            ("ProfitLoss", 1555),
            (NONCONTROLLING, -3),
            (PREFERRED, 1),
            (FOR_COMMON, 1557),
        ];
        let sums = [
            (FOR_COMMON, "ProfitLoss", 1),
            (FOR_COMMON, NONCONTROLLING, -1),
            (FOR_COMMON, PREFERRED, -1),
        ];
        let labels = labels(&[(PREFERRED, "Preferred stock dividends of subsidiary")]);

        let expected_result = vec![(
            BigDecimal::from(1557),
            "us-gaap/proven-part/net-income-attributable-to-parent@1".to_string(),
        )];

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_income_of_the_parent_when_the_label_names_no_subsidiary() {
        let facts = [
            ("ProfitLoss", 1555),
            (NONCONTROLLING, -3),
            (PREFERRED, 1),
            (FOR_COMMON, 1557),
        ];
        let sums = [
            (FOR_COMMON, "ProfitLoss", 1),
            (FOR_COMMON, NONCONTROLLING, -1),
            (FOR_COMMON, PREFERRED, -1),
        ];
        let labels = labels(&[(PREFERRED, "Preferred stock dividends")]);

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_income_of_the_parent_when_the_preferred_stock_has_no_label() {
        let facts = [
            ("ProfitLoss", 1555),
            (NONCONTROLLING, -3),
            (PREFERRED, 1),
            (FOR_COMMON, 1557),
        ];
        let sums = [
            (FOR_COMMON, "ProfitLoss", 1),
            (FOR_COMMON, NONCONTROLLING, -1),
            (FOR_COMMON, PREFERRED, -1),
        ];
        let labels = labels(&[]);

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_income_for_common_shareholders_when_the_preferred_dividend_of_the_parent_is_zero()
     {
        let facts = [
            ("ProfitLoss", 1555),
            (NONCONTROLLING, -3),
            (PREFERRED, 0),
            (FOR_COMMON, 1558),
        ];
        let sums = [
            (FOR_COMMON, "ProfitLoss", 1),
            (FOR_COMMON, NONCONTROLLING, -1),
            (FOR_COMMON, PREFERRED, -1),
        ];
        let labels = labels(&[]);

        let expected_result = vec![(
            BigDecimal::from(1558),
            "us-gaap/proven-part/net-income-attributable-to-parent@1".to_string(),
        )];

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_income_for_common_shareholders_when_an_owner_holds_a_redeemable_interest() {
        let facts = [
            ("ProfitLoss", 90),
            (NONCONTROLLING, 5),
            (
                "NetIncomeLossAttributableToRedeemableNoncontrollingInterest",
                10,
            ),
            (FOR_COMMON, 75),
        ];
        let sums = [
            (FOR_COMMON, "ProfitLoss", 1),
            (FOR_COMMON, NONCONTROLLING, -1),
            (
                FOR_COMMON,
                "NetIncomeLossAttributableToRedeemableNoncontrollingInterest",
                -1,
            ),
        ];
        let labels = labels(&[]);

        let expected_result = vec![(
            BigDecimal::from(75),
            "us-gaap/proven-part/net-income-attributable-to-parent@1".to_string(),
        )];

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_income_for_common_shareholders_when_the_redemption_value_of_a_minority_interest_changes()
     {
        let facts = [
            ("ProfitLoss", 90),
            ("MinorityInterestChangeInRedemptionValue", 15),
            (FOR_COMMON, 75),
        ];
        let sums = [
            (FOR_COMMON, "ProfitLoss", 1),
            (FOR_COMMON, "MinorityInterestChangeInRedemptionValue", -1),
        ];
        let labels = labels(&[]);

        let expected_result = vec![(
            BigDecimal::from(75),
            "us-gaap/proven-part/net-income-attributable-to-parent@1".to_string(),
        )];

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_income_of_the_parent_when_the_label_also_names_participating_securities() {
        let facts = [("ProfitLoss", 90), (NONCONTROLLING, 15), (FOR_COMMON, 75)];
        let sums = [
            (FOR_COMMON, "ProfitLoss", 1),
            (FOR_COMMON, NONCONTROLLING, -1),
        ];
        let labels = labels(&[(
            NONCONTROLLING,
            "Noncontrolling interests and participating securities",
        )]);

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_income_for_common_shareholders_when_the_label_writes_non_controlling_with_a_hyphen()
     {
        let line = "abc:NetIncomeOfPartners";
        let facts = [("ProfitLoss", 90), (line, 15), (FOR_COMMON, 75)];
        let sums = [(FOR_COMMON, "ProfitLoss", 1), (FOR_COMMON, line, -1)];
        let labels = labels(&[(line, "Net income of non-controlling interests")]);

        let expected_result = vec![(
            BigDecimal::from(75),
            "us-gaap/proven-part/net-income-attributable-to-parent@1".to_string(),
        )];

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_income_for_common_shareholders_when_the_label_names_a_minority_interest() {
        let line = "abc:NetIncomeOfPartners";
        let facts = [("ProfitLoss", 90), (line, 15), (FOR_COMMON, 75)];
        let sums = [(FOR_COMMON, "ProfitLoss", 1), (FOR_COMMON, line, -1)];
        let labels = labels(&[(line, "Minority interest in net income")]);

        let expected_result = vec![(
            BigDecimal::from(75),
            "us-gaap/proven-part/net-income-attributable-to-parent@1".to_string(),
        )];

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_income_for_common_shareholders_when_a_redeemable_noncontrolling_interest_accretes()
     {
        let line = "abc:AccretionOfRedeemableNoncontrollingInterest";
        let facts = [("ProfitLoss", 90), (line, 15), (FOR_COMMON, 75)];
        let sums = [(FOR_COMMON, "ProfitLoss", 1), (FOR_COMMON, line, -1)];
        let labels = labels(&[]);

        let expected_result = vec![(
            BigDecimal::from(75),
            "us-gaap/proven-part/net-income-attributable-to-parent@1".to_string(),
        )];

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_income_of_the_parent_when_the_adjusted_interest_is_not_redeemable() {
        let facts = [
            ("ProfitLoss", 90),
            ("abc:AccretionOfNoncontrollingInterest", 15),
            (FOR_COMMON, 75),
        ];
        let sums = [
            (FOR_COMMON, "ProfitLoss", 1),
            (FOR_COMMON, "abc:AccretionOfNoncontrollingInterest", -1),
        ];
        let labels = labels(&[]);

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_income_of_the_parent_when_the_redeemable_interest_is_preferred_stock() {
        let facts = [
            ("ProfitLoss", 90),
            ("abc:AccretionOfRedeemableNoncontrollingInterest", 15),
            (FOR_COMMON, 75),
        ];
        let sums = [
            (FOR_COMMON, "ProfitLoss", 1),
            (
                FOR_COMMON,
                "abc:AccretionOfRedeemableNoncontrollingInterest",
                -1,
            ),
        ];
        let labels = labels(&[(
            "abc:AccretionOfRedeemableNoncontrollingInterest",
            "Accretion of redeemable preferred stock",
        )]);

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_income_of_the_parent_when_the_redemption_line_also_names_repurchase() {
        let line = "MinorityInterestChangeInRedemptionValue";
        let facts = [("ProfitLoss", 90), (line, 15), (FOR_COMMON, 75)];
        let sums = [(FOR_COMMON, "ProfitLoss", 1), (FOR_COMMON, line, -1)];
        let labels = labels(&[(line, "Repurchase of redeemable noncontrolling interests")]);

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_income_of_the_parent_when_the_redemption_line_also_names_deemed_dividend() {
        let line = "MinorityInterestChangeInRedemptionValue";
        let facts = [("ProfitLoss", 90), (line, 15), (FOR_COMMON, 75)];
        let sums = [(FOR_COMMON, "ProfitLoss", 1), (FOR_COMMON, line, -1)];
        let labels = labels(&[(
            line,
            "Deemed dividend on redeemable noncontrolling interests",
        )]);

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_income_of_the_parent_when_the_redemption_line_also_names_participating_interest()
     {
        let line = "MinorityInterestChangeInRedemptionValue";
        let facts = [("ProfitLoss", 90), (line, 15), (FOR_COMMON, 75)];
        let sums = [(FOR_COMMON, "ProfitLoss", 1), (FOR_COMMON, line, -1)];
        let labels = labels(&[(
            line,
            "Redeemable and participating noncontrolling interests, change in redemption value",
        )]);

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_income_of_the_parent_when_the_redemption_line_also_names_dilution() {
        let line = "MinorityInterestChangeInRedemptionValue";
        let facts = [("ProfitLoss", 90), (line, 15), (FOR_COMMON, 75)];
        let sums = [(FOR_COMMON, "ProfitLoss", 1), (FOR_COMMON, line, -1)];
        let labels = labels(&[(line, "Dilution from redeemable noncontrolling interests")]);

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_income_of_the_parent_when_the_redemption_line_also_names_ordinary_shares() {
        let line = "MinorityInterestChangeInRedemptionValue";
        let facts = [("ProfitLoss", 90), (line, 15), (FOR_COMMON, 75)];
        let sums = [(FOR_COMMON, "ProfitLoss", 1), (FOR_COMMON, line, -1)];
        let labels = labels(&[(line, "Accretion of ordinary shares to redemption value")]);

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_income_of_the_parent_when_the_redemption_line_also_names_common_stock() {
        let line = "MinorityInterestChangeInRedemptionValue";
        let facts = [("ProfitLoss", 90), (line, 15), (FOR_COMMON, 75)];
        let sums = [(FOR_COMMON, "ProfitLoss", 1), (FOR_COMMON, line, -1)];
        let labels = labels(&[(line, "Accretion of common stock to redemption value")]);

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_income_of_the_parent_when_the_redemption_line_also_names_class_a_shares() {
        let line = "MinorityInterestChangeInRedemptionValue";
        let facts = [("ProfitLoss", 90), (line, 15), (FOR_COMMON, 75)];
        let sums = [(FOR_COMMON, "ProfitLoss", 1), (FOR_COMMON, line, -1)];
        let labels = labels(&[(line, "Accretion of Class A shares to redemption value")]);

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_income_of_the_parent_when_the_sum_subtracts_a_dilution_by_a_subsidiary()
     {
        let line = "abc:DilutiveEffectOfSubsidiarySecurities";
        let diluted = "NetIncomeLossAttributableToParentDiluted";
        let facts = [("NetIncomeLoss", 100), (line, 1), (diluted, 99)];
        let sums = [(diluted, "NetIncomeLoss", 1), (diluted, line, -1)];
        let labels = labels(&[]);

        let expected_result = vec![(
            BigDecimal::from(100),
            "us-gaap/alias/net-income-attributable-to-parent@1".to_string(),
        )];

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_income_of_the_parent_when_the_name_of_the_redemption_line_also_names_class_a_shares()
     {
        let line = "abc:AccretionOfClassASharesAndRedeemableNoncontrollingInterest";
        let facts = [("NetIncomeLoss", 100), (line, 4), (FOR_COMMON, 96)];
        let sums = [(FOR_COMMON, "NetIncomeLoss", 1), (FOR_COMMON, line, -1)];
        let labels = labels(&[]);

        let expected_result = vec![(
            BigDecimal::from(100),
            "us-gaap/alias/net-income-attributable-to-parent@1".to_string(),
        )];

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_income_of_the_parent_when_the_redemption_line_belongs_to_shares_subject_to_possible_redemption()
     {
        let line = "MinorityInterestChangeInRedemptionValue";
        let facts = [("NetIncomeLoss", 100), (line, 4), (FOR_COMMON, 96)];
        let sums = [(FOR_COMMON, "NetIncomeLoss", 1), (FOR_COMMON, line, -1)];
        let labels = labels(&[(
            line,
            "Remeasurement of shares subject to possible redemption",
        )]);

        let expected_result = vec![(
            BigDecimal::from(100),
            "us-gaap/alias/net-income-attributable-to-parent@1".to_string(),
        )];

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_income_of_the_parent_when_the_name_of_the_redemption_line_says_possible_redemption()
     {
        let line = "abc:RemeasurementOfNoncontrollingInterestAndSharesSubjectToPossibleRedemption";
        let facts = [("NetIncomeLoss", 100), (line, 4), (FOR_COMMON, 96)];
        let sums = [(FOR_COMMON, "NetIncomeLoss", 1), (FOR_COMMON, line, -1)];
        let labels = labels(&[]);

        let expected_result = vec![(
            BigDecimal::from(100),
            "us-gaap/alias/net-income-attributable-to-parent@1".to_string(),
        )];

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_income_of_the_parent_when_the_diluted_income_adds_the_share_of_other_owners()
     {
        let others = "NetIncomeLossAttributableToNoncontrollingInterest";
        let diluted = "NetIncomeLossAttributableToParentDiluted";
        let facts = [("NetIncomeLoss", 100), (others, 5), (diluted, 105)];
        let sums = [(diluted, "NetIncomeLoss", 1), (diluted, others, 1)];
        let labels = labels(&[]);

        let expected_result = vec![(
            BigDecimal::from(100),
            "us-gaap/alias/net-income-attributable-to-parent@1".to_string(),
        )];

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_income_of_the_parent_when_the_own_diluted_line_adds_the_share_of_other_owners()
     {
        let others = "NetIncomeLossAttributableToNoncontrollingInterest";
        let diluted = "abc:NetIncomeForDilutedEarningsPerShare";
        let facts = [
            ("ProfitLoss", 100),
            ("NetIncomeLoss", 100),
            (others, 5),
            (diluted, 105),
        ];
        let sums = [(diluted, "NetIncomeLoss", 1), (diluted, others, 1)];
        let labels = labels(&[]);

        let expected_result = vec![(
            BigDecimal::from(100),
            "us-gaap/alias/net-income-attributable-to-parent@1".to_string(),
        )];

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_diluted_income_when_it_subtracts_the_other_owners_from_the_filed_income() {
        let others = "NetIncomeLossAttributableToNoncontrollingInterest";
        let diluted = "NetIncomeLossAttributableToParentDiluted";
        let facts = [("NetIncomeLoss", 100), (others, 5), (diluted, 95)];
        let sums = [(diluted, "NetIncomeLoss", 1), (diluted, others, -1)];
        let labels = labels(&[]);

        let expected_result = vec![(
            BigDecimal::from(95),
            "us-gaap/replaced-total/net-income-attributable-to-parent@1".to_string(),
        )];

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_income_of_the_parent_when_the_basic_income_adds_the_loss_of_other_owners() {
        let loss_of_others = "NetIncomeLossAttributableToNoncontrollingInterest";
        let line = "NetIncomeLossAvailableToCommonStockholdersBasic";
        let facts = [("NetIncomeLoss", 100), (loss_of_others, 5), (line, 105)];
        let sums = [(line, "NetIncomeLoss", 1), (line, loss_of_others, 1)];
        let labels = labels(&[]);

        let expected_result = vec![(
            BigDecimal::from(105),
            "us-gaap/replaced-total/net-income-attributable-to-parent@1".to_string(),
        )];

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_income_of_the_parent_when_a_basic_and_diluted_line_adds_the_loss_of_other_owners()
     {
        let loss_of_others = "NetIncomeLossAttributableToNoncontrollingInterest";
        let line = "abc:NetIncomeBasicAndDiluted";
        let facts = [
            ("ProfitLoss", 100),
            ("NetIncomeLoss", 100),
            (loss_of_others, 5),
            (line, 105),
        ];
        let sums = [(line, "NetIncomeLoss", 1), (line, loss_of_others, 1)];
        let labels = labels(&[]);

        let expected_result = vec![(
            BigDecimal::from(105),
            "us-gaap/replaced-total/net-income-attributable-to-parent@1".to_string(),
        )];

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_income_of_the_parent_when_an_own_line_adds_the_share_of_the_unitholders()
     {
        let share_of_others = "NetIncomeLossAttributableToNoncontrollingInterest";
        let line = "abc:NetIncomeAttributableToCommonStockholdersAndUnitholders";
        let facts = [("NetIncomeLoss", 100), (share_of_others, 5), (line, 105)];
        let sums = [(line, "NetIncomeLoss", 1), (line, share_of_others, 1)];
        let labels = labels(&[]);

        let expected_result = vec![(
            BigDecimal::from(100),
            "us-gaap/alias/net-income-attributable-to-parent@1".to_string(),
        )];

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_income_of_the_parent_when_the_redeemable_stock_belongs_to_the_parent() {
        let facts = [
            ("ProfitLoss", 90),
            ("abc:AccretionOfRedeemableShares", 15),
            (FOR_COMMON, 75),
        ];
        let sums = [
            (FOR_COMMON, "ProfitLoss", 1),
            (FOR_COMMON, "abc:AccretionOfRedeemableShares", -1),
        ];
        let labels = labels(&[(
            "abc:AccretionOfRedeemableShares",
            "Accretion of redeemable shares",
        )]);

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_diluted_income_of_the_parent_when_the_sum_subtracts_only_amounts_of_other_owners()
     {
        let facts = [
            ("ProfitLoss", 90),
            (NONCONTROLLING, 15),
            ("NetIncomeLossAttributableToParentDiluted", 75),
        ];
        let sums = [
            ("NetIncomeLossAttributableToParentDiluted", "ProfitLoss", 1),
            (
                "NetIncomeLossAttributableToParentDiluted",
                NONCONTROLLING,
                -1,
            ),
        ];
        let labels = labels(&[]);

        let expected_result = vec![(
            BigDecimal::from(75),
            "us-gaap/proven-part/net-income-attributable-to-parent@1".to_string(),
        )];

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_line_of_the_filer_when_the_sum_subtracts_the_share_of_other_owners() {
        let facts = [
            ("ProfitLoss", 90),
            (NONCONTROLLING, 15),
            ("abc:NetIncomeAttributableToCompany", 75),
        ];
        let sums = [
            ("abc:NetIncomeAttributableToCompany", "ProfitLoss", 1),
            ("abc:NetIncomeAttributableToCompany", NONCONTROLLING, -1),
        ];
        let labels = labels(&[]);

        let expected_result = vec![(
            BigDecimal::from(75),
            "us-gaap/proven-part/net-income-attributable-to-parent@1".to_string(),
        )];

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_replace_the_filed_income_of_the_parent_when_the_line_of_the_filer_is_lower() {
        let facts = [
            ("ProfitLoss", 90),
            (NONCONTROLLING, 15),
            ("abc:NetIncomeAttributableToCompany", 75),
            ("NetIncomeLoss", 90),
        ];
        let sums = [
            ("abc:NetIncomeAttributableToCompany", "ProfitLoss", 1),
            ("abc:NetIncomeAttributableToCompany", NONCONTROLLING, -1),
        ];
        let labels = labels(&[]);

        let expected_result = vec![(
            BigDecimal::from(75),
            "us-gaap/replaced-total/net-income-attributable-to-parent@1".to_string(),
        )];

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_prefer_the_income_for_common_shareholders_when_the_calculation_also_proves_a_line_of_the_filer()
     {
        let facts = [
            ("ProfitLoss", 90),
            (NONCONTROLLING, 15),
            ("abc:NetIncomeAttributableToCompany", 75),
            (FOR_COMMON, 70),
            ("abc:NoncontrollingInterestOfFund", 20),
        ];
        let sums = [
            ("abc:NetIncomeAttributableToCompany", "ProfitLoss", 1),
            ("abc:NetIncomeAttributableToCompany", NONCONTROLLING, -1),
            (FOR_COMMON, "ProfitLoss", 1),
            (FOR_COMMON, "abc:NoncontrollingInterestOfFund", -1),
        ];
        let labels = labels(&[]);

        let expected_result = vec![(
            BigDecimal::from(70),
            "us-gaap/proven-part/net-income-attributable-to-parent@1".to_string(),
        )];

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_income_of_the_parent_when_the_calculation_proves_two_lines_of_the_filer() {
        let facts = [
            ("ProfitLoss", 90),
            (NONCONTROLLING, 15),
            ("abc:NetIncomeAttributableToCompany", 75),
            ("abc:NetIncomeOfShareholders", 75),
        ];
        let sums = [
            ("abc:NetIncomeAttributableToCompany", "ProfitLoss", 1),
            ("abc:NetIncomeAttributableToCompany", NONCONTROLLING, -1),
            ("abc:NetIncomeOfShareholders", "ProfitLoss", 1),
            ("abc:NetIncomeOfShareholders", NONCONTROLLING, -1),
        ];
        let labels = labels(&[]);

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_income_of_the_parent_when_the_line_of_the_filer_covers_only_the_continuing_operations()
     {
        let facts = [
            ("ProfitLoss", 90),
            (NONCONTROLLING, 15),
            ("abc:NetIncomeFromContinuingOperations", 75),
        ];
        let sums = [
            ("abc:NetIncomeFromContinuingOperations", "ProfitLoss", 1),
            ("abc:NetIncomeFromContinuingOperations", NONCONTROLLING, -1),
        ];
        let labels = labels(&[]);

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_income_of_the_parent_when_the_name_of_the_line_of_the_filer_is_no_net_income()
    {
        let facts = [
            ("ProfitLoss", 90),
            (NONCONTROLLING, 15),
            ("abc:AmountAttributableToCompany", 75),
        ];
        let sums = [
            ("abc:AmountAttributableToCompany", "ProfitLoss", 1),
            ("abc:AmountAttributableToCompany", NONCONTROLLING, -1),
        ];
        let labels = labels(&[]);

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_income_of_the_parent_when_the_label_of_the_line_of_the_filer_names_other_owners()
     {
        let facts = [
            ("ProfitLoss", 90),
            (NONCONTROLLING, 15),
            ("abc:NetIncomeAttributableToCompany", 75),
        ];
        let sums = [
            ("abc:NetIncomeAttributableToCompany", "ProfitLoss", 1),
            ("abc:NetIncomeAttributableToCompany", NONCONTROLLING, -1),
        ];
        let labels = labels(&[(
            "abc:NetIncomeAttributableToCompany",
            "Net income attributable to minority owners",
        )]);

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_income_of_the_parent_when_the_line_of_the_filer_equals_the_income_of_all_owners()
     {
        let facts = [
            ("ProfitLoss", 90),
            (NONCONTROLLING, 0),
            ("abc:NetIncomeAttributableToCompany", 90),
        ];
        let sums = [
            ("abc:NetIncomeAttributableToCompany", "ProfitLoss", 1),
            ("abc:NetIncomeAttributableToCompany", NONCONTROLLING, -1),
        ];
        let labels = labels(&[]);

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_income_of_the_parent_when_the_sum_subtracts_an_adjustment() {
        let line = "abc:NoncontrollingInterestFairValueAdjustment";
        let facts = [("ProfitLoss", 90), (line, 15), (FOR_COMMON, 75)];
        let sums = [(FOR_COMMON, "ProfitLoss", 1), (FOR_COMMON, line, -1)];
        let labels = labels(&[]);

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_income_of_the_parent_when_the_sum_subtracts_a_deemed_dividend() {
        let line = "abc:DeemedDividendToNoncontrollingInterest";
        let facts = [("ProfitLoss", 90), (line, 15), (FOR_COMMON, 75)];
        let sums = [(FOR_COMMON, "ProfitLoss", 1), (FOR_COMMON, line, -1)];
        let labels = labels(&[]);

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_income_of_the_parent_when_the_sum_subtracts_a_premium_on_a_repurchase() {
        let line = "abc:PremiumOnRepurchaseOfNoncontrollingInterest";
        let facts = [("ProfitLoss", 90), (line, 15), (FOR_COMMON, 75)];
        let sums = [(FOR_COMMON, "ProfitLoss", 1), (FOR_COMMON, line, -1)];
        let labels = labels(&[]);

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_income_of_the_parent_when_the_label_also_names_preferred_stock() {
        let facts = [("ProfitLoss", 90), (NONCONTROLLING, 15), (FOR_COMMON, 75)];
        let sums = [
            (FOR_COMMON, "ProfitLoss", 1),
            (FOR_COMMON, NONCONTROLLING, -1),
        ];
        let labels = labels(&[(
            NONCONTROLLING,
            "Noncontrolling interests and preferred dividends",
        )]);

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_income_of_the_parent_when_the_lines_do_not_give_the_income_for_common_shareholders()
     {
        let facts = [
            ("ProfitLoss", 1555),
            (NONCONTROLLING, -3),
            (PREFERRED, 1),
            (FOR_COMMON, 1500),
        ];
        let sums = [
            (FOR_COMMON, "ProfitLoss", 1),
            (FOR_COMMON, NONCONTROLLING, -1),
            (FOR_COMMON, PREFERRED, -1),
        ];
        let labels = labels(&[(PREFERRED, "Preferred stock dividends of subsidiary")]);

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_income_of_the_parent_when_the_filing_also_has_the_income_for_common_shareholders()
     {
        let facts = [
            ("ProfitLoss", 1555),
            (NONCONTROLLING, -3),
            (PREFERRED, 1),
            (FOR_COMMON, 1557),
            ("NetIncomeLoss", 1558),
        ];
        let sums = [
            (FOR_COMMON, "ProfitLoss", 1),
            (FOR_COMMON, NONCONTROLLING, -1),
            (FOR_COMMON, PREFERRED, -1),
        ];
        let labels = labels(&[(PREFERRED, "Preferred stock dividends of subsidiary")]);

        let expected_result = vec![(
            BigDecimal::from(1558),
            "us-gaap/alias/net-income-attributable-to-parent@1".to_string(),
        )];

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_replace_the_filed_income_of_the_parent_when_it_equals_the_income_of_all_owners() {
        let facts = [
            ("ProfitLoss", 452),
            ("NetIncomeLoss", 452),
            (NONCONTROLLING, -8),
            (FOR_COMMON, 460),
        ];
        let sums = [
            (FOR_COMMON, "ProfitLoss", 1),
            (FOR_COMMON, NONCONTROLLING, -1),
        ];
        let labels = labels(&[]);

        let expected_result = vec![(
            BigDecimal::from(460),
            "us-gaap/replaced-total/net-income-attributable-to-parent@1".to_string(),
        )];

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_replace_the_filed_income_of_the_parent_when_the_sum_starts_from_it() {
        let facts = [
            ("NetIncomeLoss", 148),
            (NONCONTROLLING, -2),
            (FOR_COMMON, 150),
        ];
        let sums = [
            (FOR_COMMON, "NetIncomeLoss", 1),
            (FOR_COMMON, NONCONTROLLING, -1),
        ];
        let labels = labels(&[]);

        let expected_result = vec![(
            BigDecimal::from(150),
            "us-gaap/replaced-total/net-income-attributable-to-parent@1".to_string(),
        )];

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_income_of_the_parent_when_the_sum_starts_from_it_and_the_income_of_all_owners_differs()
     {
        let facts = [
            ("ProfitLoss", 25),
            ("NetIncomeLoss", 22),
            (NONCONTROLLING, 12),
            (FOR_COMMON, 10),
        ];
        let sums = [
            (FOR_COMMON, "NetIncomeLoss", 1),
            (FOR_COMMON, NONCONTROLLING, -1),
        ];
        let labels = labels(&[]);

        let expected_result = vec![(
            BigDecimal::from(22),
            "us-gaap/alias/net-income-attributable-to-parent@1".to_string(),
        )];

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_income_of_the_parent_when_the_sum_subtracts_a_preferred_dividend_of_the_parent()
     {
        let facts = [("NetIncomeLoss", 100), (PREFERRED, 4), (FOR_COMMON, 96)];
        let sums = [
            (FOR_COMMON, "NetIncomeLoss", 1),
            (FOR_COMMON, PREFERRED, -1),
        ];
        let labels = labels(&[(PREFERRED, "Preferred stock dividends")]);

        let expected_result = vec![(
            BigDecimal::from(100),
            "us-gaap/alias/net-income-attributable-to-parent@1".to_string(),
        )];

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_income_of_the_parent_when_the_sum_does_not_give_the_income_for_common_shareholders()
     {
        let facts = [
            ("ProfitLoss", 452),
            ("NetIncomeLoss", 452),
            (NONCONTROLLING, -8),
            (FOR_COMMON, 444),
        ];
        let sums = [
            (FOR_COMMON, "ProfitLoss", 1),
            (FOR_COMMON, NONCONTROLLING, -1),
        ];
        let labels = labels(&[]);

        let expected_result = vec![(
            BigDecimal::from(452),
            "us-gaap/alias/net-income-attributable-to-parent@1".to_string(),
        )];

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_income_of_all_owners_when_the_filed_income_of_the_parent_gives_way() {
        let facts = [
            ("NetIncomeLoss", 148),
            (NONCONTROLLING, -2),
            (FOR_COMMON, 150),
        ];
        let sums = [
            (FOR_COMMON, "NetIncomeLoss", 1),
            (FOR_COMMON, NONCONTROLLING, -1),
        ];

        let expected_result = vec![(
            BigDecimal::from(148),
            "us-gaap/proven-part/net-income@1".to_string(),
        )];

        let result = candidates_of(IncomeStatementConcept::NetIncome, &facts, &arcs(&sums));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_income_of_the_parent_when_the_income_for_common_shareholders_is_equal()
    {
        let facts = [
            ("ProfitLoss", 452),
            ("NetIncomeLoss", 452),
            (NONCONTROLLING, 0),
            (FOR_COMMON, 452),
        ];
        let sums = [
            (FOR_COMMON, "ProfitLoss", 1),
            (FOR_COMMON, NONCONTROLLING, -1),
        ];
        let labels = labels(&[]);

        let expected_result = vec![(
            BigDecimal::from(452),
            "us-gaap/alias/net-income-attributable-to-parent@1".to_string(),
        )];

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_income_of_the_parent_when_the_income_of_all_owners_has_two_values() {
        let facts = [
            ("ProfitLoss", 140),
            ("ProfitLoss", 141),
            ("NetIncomeLoss", 148),
            (NONCONTROLLING, -2),
            (FOR_COMMON, 150),
        ];
        let sums = [
            (FOR_COMMON, "NetIncomeLoss", 1),
            (FOR_COMMON, NONCONTROLLING, -1),
        ];
        let labels = labels(&[]);

        let expected_result = vec![(
            BigDecimal::from(148),
            "us-gaap/alias/net-income-attributable-to-parent@1".to_string(),
        )];

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_income_of_the_parent_when_the_sum_adds_the_share_of_temporary_equity()
    {
        let facts = [
            ("NetIncomeLoss", -114),
            ("TemporaryEquityInterestInSubsidiaryEarnings", -9),
            (FOR_COMMON, -123),
        ];
        let sums = [
            (FOR_COMMON, "NetIncomeLoss", 1),
            (FOR_COMMON, "TemporaryEquityInterestInSubsidiaryEarnings", 1),
        ];
        let labels = labels(&[]);

        let expected_result = vec![(
            BigDecimal::from(-114),
            "us-gaap/alias/net-income-attributable-to-parent@1".to_string(),
        )];

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_income_for_common_shareholders_when_the_label_of_the_temporary_equity_names_a_noncontrolling_interest()
     {
        let facts = [
            ("ProfitLoss", 90),
            ("TemporaryEquityNetIncome", 10),
            (FOR_COMMON, 80),
        ];
        let sums = [
            (FOR_COMMON, "ProfitLoss", 1),
            (FOR_COMMON, "TemporaryEquityNetIncome", -1),
        ];
        let labels = labels(&[(
            "TemporaryEquityNetIncome",
            "Net income attributable to redeemable noncontrolling interests",
        )]);

        let expected_result = vec![(
            BigDecimal::from(80),
            "us-gaap/proven-part/net-income-attributable-to-parent@1".to_string(),
        )];

        let result = parent_income(&facts, &sums, &labels);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_income_of_all_owners_when_the_filed_income_of_the_parent_gives_way() {
        let facts = [
            ("ProfitLoss", 452),
            ("NetIncomeLoss", 452),
            (NONCONTROLLING, -8),
            (FOR_COMMON, 460),
        ];
        let sums = [
            (FOR_COMMON, "ProfitLoss", 1),
            (FOR_COMMON, NONCONTROLLING, -1),
        ];

        let expected_result = vec![(
            BigDecimal::from(452),
            "us-gaap/alias/net-income@1".to_string(),
        )];

        let result = candidates_of(IncomeStatementConcept::NetIncome, &facts, &arcs(&sums));

        assert_eq!(result, expected_result);
    }

    const EFFECT: &str =
        "EffectOfExchangeRateOnCashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents";
    const EFFECT_ON_DISPOSAL_GROUPS: &str = "EffectOfExchangeRateOnCashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsDisposalGroupIncludingDiscontinuedOperations";
    const CHANGE_IN_CASH: &str = "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsPeriodIncreaseDecreaseIncludingExchangeRateEffect";
    const CHANGE_OF_DISPOSAL_GROUPS: &str = "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsPeriodIncreaseDecreaseIncludingExchangeRateEffectDisposalGroupIncludingDiscontinuedOperations";
    const FLOWS: &str = "NetCashProvidedByUsedInOperatingActivities";

    /// The flows and one effect, as in the cash flow statement of Restaurant Brands International Limited Partnership.
    const ONE_EFFECT: [Arc<'_>; 2] = [(CHANGE_IN_CASH, FLOWS, 1), (CHANGE_IN_CASH, EFFECT, 1)];

    fn exchange_rate_effect(facts: &[(&str, i64)], sums: &[Arc<'_>]) -> Vec<(BigDecimal, String)> {
        labeled_candidates_of(
            CashFlowConcept::ExchangeRateEffect.element(),
            facts,
            &arcs(sums),
            &LineLabels::default(),
        )
    }

    #[test]
    fn should_take_the_effect_of_the_statement_when_the_sum_leaves_out_the_effect_on_disposal_groups()
     {
        // Restaurant Brands International Limited Partnership, fiscal year 2025, 0001618755-26-000009. The test gives the
        // four flows as one.
        let facts = [
            (FLOWS, -121),
            (EFFECT, 16),
            (EFFECT_ON_DISPOSAL_GROUPS, 16),
            (CHANGE_IN_CASH, -105),
        ];

        let expected_result = vec![(
            BigDecimal::from(16),
            "us-gaap/proven-part/exchange-rate-effect@1".to_string(),
        )];

        let result = exchange_rate_effect(&facts, &ONE_EFFECT);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_effect_when_the_sum_also_adds_the_effect_on_disposal_groups() {
        // Plains All American Pipeline adds both effects.
        let facts = [
            (FLOWS, 100),
            (EFFECT, -13),
            (EFFECT_ON_DISPOSAL_GROUPS, 2),
            (CHANGE_IN_CASH, 89),
        ];
        let sums = [
            (CHANGE_IN_CASH, FLOWS, 1),
            (CHANGE_IN_CASH, EFFECT, 1),
            (CHANGE_IN_CASH, EFFECT_ON_DISPOSAL_GROUPS, 1),
        ];

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = exchange_rate_effect(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_effect_when_another_sum_adds_the_effect_on_disposal_groups() {
        // Pursuit Attractions and Hospitality adds the second effect to the change in cash of its disposal groups.
        let subtotal = "NetCashProvidedByUsedInDiscontinuedOperations";
        let facts = [
            (FLOWS, 27),
            (subtotal, -29),
            (EFFECT, -13),
            (EFFECT_ON_DISPOSAL_GROUPS, -11),
            (CHANGE_IN_CASH, -15),
        ];
        let sums = [
            (CHANGE_IN_CASH, FLOWS, 1),
            (CHANGE_IN_CASH, subtotal, 1),
            (CHANGE_IN_CASH, EFFECT, 1),
            (subtotal, EFFECT_ON_DISPOSAL_GROUPS, 1),
        ];

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = exchange_rate_effect(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_effect_when_another_line_of_the_sum_holds_its_own_effect() {
        let facts = [
            (FLOWS, 297),
            (CHANGE_OF_DISPOSAL_GROUPS, -98),
            (EFFECT, -7),
            (EFFECT_ON_DISPOSAL_GROUPS, -5),
            (CHANGE_IN_CASH, 192),
        ];
        let sums = [
            (CHANGE_IN_CASH, FLOWS, 1),
            (CHANGE_IN_CASH, CHANGE_OF_DISPOSAL_GROUPS, 1),
            (CHANGE_IN_CASH, EFFECT, 1),
        ];

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = exchange_rate_effect(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_effect_when_the_effect_below_another_line_has_a_value_only_for_a_member() {
        let subtotal = "NetCashProvidedByUsedInDiscontinuedOperations";
        let mut facts = rows(&[
            (FLOWS, 27),
            (subtotal, -29),
            (EFFECT, -13),
            (CHANGE_IN_CASH, -15),
            (EFFECT_ON_DISPOSAL_GROUPS, -11),
        ]);
        facts[4].context.dimensions = Dimensions::new([("BusinessSegments", "Cloud")])
            .expect("Given one hardcoded axis and member, the creation should always succeed");
        let sums = arcs(&[
            (CHANGE_IN_CASH, FLOWS, 1),
            (CHANGE_IN_CASH, subtotal, 1),
            (CHANGE_IN_CASH, EFFECT, 1),
            (subtotal, EFFECT_ON_DISPOSAL_GROUPS, 1),
        ]);

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = candidates_of_rows(
            CashFlowConcept::ExchangeRateEffect.element(),
            &facts,
            &sums,
            &LineLabels::default(),
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_effect_when_the_sum_adds_a_second_effect_with_another_name() {
        let second_effect = "EffectOfExchangeRateOnCashHeldForSale";
        let facts = [
            (FLOWS, 100),
            (EFFECT, -13),
            (second_effect, 2),
            (EFFECT_ON_DISPOSAL_GROUPS, 2),
            (CHANGE_IN_CASH, 89),
        ];
        let sums = [
            (CHANGE_IN_CASH, FLOWS, 1),
            (CHANGE_IN_CASH, EFFECT, 1),
            (CHANGE_IN_CASH, second_effect, 1),
        ];

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = exchange_rate_effect(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_effect_when_the_sum_leaves_out_the_effect_of_the_statement() {
        let facts = [
            (FLOWS, -105),
            (EFFECT, 16),
            (EFFECT_ON_DISPOSAL_GROUPS, 16),
            (CHANGE_IN_CASH, -105),
        ];
        let sums = [(CHANGE_IN_CASH, FLOWS, 1)];

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = exchange_rate_effect(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_effect_when_the_effect_two_sums_below_a_line_has_a_value_only_for_a_member() {
        let subtotal = "NetCashProvidedByUsedInDiscontinuedOperations";
        let lower_subtotal = "OtherCashOfDiscontinuedOperations";
        let mut facts = rows(&[
            (FLOWS, 27),
            (subtotal, -29),
            (EFFECT, -13),
            (CHANGE_IN_CASH, -15),
            (EFFECT_ON_DISPOSAL_GROUPS, -11),
        ]);
        facts[4].context.dimensions = Dimensions::new([("BusinessSegments", "Cloud")])
            .expect("Given one hardcoded axis and member, the creation should always succeed");
        let sums = arcs(&[
            (CHANGE_IN_CASH, FLOWS, 1),
            (CHANGE_IN_CASH, subtotal, 1),
            (CHANGE_IN_CASH, EFFECT, 1),
            (subtotal, lower_subtotal, 1),
            (lower_subtotal, EFFECT_ON_DISPOSAL_GROUPS, 1),
        ]);

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = candidates_of_rows(
            CashFlowConcept::ExchangeRateEffect.element(),
            &facts,
            &sums,
            &LineLabels::default(),
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_effect_of_the_statement_when_a_subtotal_excludes_the_effect() {
        let subtotal = "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsPeriodIncreaseDecreaseExcludingExchangeRateEffect";
        let facts = [
            (FLOWS, -121),
            (subtotal, -121),
            (EFFECT, 16),
            (EFFECT_ON_DISPOSAL_GROUPS, 16),
            (CHANGE_IN_CASH, -105),
        ];
        let sums = [
            (subtotal, FLOWS, 1),
            (CHANGE_IN_CASH, subtotal, 1),
            (CHANGE_IN_CASH, EFFECT, 1),
        ];

        let expected_result = vec![(
            BigDecimal::from(16),
            "us-gaap/proven-part/exchange-rate-effect@1".to_string(),
        )];

        let result = exchange_rate_effect(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_effect_when_a_sum_outside_the_statement_adds_the_effect_on_disposal_groups() {
        let facts = [
            (FLOWS, 100),
            (EFFECT, -13),
            (EFFECT_ON_DISPOSAL_GROUPS, 2),
            (CHANGE_IN_CASH, 87),
        ];
        let sums = [
            (CHANGE_IN_CASH, FLOWS, 1),
            (CHANGE_IN_CASH, EFFECT, 1),
            (CHANGE_OF_DISPOSAL_GROUPS, EFFECT_ON_DISPOSAL_GROUPS, 1),
        ];

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = exchange_rate_effect(&facts, &sums);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_effect_when_the_sum_does_not_give_the_change_in_cash() {
        let facts = [
            (FLOWS, -121),
            (EFFECT, 16),
            (EFFECT_ON_DISPOSAL_GROUPS, 16),
            (CHANGE_IN_CASH, -89),
        ];

        let expected_result = Vec::<(BigDecimal, String)>::new();

        let result = exchange_rate_effect(&facts, &ONE_EFFECT);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_part_rule_when_the_filing_reports_only_one_effect() {
        let facts = [(FLOWS, -121), (EFFECT, 16), (CHANGE_IN_CASH, -105)];

        let expected_result = vec![(
            BigDecimal::from(16),
            "us-gaap/part/exchange-rate-effect@1".to_string(),
        )];

        let result = exchange_rate_effect(&facts, &ONE_EFFECT);

        assert_eq!(result, expected_result);
    }
}

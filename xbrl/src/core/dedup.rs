//! # Dedup
//!
//! Provides the two dedup rules of the standardized layer: [`more_precise`] picks one copy of a
//! value key in one filing, and [`newest_filing`] picks one candidate across filings.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use bigdecimal::{BigDecimal, RoundingMode, Zero};
use jiff::Timestamp;
use jiff::tz::TimeZone;

use super::candidate::{Candidate, CandidateValue, SeriesKey};
use super::elements::{BalanceSheetConcept, IncomeStatementConcept};
use super::fact::{AsIsFact, Decimals, FactValue, FilingSource};
use super::filing::EntityId;
use super::period::{Duration, Period};
use super::rule::RuleId;
use super::scope::Scope;
use super::standardized::StandardizedFact;
use super::unit::Unit;

/// The ID of the rule that picks one copy of a value key in one filing.
pub const MORE_PRECISE: &str = "core/dedup/more-precise@1";

/// The ID of the rule that picks one candidate of a standard concept across filings.
pub const NEWEST_FILING: &str = "core/dedup/newest-filing@1";

/// The concepts whose line total never gives way to a filed total. [`newest_filing`] says why.
///
/// It must hold each concept whose line total comes before its alias list. `Revenue` is here for
/// another reason.
pub(crate) const STANDING_LINE_TOTALS: [IncomeStatementConcept; 2] = [
    IncomeStatementConcept::Revenue,
    IncomeStatementConcept::ProvisionForCreditLosses,
];

/// The as-is facts of one filing after [`more_precise`].
///
/// Only [`more_precise`] builds it, so every conflict holds at least two ranks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copies<'a> {
    /// The lowest rank of each value key with no rank that conflicts with it.
    pub(crate) facts: Vec<&'a AsIsFact>,
    /// The ranks of each value key with a rank that conflicts with the lowest rank, sorted by rank.
    pub(crate) conflicts: Vec<Vec<&'a AsIsFact>>,
}

impl<'a> Copies<'a> {
    /// Returns the lowest rank of each value key with no rank that conflicts with it.
    #[must_use]
    pub fn facts(&self) -> &[&'a AsIsFact] {
        &self.facts
    }

    /// Returns the ranks of each value key with a rank that conflicts with the lowest rank, sorted
    /// by rank.
    #[must_use]
    pub fn conflicts(&self) -> &[Vec<&'a AsIsFact>] {
        &self.conflicts
    }
}

/// Applies `core/dedup/more-precise@1` to the as-is facts of one filing.
///
/// The rule groups the facts by value key without `copy_rank`, and compares every rank of a group
/// with the lowest rank, which the parsers number 0. Only the pairs with the lowest rank count, so
/// the result does not depend on the order of the checks. If no rank conflicts with the lowest
/// rank, the group keeps the lowest rank. Otherwise the group keeps every rank as a conflict.
///
/// A rank is a copy of the lowest rank if both have the same exact start, or if either is an
/// instant. A copy conflicts if its value disagrees. Two numeric values agree if they are equal
/// after rounding both to the precision of the less precise one. A half agrees with the rounded value
/// on each side. If either has no `decimals`, they agree only if they are equal. Two values that are
/// not both numeric agree only if they are equal.
///
/// A rank with another exact start is another fact, such as a 4-month stub next to a quarter. It
/// gets no candidate. It conflicts only if its length lies nearer to its whole number of quarters
/// than the length of the lowest rank, so a stub never takes the place of the quarter. If the value
/// key has 0 quarters, such a rank never conflicts, because a shorter duration always lies nearer.
#[must_use]
pub fn more_precise(facts: &[AsIsFact]) -> Copies<'_> {
    let mut groups: BTreeMap<_, Vec<&AsIsFact>> = BTreeMap::new();
    for fact in facts {
        let mut key = fact.key();
        key.copy_rank = 0;
        groups.entry(key).or_default().push(fact);
    }
    let mut copies = Copies {
        facts: Vec::new(),
        conflicts: Vec::new(),
    };
    for mut ranks in groups.into_values() {
        ranks.sort_by_key(|fact| fact.copy_rank);
        let first = ranks[0];
        if ranks[1..].iter().any(|rank| conflicts_with(first, rank)) {
            copies.conflicts.push(ranks);
        } else {
            copies.facts.push(first);
        }
    }
    copies
}

/// The standardized facts of one entity after [`newest_filing`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Series {
    /// One fact per series key whose newest candidate reports a value, sorted by series key.
    pub facts: Vec<StandardizedFact>,
    /// The series keys whose newest candidate is blocked, sorted. Tiers 3 and 4 derive no value for
    /// them.
    pub blocked: Vec<SeriesKey>,
}

/// Applies `core/dedup/newest-filing@1` to the candidates of one entity.
///
/// The rule groups the candidates by [`SeriesKey`] and takes the candidate of the newest filing:
/// the latest `filed`, then the latest `accepted`, then the highest filing ID. A filing with an
/// `accepted` time ranks above a filing of the same day without one, so the order is total.
///
/// If the newest candidate is blocked, the series key gets no fact and goes to
/// [`Series::blocked`]. The rule does not fall back to an older filing, because the newer filing
/// can hold the restatement. A fact has `restated` if an older filing reports a value that
/// disagrees with it.
///
/// **Confirmed value.** A filed sum, [`RuleId::FILED_SUM_KIND`], and a value of a rule that
/// [`RuleId::confirmed`] marks are confirmed, because the lines of the statement prove them. If the newest candidate is
/// not confirmed, the rule first compares it with the newest candidate that is. It gives way to an equal or higher
/// confirmed value, also if it is a filed total.
///
/// **Exception.** A weaker value does not replace the total that an older filing reports. A value is
/// weaker if it has a [`Scope`], or if it is not confirmed and the kind of its rule is [`RuleId::NARROW_PART_KIND`],
/// [`RuleId::LINE_TOTAL_KIND`], [`RuleId::PARTS_TOTAL_KIND`], or
/// [`RuleId::NONE_REPORTED_KIND`]. If the newest candidate is weaker,
/// the rule compares it with the newest candidate that is not:
///
/// - A value with a scope gives way to a value without one.
/// - A narrow part or a line total gives way to a higher total, by absolute value. If it is as high
///   or higher, it wins, because a total cannot be lower than its part. It always gives way to a value of the kind
///   [`RuleId::CLOSING_BALANCE_KIND`], because that value can prove that a line does not count.
/// - A value with a rule of the kind [`RuleId::PARTS_TOTAL_KIND`] or
///   [`RuleId::NONE_REPORTED_KIND`] gives way to an equal or higher value of any other kind, also to a
///   narrow part or line total. These two are the weakest values, because no concept of the taxonomy names the
///   whole amount. A zero without the line also gives way to a parts total.
///
/// The filings after the total then set no `restated`. The exception covers only values without
/// dimensions. It does not cover the line total of two concepts:
///
/// - `Revenue`: the newest filing gives the revenue of two years by one method, so the growth usually
///   compares two values of one kind.
/// - `ProvisionForCreditLosses`: its line total comes before its alias, because the filed element can
///   cover another amount.
///
/// **Double count.** A value without dimensions that has the scope [`Scope::IncludesUnpaidClaims`] also
/// holds the claims. If `UnpaidClaims` has a value other than zero at the same date in the same unit, the
/// two values count the claims twice. Then the rule gives no fact for the first one, and the series key
/// does not go to [`Series::blocked`]. Inside one filing,
/// [`resolve_aliases`](super::alias::resolve_aliases) is stricter: claims with a member or with a
/// conflict also block the line.
///
/// **Deposits of a bank.** One filing can prove that its cash leaves the deposits in banks out, and another filing of the same
/// date can prove nothing, or count the deposits as cash. So `DepositsOutsideCash` and `InterestBearingDepositsInBanks`
/// are one series for such a date. The fact has the first concept if the cash that stands agrees with the cash of a filing with
/// such a proof. Otherwise it has the second one.
#[must_use]
pub fn newest_filing(candidates: &[Candidate]) -> Series {
    newest_of(candidates.iter())
}

/// Applies `core/dedup/newest-filing@1` to the candidates of the filings known at `as_of`.
///
/// A filing is known if it was accepted at or before `as_of`. A filing without an `accepted` time
/// is known if it was filed before the date of `as_of` in UTC. Such a filing has only a filing
/// date, so a filing of that date can still be in the future.
#[must_use]
pub fn newest_filing_as_of(candidates: &[Candidate], as_of: Timestamp) -> Series {
    newest_of(
        candidates
            .iter()
            .filter(|candidate| is_known_at(&candidate.source, as_of)),
    )
}

fn newest_of<'a>(candidates: impl Iterator<Item = &'a Candidate>) -> Series {
    let mut series: BTreeMap<SeriesKey, Vec<&Candidate>> = BTreeMap::new();
    for candidate in candidates {
        series
            .entry(candidate.series_key())
            .or_default()
            .push(candidate);
    }
    join_deposits(&mut series);
    let mut result = Series {
        facts: Vec::new(),
        blocked: Vec::new(),
    };
    for (key, mut group) in series {
        if key.dimensions.is_empty() {
            group.sort_by(|left, right| filing_order(&left.source, &right.source));
            drop_weaker_newer(&mut group);
        }
        match standardize(&group) {
            Some(fact) => result.facts.push(StandardizedFact {
                concept: key.concept,
                ..fact
            }),
            None => result.blocked.push(key),
        }
    }
    drop_double_claims(&mut result.facts);
    result
}

/// Drops each value that also holds the unpaid claims, if `facts` holds these claims too, as
/// [`newest_filing`] defines it.
fn drop_double_claims(facts: &mut Vec<StandardizedFact>) {
    let claims: Vec<(EntityId, Period, Unit)> = facts
        .iter()
        .filter(|fact| {
            fact.concept == BalanceSheetConcept::UnpaidClaims.element()
                && fact.dimensions.is_empty()
                && !fact.value.is_zero()
        })
        .map(|fact| (fact.entity.clone(), fact.period, fact.unit.clone()))
        .collect();
    facts.retain(|fact| {
        fact.scope != Some(Scope::IncludesUnpaidClaims)
            || !fact.dimensions.is_empty()
            || !claims.iter().any(|(entity, period, unit)| {
                *entity == fact.entity && *period == fact.period && *unit == fact.unit
            })
    });
}

/// Moves the deposits in banks of each date into one series, as [`newest_filing`] defines it. A date without
/// `DepositsOutsideCash` stays as it is.
fn join_deposits(series: &mut BTreeMap<SeriesKey, Vec<&Candidate>>) {
    let outside: Vec<SeriesKey> = series
        .keys()
        .filter(|key| {
            key.concept == BalanceSheetConcept::DepositsOutsideCash.element()
                && key.dimensions.is_empty()
        })
        .cloned()
        .collect();
    for outside_key in outside {
        let key_of = |concept: BalanceSheetConcept| SeriesKey {
            concept: concept.element(),
            ..outside_key.clone()
        };
        let inside_key = key_of(BalanceSheetConcept::InterestBearingDepositsInBanks);
        let mut group = series.remove(&outside_key).unwrap_or_default();
        let cash = series.get(&key_of(BalanceSheetConcept::CashAndEquivalents));
        let key = if cash.is_some_and(|cash| is_proof_standing(&group, cash)) {
            outside_key
        } else {
            inside_key.clone()
        };
        group.extend(series.remove(&inside_key).unwrap_or_default());
        series.insert(key, group);
    }
}

/// Returns `true` if the cash that stands in the series `cash` agrees with the cash of a filing of `outside`, the filings that
/// prove that their cash leaves the deposits out.
fn is_proof_standing(outside: &[&Candidate], cash: &[&Candidate]) -> bool {
    let mut standing = cash.to_vec();
    standing.sort_by(|left, right| filing_order(&left.source, &right.source));
    drop_weaker_newer(&mut standing);
    let Some(standing) = standing.last() else {
        return false;
    };
    cash.iter()
        .filter(|cash| outside.iter().any(|proof| proof.source == cash.source))
        .any(|cash| values_agree(cash, standing))
}

/// Returns `true` if both candidates report a value, and the values agree within their precision.
fn values_agree(left: &Candidate, right: &Candidate) -> bool {
    match (&left.value, &right.value) {
        (
            CandidateValue::Reported {
                value, decimals, ..
            },
            CandidateValue::Reported {
                value: other,
                decimals: other_decimals,
                ..
            },
        ) => numbers_agree(value, *decimals, other, *other_decimals),
        _ => false,
    }
}

/// Drops the candidates that are newer than a stronger value, if the newest one gives way to it, as
/// [`newest_filing`] defines it. `group` holds one series, from the oldest filing to the newest.
///
/// A value that is not confirmed first meets the newest confirmed value. The value that then stands meets the newest
/// value of a stronger kind, one kind after the other: a zero of a statement without the line, then a parts total,
/// then any value weaker than a filed total.
pub(super) fn drop_weaker_newer(group: &mut Vec<&Candidate>) {
    drop_newer_than(group, |candidate| {
        !Coverage::of(&candidate.rule).is_confirmed
    });
    drop_newer_than(group, |candidate| {
        Coverage::of(&candidate.rule).is_none_reported()
    });
    drop_newer_than(group, is_weakest);
    drop_newer_than(group, is_weaker);
}

/// Drops the candidates after the newest one that `is_weak` does not accept, if `is_weak` accepts the
/// last candidate and the last one gives way to it.
fn drop_newer_than(group: &mut Vec<&Candidate>, is_weak: fn(&Candidate) -> bool) {
    let Some(newest) = group.last().filter(|newest| is_weak(newest)) else {
        return;
    };
    let Some(position) = group.iter().rposition(|candidate| !is_weak(candidate)) else {
        return;
    };
    if gives_way(newest, group[position]) {
        group.truncate(position + 1);
    }
}

/// Returns `true` if no concept of the taxonomy names the whole amount of `candidate` and no filed sum confirms it:
/// it is a parts total, or a zero of a statement without such a line.
fn is_weakest(candidate: &Candidate) -> bool {
    let coverage = Coverage::of(&candidate.rule);
    !coverage.is_confirmed
        && matches!(
            coverage.kind,
            ValueKind::PartsTotal | ValueKind::NoneReported
        )
}

/// Returns `true` if `candidate` can give way to a filed total: it has a scope, or a weaker rule. A line
/// total of a concept in [`STANDING_LINE_TOTALS`] does not give way, but [`Coverage`] still
/// counts it as another kind.
fn is_weaker(candidate: &Candidate) -> bool {
    let is_standing_line_total = candidate.rule.kind() == RuleId::LINE_TOTAL_KIND
        && STANDING_LINE_TOTALS
            .iter()
            .any(|concept| candidate.concept == concept.element());
    candidate.scope.is_some() || (has_weaker_rule(&candidate.rule) && !is_standing_line_total)
}

/// Returns `true` if `rule` picks a narrow part, or adds the lines of a total or the parts of a line, and no filed
/// sum confirms its value.
fn has_weaker_rule(rule: &RuleId) -> bool {
    let coverage = Coverage::of(rule);
    !coverage.is_confirmed && coverage.kind != ValueKind::FiledTotal
}

/// What a value covers, by its rule. [`Coverage::can_subtract`] says which difference of two
/// values is a quarter.
///
/// `gold/sql/statement_lines.sql` compares the same kinds. If you change a kind here, change it there too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Coverage {
    kind: ValueKind,
    /// `true` if the calculation linkbase of the filer proves the sum of the counted lines.
    is_confirmed: bool,
    /// Which figure the value can hold, for a concept with a filed total that some filers use for another figure. `None`
    /// if the value fits both.
    basis: Option<Basis>,
}

/// Which figure a pretax income or a net income of the parent holds. The difference of two values of two bases is no
/// quarter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Basis {
    /// The filed total. A pretax income can hold the income of equity method investments. A net income of the
    /// parent can hold the net income of all owners.
    FiledTotal,
    /// The proven part. A pretax income leaves the income of equity method investments out. A line that the filer names
    /// itself, or a standard element that a label names, has the same rule, and it can hold the income. So the two can
    /// differ, but only if the filer changes its element within a year. A net income of the parent is of this basis only
    /// if it replaces a filed total.
    ProvenPart,
}

impl Basis {
    /// Returns the basis of a value with `rule`.
    ///
    /// A reversed part has the same rule as a reversed proven part, so it has no basis.
    fn of(rule: &RuleId) -> Option<Self> {
        let proven_kind = if rule.as_str().contains("/pretax-income@") {
            RuleId::PROVEN_PART_KIND
        } else if rule
            .as_str()
            .contains("/net-income-attributable-to-parent@")
        {
            RuleId::REPLACED_TOTAL_KIND
        } else {
            return None;
        };
        match rule.kind() {
            RuleId::ALIAS_KIND => Some(Self::FiledTotal),
            // Version 1 reverses the alias, and version 2 reverses a part.
            RuleId::REVERSED_SIGN_KIND if rule.version() == 1 => Some(Self::FiledTotal),
            kind if kind == proven_kind => Some(Self::ProvenPart),
            _ => None,
        }
    }
}

/// How a rule finds its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ValueKind {
    /// A total that the filing reports, or a part that stands for it.
    FiledTotal,
    /// A narrow part or a line total.
    PartOrLines,
    /// A sum of the parts of a line that the filing does not report.
    PartsTotal,
    /// A sum of the lines that the calculation linkbase of the filer names.
    FiledSum,
    /// Zero, because the complete statement has no such line.
    NoneReported,
}

impl Coverage {
    /// Returns what a value with `rule` covers.
    pub(super) fn of(rule: &RuleId) -> Self {
        let confirmed_kind = rule.kind().strip_prefix(RuleId::CONFIRMED_KIND_START);
        let kind = match confirmed_kind.unwrap_or_else(|| rule.kind()) {
            RuleId::NARROW_PART_KIND | RuleId::LINE_TOTAL_KIND => ValueKind::PartOrLines,
            RuleId::PARTS_TOTAL_KIND => ValueKind::PartsTotal,
            RuleId::FILED_SUM_KIND => ValueKind::FiledSum,
            RuleId::NONE_REPORTED_KIND => ValueKind::NoneReported,
            _ => ValueKind::FiledTotal,
        };
        Self {
            kind,
            is_confirmed: confirmed_kind.is_some() || kind == ValueKind::FiledSum,
            basis: Basis::of(rule),
        }
    }

    /// Returns `true` if the value is zero because the complete statement has no such line.
    pub(super) fn is_none_reported(self) -> bool {
        self.kind == ValueKind::NoneReported
    }

    /// Returns `true` if a value with this coverage less an `earlier` value is a quarter: both are of one kind, or
    /// both are confirmed. An earlier zero of a statement without the line fits every value, because it subtracts
    /// nothing. The other way around, a year without such a line contradicts earlier months that have one. Two values of
    /// two [`Basis`] values do not fit.
    pub(super) fn can_subtract(self, earlier: Self) -> bool {
        let is_one_basis = match (self.basis, earlier.basis) {
            (Some(own), Some(other)) => own == other,
            _ => true,
        };
        is_one_basis
            && (self.kind == earlier.kind
                || (self.is_confirmed && earlier.is_confirmed)
                || earlier.is_none_reported())
    }
}

/// Returns `true` if the value of `weaker` gives way to the value of `stronger`. A blocked candidate
/// never gives way, and nothing gives way to one. A value of the weakest kinds, and any value that meets a confirmed
/// one, also gives way to a value that agrees with it, because more periods have a value of the stronger kind, and a
/// derived quarter needs two values that fit.
fn gives_way(weaker: &Candidate, stronger: &Candidate) -> bool {
    match (&weaker.value, &stronger.value) {
        (
            CandidateValue::Reported {
                value, decimals, ..
            },
            CandidateValue::Reported {
                value: total,
                decimals: total_decimals,
                ..
            },
        ) => {
            weaker.scope.is_some()
                || value.abs() < total.abs()
                || (Coverage::of(&weaker.rule).kind == ValueKind::PartOrLines
                    && stronger.rule.kind() == RuleId::CLOSING_BALANCE_KIND)
                || ((is_weakest(weaker) || Coverage::of(&stronger.rule).is_confirmed)
                    && numbers_agree(&value.abs(), *decimals, &total.abs(), *total_decimals))
        }
        _ => false,
    }
}

/// Returns the fact of the newest candidate, or `None` if that candidate is blocked.
pub(super) fn standardize(group: &[&Candidate]) -> Option<StandardizedFact> {
    let newest = group
        .iter()
        .copied()
        .max_by(|left, right| filing_order(&left.source, &right.source))?;
    let CandidateValue::Reported {
        value,
        decimals,
        confidence,
    } = &newest.value
    else {
        return None;
    };
    let restated = group.iter().any(|older| match &older.value {
        CandidateValue::Reported {
            value: older_value,
            decimals: older_decimals,
            ..
        } => !numbers_agree(value, *decimals, older_value, *older_decimals),
        CandidateValue::Blocked => false,
    });
    Some(StandardizedFact {
        entity: newest.entity.clone(),
        concept: newest.concept,
        period: newest.period,
        unit: newest.unit.clone(),
        dimensions: newest.dimensions.clone(),
        value: value.clone(),
        confidence: *confidence,
        rule: newest.rule.clone(),
        release: newest.release.clone(),
        inputs: newest.inputs.clone(),
        restated,
        scope: newest.scope,
    })
}

/// Returns the order of two filings in `core/dedup/newest-filing@1`: the newest filing is the greatest.
pub(super) fn filing_order(left: &FilingSource, right: &FilingSource) -> Ordering {
    left.filed
        .cmp(&right.filed)
        .then_with(|| left.accepted.cmp(&right.accepted))
        .then_with(|| left.filing.cmp(&right.filing))
}

fn is_known_at(source: &FilingSource, as_of: Timestamp) -> bool {
    source.accepted.map_or_else(
        || source.filed < TimeZone::UTC.to_datetime(as_of).date(),
        |accepted| accepted <= as_of,
    )
}

/// Returns `true` if `rank` conflicts with `first`, the lowest rank of its value key, as
/// [`more_precise`] defines it.
pub(super) fn conflicts_with(first: &AsIsFact, rank: &AsIsFact) -> bool {
    match (first.context.period, rank.context.period) {
        (Period::Duration(first_period), Period::Duration(rank_period))
            if first_period.start() != rank_period.start() =>
        {
            first_period.quarters() > 0 && is_nearer_to_full_quarters(rank_period, first_period)
        }
        _ => !facts_agree(first, rank),
    }
}

/// Returns `true` if the length of `rank` lies nearer to its whole number of quarters than the
/// length of `first`. On a tie, which needs a multiple of 8 quarters, `first` stays.
fn is_nearer_to_full_quarters(rank: Duration, first: Duration) -> bool {
    rank.distance_to_full_quarters() < first.distance_to_full_quarters()
}

/// Returns `true` if the value of `copy` agrees with the value of `first`.
fn facts_agree(first: &AsIsFact, copy: &AsIsFact) -> bool {
    match (&first.value, &copy.value) {
        (FactValue::Numeric(left), FactValue::Numeric(right)) => {
            numbers_agree(left, first.decimals, right, copy.decimals)
        }
        (left, right) => left == right,
    }
}

/// Returns `true` if the two values are equal after rounding both to the precision of the less
/// precise one, or if they are equal and one has no `decimals`.
///
/// Filers round a half to the even digit, away from zero, or toward zero. The values agree if one of
/// these ways makes them equal.
pub(crate) fn numbers_agree(
    left: &BigDecimal,
    left_decimals: Option<Decimals>,
    right: &BigDecimal,
    right_decimals: Option<Decimals>,
) -> bool {
    match (left_decimals, right_decimals) {
        (Some(left_decimals), Some(right_decimals)) => match left_decimals.min(right_decimals) {
            Decimals::Finite(places) => {
                let places = i64::from(places);
                [
                    // Without this mode, two halves such as 1.5 and 2.5 do not agree to 0 decimals.
                    RoundingMode::HalfEven,
                    RoundingMode::HalfUp,
                    RoundingMode::HalfDown,
                ]
                .into_iter()
                .any(|mode| {
                    left.with_scale_round(places, mode) == right.with_scale_round(places, mode)
                })
            }
            Decimals::Infinite => left == right,
        },
        _ => left == right,
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::confidence::Confidence;
    use crate::core::elements::CanonicalElementKind;
    use crate::core::fact::Dimensions;
    use crate::core::period::Duration;
    use crate::tests::fixtures::sample_fact::{candidate, date, fact, source};

    fn moment(year: i16, month: i8, day: i8, hour: i8) -> Timestamp {
        TimeZone::UTC
            .to_timestamp(date(year, month, day).at(hour, 0, 0, 0))
            .expect("Given a hardcoded valid time in UTC, the creation should always succeed")
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_copies() {
        implements_auto_traits::<Copies<'static>>();
    }

    #[test]
    const fn should_implement_auto_traits_for_series() {
        implements_auto_traits::<Series>();
    }

    #[test]
    fn should_keep_rank_zero_when_a_rank_agrees_within_the_less_precise_decimals() {
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let rounded = fact(&filing, "Revenues", "68000000");
        let mut exact = fact(&filing, "Revenues", "68106000");
        exact.decimals = Some(Decimals::Finite(0));
        exact.copy_rank = 1;
        let facts = vec![rounded.clone(), exact];

        let expected_result = Copies {
            facts: vec![&rounded],
            conflicts: Vec::new(),
        };

        let result = more_precise(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_rank_zero_when_the_filer_rounds_a_half_away_from_zero() {
        // Apogee Therapeutics files both values of its operating cash flow of 2025.
        let filing = source("0001974640-26-000002", date(2026, 3, 2));
        let mut rounded = fact(
            &filing,
            "NetCashProvidedByUsedInOperatingActivities",
            "-227500000",
        );
        rounded.decimals = Some(Decimals::Finite(-5));
        let mut exact = fact(
            &filing,
            "NetCashProvidedByUsedInOperatingActivities",
            "-227450000",
        );
        exact.decimals = Some(Decimals::Finite(-3));
        exact.copy_rank = 1;
        let facts = vec![rounded.clone(), exact];

        let expected_result = Copies {
            facts: vec![&rounded],
            conflicts: Vec::new(),
        };

        let result = more_precise(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_rank_zero_when_the_filer_rounds_a_half_to_the_even_digit() {
        // The half lies between 227.4 and 227.5 million USD, and 4 is the even digit.
        let filing = source("0001974640-26-000002", date(2026, 3, 2));
        let mut rounded = fact(
            &filing,
            "NetCashProvidedByUsedInOperatingActivities",
            "-227400000",
        );
        rounded.decimals = Some(Decimals::Finite(-5));
        let mut exact = fact(
            &filing,
            "NetCashProvidedByUsedInOperatingActivities",
            "-227450000",
        );
        exact.decimals = Some(Decimals::Finite(-3));
        exact.copy_rank = 1;
        let facts = vec![rounded.clone(), exact];

        let expected_result = Copies {
            facts: vec![&rounded],
            conflicts: Vec::new(),
        };

        let result = more_precise(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_both_ranks_as_a_conflict_when_the_value_is_below_the_half() {
        // 227.449 million USD rounds to 227.4 in each way.
        let filing = source("0001974640-26-000002", date(2026, 3, 2));
        let mut rounded = fact(
            &filing,
            "NetCashProvidedByUsedInOperatingActivities",
            "-227500000",
        );
        rounded.decimals = Some(Decimals::Finite(-5));
        let mut exact = fact(
            &filing,
            "NetCashProvidedByUsedInOperatingActivities",
            "-227449000",
        );
        exact.decimals = Some(Decimals::Finite(-3));
        exact.copy_rank = 1;
        let facts = vec![rounded.clone(), exact.clone()];

        let expected_result = Copies {
            facts: Vec::new(),
            conflicts: vec![vec![&rounded, &exact]],
        };

        let result = more_precise(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_both_ranks_as_a_conflict_when_the_value_is_above_the_half() {
        // 227.451 million USD rounds to 227.5 in each way.
        let filing = source("0001974640-26-000002", date(2026, 3, 2));
        let mut rounded = fact(
            &filing,
            "NetCashProvidedByUsedInOperatingActivities",
            "-227400000",
        );
        rounded.decimals = Some(Decimals::Finite(-5));
        let mut exact = fact(
            &filing,
            "NetCashProvidedByUsedInOperatingActivities",
            "-227451000",
        );
        exact.decimals = Some(Decimals::Finite(-3));
        exact.copy_rank = 1;
        let facts = vec![rounded.clone(), exact.clone()];

        let expected_result = Copies {
            facts: Vec::new(),
            conflicts: vec![vec![&rounded, &exact]],
        };

        let result = more_precise(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_rank_zero_when_the_filer_rounds_a_half_toward_zero() {
        // 227.55 million USD lies between 227.5 and 227.6, and 6 is the even digit.
        let filing = source("0001974640-26-000002", date(2026, 3, 2));
        let mut rounded = fact(
            &filing,
            "NetCashProvidedByUsedInOperatingActivities",
            "-227500000",
        );
        rounded.decimals = Some(Decimals::Finite(-5));
        let mut exact = fact(
            &filing,
            "NetCashProvidedByUsedInOperatingActivities",
            "-227550000",
        );
        exact.decimals = Some(Decimals::Finite(-3));
        exact.copy_rank = 1;
        let facts = vec![rounded.clone(), exact];

        let expected_result = Copies {
            facts: vec![&rounded],
            conflicts: Vec::new(),
        };

        let result = more_precise(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_every_rank_as_a_conflict_when_a_rank_disagrees_with_rank_zero() {
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let quarter = fact(&filing, "Revenues", "94930000000");
        let mut stub = fact(&filing, "Revenues", "61000000000");
        stub.copy_rank = 1;
        let facts = vec![stub.clone(), quarter.clone()];

        let expected_result = Copies {
            facts: Vec::new(),
            conflicts: vec![vec![&quarter, &stub]],
        };

        let result = more_precise(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_compare_with_rank_zero_only_when_two_later_ranks_disagree_with_each_other() {
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let mut millions = fact(&filing, "Revenues", "68000000");
        millions.decimals = Some(Decimals::Finite(-6));
        let mut low = fact(&filing, "Revenues", "67600000");
        low.decimals = Some(Decimals::Finite(0));
        low.copy_rank = 1;
        let mut high = fact(&filing, "Revenues", "68400000");
        high.decimals = Some(Decimals::Finite(0));
        high.copy_rank = 2;
        let facts = vec![millions.clone(), low, high];

        let expected_result = Copies {
            facts: vec![&millions],
            conflicts: Vec::new(),
        };

        let result = more_precise(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_a_conflict_when_a_rank_without_decimals_differs_from_rank_zero() {
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let mut first = fact(&filing, "Revenues", "68000000");
        first.decimals = None;
        let mut second = fact(&filing, "Revenues", "68106000");
        second.decimals = None;
        second.copy_rank = 1;
        let facts = vec![first.clone(), second.clone()];

        let expected_result = Copies {
            facts: Vec::new(),
            conflicts: vec![vec![&first, &second]],
        };

        let result = more_precise(&facts);

        assert_eq!(result, expected_result);
    }

    /// Returns `fact` with the duration from `start` to 2026-09-30.
    fn from(mut fact: AsIsFact, start: jiff::civil::Date) -> AsIsFact {
        fact.context.period = Period::Duration(
            Duration::from_dates(start, date(2026, 9, 30))
                .expect("Given a start before the end, the creation should always succeed"),
        );
        fact
    }

    #[test]
    fn should_report_a_conflict_when_an_instant_disagrees_with_a_zero_quarter_duration_of_one_end()
    {
        let filing = source("0001628280-26-068246", date(2026, 11, 5));
        let stub = from(fact(&filing, "Revenues", "500000000"), date(2026, 9, 1));
        let mut instant = fact(&filing, "Revenues", "660000000");
        instant.context.period = Period::Instant {
            end: date(2026, 9, 30),
        };
        instant.copy_rank = 1;
        let facts = vec![stub.clone(), instant.clone()];

        let expected_result = Copies {
            facts: Vec::new(),
            conflicts: vec![vec![&stub, &instant]],
        };

        let result = more_precise(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_rank_zero_when_a_rank_with_another_exact_start_disagrees() {
        let filing = source("0001628280-26-068246", date(2026, 11, 5));
        let quarter = from(fact(&filing, "Revenues", "500000000"), date(2026, 7, 1));
        let mut stub = from(fact(&filing, "Revenues", "660000000"), date(2026, 6, 1));
        stub.copy_rank = 1;
        let facts = vec![quarter.clone(), stub];

        let expected_result = Copies {
            facts: vec![&quarter],
            conflicts: Vec::new(),
        };

        let result = more_precise(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_a_conflict_when_a_more_precise_stub_is_rank_zero_before_the_quarter() {
        let filing = source("0001628280-26-068246", date(2026, 11, 5));
        let mut stub = from(fact(&filing, "Revenues", "660400000"), date(2026, 6, 1));
        stub.decimals = Some(Decimals::Finite(-5));
        let mut quarter = from(fact(&filing, "Revenues", "500000000"), date(2026, 7, 1));
        quarter.copy_rank = 1;
        let facts = vec![stub.clone(), quarter.clone()];

        let expected_result = Copies {
            facts: Vec::new(),
            conflicts: vec![vec![&stub, &quarter]],
        };

        let result = more_precise(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_stub_at_rank_zero_when_the_rank_with_another_start_lies_farther_from_a_quarter()
     {
        let filing = source("0001628280-26-068246", date(2026, 11, 5));
        let stub = from(fact(&filing, "Revenues", "660000000"), date(2026, 6, 1));
        let mut short = from(fact(&filing, "Revenues", "250000000"), date(2026, 8, 15));
        short.copy_rank = 1;
        let facts = vec![stub.clone(), short];

        let expected_result = Copies {
            facts: vec![&stub],
            conflicts: Vec::new(),
        };

        let result = more_precise(&facts);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_rank_zero_when_a_shorter_rank_with_another_start_shares_a_value_key_of_0_quarters()
     {
        let filing = source("0001628280-26-068246", date(2026, 11, 5));
        let month = from(fact(&filing, "Revenues", "220000000"), date(2026, 9, 1));
        let mut week = from(fact(&filing, "Revenues", "50000000"), date(2026, 9, 23));
        week.copy_rank = 1;
        let facts = vec![month.clone(), week];

        let expected_result = Copies {
            facts: vec![&month],
            conflicts: Vec::new(),
        };

        let result = more_precise(&facts);

        assert_eq!(result, expected_result);
    }

    /// Returns a candidate of `source` for revenue from `start` to 2024-09-28.
    fn short_candidate(source: &FilingSource, start: jiff::civil::Date) -> Candidate {
        let mut short = candidate(source, "100");
        short.period = Period::Duration(
            Duration::from_dates(start, date(2024, 9, 28))
                .expect("Given a start before the end, the creation should always succeed"),
        );
        short
    }

    #[test]
    fn should_keep_two_series_when_two_short_durations_of_one_end_differ_in_the_exact_start() {
        let month = short_candidate(
            &source("0000320193-24-000123", date(2024, 11, 1)),
            date(2024, 9, 1),
        );
        let week = short_candidate(
            &source("0000320193-25-000010", date(2025, 10, 31)),
            date(2024, 9, 22),
        );
        let candidates = vec![month, week];

        let expected_result = vec![Some(date(2024, 9, 1)), Some(date(2024, 9, 22))];

        let result: Vec<Option<jiff::civil::Date>> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| fact.period.start())
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_value_of_the_latest_filed_filing_when_two_filings_report_a_period() {
        let older = candidate(&source("0000320193-25-000099", date(2024, 11, 1)), "100");
        let newer = candidate(&source("0000320193-24-000001", date(2025, 10, 31)), "110");
        let candidates = vec![newer, older];

        let expected_result = vec![BigDecimal::from(110)];

        let result: Vec<BigDecimal> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| fact.value)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_later_acceptance_when_two_filings_are_filed_on_one_day() {
        let mut early = source("0000320193-25-000020", date(2025, 10, 31));
        early.accepted = Some(moment(2025, 10, 31, 14));
        let mut late = source("0000320193-25-000010", date(2025, 10, 31));
        late.accepted = Some(moment(2025, 10, 31, 20));
        let candidates = vec![candidate(&late, "110"), candidate(&early, "100")];

        let expected_result = vec![BigDecimal::from(110)];

        let result: Vec<BigDecimal> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| fact.value)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_filing_with_acceptance_when_two_filings_of_one_day_differ_in_acceptance() {
        let mut accepted = source("0000320193-25-000010", date(2025, 10, 31));
        accepted.accepted = Some(moment(2025, 10, 31, 14));
        let unaccepted = source("0000320193-25-000020", date(2025, 10, 31));
        let candidates = vec![candidate(&accepted, "110"), candidate(&unaccepted, "100")];

        let expected_result = vec![BigDecimal::from(110)];

        let result: Vec<BigDecimal> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| fact.value)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_higher_filing_id_when_two_filings_have_one_filed_date_and_no_acceptance() {
        let low = source("0000320193-25-000010", date(2025, 10, 31));
        let high = source("0000320193-25-000020", date(2025, 10, 31));
        let candidates = vec![candidate(&high, "110"), candidate(&low, "100")];

        let expected_result = vec![BigDecimal::from(110)];

        let result: Vec<BigDecimal> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| fact.value)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_fact_when_the_newest_candidate_is_blocked() {
        let older = candidate(&source("0000320193-24-000123", date(2024, 11, 1)), "100");
        let mut newer = candidate(&source("0000320193-25-000010", date(2025, 10, 31)), "110");
        newer.value = CandidateValue::Blocked;
        let key = newer.series_key();
        let candidates = vec![older, newer];

        let expected_result = Series {
            facts: Vec::new(),
            blocked: vec![key],
        };

        let result = newest_filing(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_newer_value_when_an_older_candidate_is_blocked() {
        let mut older = candidate(&source("0000320193-24-000123", date(2024, 11, 1)), "100");
        older.value = CandidateValue::Blocked;
        let newer = candidate(&source("0000320193-25-000010", date(2025, 10, 31)), "110");
        let candidates = vec![older, newer];

        let expected_result = vec![(BigDecimal::from(110), false)];

        let result: Vec<(BigDecimal, bool)> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| (fact.value, fact.restated))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_mark_the_fact_restated_when_an_older_filing_reports_another_value() {
        let older = candidate(
            &source("0000320193-24-000123", date(2024, 11, 1)),
            "100000000",
        );
        let newer = candidate(
            &source("0000320193-25-000010", date(2025, 10, 31)),
            "110000000",
        );
        let candidates = vec![older, newer];

        let expected_result = vec![true];

        let result: Vec<bool> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| fact.restated)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_mark_the_fact_restated_when_the_newer_value_is_the_older_one_with_its_half_rounded()
     {
        let mut older = candidate(
            &source("0000320193-24-000123", date(2024, 11, 1)),
            "227450000",
        );
        let mut newer = candidate(
            &source("0000320193-25-000010", date(2025, 10, 31)),
            "227500000",
        );
        for (candidate, places) in [(&mut older, -3), (&mut newer, -5)] {
            if let CandidateValue::Reported { decimals, .. } = &mut candidate.value {
                *decimals = Some(Decimals::Finite(places));
            }
        }
        let candidates = vec![older, newer];

        let expected_result = vec![(BigDecimal::from(227_500_000), false)];

        let result: Vec<(BigDecimal, bool)> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| (fact.value, fact.restated))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_confirmed_value_when_a_newer_filing_rounds_its_half() {
        let mut candidates = total_and_newer(
            "227450000",
            "227500000",
            "us-gaap/alias/capital-expenditures@1",
        );
        candidates[1].rule = RuleId::from_str("us-gaap/confirmed-alias/capital-expenditures@1")
            .expect(
                "Given a hardcoded rule ID in the documented form, the parse should always succeed",
            );
        for (candidate, places) in candidates.iter_mut().zip([-5, -3]) {
            if let CandidateValue::Reported { decimals, .. } = &mut candidate.value {
                *decimals = Some(Decimals::Finite(places));
            }
        }

        let expected_result = vec![(BigDecimal::from(227_450_000), false)];

        let result: Vec<(BigDecimal, bool)> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| (fact.value, fact.restated))
            .collect();

        assert_eq!(result, expected_result);
    }

    /// Returns a filed total of cash of 2018 and a value of `rule` that the filing of 2019 reports.
    fn total_and_newer(total: &str, newer: &str, rule: &str) -> Vec<Candidate> {
        let total = candidate(&source("0000759944-19-000001", date(2019, 2, 21)), total);
        let mut newer = candidate(&source("0000759944-20-000001", date(2020, 2, 24)), newer);
        newer.rule = RuleId::from_str(rule).expect(
            "Given a hardcoded rule ID in the documented form, the parse should always succeed",
        );
        let mut candidates = vec![newer, total];
        for candidate in &mut candidates {
            candidate.concept = BalanceSheetConcept::CashAndEquivalents.element();
        }
        candidates
    }

    /// The cash of Citizens Financial at the end of 2018.
    #[test]
    fn should_keep_the_filed_total_when_a_newer_filing_gives_a_lower_line_total() {
        let candidates = total_and_newer("4074000000", "1229000000", "us-gaap/total/cash@1");

        let expected_result = vec![(BigDecimal::from(4_074_000_000_i64), false)];

        let result: Vec<(BigDecimal, bool)> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| (fact.value, fact.restated))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_closing_balance_when_a_newer_filing_gives_a_higher_line_total() {
        let mut candidates = total_and_newer("2128000000", "21425000000", "us-gaap/total/cash@1");
        candidates[1].rule = RuleId::from_str("us-gaap/closing-balance/cash@1")
            .expect("Given a hardcoded rule ID, the parse should always succeed");

        let expected_result = vec![(BigDecimal::from(2_128_000_000_i64), false)];

        let result: Vec<(BigDecimal, bool)> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| (fact.value, fact.restated))
            .collect();

        assert_eq!(result, expected_result);
    }

    /// Returns the concept, the value, and `restated` of each fact of two filings of a bank for one date. Each filing has a
    /// value of the cash, and the concept and the value of its deposits.
    fn deposits_of(
        older: (&str, BalanceSheetConcept, &str),
        newer: (&str, BalanceSheetConcept, &str),
    ) -> Vec<(CanonicalElementKind, BigDecimal, bool)> {
        let mut cash = total_and_newer(older.0, newer.0, "us-gaap/alias/cash@1");
        let mut deposits = total_and_newer(older.2, newer.2, "us-gaap/alias/deposits@1");
        deposits[0].concept = newer.1.element();
        deposits[1].concept = older.1.element();
        cash.extend(deposits);
        newest_filing(&cash)
            .facts
            .into_iter()
            .filter(|fact| fact.concept != BalanceSheetConcept::CashAndEquivalents.element())
            .map(|fact| (fact.concept, fact.value, fact.restated))
            .collect()
    }

    const INSIDE: BalanceSheetConcept = BalanceSheetConcept::InterestBearingDepositsInBanks;
    const OUTSIDE: BalanceSheetConcept = BalanceSheetConcept::DepositsOutsideCash;

    #[test]
    fn should_give_only_the_deposits_outside_the_cash_when_an_older_filing_has_them_inside() {
        let older = ("40000000", INSIDE, "900000000");
        let newer = ("40000000", OUTSIDE, "900000000");

        let expected_result = vec![(OUTSIDE.element(), BigDecimal::from(900_000_000), false)];

        let result = deposits_of(older, newer);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_only_the_deposits_outside_the_cash_when_a_newer_filing_proves_nothing() {
        let older = ("40000000", OUTSIDE, "900000000");
        let newer = ("40000000", INSIDE, "880000000");

        let expected_result = vec![(OUTSIDE.element(), BigDecimal::from(880_000_000), true)];

        let result = deposits_of(older, newer);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_only_the_deposits_inside_the_cash_when_a_newer_filing_counts_them_as_cash() {
        let older = ("40000000", OUTSIDE, "900000000");
        let newer = ("940000000", INSIDE, "900000000");

        let expected_result = vec![(INSIDE.element(), BigDecimal::from(900_000_000), false)];

        let result = deposits_of(older, newer);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_deposits_outside_the_cash_when_a_newer_line_total_gives_way_to_the_closing_cash()
     {
        let mut candidates = total_and_newer("40000000", "940000000", "us-gaap/total/cash@1");
        candidates[1].rule = RuleId::from_str("us-gaap/closing-balance/cash@1")
            .expect("Given a hardcoded rule ID, the parse should always succeed");
        let mut deposits = total_and_newer("900000000", "900000000", "us-gaap/alias/deposits@1");
        deposits[0].concept = INSIDE.element();
        deposits[1].concept = OUTSIDE.element();
        candidates.extend(deposits);

        let expected_result = vec![
            BalanceSheetConcept::CashAndEquivalents.element(),
            OUTSIDE.element(),
        ];

        let result: Vec<CanonicalElementKind> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| fact.concept)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_deposits_inside_the_cash_when_a_newer_filing_reports_only_a_higher_cash() {
        let mut candidates = total_and_newer("40000000", "940000000", "us-gaap/alias/cash@1");
        let mut deposits = candidates[1].clone();
        deposits.concept = OUTSIDE.element();
        candidates.push(deposits);

        let expected_result = vec![
            BalanceSheetConcept::CashAndEquivalents.element(),
            INSIDE.element(),
        ];

        let result: Vec<CanonicalElementKind> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| fact.concept)
            .collect();

        assert_eq!(result, expected_result);
    }

    /// The interest expense of HP Inc. in fiscal year 2014.
    #[test]
    fn should_keep_the_filed_total_when_a_newer_filing_gives_a_lower_narrow_part() {
        let candidates = total_and_newer(
            "621000000",
            "167000000",
            "us-gaap/narrow-part/interest-expense@2",
        );

        let expected_result = vec![(BigDecimal::from(621_000_000), false)];

        let result: Vec<(BigDecimal, bool)> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| (fact.value, fact.restated))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_newer_filed_sum_when_it_is_lower_than_the_filed_total() {
        let mut candidates = total_and_newer(
            "621000000",
            "167000000",
            "us-gaap/filed-sum/capital-expenditures@1",
        );
        candidates[1].rule = RuleId::from_str("us-gaap/alias/capital-expenditures@1").expect(
            "Given a hardcoded rule ID in the documented form, the parse should always succeed",
        );

        let expected_result = vec![BigDecimal::from(167_000_000)];

        let result: Vec<BigDecimal> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| fact.value)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_newer_confirmed_line_total_when_it_is_lower_than_the_filed_total() {
        let mut candidates = total_and_newer(
            "621000000",
            "167000000",
            "us-gaap/confirmed-total/capital-expenditures@1",
        );
        candidates[1].rule = RuleId::from_str("us-gaap/alias/capital-expenditures@1").expect(
            "Given a hardcoded rule ID in the documented form, the parse should always succeed",
        );

        let expected_result = vec![BigDecimal::from(167_000_000)];

        let result: Vec<BigDecimal> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| fact.value)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_sum_when_a_newer_filed_total_is_lower() {
        let mut candidates = total_and_newer(
            "621000000",
            "167000000",
            "us-gaap/alias/capital-expenditures@1",
        );
        candidates[1].rule = RuleId::from_str("us-gaap/filed-sum/capital-expenditures@1").expect(
            "Given a hardcoded rule ID in the documented form, the parse should always succeed",
        );

        let expected_result = vec![BigDecimal::from(621_000_000)];

        let result: Vec<BigDecimal> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| fact.value)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_newer_filed_total_when_it_is_higher_than_the_filed_sum() {
        let mut candidates = total_and_newer(
            "167000000",
            "621000000",
            "us-gaap/alias/capital-expenditures@1",
        );
        candidates[1].rule = RuleId::from_str("us-gaap/filed-sum/capital-expenditures@1").expect(
            "Given a hardcoded rule ID in the documented form, the parse should always succeed",
        );

        let expected_result = vec![BigDecimal::from(621_000_000)];

        let result: Vec<BigDecimal> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| fact.value)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_sum_when_a_newer_filing_reports_none_of_the_line() {
        let mut candidates = total_and_newer(
            "621000000",
            "0",
            "us-gaap/none-reported/capital-expenditures@1",
        );
        candidates[1].rule = RuleId::from_str("us-gaap/filed-sum/capital-expenditures@1").expect(
            "Given a hardcoded rule ID in the documented form, the parse should always succeed",
        );

        let expected_result = vec![BigDecimal::from(621_000_000)];

        let result: Vec<BigDecimal> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| fact.value)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_rule_of_the_confirmed_value_when_a_newer_filed_total_is_equal() {
        let mut candidates = total_and_newer(
            "621000000",
            "621000000",
            "us-gaap/alias/capital-expenditures@1",
        );
        candidates[1].rule = RuleId::from_str("us-gaap/confirmed-total/capital-expenditures@1")
            .expect(
                "Given a hardcoded rule ID in the documented form, the parse should always succeed",
            );

        let expected_result = vec!["us-gaap/confirmed-total/capital-expenditures@1".to_owned()];

        let result: Vec<String> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| fact.rule.to_string())
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_total_when_a_newer_filing_reports_none_of_the_line() {
        let candidates = total_and_newer(
            "621000000",
            "0",
            "us-gaap/none-reported/capital-expenditures@1",
        );

        let expected_result = vec![BigDecimal::from(621_000_000)];

        let result: Vec<BigDecimal> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| fact.value)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_total_when_a_newer_narrow_part_has_the_opposite_sign() {
        let candidates = total_and_newer(
            "-621000000",
            "167000000",
            "us-gaap/narrow-part/interest-expense@2",
        );

        let expected_result = vec![(BigDecimal::from(-621_000_000), false)];

        let result: Vec<(BigDecimal, bool)> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| (fact.value, fact.restated))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_total_when_a_newer_filing_gives_a_lower_parts_total() {
        let candidates = total_and_newer(
            "621000000",
            "167000000",
            "us-gaap/parts-total/capital-expenditures@1",
        );

        let expected_result = vec![(BigDecimal::from(621_000_000), false)];

        let result: Vec<(BigDecimal, bool)> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| (fact.value, fact.restated))
            .collect();

        assert_eq!(result, expected_result);
    }

    /// Returns a filed total of 90, a line total of `line_total`, and a newer parts total of
    /// `parts_total`. The filing of the filed total is the oldest.
    fn three_kinds(line_total: &str, parts_total: &str) -> Vec<Candidate> {
        let mut candidates = total_and_newer(
            line_total,
            parts_total,
            "us-gaap/parts-total/capital-expenditures@1",
        );
        candidates[1].rule = RuleId::from_str("us-gaap/total/capital-expenditures@1").expect(
            "Given a hardcoded rule ID in the documented form, the parse should always succeed",
        );
        let mut oldest = candidate(&source("0000759944-18-000001", date(2018, 2, 21)), "90");
        oldest.concept = candidates[1].concept;
        candidates.push(oldest);
        candidates
    }

    #[test]
    fn should_keep_the_line_total_when_a_newer_filing_gives_a_lower_parts_total() {
        let candidates = three_kinds("100", "95");

        let expected_result = vec![BigDecimal::from(100)];

        let result: Vec<BigDecimal> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| fact.value)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_rule_of_the_line_total_when_a_newer_parts_total_is_equal() {
        let candidates = three_kinds("100", "100");

        let expected_result = vec!["us-gaap/total/capital-expenditures@1".to_owned()];

        let result: Vec<String> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| fact.rule.to_string())
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_line_total_when_a_newer_parts_total_differs_only_by_rounding() {
        let mut candidates = three_kinds("99640000", "100000000");
        for (candidate, places) in candidates.iter_mut().zip([-6, -3]) {
            if let CandidateValue::Reported { decimals, .. } = &mut candidate.value {
                *decimals = Some(Decimals::Finite(places));
            }
        }

        let expected_result = vec![BigDecimal::from(99_640_000)];

        let result: Vec<BigDecimal> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| fact.value)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_newer_parts_total_when_it_is_higher_than_the_line_total() {
        let candidates = three_kinds("100000000", "105000000");

        let expected_result = vec![BigDecimal::from(105_000_000)];

        let result: Vec<BigDecimal> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| fact.value)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_total_when_a_parts_total_gives_way_to_a_line_total_below_it() {
        let candidates = three_kinds("80", "70");

        let expected_result = vec![BigDecimal::from(90)];

        let result: Vec<BigDecimal> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| fact.value)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_total_when_a_newer_parts_total_lies_between_it_and_the_line_total() {
        let candidates = three_kinds("80", "85");

        let expected_result = vec![BigDecimal::from(90)];

        let result: Vec<BigDecimal> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| fact.value)
            .collect();

        assert_eq!(result, expected_result);
    }

    /// The intangible assets of `PepsiCo` at the end of 2025.
    #[test]
    fn should_take_the_newer_line_total_when_it_is_higher_than_the_filed_total() {
        let candidates = total_and_newer(
            "500000000",
            "15066000000",
            "us-gaap/total/intangible-assets@1",
        );

        let expected_result = vec![(BigDecimal::from(15_066_000_000_i64), true)];

        let result: Vec<(BigDecimal, bool)> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| (fact.value, fact.restated))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_newer_value_when_it_is_a_lower_part_that_is_not_narrow() {
        let candidates =
            total_and_newer("621000000", "167000000", "us-gaap/part/interest-expense@2");

        let expected_result = vec![(BigDecimal::from(167_000_000), true)];

        let result: Vec<(BigDecimal, bool)> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| (fact.value, fact.restated))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_filed_total_when_a_newer_filing_gives_a_higher_value_with_a_scope() {
        let mut candidates =
            total_and_newer("2700000", "100100000", "us-gaap/alias/long-term-debt@1");
        candidates[0].scope = Some(Scope::IncludesFinanceLeases);

        let expected_result = vec![(BigDecimal::from(2_700_000), false)];

        let result: Vec<(BigDecimal, bool)> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| (fact.value, fact.restated))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_newer_line_total_when_the_value_has_dimensions() {
        let mut candidates = total_and_newer("100000000", "80000000", "us-gaap/total/cash@1");
        for candidate in &mut candidates {
            candidate.dimensions = Dimensions::new([("StatementGeographicalAxis", "Europe")])
                .expect("Given one hardcoded axis and member, the creation should always succeed");
        }

        let expected_result = vec![(BigDecimal::from(80_000_000), true)];

        let result: Vec<(BigDecimal, bool)> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| (fact.value, fact.restated))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_newer_value_when_it_is_a_lower_line_total_of_revenue() {
        let mut candidates = total_and_newer("621000000", "167000000", "us-gaap/total/revenue@1");
        for candidate in &mut candidates {
            candidate.concept = IncomeStatementConcept::Revenue.element();
        }

        let expected_result = vec![(BigDecimal::from(167_000_000), true)];

        let result: Vec<(BigDecimal, bool)> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| (fact.value, fact.restated))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_newer_value_when_it_is_a_lower_line_total_of_the_provision() {
        let mut candidates = total_and_newer(
            "621000000",
            "167000000",
            "us-gaap/total/provision-for-credit-losses@1",
        );
        for candidate in &mut candidates {
            candidate.concept = IncomeStatementConcept::ProvisionForCreditLosses.element();
        }

        let expected_result = vec![(BigDecimal::from(167_000_000), true)];

        let result: Vec<(BigDecimal, bool)> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| (fact.value, fact.restated))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_newest_value_when_every_filing_gives_a_weaker_value() {
        let mut candidates = total_and_newer("4074000000", "1229000000", "us-gaap/total/cash@1");
        candidates[1].rule = candidates[0].rule.clone();

        let expected_result = vec![(BigDecimal::from(1_229_000_000), true)];

        let result: Vec<(BigDecimal, bool)> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| (fact.value, fact.restated))
            .collect();

        assert_eq!(result, expected_result);
    }

    /// Returns the combined line of the future benefits and the claims from a filing of 2024, and a
    /// value of `concept` from a filing of `year`, both for one date.
    fn combined_line_and(concept: BalanceSheetConcept, value: &str, year: i16) -> Vec<Candidate> {
        let combined = Candidate {
            concept: BalanceSheetConcept::FuturePolicyBenefits.element(),
            period: end_of_2021(),
            scope: Some(Scope::IncludesUnpaidClaims),
            ..candidate(
                &source("0001137774-24-000045", date(2024, 2, 21)),
                "324942000000",
            )
        };
        let other = Candidate {
            concept: concept.element(),
            period: end_of_2021(),
            ..candidate(&source("0001137774-23-000040", date(year, 2, 16)), value)
        };
        vec![combined, other]
    }

    fn end_of_2021() -> Period {
        Period::Instant {
            end: date(2021, 12, 31),
        }
    }

    /// The future policy benefits of Prudential Financial at the end of 2021.
    #[test]
    fn should_keep_the_benefits_alone_when_a_newer_filing_gives_only_the_combined_line() {
        let candidates = combined_line_and(
            BalanceSheetConcept::FuturePolicyBenefits,
            "287589000000",
            2023,
        );

        let expected_result = vec![(BigDecimal::from(287_589_000_000_i64), false)];

        let result: Vec<(BigDecimal, bool)> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| (fact.value, fact.restated))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_only_the_claims_when_an_older_filing_reports_them_next_to_a_combined_line() {
        let candidates = combined_line_and(BalanceSheetConcept::UnpaidClaims, "3000000000", 2023);

        let expected_result = vec![BalanceSheetConcept::UnpaidClaims.element()];

        let result = concepts_of(&newest_filing(&candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_only_the_claims_when_a_newer_filing_reports_them_next_to_a_combined_line() {
        let candidates = combined_line_and(BalanceSheetConcept::UnpaidClaims, "3000000000", 2025);

        let expected_result = vec![BalanceSheetConcept::UnpaidClaims.element()];

        let result = concepts_of(&newest_filing(&candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_combined_line_when_the_claims_come_from_a_filing_after_the_as_of_time() {
        let candidates = combined_line_and(BalanceSheetConcept::UnpaidClaims, "3000000000", 2025);
        let as_of = Timestamp::from_str("2024-12-31T00:00:00Z")
            .expect("Given a hardcoded RFC 3339 text, the parse should always succeed");

        let expected_result = vec![BalanceSheetConcept::FuturePolicyBenefits.element()];

        let result = concepts_of(&newest_filing_as_of(&candidates, as_of));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_block_the_series_when_the_claims_drop_the_combined_line() {
        let candidates = combined_line_and(BalanceSheetConcept::UnpaidClaims, "3000000000", 2023);

        let expected_result: Vec<SeriesKey> = Vec::new();

        let result = newest_filing(&candidates).blocked;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_combined_line_when_the_claims_are_zero() {
        let candidates = combined_line_and(BalanceSheetConcept::UnpaidClaims, "0", 2023);

        let expected_result = vec![
            BalanceSheetConcept::UnpaidClaims.element(),
            BalanceSheetConcept::FuturePolicyBenefits.element(),
        ];

        let result = concepts_of(&newest_filing(&candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_combined_line_when_the_claims_are_of_another_date() {
        let mut candidates =
            combined_line_and(BalanceSheetConcept::UnpaidClaims, "3000000000", 2023);
        candidates[1].period = Period::Instant {
            end: date(2022, 12, 31),
        };

        let expected_result = vec![
            BalanceSheetConcept::UnpaidClaims.element(),
            BalanceSheetConcept::FuturePolicyBenefits.element(),
        ];

        let result = concepts_of(&newest_filing(&candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_combined_line_when_only_a_segment_of_another_filing_has_claims() {
        let mut candidates =
            combined_line_and(BalanceSheetConcept::UnpaidClaims, "3000000000", 2023);
        candidates[1].dimensions = Dimensions::new([("BusinessSegments", "Life")])
            .expect("Given one hardcoded axis and member, the creation should always succeed");

        let expected_result = vec![
            BalanceSheetConcept::UnpaidClaims.element(),
            BalanceSheetConcept::FuturePolicyBenefits.element(),
        ];

        let result = concepts_of(&newest_filing(&candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_combined_line_of_a_segment_when_the_company_reports_claims() {
        let mut candidates =
            combined_line_and(BalanceSheetConcept::UnpaidClaims, "3000000000", 2023);
        candidates[0].dimensions = Dimensions::new([("BusinessSegments", "Life")])
            .expect("Given one hardcoded axis and member, the creation should always succeed");

        let expected_result = vec![
            BalanceSheetConcept::UnpaidClaims.element(),
            BalanceSheetConcept::FuturePolicyBenefits.element(),
        ];

        let result = concepts_of(&newest_filing(&candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_combined_line_when_the_claims_have_another_unit() {
        let mut candidates =
            combined_line_and(BalanceSheetConcept::UnpaidClaims, "3000000000", 2023);
        candidates[1].unit = Unit::from_str("EUR")
            .expect("Given a hardcoded currency code, the parse should always succeed");

        let expected_result = vec![
            BalanceSheetConcept::UnpaidClaims.element(),
            BalanceSheetConcept::FuturePolicyBenefits.element(),
        ];

        let result = concepts_of(&newest_filing(&candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_benefits_and_the_claims_when_no_value_has_a_scope() {
        let mut candidates =
            combined_line_and(BalanceSheetConcept::UnpaidClaims, "3000000000", 2023);
        candidates[0].scope = None;

        let expected_result = vec![
            BalanceSheetConcept::UnpaidClaims.element(),
            BalanceSheetConcept::FuturePolicyBenefits.element(),
        ];

        let result = concepts_of(&newest_filing(&candidates));

        assert_eq!(result, expected_result);
    }

    fn concepts_of(series: &Series) -> Vec<CanonicalElementKind> {
        series.facts.iter().map(|fact| fact.concept).collect()
    }

    #[test]
    fn should_mark_the_kept_total_restated_when_an_older_filing_reports_another_total() {
        let mut candidates = total_and_newer("4074000000", "1229000000", "us-gaap/total/cash@1");
        candidates.push(Candidate {
            concept: BalanceSheetConcept::CashAndEquivalents.element(),
            ..candidate(
                &source("0000759944-18-000001", date(2018, 11, 5)),
                "3900000000",
            )
        });

        let expected_result = vec![(BigDecimal::from(4_074_000_000_i64), true)];

        let result: Vec<(BigDecimal, bool)> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| (fact.value, fact.restated))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_fact_when_the_newest_candidate_is_a_blocked_narrow_part() {
        let mut candidates = total_and_newer(
            "621000000",
            "167000000",
            "us-gaap/narrow-part/interest-expense@2",
        );
        candidates[0].value = CandidateValue::Blocked;

        let expected_result: Vec<(BigDecimal, bool)> = Vec::new();

        let result: Vec<(BigDecimal, bool)> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| (fact.value, fact.restated))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_newer_narrow_part_when_the_older_total_is_blocked() {
        let mut candidates = total_and_newer(
            "621000000",
            "167000000",
            "us-gaap/narrow-part/interest-expense@2",
        );
        candidates[1].value = CandidateValue::Blocked;

        let expected_result = vec![(BigDecimal::from(167_000_000), false)];

        let result: Vec<(BigDecimal, bool)> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| (fact.value, fact.restated))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_mark_the_fact_restated_when_an_older_value_agrees_within_its_precision() {
        let older = candidate(
            &source("0000320193-24-000123", date(2024, 11, 1)),
            "68000000",
        );
        let mut newer = candidate(
            &source("0000320193-25-000010", date(2025, 10, 31)),
            "68106000",
        );
        newer.value = CandidateValue::Reported {
            value: BigDecimal::from(68_106_000),
            decimals: Some(Decimals::Finite(0)),
            confidence: Confidence::Exact,
        };
        let candidates = vec![older, newer];

        let expected_result = vec![false];

        let result: Vec<bool> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| fact.restated)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_match_two_filings_when_their_periods_differ_only_in_the_exact_start() {
        let mut older = candidate(&source("0000320193-24-000123", date(2024, 11, 1)), "100");
        older.period = Period::Duration(
            Duration::from_dates(date(2023, 10, 1), date(2024, 9, 28))
                .expect("Given an end after the start, the creation should always succeed"),
        );
        let newer = candidate(&source("0000320193-25-000010", date(2025, 10, 31)), "100");
        let candidates = vec![older, newer];

        let expected_result = 1;

        let result = newest_filing(&candidates).facts.len();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_two_series_when_the_lengths_in_quarters_differ() {
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        let year = candidate(&filing, "400");
        let mut quarter = candidate(&filing, "100");
        quarter.period = Period::Duration(
            Duration::from_dates(date(2024, 6, 30), date(2024, 9, 28))
                .expect("Given an end after the start, the creation should always succeed"),
        );
        let candidates = vec![year, quarter];

        let expected_result = vec![1, 4];

        let result: Vec<u16> = newest_filing(&candidates)
            .facts
            .into_iter()
            .map(|fact| fact.period.quarters())
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_ignore_a_filing_accepted_after_the_read_time_when_reading_as_of_a_time() {
        let mut older_source = source("0000320193-24-000123", date(2024, 11, 1));
        older_source.accepted = Some(moment(2024, 11, 1, 20));
        let mut newer_source = source("0000320193-25-000010", date(2025, 10, 31));
        newer_source.accepted = Some(moment(2025, 10, 31, 20));
        let candidates = vec![
            candidate(&older_source, "100000000"),
            candidate(&newer_source, "110000000"),
        ];
        let as_of = moment(2025, 10, 31, 12);

        let expected_result = vec![BigDecimal::from(100_000_000)];

        let result: Vec<BigDecimal> = newest_filing_as_of(&candidates, as_of)
            .facts
            .into_iter()
            .map(|fact| fact.value)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_ignore_a_filing_without_acceptance_when_it_is_filed_on_the_read_date() {
        let older = source("0000320193-24-000123", date(2024, 11, 1));
        let newer = source("0000320193-25-000010", date(2025, 10, 31));
        let candidates = vec![
            candidate(&older, "100000000"),
            candidate(&newer, "110000000"),
        ];
        let as_of = moment(2025, 10, 31, 12);

        let expected_result = vec![BigDecimal::from(100_000_000)];

        let result: Vec<BigDecimal> = newest_filing_as_of(&candidates, as_of)
            .facts
            .into_iter()
            .map(|fact| fact.value)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_block_no_series_key_when_only_an_older_candidate_is_blocked() {
        let mut older = candidate(&source("0000320193-24-000123", date(2024, 11, 1)), "100");
        older.value = CandidateValue::Blocked;
        let newer = candidate(&source("0000320193-25-000010", date(2025, 10, 31)), "110");
        let candidates = vec![older, newer];

        let expected_result: Vec<SeriesKey> = Vec::new();

        let result = newest_filing(&candidates).blocked;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_include_a_filing_without_acceptance_when_it_is_filed_the_day_before_the_read_date() {
        let older = source("0000320193-24-000123", date(2024, 11, 1));
        let newer = source("0000320193-25-000010", date(2025, 10, 30));
        let candidates = vec![
            candidate(&older, "100000000"),
            candidate(&newer, "110000000"),
        ];
        let as_of = moment(2025, 10, 31, 12);

        let expected_result = vec![BigDecimal::from(110_000_000)];

        let result: Vec<BigDecimal> = newest_filing_as_of(&candidates, as_of)
            .facts
            .into_iter()
            .map(|fact| fact.value)
            .collect();

        assert_eq!(result, expected_result);
    }
}

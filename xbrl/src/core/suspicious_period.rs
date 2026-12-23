//! # Suspicious Period
//!
//! Provides [`suspicious_periods`], the period check: it flags the standardized values whose period
//! is most likely a typo of the filer, and names another filing that reports the same value for a
//! plausible period.

use std::cmp::Ordering;
use std::ops::RangeInclusive;

use bigdecimal::BigDecimal;
use jiff::Span;
use jiff::civil::Date;

use super::candidate::{Candidate, CandidateValue};
use super::dedup::Series;
use super::filing::{Filing, FilingId};
use super::finding::{Finding, PeriodSignal};
use super::period::{Period, is_near};
use super::standardized::StandardizedFact;

/// No period starts before 1 January of this year. In the Notes files of 2023 to 2026, every
/// earlier date is a typo or a date the filer tagged by mistake.
const EARLIEST_YEAR: i16 = 1900;

/// The months by which the end of a period can lie away from the period of report of its filing:
/// 100 years. Ends 10 to 100 years ahead are real, such as debt terms or carbon price assumptions.
const MONTHS_FROM_REPORT: u32 = 1200;

/// The most years between the year in which a confirming value ends and the year of the period of
/// report of the flagged filing. A 10-K compares 3 years, and every confirmation in the
/// measurement ends within 2 years. The limit keeps a common value, such as 0, of another year
/// from confirming by chance.
const CONFIRMATION_YEARS: i16 = 3;

/// The lengths in quarters of a value that a typo of one year in a value of 1 to 3 quarters makes.
const SHIFTED_QUARTERS: RangeInclusive<u16> = 5..=7;

/// Checks the period of each value without dimensions in `series`, and returns one
/// [`Finding::SuspiciousPeriod`] per value that hits a signal.
///
/// The finding names every signal the value hits. A value whose period differs from the period of
/// its first input, such as a derived Q4, gets no finding: the finding on the input names the typo.
/// The check reports and never fails. A flagged value keeps its period.
///
/// - [`PeriodSignal::StartBeforeEarliestYear`]: the period starts before 1900. For an instant,
///   the date counts.
/// - [`PeriodSignal::EndFarFromReport`]: the end lies more than 100 years before or after the
///   period of report of the filing of the value. A filing missing from `filings`, or one with no
///   period of report, gives no such signal.
/// - [`PeriodSignal::OneYearShift`]: the period lasts 5 to 7 quarters, and the filing of the value
///   reports the concept for a moved period. The two moved periods of a value from S to E are S +
///   1 year to E, and S to E − 1 year, each date within 7 days. A sibling is a value of
///   `candidates` from the same filing, with the same concept, unit, and dimensions. A sibling
///   that a conflict blocks shows that the filing reports its period, but has no value. The value
///   hits the signal if its filing has a sibling for exactly one moved period and the value is
///   not the sum of two siblings that split its period at one date, or if a sibling for a moved
///   period has the same value.
///
/// `candidates` holds the candidates of every filing of the entity. The series keeps one value per
/// series key from the newest filing, so the siblings come from `candidates`.
///
/// The value key of the finding is the first input of the value. Another value confirms a value
/// that hits [`PeriodSignal::StartBeforeEarliestYear`] or [`PeriodSignal::EndFarFromReport`] if
/// it meets each condition:
///
/// - It has the same entity, concept, unit, dimensions, and value.
/// - It hits no signal.
/// - It ends on the same month and day as the flagged value, in a year at most 3 from the year of
///   the period of report of the flagged filing.
/// - It comes from another filing.
///
/// If the flagged filing is missing from `filings` or has no period of report, no value confirms
/// it. A typo in a comparative has its original in an earlier filing, and a typo in a new value
/// has its comparative in a later one, so both count.
///
/// A candidate of another filing confirms a value that hits only [`PeriodSignal::OneYearShift`]
/// if it has the same entity, concept, unit, dimensions, and value, its period matches a moved
/// period, and it hits no signal.
///
/// If several filings confirm, the finding names the newest: the latest `filed`, then the latest
/// `accepted`, then the highest filing ID.
#[must_use]
pub fn suspicious_periods(
    series: &Series,
    candidates: &[Candidate],
    filings: &[Filing],
) -> Vec<Finding> {
    let check = Check {
        series,
        candidates,
        filings,
    };
    let mut findings = Vec::new();
    for fact in series
        .facts
        .iter()
        .filter(|fact| fact.dimensions.is_empty())
    {
        let Some(key) = fact.inputs.first() else {
            continue;
        };
        if key.period_end != fact.period.end() || key.quarters != fact.period.quarters() {
            continue;
        }
        let signals = check.signals(fact);
        if signals.is_empty() {
            continue;
        }
        let confirmed_by = if signals == [PeriodSignal::OneYearShift] {
            check.shift_confirmation(fact, &key.filing)
        } else {
            check.confirmation(fact, &key.filing)
        };
        findings.push(Finding::SuspiciousPeriod {
            entity: fact.entity.clone(),
            key: key.clone(),
            standard_concept: fact.concept,
            signals,
            confirmed_by,
        });
    }
    findings
}

/// The inputs of the check.
struct Check<'a> {
    series: &'a Series,
    candidates: &'a [Candidate],
    filings: &'a [Filing],
}

impl Check<'_> {
    /// Returns the signals that the period of `fact` hits, in the order of [`PeriodSignal`].
    fn signals(&self, fact: &StandardizedFact) -> Vec<PeriodSignal> {
        let mut signals = date_signals(&fact.period, self.report_of(fact));
        if self.is_one_year_shift(fact) {
            signals.push(PeriodSignal::OneYearShift);
        }
        signals
    }

    /// Returns `true` if `fact` hits [`PeriodSignal::OneYearShift`].
    fn is_one_year_shift(&self, fact: &StandardizedFact) -> bool {
        let Period::Duration(duration) = fact.period else {
            return false;
        };
        let Some(filing) = fact.inputs.first().map(|key| &key.filing) else {
            return false;
        };
        if !SHIFTED_QUARTERS.contains(&duration.quarters()) {
            return false;
        }
        let Some(moved) = MovedPeriods::of(duration.start(), duration.end()) else {
            return false;
        };
        let siblings: Vec<&Candidate> = self
            .candidates
            .iter()
            .filter(|candidate| {
                &candidate.source.filing == filing && is_same_series(candidate, fact)
            })
            .collect();
        // A blocked sibling still shows that the filing reports its period.
        let later_start = siblings
            .iter()
            .any(|sibling| moved.later_start(&sibling.period));
        let earlier_end = siblings
            .iter()
            .any(|sibling| moved.earlier_end(&sibling.period));
        let values: Vec<(&Period, &BigDecimal)> = siblings
            .iter()
            .filter_map(|sibling| reported(sibling).map(|value| (&sibling.period, value)))
            .collect();
        let same_value = values
            .iter()
            .any(|(period, value)| moved.matches(period) && *value == &fact.value);
        (later_start != earlier_end && !is_tiled(&fact.period, &fact.value, &values)) || same_value
    }

    /// Returns the newest other filing that reports the value of `flagged` for a plausible period.
    fn confirmation(
        &self,
        flagged: &StandardizedFact,
        flagged_filing: &FilingId,
    ) -> Option<FilingId> {
        let end = flagged.period.end();
        let report = self.report_of(flagged)?;
        self.series
            .facts
            .iter()
            .filter(|other| {
                other.entity == flagged.entity
                    && other.concept == flagged.concept
                    && other.unit == flagged.unit
                    && other.dimensions == flagged.dimensions
                    && other.value == flagged.value
                    && other.period.end().month() == end.month()
                    && other.period.end().day() == end.day()
                    && (other.period.end().year() - report.year()).abs() <= CONFIRMATION_YEARS
                    && self.signals(other).is_empty()
            })
            .filter_map(|other| other.inputs.first().map(|key| &key.filing))
            .filter(|filing_id| *filing_id != flagged_filing)
            .max_by(|left, right| filing_order(left, right, self.filings))
            .cloned()
    }

    /// Returns the newest other filing that reports the value of `flagged` for a moved period.
    ///
    /// A moved period lasts 0 to 4 quarters, outside [`SHIFTED_QUARTERS`], so a confirming
    /// candidate cannot hit [`PeriodSignal::OneYearShift`] itself. Only the two date signals can
    /// rule it out.
    fn shift_confirmation(
        &self,
        flagged: &StandardizedFact,
        flagged_filing: &FilingId,
    ) -> Option<FilingId> {
        let moved = MovedPeriods::of(flagged.period.start()?, flagged.period.end())?;
        self.candidates
            .iter()
            .filter(|candidate| {
                &candidate.source.filing != flagged_filing
                    && is_same_series(candidate, flagged)
                    && reported(candidate) == Some(&flagged.value)
                    && moved.matches(&candidate.period)
                    && date_signals(&candidate.period, self.report(&candidate.source.filing))
                        .is_empty()
            })
            .map(|candidate| &candidate.source.filing)
            .max_by(|left, right| filing_order(left, right, self.filings))
            .cloned()
    }

    /// Returns the period of report of the filing of the first input of `fact`.
    fn report_of(&self, fact: &StandardizedFact) -> Option<Date> {
        fact.inputs.first().and_then(|key| self.report(&key.filing))
    }

    /// Returns the period of report of the filing `id`.
    fn report(&self, id: &FilingId) -> Option<Date> {
        filing(self.filings, id).and_then(|filing| filing.period_of_report)
    }
}

/// Returns the date signals that `period` hits, in the order of [`PeriodSignal`]. `report` is the
/// period of report of the filing of the value.
fn date_signals(period: &Period, report: Option<Date>) -> Vec<PeriodSignal> {
    let mut signals = Vec::new();
    if starts_before_earliest_year(period) {
        signals.push(PeriodSignal::StartBeforeEarliestYear);
    }
    if report.is_some_and(|report| is_far_from(period.end(), report)) {
        signals.push(PeriodSignal::EndFarFromReport);
    }
    signals
}

fn starts_before_earliest_year(period: &Period) -> bool {
    let start = match period {
        Period::Instant { end } => *end,
        Period::Duration(duration) => duration.start(),
    };
    start.year() < EARLIEST_YEAR
}

fn is_far_from(end: Date, report: Date) -> bool {
    let months = Span::new().months(MONTHS_FROM_REPORT);
    let too_late = report.checked_add(months).is_ok_and(|limit| end > limit);
    let too_early = report.checked_sub(months).is_ok_and(|limit| end < limit);
    too_late || too_early
}

/// The two periods that a typo of one year in a start or an end of a value from S to E can come
/// from: S + 1 year to E, and S to E − 1 year.
struct MovedPeriods {
    start: Date,
    end: Date,
    start_a_year_later: Date,
    end_a_year_earlier: Date,
}

impl MovedPeriods {
    /// Returns the moved periods of the value from `start` to `end`, or `None` if a moved date
    /// lies outside the range of a date.
    fn of(start: Date, end: Date) -> Option<Self> {
        let year = Span::new().years(1);
        Some(Self {
            start,
            end,
            start_a_year_later: start.checked_add(year).ok()?,
            end_a_year_earlier: end.checked_sub(year).ok()?,
        })
    }

    /// Returns `true` if `period` matches S + 1 year to E.
    fn later_start(&self, period: &Period) -> bool {
        spans(period, self.start_a_year_later, self.end)
    }

    /// Returns `true` if `period` matches S to E − 1 year.
    fn earlier_end(&self, period: &Period) -> bool {
        spans(period, self.start, self.end_a_year_earlier)
    }

    /// Returns `true` if `period` matches a moved period.
    fn matches(&self, period: &Period) -> bool {
        self.later_start(period) || self.earlier_end(period)
    }
}

/// Returns `true` if `period` is a duration whose start and end lie within 7 days of `start` and
/// `end`.
fn spans(period: &Period, start: Date, end: Date) -> bool {
    period
        .start()
        .is_some_and(|own| is_near(own, start) && is_near(period.end(), end))
}

/// Returns `true` if `value` is the sum of two siblings: one starts at the start of `period`, the
/// other ends at its end, and the first ends where the second starts, each within 7 days.
fn is_tiled(period: &Period, value: &BigDecimal, siblings: &[(&Period, &BigDecimal)]) -> bool {
    let Some(start) = period.start() else {
        return false;
    };
    let shorter = |sibling: &&(&Period, &BigDecimal)| sibling.0.quarters() < period.quarters();
    let heads = siblings
        .iter()
        .filter(shorter)
        .filter(|(head, _)| head.start().is_some_and(|own| is_near(own, start)));
    heads.into_iter().any(|(head, head_value)| {
        siblings.iter().filter(shorter).any(|(tail, tail_value)| {
            is_near(tail.end(), period.end())
                && tail.start().is_some_and(|own| is_near(own, head.end()))
                && *head_value + *tail_value == *value
        })
    })
}

/// Returns `true` if `candidate` has the entity, concept, unit, and dimensions of `fact`.
fn is_same_series(candidate: &Candidate, fact: &StandardizedFact) -> bool {
    candidate.entity == fact.entity
        && candidate.concept == fact.concept
        && candidate.unit == fact.unit
        && candidate.dimensions == fact.dimensions
}

/// Returns the value of `candidate`, or `None` if a conflict blocks it.
const fn reported(candidate: &Candidate) -> Option<&BigDecimal> {
    match &candidate.value {
        CandidateValue::Reported { value, .. } => Some(value),
        CandidateValue::Blocked => None,
    }
}

fn filing<'a>(filings: &'a [Filing], id: &FilingId) -> Option<&'a Filing> {
    filings.iter().find(|filing| &filing.id == id)
}

/// Orders two filings as `core/dedup/newest-filing@1` does. A filing missing from `filings`
/// ranks below every filing in it.
fn filing_order(left: &FilingId, right: &FilingId, filings: &[Filing]) -> Ordering {
    let time = |id: &FilingId| filing(filings, id).map(|filing| (filing.filed, filing.accepted));
    time(left).cmp(&time(right)).then_with(|| left.cmp(right))
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::elements::IncomeStatementConcept;
    use crate::core::fact::FilingSource;
    use crate::core::period::{Duration, days_of_quarters};
    use crate::core::period_identity::derive_q4;
    use crate::tests::fixtures::sample_fact::{
        date, filing as sample_filing, in_cloud_segment, standardized,
    };

    /// Returns the value `value` of the period that ends on `end` and lasts `quarters`, reported
    /// in `filing`. The period starts `quarters` times 91.3125 days before `end`, rounded down.
    fn value_in(filing: &Filing, end: Date, quarters: u16, value: &str) -> StandardizedFact {
        let start = end - Span::new().days(days_of_quarters(quarters));
        let period = Duration::from_dates(start, end)
            .expect("Given a start before the end, the creation should always succeed");
        let mut fact = standardized(Period::Duration(period), value);
        fact.inputs[0].filing = filing.id.clone();
        fact
    }

    /// Returns the value `value` of `period`, reported in `filing`.
    fn value_in_period(filing: &Filing, period: Period, value: &str) -> StandardizedFact {
        let mut fact = standardized(period, value);
        fact.inputs[0].filing = filing.id.clone();
        fact
    }

    /// Returns the instant value `value` on `end`, reported in `filing`.
    fn instant_in(filing: &Filing, end: Date, value: &str) -> StandardizedFact {
        let mut fact = standardized(Period::Instant { end }, value);
        fact.inputs[0].filing = filing.id.clone();
        fact
    }

    /// Returns the value `value` from `start` to `end`, reported in `filing`.
    fn between(filing: &Filing, start: Date, end: Date, value: &str) -> StandardizedFact {
        let period = Duration::from_dates(start, end)
            .expect("Given a start before the end, the creation should always succeed");
        value_in_period(filing, Period::Duration(period), value)
    }

    /// Returns the candidate of `filing` that gives `fact`.
    fn candidate_of(fact: &StandardizedFact, filing: &Filing) -> Candidate {
        Candidate {
            source: FilingSource {
                filing: filing.id.clone(),
                filed: filing.filed,
                accepted: filing.accepted,
            },
            entity: fact.entity.clone(),
            concept: fact.concept,
            period: fact.period,
            unit: fact.unit.clone(),
            dimensions: fact.dimensions.clone(),
            value: CandidateValue::Reported {
                value: fact.value.clone(),
                decimals: None,
                confidence: fact.confidence,
            },
            rule: fact.rule.clone(),
            release: fact.release.clone(),
            inputs: fact.inputs.clone(),
            scope: fact.scope,
        }
    }

    fn series(facts: Vec<StandardizedFact>) -> Series {
        Series {
            facts,
            blocked: Vec::new(),
        }
    }

    fn finding(
        fact: &StandardizedFact,
        signals: &[PeriodSignal],
        confirmed_by: Option<&Filing>,
    ) -> Finding {
        Finding::SuspiciousPeriod {
            entity: fact.entity.clone(),
            key: fact.inputs[0].clone(),
            standard_concept: IncomeStatementConcept::Revenue.element(),
            signals: signals.to_vec(),
            confirmed_by: confirmed_by.map(|filing| filing.id.clone()),
        }
    }

    #[test]
    fn should_flag_start_before_earliest_year_when_duration_starts_before_1900() {
        let report = sample_filing("10-K", date(2025, 12, 31), "1231");
        // 7,297 quarters before the end of 2024 start in the year 200, as in a real 10-K.
        let flagged = value_in(&report, date(2024, 12, 31), 7297, "16218");
        let facts = series(vec![flagged.clone()]);

        let expected_result = vec![finding(
            &flagged,
            &[PeriodSignal::StartBeforeEarliestYear],
            None,
        )];

        let result = suspicious_periods(&facts, &[], &[report]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_flag_nothing_when_the_value_carries_a_business_segment() {
        let report = sample_filing("10-K", date(2025, 12, 31), "1231");
        // 7,297 quarters before the end of 2024 start in the year 200, as in a real 10-K.
        let flagged = value_in(&report, date(2024, 12, 31), 7297, "16218");
        let facts = series(in_cloud_segment(vec![flagged]));

        let expected_result: Vec<Finding> = Vec::new();

        let result = suspicious_periods(&facts, &[], &[report]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_flag_both_signals_in_one_finding_when_instant_lies_before_1900() {
        let report = sample_filing("10-K", date(2025, 12, 31), "1231");
        let flagged = instant_in(&report, date(205, 12, 31), "21500000");
        let facts = series(vec![flagged.clone()]);

        let expected_result = vec![finding(
            &flagged,
            &[
                PeriodSignal::StartBeforeEarliestYear,
                PeriodSignal::EndFarFromReport,
            ],
            None,
        )];

        let result = suspicious_periods(&facts, &[], &[report]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_flag_end_far_from_report_when_end_lies_over_100_years_after_the_report() {
        let report = sample_filing("10-Q", date(2024, 6, 30), "1231");
        let flagged = value_in(&report, date(2923, 6, 30), 3603, "50000");
        let facts = series(vec![flagged.clone()]);

        let expected_result = vec![finding(&flagged, &[PeriodSignal::EndFarFromReport], None)];

        let result = suspicious_periods(&facts, &[], &[report]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_flag_nothing_when_end_lies_less_than_100_years_after_the_report() {
        let report = sample_filing("10-Q", date(2025, 9, 30), "1231");
        // A debt term of 15 years, as real filings report it.
        let term = value_in(&report, date(2042, 11, 30), 60, "6");
        let facts = series(vec![term]);

        let expected_result: Vec<Finding> = Vec::new();

        let result = suspicious_periods(&facts, &[], &[report]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_flag_nothing_when_the_filing_of_the_value_is_unknown() {
        let unknown = sample_filing("10-Q", date(2024, 6, 30), "1231");
        let flagged = value_in(&unknown, date(2923, 6, 30), 3603, "50000");
        let facts = series(vec![flagged]);

        let expected_result: Vec<Finding> = Vec::new();

        let result = suspicious_periods(&facts, &[], &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_earlier_filing_when_the_original_of_a_comparative_confirms_it() {
        let original = sample_filing("10-Q", date(2023, 6, 30), "1231");
        let report = sample_filing("10-Q", date(2024, 6, 30), "1231");
        let quarter = value_in(&original, date(2023, 6, 30), 1, "50000");
        let flagged = value_in(&report, date(2923, 6, 30), 3603, "50000");
        let facts = series(vec![quarter, flagged.clone()]);

        let expected_result = vec![finding(
            &flagged,
            &[PeriodSignal::EndFarFromReport],
            Some(&original),
        )];

        let result = suspicious_periods(&facts, &[], &[original, report]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_later_filing_when_a_later_comparative_confirms_the_value() {
        let report = sample_filing("10-Q", date(2024, 6, 30), "1231");
        let next = sample_filing("10-Q", date(2025, 6, 30), "1231");
        let flagged = value_in(&report, date(3024, 6, 30), 1, "50000");
        let comparative = value_in(&next, date(2024, 6, 30), 1, "50000");
        let facts = series(vec![comparative, flagged.clone()]);

        let expected_result = vec![finding(
            &flagged,
            &[PeriodSignal::EndFarFromReport],
            Some(&next),
        )];

        let result = suspicious_periods(&facts, &[], &[report, next]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_newest_filing_when_several_filings_confirm_the_value() {
        let original = sample_filing("10-Q", date(2023, 6, 30), "1231");
        let report = sample_filing("10-Q", date(2024, 6, 30), "1231");
        let mut amendment = sample_filing("10-Q/A", date(2023, 6, 30), "1231");
        amendment.filed = date(2023, 9, 1);
        // An ID below the ID of the original, so that only the filing date makes it the newest.
        amendment.id = FilingId::new("sec", "0000000000-23-000001")
            .expect("Given a hardcoded source and ID, the creation should always succeed");
        let quarter = value_in(&original, date(2023, 6, 30), 1, "50000");
        let half_year = value_in(&amendment, date(2023, 6, 30), 2, "50000");
        let flagged = value_in(&report, date(2923, 6, 30), 3603, "50000");
        let facts = series(vec![quarter, half_year, flagged.clone()]);

        let expected_result = vec![finding(
            &flagged,
            &[PeriodSignal::EndFarFromReport],
            Some(&amendment),
        )];

        let result = suspicious_periods(&facts, &[], &[original, report, amendment]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_no_filing_when_no_other_filing_reports_the_value() {
        let original = sample_filing("10-Q", date(2023, 6, 30), "1231");
        let report = sample_filing("10-Q", date(2024, 6, 30), "1231");
        let quarter = value_in(&original, date(2023, 6, 30), 1, "49000");
        let flagged = value_in(&report, date(2923, 6, 30), 3603, "50000");
        let facts = series(vec![quarter, flagged.clone()]);

        let expected_result = vec![finding(&flagged, &[PeriodSignal::EndFarFromReport], None)];

        let result = suspicious_periods(&facts, &[], &[original, report]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_no_filing_when_only_the_flagged_filing_reports_the_value() {
        let report = sample_filing("10-Q", date(2024, 6, 30), "1231");
        let quarter = value_in(&report, date(2024, 6, 30), 1, "50000");
        let flagged = value_in(&report, date(2924, 6, 30), 3603, "50000");
        let facts = series(vec![quarter, flagged.clone()]);

        let expected_result = vec![finding(&flagged, &[PeriodSignal::EndFarFromReport], None)];

        let result = suspicious_periods(&facts, &[], &[report]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_no_filing_when_the_other_value_ends_on_another_day_of_the_year() {
        let original = sample_filing("10-Q", date(2023, 3, 31), "1231");
        let report = sample_filing("10-Q", date(2024, 6, 30), "1231");
        let quarter = value_in(&original, date(2023, 3, 31), 1, "50000");
        let flagged = value_in(&report, date(2923, 6, 30), 3603, "50000");
        let facts = series(vec![quarter, flagged.clone()]);

        let expected_result = vec![finding(&flagged, &[PeriodSignal::EndFarFromReport], None)];

        let result = suspicious_periods(&facts, &[], &[original, report]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_no_filing_when_the_only_other_value_also_hits_a_signal() {
        let first = sample_filing("10-Q", date(2024, 6, 30), "1231");
        let second = sample_filing("10-Q", date(2025, 6, 30), "1231");
        let other_typo = value_in(&first, date(2924, 6, 30), 3603, "50000");
        let flagged = value_in(&second, date(2923, 6, 30), 3599, "50000");
        let facts = series(vec![other_typo.clone(), flagged.clone()]);

        let expected_result = vec![
            finding(&other_typo, &[PeriodSignal::EndFarFromReport], None),
            finding(&flagged, &[PeriodSignal::EndFarFromReport], None),
        ];

        let result = suspicious_periods(&facts, &[], &[first, second]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_flag_nothing_when_end_lies_exactly_100_years_after_the_report() {
        let report = sample_filing("10-Q", date(2024, 6, 30), "1231");
        let term = value_in(&report, date(2124, 6, 30), 4, "50000");
        let facts = series(vec![term]);

        let expected_result: Vec<Finding> = Vec::new();

        let result = suspicious_periods(&facts, &[], &[report]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_flag_end_far_from_report_when_end_lies_100_years_and_one_day_after_the_report() {
        let report = sample_filing("10-Q", date(2024, 6, 30), "1231");
        let flagged = value_in(&report, date(2124, 7, 1), 4, "50000");
        let facts = series(vec![flagged.clone()]);

        let expected_result = vec![finding(&flagged, &[PeriodSignal::EndFarFromReport], None)];

        let result = suspicious_periods(&facts, &[], &[report]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_no_filing_when_the_other_value_ends_more_than_3_years_from_the_report() {
        let old = sample_filing("10-K", date(2016, 6, 30), "0630");
        let report = sample_filing("10-Q", date(2024, 6, 30), "1231");
        let year = value_in(&old, date(2015, 6, 30), 4, "0");
        let flagged = value_in(&report, date(2923, 6, 30), 3603, "0");
        let facts = series(vec![year, flagged.clone()]);

        let expected_result = vec![finding(&flagged, &[PeriodSignal::EndFarFromReport], None)];

        let result = suspicious_periods(&facts, &[], &[old, report]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_flag_only_the_inputs_when_a_fourth_quarter_derives_from_typo_periods() {
        let report = sample_filing("10-K", date(2024, 12, 31), "1231");
        let span = |start, end| {
            Period::Duration(
                Duration::from_dates(start, end)
                    .expect("Given an end after the start, the creation should always succeed"),
            )
        };
        let year = value_in_period(&report, span(date(2923, 1, 1), date(2923, 12, 31)), "100");
        let nine_months = value_in_period(&report, span(date(2923, 1, 1), date(2923, 9, 30)), "70");
        let fourth_quarter = derive_q4(&series(vec![year.clone(), nine_months.clone()]), &[])
            .pop()
            .expect("Given a year and 9 months of one currency series, derive_q4 should always derive a Q4");
        let facts = series(vec![year.clone(), nine_months.clone(), fourth_quarter]);

        let expected_result = vec![
            finding(&year, &[PeriodSignal::EndFarFromReport], None),
            finding(&nine_months, &[PeriodSignal::EndFarFromReport], None),
        ];

        let result = suspicious_periods(&facts, &[], &[report]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_filing_when_the_other_value_ends_3_years_before_the_report() {
        let old = sample_filing("10-K", date(2021, 12, 31), "1231");
        let report = sample_filing("10-Q", date(2024, 6, 30), "1231");
        let quarter = value_in(&old, date(2021, 6, 30), 1, "50000");
        let flagged = value_in(&report, date(2921, 6, 30), 1, "50000");
        let facts = series(vec![quarter, flagged.clone()]);

        let expected_result = vec![finding(
            &flagged,
            &[PeriodSignal::EndFarFromReport],
            Some(&old),
        )];

        let result = suspicious_periods(&facts, &[], &[old, report]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_no_filing_when_the_other_value_ends_4_years_before_the_report() {
        let old = sample_filing("10-K", date(2020, 12, 31), "1231");
        let report = sample_filing("10-Q", date(2024, 6, 30), "1231");
        let quarter = value_in(&old, date(2020, 6, 30), 1, "50000");
        let flagged = value_in(&report, date(2920, 6, 30), 1, "50000");
        let facts = series(vec![quarter, flagged.clone()]);

        let expected_result = vec![finding(&flagged, &[PeriodSignal::EndFarFromReport], None)];

        let result = suspicious_periods(&facts, &[], &[old, report]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_flag_one_year_shift_when_a_10q_reports_five_quarters_next_to_the_current_quarter() {
        let report = sample_filing("10-Q", date(2026, 3, 31), "1231");
        let flagged = between(&report, date(2025, 1, 1), date(2026, 3, 31), "120");
        let quarter = between(&report, date(2026, 1, 1), date(2026, 3, 31), "90");
        let candidates = vec![
            candidate_of(&flagged, &report),
            candidate_of(&quarter, &report),
        ];
        let facts = series(vec![flagged.clone(), quarter]);

        let expected_result = vec![finding(&flagged, &[PeriodSignal::OneYearShift], None)];

        let result = suspicious_periods(&facts, &candidates, &[report]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_flag_one_year_shift_when_only_the_candidates_hold_the_sibling() {
        let report = sample_filing("10-Q", date(2026, 3, 31), "1231");
        let flagged = between(&report, date(2025, 1, 1), date(2026, 3, 31), "120");
        let quarter = between(&report, date(2026, 1, 1), date(2026, 3, 31), "90");
        let candidates = vec![
            candidate_of(&flagged, &report),
            candidate_of(&quarter, &report),
        ];
        let facts = series(vec![flagged.clone()]);

        let expected_result = vec![finding(&flagged, &[PeriodSignal::OneYearShift], None)];

        let result = suspicious_periods(&facts, &candidates, &[report]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_flag_nothing_when_the_filing_reports_both_moved_periods_with_other_values() {
        let report = sample_filing("10-Q", date(2025, 6, 30), "1231");
        let program = between(&report, date(2024, 1, 1), date(2025, 6, 30), "38");
        let current = between(&report, date(2025, 1, 1), date(2025, 6, 30), "11");
        let comparative = between(&report, date(2024, 1, 1), date(2024, 6, 30), "0");
        let candidates = vec![
            candidate_of(&program, &report),
            candidate_of(&current, &report),
            candidate_of(&comparative, &report),
        ];
        let facts = series(vec![program, current, comparative]);

        let expected_result: Vec<Finding> = Vec::new();

        let result = suspicious_periods(&facts, &candidates, &[report]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_flag_nothing_when_a_conflict_blocks_the_other_moved_period() {
        let report = sample_filing("10-Q", date(2025, 6, 30), "1231");
        let program = between(&report, date(2024, 1, 1), date(2025, 6, 30), "38");
        let current = between(&report, date(2025, 1, 1), date(2025, 6, 30), "11");
        let comparative = between(&report, date(2024, 1, 1), date(2024, 6, 30), "0");
        let mut blocked = candidate_of(&comparative, &report);
        blocked.value = CandidateValue::Blocked;
        let candidates = vec![
            candidate_of(&program, &report),
            candidate_of(&current, &report),
            blocked,
        ];
        let facts = series(vec![program, current]);

        let expected_result: Vec<Finding> = Vec::new();

        let result = suspicious_periods(&facts, &candidates, &[report]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_flag_one_year_shift_when_only_another_filing_reports_the_other_moved_period() {
        let original = sample_filing("10-Q", date(2025, 3, 31), "1231");
        let report = sample_filing("10-Q", date(2026, 3, 31), "1231");
        let comparative = between(&original, date(2025, 1, 1), date(2025, 3, 31), "100");
        let flagged = between(&report, date(2025, 1, 1), date(2026, 3, 31), "120");
        let quarter = between(&report, date(2026, 1, 1), date(2026, 3, 31), "90");
        let candidates = vec![
            candidate_of(&comparative, &original),
            candidate_of(&flagged, &report),
            candidate_of(&quarter, &report),
        ];
        let facts = series(vec![comparative, flagged.clone(), quarter]);

        let expected_result = vec![finding(&flagged, &[PeriodSignal::OneYearShift], None)];

        let result = suspicious_periods(&facts, &candidates, &[original, report]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_flag_nothing_when_the_value_is_the_sum_of_two_values_of_the_filing() {
        let report = sample_filing("10-Q", date(2025, 3, 31), "1231");
        let program = between(&report, date(2024, 1, 1), date(2025, 3, 31), "1000");
        let year = between(&report, date(2024, 1, 1), date(2024, 12, 31), "400");
        let quarter = between(&report, date(2025, 1, 1), date(2025, 3, 31), "600");
        let candidates = vec![
            candidate_of(&program, &report),
            candidate_of(&year, &report),
            candidate_of(&quarter, &report),
        ];
        let facts = series(vec![program, year, quarter]);

        let expected_result: Vec<Finding> = Vec::new();

        let result = suspicious_periods(&facts, &candidates, &[report]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_flag_one_year_shift_when_both_moved_periods_are_present_and_one_has_the_same_value() {
        let report = sample_filing("10-Q", date(2024, 6, 30), "1231");
        let flagged = between(&report, date(2023, 4, 1), date(2024, 6, 30), "6000");
        let current = between(&report, date(2024, 4, 1), date(2024, 6, 30), "6000");
        let comparative = between(&report, date(2023, 4, 1), date(2023, 6, 30), "5000");
        let candidates = vec![
            candidate_of(&flagged, &report),
            candidate_of(&current, &report),
            candidate_of(&comparative, &report),
        ];
        let facts = series(vec![flagged.clone(), current, comparative]);

        let expected_result = vec![finding(&flagged, &[PeriodSignal::OneYearShift], None)];

        let result = suspicious_periods(&facts, &candidates, &[report]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_flag_nothing_when_the_value_lasts_4_quarters() {
        let report = sample_filing("10-K", date(2025, 12, 31), "1231");
        let year = between(&report, date(2025, 1, 1), date(2025, 12, 31), "400");
        let quarter = between(&report, date(2025, 10, 1), date(2025, 12, 31), "100");
        let candidates = vec![
            candidate_of(&year, &report),
            candidate_of(&quarter, &report),
        ];
        let facts = series(vec![year, quarter]);

        let expected_result: Vec<Finding> = Vec::new();

        let result = suspicious_periods(&facts, &candidates, &[report]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_flag_nothing_when_the_value_lasts_8_quarters_next_to_a_moved_period() {
        let report = sample_filing("10-K", date(2025, 12, 31), "1231");
        let two_years = between(&report, date(2024, 1, 1), date(2025, 12, 31), "900");
        let year = between(&report, date(2025, 1, 1), date(2025, 12, 31), "400");
        let candidates = vec![
            candidate_of(&two_years, &report),
            candidate_of(&year, &report),
        ];
        let facts = series(vec![two_years, year]);

        let expected_result: Vec<Finding> = Vec::new();

        let result = suspicious_periods(&facts, &candidates, &[report]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_flag_nothing_when_the_shifted_value_carries_a_business_segment() {
        let report = sample_filing("10-Q", date(2026, 3, 31), "1231");
        let values = in_cloud_segment(vec![
            between(&report, date(2025, 1, 1), date(2026, 3, 31), "120"),
            between(&report, date(2026, 1, 1), date(2026, 3, 31), "90"),
        ]);
        let candidates: Vec<Candidate> = values
            .iter()
            .map(|value| candidate_of(value, &report))
            .collect();
        let facts = series(values);

        let expected_result: Vec<Finding> = Vec::new();

        let result = suspicious_periods(&facts, &candidates, &[report]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_flag_one_year_shift_when_the_moved_start_lies_3_days_away_in_a_52_53_week_year() {
        let report = sample_filing("10-Q", date(2025, 3, 29), "1228");
        let flagged = between(&report, date(2024, 1, 1), date(2025, 3, 29), "120");
        let quarter = between(&report, date(2024, 12, 29), date(2025, 3, 29), "90");
        let candidates = vec![
            candidate_of(&flagged, &report),
            candidate_of(&quarter, &report),
        ];
        let facts = series(vec![flagged.clone(), quarter]);

        let expected_result = vec![finding(&flagged, &[PeriodSignal::OneYearShift], None)];

        let result = suspicious_periods(&facts, &candidates, &[report]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_filing_when_another_filing_reports_the_value_for_a_moved_period() {
        let original = sample_filing("10-Q", date(2025, 3, 31), "1231");
        let report = sample_filing("10-Q", date(2026, 3, 31), "1231");
        // An end 3 days off, as in a 52-53 week year, so the date rule cannot confirm it.
        let first_quarter = between(&original, date(2025, 1, 1), date(2025, 3, 28), "120");
        let flagged = between(&report, date(2025, 1, 1), date(2026, 3, 31), "120");
        let quarter = between(&report, date(2026, 1, 1), date(2026, 3, 31), "90");
        let candidates = vec![
            candidate_of(&first_quarter, &original),
            candidate_of(&flagged, &report),
            candidate_of(&quarter, &report),
        ];
        let facts = series(vec![first_quarter, flagged.clone(), quarter]);

        let expected_result = vec![finding(
            &flagged,
            &[PeriodSignal::OneYearShift],
            Some(&original),
        )];

        let result = suspicious_periods(&facts, &candidates, &[original, report]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_no_filing_when_another_filing_reports_the_value_only_for_the_same_end() {
        let other = sample_filing("10-Q", date(2026, 6, 30), "1231");
        let report = sample_filing("10-Q", date(2026, 3, 31), "1231");
        let half_year = between(&other, date(2025, 10, 1), date(2026, 3, 31), "120");
        let flagged = between(&report, date(2025, 1, 1), date(2026, 3, 31), "120");
        let quarter = between(&report, date(2026, 1, 1), date(2026, 3, 31), "90");
        let candidates = vec![
            candidate_of(&half_year, &other),
            candidate_of(&flagged, &report),
            candidate_of(&quarter, &report),
        ];
        let facts = series(vec![half_year, flagged.clone(), quarter]);

        let expected_result = vec![finding(&flagged, &[PeriodSignal::OneYearShift], None)];

        let result = suspicious_periods(&facts, &candidates, &[other, report]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_date_rule_of_confirmation_when_the_value_also_hits_a_date_signal() {
        let other = sample_filing("10-Q", date(2024, 3, 31), "1231");
        let report = sample_filing("10-Q", date(2025, 3, 31), "1231");
        let quarter_by_end = value_in(&other, date(2024, 3, 31), 1, "120");
        let flagged = between(&report, date(1899, 1, 1), date(1900, 3, 31), "120");
        let moved = between(&report, date(1900, 1, 1), date(1900, 3, 31), "90");
        let candidates = vec![
            candidate_of(&quarter_by_end, &other),
            candidate_of(&flagged, &report),
            candidate_of(&moved, &report),
        ];
        let facts = series(vec![quarter_by_end, flagged.clone(), moved.clone()]);

        let expected_result = vec![
            finding(
                &flagged,
                &[
                    PeriodSignal::StartBeforeEarliestYear,
                    PeriodSignal::EndFarFromReport,
                    PeriodSignal::OneYearShift,
                ],
                Some(&other),
            ),
            finding(&moved, &[PeriodSignal::EndFarFromReport], None),
        ];

        let result = suspicious_periods(&facts, &candidates, &[other, report]);

        assert_eq!(result, expected_result);
    }
}

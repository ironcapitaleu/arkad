//! # Chronology
//!
//! Provides [`check_chronology`], the gap check: it orders the standardized values of each entity
//! and concept over time, and reports gaps, overlaps, restatements, and suspicious periods as
//! findings.

use std::collections::{BTreeMap, BTreeSet};

use jiff::Span;
use jiff::civil::Date;

use super::candidate::{Candidate, SeriesKey};
use super::dedup::Series;
use super::elements::{BalanceSheetConcept, Cadence, CanonicalElementKind};
use super::fact::Dimensions;
use super::filing::{EntityId, Filing};
use super::finding::{Finding, GapReason, MissingReportReason};
use super::fiscal_period::FiscalPeriod;
use super::fiscal_year_end::FiscalYearEnd;
use super::form::Form;
use super::period::{Duration, Period, TOLERANCE_DAYS, days_of_quarters, is_near};
use super::suspicious_period::suspicious_periods;
use super::unit::Unit;

/// The forms of a quarterly report. A `10-QT` reports a transition period.
pub(super) const QUARTERLY_FORMS: [&str; 2] = ["10-Q", "10-QT"];

/// The forms of the annual report of a filer that also files quarterly reports.
const DOMESTIC_ANNUAL_FORMS: [&str; 2] = ["10-K", "10-KT"];

/// The forms of an annual report. A `10-KT` reports a transition period.
pub(super) const ANNUAL_FORMS: [&str; 4] = ["10-K", "10-KT", "20-F", "40-F"];

/// The form of an annual report that reports a transition period.
const TRANSITION_ANNUAL_FORMS: [&str; 1] = ["10-KT"];

/// The form of a quarterly report that reports a transition period.
const TRANSITION_QUARTERLY_FORMS: [&str; 1] = ["10-QT"];

/// The months between two expected periods of a filer that reports every quarter.
const QUARTER_MONTHS: u32 = 3;

/// The months of a fiscal year.
const YEAR_MONTHS: u32 = 12;

/// The length of a quarter, in quarters.
const QUARTER_LENGTH: u16 = 1;

/// The length of a fiscal year, in quarters.
const YEAR_LENGTH: u16 = 4;

/// The fiscal periods by the number of quarters they end before the fiscal year end.
const FISCAL_PERIODS: [&str; 4] = ["FY", "Q3", "Q2", "Q1"];

/// The fiscal periods of a quarterly report that take the computed end of that fiscal period.
const QUARTERS: [&str; 3] = ["Q1", "Q2", "Q3"];

/// The standardized values and the findings of the gap check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chronology {
    /// The values after dedup and derivation, unchanged.
    pub series: Series,
    /// The `Gap`, `Overlap`, `MissingReport`, `Restatement`, and `SuspiciousPeriod` findings, then
    /// the findings of dedup.
    pub findings: Vec<Finding>,
}

/// Checks the values without dimensions of each entity, concept, and unit over time, and returns
/// all values of `series` with the findings. The check reports and never fails.
///
/// The forms the entity files give the expected periods. An entity that files a `10-Q` expects
/// `Q1`, `Q2`, `Q3`, and `FY` in the years it closes with a `10-K` or `10-KT`. A filer of only
/// `10-K`, `10-KT`, `20-F`, or `40-F` expects `FY`. Another filer expects no period. The period of
/// report of each annual report is a fiscal year end. Between two year ends, the check expects a
/// period every 3 months back from the later end if the annual report for that end is a `10-K` or
/// `10-KT` and the entity filed a quarterly report before that end, otherwise every 12 months.
/// After the last year end, it steps forward up to the latest period of report: every 3 months if
/// the last annual report is a `10-K` or `10-KT` and the entity filed any quarterly report,
/// otherwise every 12 months. The period of report of a quarterly report replaces the expected end
/// within 7 days of it. Without such an end, a report of the fiscal period `Q1`, `Q2`, or `Q3`
/// replaces the computed end of that fiscal period that no other quarterly report covers. That end
/// lies after the expected fiscal year end before the period of report and no later than the next
/// one, or the latest period of report. Otherwise the report adds an end. Every timeline of the entity
/// expects the same periods, except a timeline whose concept has the cadence
/// [`Cadence::FiscalYearEnd`]: it expects only the fiscal year ends. A timeline with the cadence
/// [`Cadence::WhenFiled`] expects no period, so it has no gap.
///
/// - A **gap** is an expected period between the first and the last filled period, with no value
///   that ends within 7 days of it. A short duration, one of 0 quarters, fills only an expected
///   period of 0 quarters, such as a `10-KT` within 45 days of the previous fiscal year end. A
///   value of any other length fills it. A blocked value gives the reason [`GapReason::Conflict`].
///   A blocked short duration gives it only to an expected period of 0 quarters. Otherwise a gap in the 12 months after the last report
///   period under an old fiscal year end gives the reason [`GapReason::FiscalYearChange`]. A gap
///   names the length of its expected period in quarters, or 0 if no value of the timeline is a
///   duration.
/// - An **overlap** is a pair of values of the same length whose ends lie closer than that length,
///   less 7 days.
/// - A **missing report** is an expected end of an entity of `filings` that no periodic report
///   covers. A report covers an end if its period of report lies within 7 days of it. An annual
///   report or a `10-QT` covers any end, a `10-Q` only an end that is no fiscal year end. The
///   cadence of a concept does not apply, and an entity with no value gets the check too. An end
///   more than 7 days after the latest periodic report gives no finding. An end in
///   the 12 months after the last period of report under an old fiscal year end gives the reason
///   [`MissingReportReason::FiscalYearChange`].
/// - A **restatement** is a value with `restated`.
/// - A **suspicious period** is a period that hits a signal of [`suspicious_periods`].
///
/// The gaps and overlaps of each timeline come first. The missing reports follow, by entity ID
/// and then by date. The restatements and the suspicious periods come next. `findings` holds the
/// findings of dedup, for example [`Finding::Conflict`], after the findings of the check.
/// `candidates` holds the candidates of every filing of the entity, which [`suspicious_periods`]
/// reads for the values of one filing.
#[must_use]
pub fn check_chronology(
    series: Series,
    candidates: &[Candidate],
    filings: &[Filing],
    findings: Vec<Finding>,
) -> Chronology {
    let mut checked = Vec::new();
    let mut calendars: BTreeMap<EntityId, Calendar> = filings
        .iter()
        .map(|filing| &filing.entity)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(|entity| (entity.clone(), Calendar::of(entity, filings)))
        .collect();
    for (timeline, ends) in timelines(&series) {
        // An entity with values and no filing gets an empty calendar here.
        let calendar = calendars
            .entry(timeline.entity.clone())
            .or_insert_with(|| Calendar::of(&timeline.entity, filings));
        checked.extend(gaps(&timeline, &ends, calendar));
        checked.extend(overlaps(&timeline, &ends));
    }
    for (entity, calendar) in &calendars {
        checked.extend(calendar.missing_reports(entity));
    }
    checked.extend(
        series
            .facts
            .iter()
            .filter(|fact| fact.restated && fact.dimensions.is_empty())
            .map(|fact| Finding::Restatement {
                key: fact.series_key(),
            }),
    );
    checked.extend(suspicious_periods(&series, candidates, filings));
    checked.extend(findings);
    Chronology {
        series,
        findings: checked,
    }
}

/// The values without dimensions of one entity, concept, and unit over time.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Timeline {
    entity: EntityId,
    concept: CanonicalElementKind,
    unit: Unit,
    dimensions: Dimensions,
}

impl Timeline {
    /// Returns the timeline of `key`. The deposits of a bank can be inside its cash at one date and outside at another, so both
    /// concepts are one timeline.
    fn of(key: &SeriesKey) -> Self {
        let concept = if key.concept == BalanceSheetConcept::DepositsOutsideCash.element() {
            BalanceSheetConcept::InterestBearingDepositsInBanks.element()
        } else {
            key.concept
        };
        Self {
            entity: key.entity.clone(),
            concept,
            unit: key.unit.clone(),
            dimensions: key.dimensions.clone(),
        }
    }

    fn key(&self, period_end: Date, quarters: u16) -> SeriesKey {
        SeriesKey {
            entity: self.entity.clone(),
            concept: self.concept,
            period_end,
            quarters,
            period_start: None,
            unit: self.unit.clone(),
            dimensions: self.dimensions.clone(),
        }
    }
}

/// The period ends of one timeline: of the values, with their length in quarters, and of the
/// blocked keys. The ends of short durations, which fill only an expected period of 0 quarters,
/// stay apart.
#[derive(Debug, Default)]
struct Ends {
    reported: BTreeSet<(Date, u16)>,
    reported_short: BTreeSet<Date>,
    blocked: BTreeSet<Date>,
    blocked_short: BTreeSet<Date>,
    /// Whether a value of the timeline is a duration.
    has_duration: bool,
}

fn timelines(series: &Series) -> BTreeMap<Timeline, Ends> {
    let mut timelines: BTreeMap<Timeline, Ends> = BTreeMap::new();
    for fact in series
        .facts
        .iter()
        .filter(|fact| fact.dimensions.is_empty())
    {
        let key = fact.series_key();
        let ends = timelines.entry(Timeline::of(&key)).or_default();
        if key.period_start.is_some() {
            ends.reported_short.insert(key.period_end);
        } else {
            ends.reported.insert((key.period_end, key.quarters));
        }
        ends.has_duration |= matches!(fact.period, Period::Duration(_));
    }
    for key in series
        .blocked
        .iter()
        .filter(|key| key.dimensions.is_empty())
    {
        let ends = timelines.entry(Timeline::of(key)).or_default();
        if key.period_start.is_some() {
            ends.blocked_short.insert(key.period_end);
        } else {
            ends.blocked.insert(key.period_end);
        }
    }
    timelines
}

fn gaps(timeline: &Timeline, ends: &Ends, calendar: &Calendar) -> Vec<Finding> {
    let expected = calendar.expected_for(timeline.concept);
    let filled = |expected: &&Expected| {
        ends.reported
            .iter()
            .map(|(end, _)| end)
            .chain(
                ends.reported_short
                    .iter()
                    .filter(|_| expected.quarters == 0),
            )
            .any(|end| is_near(*end, expected.end))
    };
    let (Some(first), Some(last)) = (
        expected.iter().position(filled),
        expected.iter().rposition(filled),
    ) else {
        return Vec::new();
    };
    expected[first..last]
        .iter()
        .filter(|expected| !filled(expected))
        .map(|expected| Finding::Gap {
            entity: timeline.entity.clone(),
            concept: timeline.concept,
            unit: timeline.unit.clone(),
            dimensions: timeline.dimensions.clone(),
            period_end: expected.end,
            fiscal_period: expected.fiscal_period.clone(),
            quarters: if ends.has_duration {
                expected.quarters
            } else {
                Period::Instant { end: expected.end }.quarters()
            },
            reason: calendar.reason(expected, ends),
        })
        .collect()
}

fn overlaps(timeline: &Timeline, ends: &Ends) -> Vec<Finding> {
    let mut by_length: BTreeMap<u16, Vec<Date>> = BTreeMap::new();
    for &(end, quarters) in &ends.reported {
        by_length.entry(quarters).or_default().push(end);
    }
    let mut findings = Vec::new();
    for (quarters, ends) in by_length {
        let days = days_of_quarters(quarters);
        for (index, &first) in ends.iter().enumerate() {
            for &second in ends[index + 1..].iter().take_while(|second| {
                i64::from((**second - first).get_days()) < days - TOLERANCE_DAYS
            }) {
                findings.push(Finding::Overlap {
                    first: timeline.key(first, quarters),
                    second: timeline.key(second, quarters),
                });
            }
        }
    }
    findings
}

/// One expected period: its end, its fiscal period, if it is known, its length in quarters,
/// whether it ends a fiscal year, and whether a quarterly report covers it.
#[derive(Debug, Clone)]
struct Expected {
    end: Date,
    fiscal_period: Option<FiscalPeriod>,
    quarters: u16,
    is_fiscal_year_end: bool,
    is_covered: bool,
}

/// The period of report of one periodic report, and whether the report covers a fiscal year end.
/// An annual report and a `10-QT` cover one, a `10-Q` does not.
#[derive(Debug, Clone, Copy)]
struct PeriodicReport {
    period_of_report: Date,
    covers_fiscal_year_end: bool,
}

impl PeriodicReport {
    /// Returns `true` if the report covers `expected`: its period of report lies within 7 days of
    /// the end, and the end is no fiscal year end unless the report covers one.
    fn covers(self, expected: &Expected) -> bool {
        is_near(self.period_of_report, expected.end)
            && (self.covers_fiscal_year_end || !expected.is_fiscal_year_end)
    }
}

/// The expected periods of one entity, sorted by end, its periodic reports, and the spans in which
/// it changed its fiscal year end.
#[derive(Debug, Default)]
struct Calendar {
    expected: Vec<Expected>,
    reports: Vec<PeriodicReport>,
    changes: Vec<(Date, Date)>,
}

impl Calendar {
    fn of(entity: &EntityId, filings: &[Filing]) -> Self {
        let filings: Vec<&Filing> = filings
            .iter()
            .filter(|filing| &filing.entity == entity)
            .collect();
        let quarterly: Vec<&Filing> = filings
            .iter()
            .copied()
            .filter(|filing| is_form(&filing.form, &QUARTERLY_FORMS))
            .collect();
        let year_ends: BTreeSet<Date> = filings
            .iter()
            .filter(|filing| is_form(&filing.form, &ANNUAL_FORMS))
            .filter_map(|filing| filing.period_of_report)
            .collect();
        let mut expected = Vec::new();
        let mut previous: Option<Date> = None;
        for &year_end in &year_ends {
            if let Some(previous) = previous {
                let step = step_before(&filings, &quarterly, year_end);
                expected.extend(steps_back(previous, year_end, step));
            }
            expected.push(Expected {
                end: year_end,
                fiscal_period: fiscal_period(0),
                quarters: year_length(&filings, previous, year_end),
                is_fiscal_year_end: true,
                is_covered: false,
            });
            previous = Some(year_end);
        }
        let latest = filings
            .iter()
            .filter_map(|filing| filing.period_of_report)
            .max();
        if let (Some(last), Some(latest)) = (previous, latest) {
            let step = step(is_domestic_at(&filings, last), !quarterly.is_empty());
            expected.extend(steps_forward(last, latest, step));
        }
        place_quarterly_reports(&mut expected, &quarterly, latest);
        expected.sort_by_key(|known| known.end);
        Self {
            expected,
            reports: periodic_reports(&filings),
            changes: changes(&filings),
        }
    }

    /// Returns a [`Finding::MissingReport`] for each expected end that no periodic report covers,
    /// in date order. A fiscal year end has the fiscal period `FY`. An end more than 7 days after
    /// the latest periodic report gives no finding, because its report can still be due.
    fn missing_reports(&self, entity: &EntityId) -> Vec<Finding> {
        let Some(latest) = self
            .reports
            .iter()
            .map(|report| report.period_of_report)
            .max()
        else {
            return Vec::new();
        };
        self.expected
            .iter()
            .filter(|expected| i64::from((expected.end - latest).get_days()) <= TOLERANCE_DAYS)
            .filter(|expected| !self.reports.iter().any(|report| report.covers(expected)))
            .filter_map(|expected| {
                let fiscal_period = if expected.is_fiscal_year_end {
                    fiscal_period(0)
                } else {
                    expected.fiscal_period.clone()
                }?;
                Some(Finding::MissingReport {
                    entity: entity.clone(),
                    period_end: expected.end,
                    fiscal_period,
                    reason: self
                        .is_after_fiscal_year_change(expected.end)
                        .then_some(MissingReportReason::FiscalYearChange),
                })
            })
            .collect()
    }

    /// Returns the expected periods of a timeline of `concept`: only the fiscal year ends if the
    /// concept has the cadence [`Cadence::FiscalYearEnd`], none if it has [`Cadence::WhenFiled`],
    /// otherwise every expected period.
    fn expected_for(&self, concept: CanonicalElementKind) -> Vec<&Expected> {
        self.expected
            .iter()
            .filter(|expected| match concept.cadence() {
                Cadence::EveryPeriod => true,
                Cadence::FiscalYearEnd => expected.is_fiscal_year_end,
                Cadence::WhenFiled => false,
            })
            .collect()
    }

    /// Returns the reason of a gap at `expected`. A blocked short key gives
    /// [`GapReason::Conflict`] only to an expected period of 0 quarters. [`GapReason::Conflict`]
    /// wins over [`GapReason::FiscalYearChange`].
    fn reason(&self, expected: &Expected, ends: &Ends) -> Option<GapReason> {
        let end = expected.end;
        if ends
            .blocked
            .iter()
            .chain(ends.blocked_short.iter().filter(|_| expected.quarters == 0))
            .any(|blocked| is_near(*blocked, end))
        {
            return Some(GapReason::Conflict);
        }
        self.is_after_fiscal_year_change(end)
            .then_some(GapReason::FiscalYearChange)
    }

    /// Returns `true` if `end` lies in the 12 months after the latest period of report under an
    /// old fiscal year end.
    fn is_after_fiscal_year_change(&self, end: Date) -> bool {
        self.changes
            .iter()
            .any(|(after, until)| *after < end && end <= *until)
    }
}

/// Places the period of report of each quarterly report in `expected`. A report replaces the
/// expected end within 7 days of it. Without such an end, it replaces the free computed end of its
/// fiscal period in the same fiscal year, and otherwise adds an end. The fiscal year ends are those
/// of `expected`. The reports with an end within 7 days go first, then the others in the order of
/// their periods of report. `latest` is the latest period of report, the limit after the last
/// fiscal year end.
fn place_quarterly_reports(
    expected: &mut Vec<Expected>,
    quarterly: &[&Filing],
    latest: Option<Date>,
) {
    let year_ends: BTreeSet<Date> = expected
        .iter()
        .filter(|known| known.is_fiscal_year_end)
        .map(|known| known.end)
        .collect();
    let mut reports: Vec<(&Filing, Date)> = quarterly
        .iter()
        .filter_map(|filing| Some((*filing, filing.period_of_report?)))
        .collect();
    reports.sort_by_key(|(_, report)| *report);
    let (near, far): (Vec<_>, Vec<_>) = reports
        .into_iter()
        .partition(|(_, report)| expected.iter().any(|known| is_near(known.end, *report)));
    for (filing, report) in near.into_iter().chain(far) {
        let after = year_ends.range(..report).next_back().copied();
        let until = year_ends.range(report..).next().copied().or(latest);
        let index = expected
            .iter()
            .position(|known| is_near(known.end, report))
            .or_else(|| end_of_fiscal_period(expected, filing, after, until));
        match index {
            Some(index) => {
                let known = &mut expected[index];
                known.end = report;
                known.is_covered = true;
                if filing.fiscal_period.is_some() {
                    known.fiscal_period.clone_from(&filing.fiscal_period);
                }
            }
            None => expected.push(Expected {
                end: report,
                fiscal_period: filing.fiscal_period.clone(),
                quarters: QUARTER_LENGTH,
                is_fiscal_year_end: false,
                is_covered: true,
            }),
        }
    }
}

/// Returns the index of the computed end that a quarterly report takes by its fiscal period: the
/// end of the fiscal period `Q1`, `Q2`, or `Q3` of `filing` that lies after the fiscal year end
/// `after` and no later than `until`, and that no quarterly report covers yet. Returns `None` if
/// `filing` names no such fiscal period, or if no such end exists.
fn end_of_fiscal_period(
    expected: &[Expected],
    filing: &Filing,
    after: Option<Date>,
    until: Option<Date>,
) -> Option<usize> {
    let fiscal_period = filing
        .fiscal_period
        .as_ref()
        .filter(|fiscal_period| QUARTERS.contains(&fiscal_period.as_str()))?;
    let until = until?;
    expected.iter().position(|known| {
        !known.is_fiscal_year_end
            && !known.is_covered
            && known.fiscal_period.as_ref() == Some(fiscal_period)
            && after.is_none_or(|after| after < known.end)
            && known.end <= until
    })
}

/// Returns the periodic reports of `filings` with a period of report.
fn periodic_reports(filings: &[&Filing]) -> Vec<PeriodicReport> {
    filings
        .iter()
        .filter_map(|filing| {
            let period_of_report = filing.period_of_report?;
            let is_annual = is_form(&filing.form, &ANNUAL_FORMS);
            let is_quarterly = is_form(&filing.form, &QUARTERLY_FORMS);
            (is_annual || is_quarterly).then(|| PeriodicReport {
                period_of_report,
                covers_fiscal_year_end: is_annual
                    || is_form(&filing.form, &TRANSITION_QUARTERLY_FORMS),
            })
        })
        .collect()
}

/// Returns `true` if the form, without the amendment suffix, is one of `forms`.
pub(super) fn is_form(form: &Form, forms: &[&str]) -> bool {
    let base = form
        .as_str()
        .strip_suffix(Form::AMENDMENT_SUFFIX)
        .unwrap_or(form.as_str());
    forms.contains(&base)
}

/// Returns `true` if a short duration, one of 0 quarters, fills the period of report
/// `period_end` of the entity of `filings`: the period of report of a `10-KT` within 45 days of
/// the previous fiscal year end. `filings` holds the filings of one entity.
pub(super) fn takes_short_duration(filings: &[&Filing], period_end: Date) -> bool {
    let previous = filings
        .iter()
        .filter(|filing| is_form(&filing.form, &ANNUAL_FORMS))
        .filter_map(|filing| filing.period_of_report)
        .filter(|year_end| *year_end < period_end)
        .max();
    year_length(filings, previous, period_end) == 0
}

/// Returns the length in quarters of the fiscal year that ends at `year_end`. A `10-KT` reports a
/// transition period, so its length runs from the previous fiscal year end, rounded as
/// [`Duration::from_dates`] rounds, and limited to 4 quarters. Every other fiscal year, and a
/// `10-KT` with no previous fiscal year end, is 4 quarters.
fn year_length(filings: &[&Filing], previous: Option<Date>, year_end: Date) -> u16 {
    let is_transition = filings.iter().any(|filing| {
        filing.period_of_report == Some(year_end) && is_form(&filing.form, &TRANSITION_ANNUAL_FORMS)
    });
    match previous {
        Some(previous) if is_transition => Duration::from_dates(previous, year_end)
            .map_or(YEAR_LENGTH, |duration| duration.quarters().min(YEAR_LENGTH)),
        _ => YEAR_LENGTH,
    }
}

/// Returns the step in quarters for the span that ends at the fiscal year end `year_end`: 1 if the
/// annual report for that end is a `10-K` or `10-KT` and the entity filed a quarterly report
/// before that end, otherwise 4.
fn step_before(filings: &[&Filing], quarterly: &[&Filing], year_end: Date) -> u16 {
    let is_quarterly = quarterly
        .iter()
        .filter_map(|filing| filing.period_of_report)
        .any(|report| report < year_end);
    step(is_domestic_at(filings, year_end), is_quarterly)
}

/// Returns the step in quarters: 1 if the year closes with a `10-K` or `10-KT` and the entity
/// files quarterly reports, otherwise 4. Each expected period is one step long.
const fn step(is_domestic: bool, is_quarterly: bool) -> u16 {
    if is_domestic && is_quarterly {
        QUARTER_LENGTH
    } else {
        YEAR_LENGTH
    }
}

/// Returns `true` if the annual report for the fiscal year end `year_end` is a `10-K` or `10-KT`.
fn is_domestic_at(filings: &[&Filing], year_end: Date) -> bool {
    filings.iter().any(|filing| {
        filing.period_of_report == Some(year_end) && is_form(&filing.form, &DOMESTIC_ANNUAL_FORMS)
    })
}

/// Returns the expected periods before `year_end`, every `step` quarters back, that lie more than
/// 7 days after `previous`.
fn steps_back(previous: Date, year_end: Date, step: u16) -> Vec<Expected> {
    (1..)
        .map(|count| u32::from(step) * QUARTER_MONTHS * count)
        .map_while(|months| {
            let end = year_end
                .checked_sub(Span::new().try_months(months).ok()?)
                .ok()?;
            (i64::from((end - previous).get_days()) > TOLERANCE_DAYS).then(|| Expected {
                end,
                fiscal_period: fiscal_period(months),
                quarters: step,
                is_fiscal_year_end: months % YEAR_MONTHS == 0,
                is_covered: false,
            })
        })
        .collect()
}

/// Returns the expected periods after the last fiscal year end `last`, every `step` quarters, up
/// to 7 days after the latest period of report.
fn steps_forward(last: Date, latest: Date, step: u16) -> Vec<Expected> {
    (1..)
        .map(|count| u32::from(step) * QUARTER_MONTHS * count)
        .map_while(|months| {
            let end = last
                .checked_add(Span::new().try_months(months).ok()?)
                .ok()?;
            (i64::from((end - latest).get_days()) <= TOLERANCE_DAYS).then(|| Expected {
                end,
                fiscal_period: fiscal_period((YEAR_MONTHS - months % YEAR_MONTHS) % YEAR_MONTHS),
                quarters: step,
                is_fiscal_year_end: months % YEAR_MONTHS == 0,
                is_covered: false,
            })
        })
        .collect()
}

/// Returns the fiscal period that ends `months` before the fiscal year end.
fn fiscal_period(months: u32) -> Option<FiscalPeriod> {
    let index = usize::try_from(months % YEAR_MONTHS / QUARTER_MONTHS).ok()?;
    FiscalPeriod::new(*FISCAL_PERIODS.get(index)?).ok()
}

/// Returns the spans in which the entity changed its fiscal year end. A span runs from the latest
/// period of report under the old year end, exclusive, for 12 months.
///
/// The filings count in the order they were filed, because a filing states the fiscal year end as
/// of its filing date. An amendment does not count, because it can state the end of the year it
/// amends.
fn changes(filings: &[&Filing]) -> Vec<(Date, Date)> {
    let mut filings: Vec<&Filing> = filings
        .iter()
        .copied()
        .filter(|filing| !filing.is_amendment)
        .collect();
    filings.sort_by(|left, right| {
        (left.filed, left.accepted, &left.id).cmp(&(right.filed, right.accepted, &right.id))
    });
    let mut changes = Vec::new();
    let mut current: Option<(&FiscalYearEnd, Option<Date>)> = None;
    for filing in filings {
        let Some(year_end) = filing.company.fiscal_year_end.as_ref() else {
            continue;
        };
        let report = filing.period_of_report;
        current = Some(match current {
            Some((old, latest)) if old.differs_from(year_end) => {
                if let Some(after) = latest {
                    changes.extend(
                        after
                            .checked_add(Span::new().months(YEAR_MONTHS))
                            .ok()
                            .map(|until| (after, until)),
                    );
                }
                (year_end, report)
            }
            Some((_, latest)) => (year_end, latest.max(report)),
            None => (year_end, report),
        });
    }
    changes
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::elements::{DebtMaturityConcept, IncomeStatementConcept, ShareCountConcept};
    use crate::core::finding::PeriodSignal;
    use crate::core::standardized::StandardizedFact;
    use crate::tests::fixtures::sample_fact::{
        apple, date, fact, filing, in_cloud_segment, source, standardized,
    };

    /// Returns a value of `quarters` quarters to `end`. It starts `quarters` times 91.3125 days
    /// before `end`, rounded down.
    fn value(end: Date, quarters: u16) -> StandardizedFact {
        let start = end - Span::new().days(days_of_quarters(quarters));
        let period = Duration::from_dates(start, end)
            .expect("Given a start before the end, the creation should always succeed");
        standardized(Period::Duration(period), "100")
    }

    fn gap(end: Date, fiscal_period: &str, quarters: u16, reason: Option<GapReason>) -> Finding {
        let template = value(end, 1);
        Finding::Gap {
            entity: template.entity,
            concept: template.concept,
            unit: template.unit,
            dimensions: Dimensions::default(),
            period_end: end,
            fiscal_period: Some(FiscalPeriod::new(fiscal_period).expect(
                "Given a hardcoded period without whitespace, the creation should always succeed",
            )),
            quarters,
            reason,
        }
    }

    fn series(facts: Vec<StandardizedFact>, blocked: Vec<SeriesKey>) -> Series {
        Series { facts, blocked }
    }

    /// The filings of a 10-Q filer with the fiscal year end `0930`, from the year 2023 to the
    /// year 2024.
    fn quarterly_filings() -> Vec<Filing> {
        vec![
            filing("10-K", date(2023, 9, 30), "0930"),
            filing("10-Q", date(2023, 12, 30), "0930"),
            filing("10-Q", date(2024, 3, 30), "0930"),
            filing("10-Q", date(2024, 6, 29), "0930"),
            filing("10-K", date(2024, 9, 28), "0930"),
        ]
    }

    /// The filings of a filer that moves its fiscal year end from `1231` to `0630`.
    fn fiscal_year_change_filings() -> Vec<Filing> {
        vec![
            filing("10-K", date(2022, 12, 31), "1231"),
            filing("10-Q", date(2023, 3, 31), "1231"),
            filing("10-KT", date(2023, 6, 30), "0630"),
            filing("10-Q", date(2023, 9, 30), "0630"),
        ]
    }

    fn conflict() -> Finding {
        let filing = source("0000320193-24-000123", date(2024, 11, 1));
        Finding::Conflict {
            entity: value(date(2024, 3, 30), 1).entity,
            key: fact(&filing, "Revenues", "1").key(),
            ranks: vec![1],
            standard_concept: Some(IncomeStatementConcept::Revenue.element()),
        }
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_chronology() {
        implements_auto_traits::<Chronology>();
    }

    #[test]
    fn should_report_gap_when_quarterly_filer_has_no_q2_value() {
        let facts = vec![
            value(date(2023, 9, 30), 4),
            value(date(2023, 12, 30), 1),
            value(date(2024, 6, 29), 1),
            value(date(2024, 9, 28), 4),
        ];
        let filings = quarterly_filings();

        let expected_result = vec![gap(date(2024, 3, 30), "Q2", 1, None)];

        let result =
            check_chronology(series(facts, Vec::new()), &[], &filings, Vec::new()).findings;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_no_gap_when_the_series_carries_a_business_segment() {
        let facts = in_cloud_segment(vec![
            value(date(2023, 9, 30), 4),
            value(date(2023, 12, 30), 1),
            value(date(2024, 6, 29), 1),
            value(date(2024, 9, 28), 4),
        ]);
        let filings = quarterly_filings();

        let expected_result: Vec<Finding> = Vec::new();

        let result =
            check_chronology(series(facts, Vec::new()), &[], &filings, Vec::new()).findings;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_no_gap_when_series_starts_after_the_first_expected_period() {
        let facts = vec![value(date(2024, 6, 29), 1), value(date(2024, 9, 28), 4)];
        let filings = quarterly_filings();

        let expected_result: Vec<Finding> = Vec::new();

        let result =
            check_chronology(series(facts, Vec::new()), &[], &filings, Vec::new()).findings;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_no_gap_when_series_ends_before_the_last_expected_period() {
        let facts = vec![value(date(2023, 9, 30), 4), value(date(2023, 12, 30), 1)];
        let filings = quarterly_filings();

        let expected_result: Vec<Finding> = Vec::new();

        let result =
            check_chronology(series(facts, Vec::new()), &[], &filings, Vec::new()).findings;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_expect_a_fiscal_year_when_annual_filer_skips_a_year() {
        let facts = vec![value(date(2022, 9, 24), 4), value(date(2024, 9, 28), 4)];
        let filings = vec![
            filing("10-K", date(2022, 9, 24), "0930"),
            filing("10-K", date(2024, 9, 28), "0930"),
        ];

        let expected_result = vec![gap(date(2023, 9, 28), "FY", 4, None)];

        let result = gaps_of(check_chronology(
            series(facts, Vec::new()),
            &[],
            &filings,
            Vec::new(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_reason_fiscal_year_change_when_gap_follows_a_new_fiscal_year_end() {
        let facts = vec![
            value(date(2022, 12, 31), 4),
            value(date(2023, 3, 31), 1),
            value(date(2023, 9, 30), 1),
        ];
        let filings = fiscal_year_change_filings();

        let expected_result = vec![gap(
            date(2023, 6, 30),
            "FY",
            2,
            Some(GapReason::FiscalYearChange),
        )];

        let result =
            check_chronology(series(facts, Vec::new()), &[], &filings, Vec::new()).findings;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_no_gap_when_the_deposits_of_a_bank_are_outside_its_cash_for_one_quarter() {
        let facts = [
            (
                date(2023, 9, 30),
                BalanceSheetConcept::InterestBearingDepositsInBanks,
            ),
            (date(2023, 12, 30), BalanceSheetConcept::DepositsOutsideCash),
            (
                date(2024, 3, 30),
                BalanceSheetConcept::InterestBearingDepositsInBanks,
            ),
        ]
        .map(|(end, concept)| StandardizedFact {
            concept: concept.element(),
            ..standardized(Period::Instant { end }, "100")
        })
        .to_vec();
        let filings = quarterly_filings();

        let expected_result = Vec::new();

        let result =
            check_chronology(series(facts, Vec::new()), &[], &filings, Vec::new()).findings;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_deposits_in_banks_when_the_deposits_outside_the_cash_have_a_gap() {
        let facts = [date(2023, 9, 30), date(2024, 3, 30)]
            .map(|end| StandardizedFact {
                concept: BalanceSheetConcept::DepositsOutsideCash.element(),
                ..standardized(Period::Instant { end }, "100")
            })
            .to_vec();
        let filings = quarterly_filings();

        let expected_result = vec![BalanceSheetConcept::InterestBearingDepositsInBanks.element()];

        let result: Vec<CanonicalElementKind> =
            check_chronology(series(facts, Vec::new()), &[], &filings, Vec::new())
                .findings
                .into_iter()
                .filter_map(|finding| match finding {
                    Finding::Gap { concept, .. } => Some(concept),
                    _ => None,
                })
                .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_reason_conflict_when_blocked_period_lies_between_values() {
        let facts = vec![value(date(2023, 9, 30), 4), value(date(2024, 6, 29), 1)];
        let blocked = vec![value(date(2024, 3, 30), 1).series_key()];
        let filings = quarterly_filings();

        let expected_result = vec![
            gap(date(2023, 12, 30), "Q1", 1, None),
            gap(date(2024, 3, 30), "Q2", 1, Some(GapReason::Conflict)),
        ];

        let result = check_chronology(series(facts, blocked), &[], &filings, Vec::new()).findings;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_only_the_conflict_when_blocked_period_lies_at_the_end() {
        let facts = vec![value(date(2023, 9, 30), 4), value(date(2023, 12, 30), 1)];
        let blocked = vec![value(date(2024, 3, 30), 1).series_key()];
        let filings = quarterly_filings();
        let findings = vec![conflict()];

        let expected_result = vec![conflict()];

        let result = check_chronology(series(facts, blocked), &[], &filings, findings).findings;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_reason_conflict_when_blocked_period_lies_in_fiscal_year_change() {
        let facts = vec![
            value(date(2022, 12, 31), 4),
            value(date(2023, 3, 31), 1),
            value(date(2023, 9, 30), 1),
        ];
        let blocked = vec![value(date(2023, 6, 30), 1).series_key()];
        let filings = fiscal_year_change_filings();

        let expected_result = vec![gap(date(2023, 6, 30), "FY", 2, Some(GapReason::Conflict))];

        let result = check_chronology(series(facts, blocked), &[], &filings, Vec::new()).findings;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_overlap_when_two_fiscal_years_overlap() {
        let first = value(date(2022, 12, 31), 4);
        let second = value(date(2023, 6, 30), 4);

        let expected_result = vec![Finding::Overlap {
            first: first.series_key(),
            second: second.series_key(),
        }];

        let result = check_chronology(
            series(vec![first, second], Vec::new()),
            &[],
            &[],
            Vec::new(),
        )
        .findings;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_no_overlap_when_the_series_carries_a_business_segment() {
        let facts = in_cloud_segment(vec![
            value(date(2022, 12, 31), 4),
            value(date(2023, 6, 30), 4),
        ]);

        let expected_result: Vec<Finding> = Vec::new();

        let result = check_chronology(series(facts, Vec::new()), &[], &[], Vec::new()).findings;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_no_overlap_when_52_53_week_years_follow_each_other() {
        let facts = vec![value(date(2023, 9, 30), 4), value(date(2024, 9, 28), 4)];

        let expected_result: Vec<Finding> = Vec::new();

        let result = check_chronology(series(facts, Vec::new()), &[], &[], Vec::new()).findings;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_restatement_when_value_is_restated() {
        let mut restated = value(date(2024, 9, 28), 4);
        restated.restated = true;

        let expected_result = vec![Finding::Restatement {
            key: restated.series_key(),
        }];

        let result =
            check_chronology(series(vec![restated], Vec::new()), &[], &[], Vec::new()).findings;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_no_restatement_when_the_restated_value_carries_a_business_segment() {
        let mut restated = value(date(2024, 9, 28), 4);
        restated.restated = true;
        let facts = in_cloud_segment(vec![restated]);

        let expected_result: Vec<Finding> = Vec::new();

        let result = check_chronology(series(facts, Vec::new()), &[], &[], Vec::new()).findings;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_no_suspicious_period_when_the_value_carries_a_business_segment() {
        let report = filing("10-K", date(2025, 12, 31), "1231");
        // 7,297 quarters before the end of 2024 start in the year 200, as in a real 10-K.
        let mut flagged = value(date(2024, 12, 31), 7297);
        flagged.inputs[0].filing = report.id.clone();
        let facts = in_cloud_segment(vec![flagged]);

        let expected_result: Vec<Finding> = Vec::new();

        let result =
            check_chronology(series(facts, Vec::new()), &[], &[report], Vec::new()).findings;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_amendment_as_its_form_when_form_has_suffix() {
        let form = Form::new("10-K/A")
            .expect("Given a hardcoded form type, the creation should always succeed");

        let expected_result = true;

        let result = is_form(&form, &ANNUAL_FORMS);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_expect_no_quarters_when_filer_files_no_quarterly_report_in_the_year() {
        let facts = vec![
            value(date(2021, 12, 31), 4),
            value(date(2022, 12, 31), 4),
            value(date(2023, 3, 31), 1),
        ];
        let filings = vec![
            filing("20-F", date(2021, 12, 31), "1231"),
            filing("10-K", date(2022, 12, 31), "1231"),
            filing("10-Q", date(2023, 3, 31), "1231"),
        ];

        let expected_result: Vec<Finding> = Vec::new();

        let result =
            check_chronology(series(facts, Vec::new()), &[], &filings, Vec::new()).findings;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_gap_when_quarterly_report_after_the_last_year_end_never_came() {
        let facts = vec![value(date(2024, 9, 28), 4), value(date(2025, 3, 29), 1)];
        let mut filings = quarterly_filings();
        filings.push(filing("10-Q", date(2025, 3, 29), "0930"));

        let expected_result = vec![gap(date(2024, 12, 28), "Q1", 1, None)];

        let result = gaps_of(check_chronology(
            series(facts, Vec::new()),
            &[],
            &filings,
            Vec::new(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_label_gap_by_the_filing_when_quarterly_report_names_its_period() {
        let facts = vec![value(date(2022, 12, 31), 4), value(date(2023, 6, 30), 2)];
        let mut report = filing("10-Q", date(2023, 3, 31), "1231");
        report.fiscal_period = Some(FiscalPeriod::new("Q1").expect(
            "Given a hardcoded period without whitespace, the creation should always succeed",
        ));
        let filings = vec![
            filing("10-K", date(2022, 12, 31), "1231"),
            report,
            filing("10-KT", date(2023, 6, 30), "0630"),
            filing("10-Q", date(2023, 9, 30), "0630"),
        ];

        let expected_result = vec![gap(date(2023, 3, 31), "Q1", 1, None)];

        let result =
            check_chronology(series(facts, Vec::new()), &[], &filings, Vec::new()).findings;

        assert_eq!(result, expected_result);
    }

    /// Returns the `Gap` findings of `chronology`. The filings of a test of the calendar can leave
    /// expected ends without a report, and a quarter that ends 15 days early overlaps the quarter
    /// before it, so such a test reads only gaps.
    fn gaps_of(chronology: Chronology) -> Vec<Finding> {
        chronology
            .findings
            .into_iter()
            .filter(|finding| matches!(finding, Finding::Gap { .. }))
            .collect()
    }

    /// Returns a `10-Q` of the fiscal year end `0930` with the period of report `end` and the
    /// fiscal period `fiscal_period`.
    fn quarterly_report(end: Date, fiscal_period: &str) -> Filing {
        let mut report = filing("10-Q", end, "0930");
        report.fiscal_period = Some(FiscalPeriod::new(fiscal_period).expect(
            "Given a hardcoded period without whitespace, the creation should always succeed",
        ));
        report
    }

    /// The filings of a 10-Q filer with the fiscal year end `0930` whose `Q2` report ends 15 days
    /// before the computed `Q2` end, 2024-03-28.
    fn early_q2_filings() -> Vec<Filing> {
        vec![
            filing("10-K", date(2023, 9, 30), "0930"),
            quarterly_report(date(2023, 12, 28), "Q1"),
            quarterly_report(date(2024, 3, 13), "Q2"),
            quarterly_report(date(2024, 6, 28), "Q3"),
            filing("10-K", date(2024, 9, 28), "0930"),
        ]
    }

    /// The values at each period of report of [`early_q2_filings`].
    fn early_q2_values() -> Vec<StandardizedFact> {
        vec![
            value(date(2023, 9, 30), 4),
            value(date(2023, 12, 28), 1),
            value(date(2024, 3, 13), 1),
            value(date(2024, 6, 28), 1),
            value(date(2024, 9, 28), 4),
        ]
    }

    #[test]
    fn should_report_no_gap_at_the_computed_end_when_q2_report_ends_15_days_before_it() {
        let facts = early_q2_values();
        let filings = early_q2_filings();

        let expected_result: Vec<Finding> = Vec::new();

        let result = gaps_of(check_chronology(
            series(facts, Vec::new()),
            &[],
            &filings,
            Vec::new(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_an_end_of_its_own_when_another_report_already_covers_the_computed_end() {
        let facts = early_q2_values();
        let mut filings = early_q2_filings();
        filings.insert(0, quarterly_report(date(2024, 4, 20), "Q2"));

        let expected_result = vec![gap(date(2024, 4, 20), "Q2", 1, None)];

        let result = gaps_of(check_chronology(
            series(facts, Vec::new()),
            &[],
            &filings,
            Vec::new(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_an_end_of_its_own_when_the_report_has_no_fiscal_period() {
        let facts = early_q2_values();
        let mut filings = early_q2_filings();
        filings[2].fiscal_period = None;

        let expected_result = vec![gap(date(2024, 3, 28), "Q2", 1, None)];

        let result = gaps_of(check_chronology(
            series(facts, Vec::new()),
            &[],
            &filings,
            Vec::new(),
        ));

        assert_eq!(result, expected_result);
    }

    /// The values at each period of report of [`early_q2_filings`] and of the next fiscal year up
    /// to its `Q3`, 2025-06-28, except its `Q2`.
    fn values_without_next_q2() -> Vec<StandardizedFact> {
        vec![
            value(date(2023, 9, 30), 4),
            value(date(2023, 12, 28), 1),
            value(date(2024, 3, 13), 1),
            value(date(2024, 4, 20), 1),
            value(date(2024, 6, 28), 1),
            value(date(2024, 9, 28), 4),
            value(date(2024, 12, 28), 1),
            value(date(2025, 6, 28), 1),
        ]
    }

    #[test]
    fn should_add_an_end_of_its_own_when_the_free_end_of_its_fiscal_period_lies_in_the_next_fiscal_year()
     {
        let facts = values_without_next_q2();
        let mut filings = early_q2_filings();
        filings.push(quarterly_report(date(2024, 4, 20), "Q2"));
        filings.push(quarterly_report(date(2024, 12, 28), "Q1"));
        filings.push(quarterly_report(date(2025, 6, 28), "Q3"));

        let expected_result = vec![gap(date(2025, 3, 28), "Q2", 1, None)];

        let result = gaps_of(check_chronology(
            series(facts, Vec::new()),
            &[],
            &filings,
            Vec::new(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_no_gap_at_the_computed_end_when_q2_report_after_the_last_year_end_ends_before_it()
     {
        let mut facts = values_without_next_q2();
        facts.push(value(date(2025, 3, 13), 1));
        let mut filings = early_q2_filings();
        filings.push(quarterly_report(date(2024, 4, 20), "Q2"));
        filings.push(quarterly_report(date(2024, 12, 28), "Q1"));
        filings.push(quarterly_report(date(2025, 3, 13), "Q2"));
        filings.push(quarterly_report(date(2025, 6, 28), "Q3"));

        let expected_result: Vec<Finding> = Vec::new();

        let result = gaps_of(check_chronology(
            series(facts, Vec::new()),
            &[],
            &filings,
            Vec::new(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_end_of_its_own_fiscal_year_when_the_annual_report_of_that_year_is_missing() {
        let facts = vec![
            value(date(2016, 6, 30), 4),
            value(date(2016, 9, 30), 1),
            value(date(2016, 12, 17), 1),
            value(date(2017, 3, 30), 1),
            value(date(2017, 6, 30), 4),
            value(date(2017, 9, 30), 1),
            value(date(2018, 3, 30), 1),
            value(date(2018, 6, 30), 4),
        ];
        let filings = vec![
            filing("10-K", date(2016, 6, 30), "0630"),
            filing("10-Q", date(2016, 9, 30), "0630"),
            quarterly_report(date(2016, 12, 17), "Q2"),
            filing("10-Q", date(2017, 3, 30), "0630"),
            filing("10-Q", date(2017, 9, 30), "0630"),
            filing("10-Q", date(2018, 3, 30), "0630"),
            filing("10-K", date(2018, 6, 30), "0630"),
        ];

        let expected_result = vec![gap(date(2017, 12, 30), "Q2", 1, None)];

        let result = gaps_of(check_chronology(
            series(facts, Vec::new()),
            &[],
            &filings,
            Vec::new(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_place_the_near_report_first_when_a_far_report_of_the_same_fiscal_period_ends_before_it()
     {
        let mut facts = early_q2_values();
        facts.push(value(date(2024, 3, 10), 1));
        let mut filings = early_q2_filings();
        filings[2] = quarterly_report(date(2024, 3, 10), "Q2");
        filings.push(filing("10-Q", date(2024, 3, 26), "0930"));

        let expected_result = vec![gap(date(2024, 3, 26), "Q2", 1, None)];

        let result = gaps_of(check_chronology(
            series(facts, Vec::new()),
            &[],
            &filings,
            Vec::new(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_place_the_far_reports_in_the_order_of_their_periods_of_report() {
        let facts = early_q2_values();
        let mut filings = early_q2_filings();
        filings.insert(0, filing("10-Q", date(2024, 3, 16), "0930"));

        let expected_result: Vec<Finding> = Vec::new();

        let result = gaps_of(check_chronology(
            series(facts, Vec::new()),
            &[],
            &filings,
            Vec::new(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_ignore_amendment_when_it_states_the_old_fiscal_year_end() {
        let mut amendment = filing("10-K/A", date(2022, 12, 31), "1231");
        amendment.filed = date(2023, 11, 15);
        let mut filings = fiscal_year_change_filings();
        filings.push(amendment);
        let filings: Vec<&Filing> = filings.iter().collect();

        let expected_result = vec![(date(2023, 3, 31), date(2024, 3, 31))];

        let result = changes(&filings);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_no_overlap_when_values_are_instants() {
        let facts = vec![
            standardized(
                Period::Instant {
                    end: date(2024, 9, 28),
                },
                "1",
            ),
            standardized(
                Period::Instant {
                    end: date(2024, 9, 30),
                },
                "1",
            ),
        ];

        let expected_result: Vec<Finding> = Vec::new();

        let result = check_chronology(series(facts, Vec::new()), &[], &[], Vec::new()).findings;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_order_overlaps_then_restatements_then_dedup_findings() {
        let first = value(date(2022, 12, 31), 4);
        let mut second = value(date(2023, 6, 30), 4);
        second.restated = true;
        let findings = vec![conflict()];

        let expected_result = vec![
            Finding::Overlap {
                first: first.series_key(),
                second: second.series_key(),
            },
            Finding::Restatement {
                key: second.series_key(),
            },
            conflict(),
        ];

        let result =
            check_chronology(series(vec![first, second], Vec::new()), &[], &[], findings).findings;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_order_restatements_then_suspicious_periods_then_dedup_findings() {
        let mut restated = value(date(2023, 6, 30), 4);
        restated.restated = true;
        // 7,297 quarters start in the year 200.
        let suspicious = value(date(2024, 12, 31), 7297);
        let findings = vec![conflict()];

        let expected_result = vec![
            Finding::Restatement {
                key: restated.series_key(),
            },
            Finding::SuspiciousPeriod {
                entity: apple(),
                key: suspicious.inputs[0].clone(),
                standard_concept: IncomeStatementConcept::Revenue.element(),
                signals: vec![PeriodSignal::StartBeforeEarliestYear],
                confirmed_by: None,
            },
            conflict(),
        ];

        let result = check_chronology(
            series(vec![restated, suspicious], Vec::new()),
            &[],
            &[],
            findings,
        )
        .findings;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_gaps_when_quarterly_filer_files_no_quarterly_report_for_a_year() {
        let facts = vec![
            value(date(2022, 12, 31), 4),
            value(date(2023, 12, 31), 4),
            value(date(2024, 3, 31), 1),
        ];
        let filings = vec![
            filing("10-Q", date(2022, 3, 31), "1231"),
            filing("10-K", date(2022, 12, 31), "1231"),
            filing("10-K", date(2023, 12, 31), "1231"),
            filing("10-Q", date(2024, 3, 31), "1231"),
        ];

        let expected_result = vec![
            gap(date(2023, 3, 31), "Q1", 1, None),
            gap(date(2023, 6, 30), "Q2", 1, None),
            gap(date(2023, 9, 30), "Q3", 1, None),
        ];

        let result = gaps_of(check_chronology(
            series(facts, Vec::new()),
            &[],
            &filings,
            Vec::new(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_expect_no_quarters_when_filer_moves_from_10_k_to_20_f() {
        let facts = vec![
            value(date(2022, 12, 31), 4),
            value(date(2023, 12, 31), 4),
            value(date(2024, 12, 31), 4),
        ];
        let filings = vec![
            filing("10-K", date(2021, 12, 31), "1231"),
            filing("10-Q", date(2022, 3, 31), "1231"),
            filing("10-K", date(2022, 12, 31), "1231"),
            filing("20-F", date(2023, 12, 31), "1231"),
            filing("20-F", date(2024, 12, 31), "1231"),
        ];

        let expected_result: Vec<Finding> = Vec::new();

        let result = gaps_of(check_chronology(
            series(facts, Vec::new()),
            &[],
            &filings,
            Vec::new(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_expect_no_quarters_after_the_last_year_end_when_last_annual_report_is_a_20_f() {
        let facts = vec![value(date(2023, 12, 31), 4), value(date(2024, 6, 30), 2)];
        let filings = vec![
            filing("10-K", date(2021, 12, 31), "1231"),
            filing("10-Q", date(2022, 3, 31), "1231"),
            filing("10-K", date(2022, 12, 31), "1231"),
            filing("20-F", date(2023, 12, 31), "1231"),
            filing("6-K", date(2024, 6, 30), "1231"),
        ];

        let expected_result: Vec<Finding> = Vec::new();

        let result = gaps_of(check_chronology(
            series(facts, Vec::new()),
            &[],
            &filings,
            Vec::new(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_gap_the_length_of_the_transition_period_when_10_kt_closes_it() {
        let facts = vec![value(date(2022, 12, 31), 4), value(date(2023, 9, 30), 1)];
        let filings = vec![
            filing("10-K", date(2022, 12, 31), "0630"),
            filing("10-KT", date(2023, 6, 30), "0630"),
            filing("10-Q", date(2023, 9, 30), "0630"),
        ];

        let expected_result = vec![gap(date(2023, 6, 30), "FY", 2, None)];

        let result =
            check_chronology(series(facts, Vec::new()), &[], &filings, Vec::new()).findings;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_transition_period_4_quarters_when_10_kt_has_no_previous_year_end() {
        let facts = vec![value(date(2023, 3, 31), 1), value(date(2023, 9, 30), 1)];
        let filings = vec![
            filing("10-Q", date(2023, 3, 31), "0630"),
            filing("10-KT", date(2023, 6, 30), "0630"),
            filing("10-Q", date(2023, 9, 30), "0630"),
        ];

        let expected_result = vec![gap(date(2023, 6, 30), "FY", 4, None)];

        let result =
            check_chronology(series(facts, Vec::new()), &[], &filings, Vec::new()).findings;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_limit_transition_period_to_4_quarters_when_previous_year_end_lies_further_back() {
        let facts = vec![value(date(2021, 12, 31), 4), value(date(2024, 6, 30), 4)];
        let filings = vec![
            filing("10-K", date(2021, 12, 31), "0630"),
            filing("10-KT", date(2023, 6, 30), "0630"),
            filing("10-K", date(2024, 6, 30), "0630"),
        ];

        let expected_result = vec![
            gap(date(2022, 6, 30), "FY", 4, None),
            gap(date(2023, 6, 30), "FY", 4, None),
        ];

        let result = gaps_of(check_chronology(
            series(facts, Vec::new()),
            &[],
            &filings,
            Vec::new(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_transition_period_0_quarters_when_10_kt_ends_a_month_after_the_year_end() {
        let facts = vec![value(date(2022, 12, 31), 4), value(date(2023, 4, 30), 1)];
        let filings = vec![
            filing("10-K", date(2022, 12, 31), "0131"),
            filing("10-KT", date(2023, 1, 31), "0131"),
            filing("10-Q", date(2023, 4, 30), "0131"),
        ];

        let expected_result = vec![gap(date(2023, 1, 31), "FY", 0, None)];

        let result =
            check_chronology(series(facts, Vec::new()), &[], &filings, Vec::new()).findings;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_gap_0_quarters_when_every_value_of_the_timeline_is_an_instant() {
        let facts = vec![
            standardized(
                Period::Instant {
                    end: date(2023, 12, 30),
                },
                "1",
            ),
            standardized(
                Period::Instant {
                    end: date(2024, 6, 29),
                },
                "1",
            ),
        ];
        let filings = quarterly_filings();

        let expected_result = vec![gap(date(2024, 3, 30), "Q2", 0, None)];

        let result =
            check_chronology(series(facts, Vec::new()), &[], &filings, Vec::new()).findings;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_no_gap_when_every_duration_of_the_timeline_rounds_to_0() {
        let facts = vec![value(date(2023, 12, 30), 0), value(date(2024, 6, 29), 0)];
        let filings = quarterly_filings();

        let expected_result: Vec<Finding> = Vec::new();

        let result =
            check_chronology(series(facts, Vec::new()), &[], &filings, Vec::new()).findings;

        assert_eq!(result, expected_result);
    }

    /// Returns a value of the 29 days to `end`, a short duration of 0 quarters.
    fn month(end: Date) -> StandardizedFact {
        let period = Duration::from_dates(end - Span::new().days(29), end)
            .expect("Given a start before the end, the creation should always succeed");
        standardized(Period::Duration(period), "30")
    }

    #[test]
    fn should_report_gap_when_only_a_month_ends_at_an_expected_quarter() {
        let facts = vec![
            value(date(2023, 9, 30), 4),
            value(date(2023, 12, 30), 1),
            month(date(2024, 3, 30)),
            value(date(2024, 6, 29), 1),
            value(date(2024, 9, 28), 4),
        ];
        let filings = quarterly_filings();

        let expected_result = vec![gap(date(2024, 3, 30), "Q2", 1, None)];

        let result =
            check_chronology(series(facts, Vec::new()), &[], &filings, Vec::new()).findings;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_no_reason_conflict_when_a_blocked_month_ends_at_an_expected_quarter() {
        let facts = vec![
            value(date(2023, 9, 30), 4),
            value(date(2023, 12, 30), 1),
            value(date(2024, 6, 29), 1),
            value(date(2024, 9, 28), 4),
        ];
        let blocked = vec![month(date(2024, 3, 30)).series_key()];
        let filings = quarterly_filings();

        let expected_result = vec![gap(date(2024, 3, 30), "Q2", 1, None)];

        let result = check_chronology(series(facts, blocked), &[], &filings, Vec::new()).findings;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fill_a_transition_period_of_0_quarters_when_a_month_ends_at_the_10_kt() {
        let facts = vec![
            value(date(2022, 12, 31), 4),
            month(date(2023, 1, 31)),
            value(date(2023, 4, 30), 1),
        ];
        let filings = vec![
            filing("10-K", date(2022, 12, 31), "0131"),
            filing("10-KT", date(2023, 1, 31), "0131"),
            filing("10-Q", date(2023, 4, 30), "0131"),
        ];

        let expected_result: Vec<Finding> = Vec::new();

        let result =
            check_chronology(series(facts, Vec::new()), &[], &filings, Vec::new()).findings;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_reason_conflict_when_a_blocked_month_ends_at_a_10_kt_of_0_quarters() {
        let facts = vec![value(date(2022, 12, 31), 4), value(date(2023, 4, 30), 1)];
        let blocked = vec![month(date(2023, 1, 31)).series_key()];
        let filings = vec![
            filing("10-K", date(2022, 12, 31), "0131"),
            filing("10-KT", date(2023, 1, 31), "0131"),
            filing("10-Q", date(2023, 4, 30), "0131"),
        ];

        let expected_result = vec![gap(date(2023, 1, 31), "FY", 0, Some(GapReason::Conflict))];

        let result = check_chronology(series(facts, blocked), &[], &filings, Vec::new()).findings;

        assert_eq!(result, expected_result);
    }

    /// Returns the standardized value of `concept` at the instant `end`.
    fn debt_value(concept: DebtMaturityConcept, end: Date) -> StandardizedFact {
        let mut debt = standardized(Period::Instant { end }, "500000000");
        debt.concept = concept.element();
        debt
    }

    /// Returns the gap of `concept` at the instant `end` with the fiscal period `fiscal_period`.
    fn debt_gap(concept: DebtMaturityConcept, end: Date, fiscal_period: &str) -> Finding {
        let template = debt_value(concept, end);
        Finding::Gap {
            entity: template.entity,
            concept: template.concept,
            unit: template.unit,
            dimensions: Dimensions::default(),
            period_end: end,
            fiscal_period: Some(FiscalPeriod::new(fiscal_period).expect(
                "Given a hardcoded period without whitespace, the creation should always succeed",
            )),
            quarters: 0,
            reason: None,
        }
    }

    #[test]
    fn should_report_no_gap_for_a_bucket_when_a_10_q_filer_reports_the_ladder_in_each_10_k() {
        let facts = vec![
            debt_value(DebtMaturityConcept::DebtDueInYearTwo, date(2023, 9, 30)),
            debt_value(DebtMaturityConcept::DebtDueInYearTwo, date(2024, 9, 28)),
        ];
        let filings = quarterly_filings();

        let expected_result: Vec<Finding> = Vec::new();

        let result =
            check_chronology(series(facts, Vec::new()), &[], &filings, Vec::new()).findings;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_no_gap_for_a_count_of_shares_bought_when_two_quarters_have_no_value() {
        let bought = |end| StandardizedFact {
            concept: ShareCountConcept::SharesBoughtBack.element(),
            ..value(end, 1)
        };
        let facts = vec![bought(date(2023, 12, 30)), bought(date(2024, 9, 28))];
        let filings = quarterly_filings();

        let expected_result: Vec<Finding> = Vec::new();

        let result =
            check_chronology(series(facts, Vec::new()), &[], &filings, Vec::new()).findings;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_a_gap_for_each_quarter_of_the_total_when_a_10_q_filer_reports_it_only_in_each_10_k()
     {
        let total = DebtMaturityConcept::LongTermDebtIncludingCurrentMaturities;
        let facts = vec![
            debt_value(total, date(2023, 9, 30)),
            debt_value(total, date(2024, 9, 28)),
        ];
        let filings = quarterly_filings();

        let expected_result = vec![
            debt_gap(total, date(2023, 12, 30), "Q1"),
            debt_gap(total, date(2024, 3, 30), "Q2"),
            debt_gap(total, date(2024, 6, 29), "Q3"),
        ];

        let result =
            check_chronology(series(facts, Vec::new()), &[], &filings, Vec::new()).findings;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_a_gap_for_a_bucket_when_a_fiscal_year_end_between_its_values_has_no_value() {
        let bucket = DebtMaturityConcept::DebtDueInYearOne;
        let facts = vec![
            debt_value(bucket, date(2022, 9, 24)),
            debt_value(bucket, date(2024, 9, 28)),
        ];
        let mut filings = vec![filing("10-K", date(2022, 9, 24), "0930")];
        filings.extend(quarterly_filings());

        let expected_result = vec![debt_gap(bucket, date(2023, 9, 30), "FY")];

        let result =
            check_chronology(series(facts, Vec::new()), &[], &filings, Vec::new()).findings;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_a_gap_for_a_bucket_when_a_20_f_filer_misses_a_fiscal_year_end() {
        let bucket = DebtMaturityConcept::DebtDueInYearOne;
        let facts = vec![
            debt_value(bucket, date(2022, 9, 24)),
            debt_value(bucket, date(2024, 9, 28)),
        ];
        let filings = vec![
            filing("20-F", date(2022, 9, 24), "0930"),
            filing("20-F", date(2024, 9, 28), "0930"),
        ];

        let expected_result = vec![debt_gap(bucket, date(2023, 9, 28), "FY")];

        let result = gaps_of(check_chronology(
            series(facts, Vec::new()),
            &[],
            &filings,
            Vec::new(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_a_gap_for_a_bucket_when_a_10_q_filer_misses_the_fiscal_year_end_after_its_last_10_k()
     {
        // The 10-K for 2024 is missing from the filings, so the calendar steps forward past the
        // year ends 2023 and 2024. The test checks only how the calendar marks those steps.
        let bucket = DebtMaturityConcept::DebtDueInYearOne;
        let facts = vec![
            debt_value(bucket, date(2022, 9, 24)),
            debt_value(bucket, date(2024, 9, 24)),
        ];
        let filings = vec![
            filing("10-K", date(2022, 9, 24), "0930"),
            filing("10-Q", date(2022, 12, 24), "0930"),
            filing("10-Q", date(2024, 12, 24), "0930"),
        ];

        let expected_result = vec![debt_gap(bucket, date(2023, 9, 24), "FY")];

        let result = gaps_of(check_chronology(
            series(facts, Vec::new()),
            &[],
            &filings,
            Vec::new(),
        ));

        assert_eq!(result, expected_result);
    }

    fn missing_report(
        end: Date,
        fiscal_period: &str,
        reason: Option<MissingReportReason>,
    ) -> Finding {
        missing_report_of(apple(), end, fiscal_period, reason)
    }

    fn missing_report_of(
        entity: EntityId,
        end: Date,
        fiscal_period: &str,
        reason: Option<MissingReportReason>,
    ) -> Finding {
        Finding::MissingReport {
            entity,
            period_end: end,
            fiscal_period: FiscalPeriod::new(fiscal_period).expect(
                "Given a hardcoded period without whitespace, the creation should always succeed",
            ),
            reason,
        }
    }

    /// Returns the `MissingReport` findings of `chronology`.
    fn missing_reports_of(chronology: Chronology) -> Vec<Finding> {
        chronology
            .findings
            .into_iter()
            .filter(|finding| matches!(finding, Finding::MissingReport { .. }))
            .collect()
    }

    /// The filings of a 10-Q filer with the fiscal year end `1231` from 2022 to 2024, with no
    /// annual report for 2023. `year_end_form` files the report for 2023-12-31.
    fn filings_without_annual_report_2023(year_end_form: &str) -> Vec<Filing> {
        vec![
            filing("10-K", date(2022, 12, 31), "1231"),
            filing("10-Q", date(2023, 3, 31), "1231"),
            filing("10-Q", date(2023, 6, 30), "1231"),
            filing("10-Q", date(2023, 9, 30), "1231"),
            filing(year_end_form, date(2023, 12, 31), "1231"),
            filing("10-Q", date(2024, 3, 31), "1231"),
            filing("10-Q", date(2024, 6, 30), "1231"),
            filing("10-Q", date(2024, 9, 30), "1231"),
            filing("10-K", date(2024, 12, 31), "1231"),
        ]
    }

    #[test]
    fn should_report_a_missing_report_when_an_entity_with_no_value_skips_an_annual_report() {
        let filings = vec![
            filing("10-K", date(2022, 9, 24), "0930"),
            filing("10-K", date(2024, 9, 28), "0930"),
        ];

        let expected_result = vec![missing_report(date(2023, 9, 28), "FY", None)];

        let result =
            check_chronology(series(Vec::new(), Vec::new()), &[], &filings, Vec::new()).findings;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_a_missing_report_when_a_quarterly_filer_skips_a_10_q() {
        let filings = vec![
            filing("10-K", date(2023, 9, 30), "0930"),
            filing("10-Q", date(2023, 12, 30), "0930"),
            filing("10-Q", date(2024, 6, 29), "0930"),
            filing("10-K", date(2024, 9, 28), "0930"),
        ];

        let expected_result = vec![missing_report(date(2024, 3, 28), "Q2", None)];

        let result = missing_reports_of(check_chronology(
            series(Vec::new(), Vec::new()),
            &[],
            &filings,
            Vec::new(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_a_missing_report_with_fy_when_only_a_10_q_lies_within_7_days_of_a_fiscal_year_end()
     {
        let filings = filings_without_annual_report_2023("10-Q");

        let expected_result = vec![missing_report(date(2023, 12, 31), "FY", None)];

        let result = missing_reports_of(check_chronology(
            series(Vec::new(), Vec::new()),
            &[],
            &filings,
            Vec::new(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_no_missing_report_when_a_10_qt_lies_within_7_days_of_a_fiscal_year_end() {
        let filings = filings_without_annual_report_2023("10-QT");

        let expected_result: Vec<Finding> = Vec::new();

        let result = missing_reports_of(check_chronology(
            series(Vec::new(), Vec::new()),
            &[],
            &filings,
            Vec::new(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_no_missing_report_when_an_amended_annual_report_covers_a_fiscal_year_end() {
        let filings = filings_without_annual_report_2023("10-K/A");

        let expected_result: Vec<Finding> = Vec::new();

        let result = missing_reports_of(check_chronology(
            series(Vec::new(), Vec::new()),
            &[],
            &filings,
            Vec::new(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_expect_quarterly_reports_only_after_the_first_10_q_when_a_filer_moves_from_20_f_to_10_k()
     {
        let filings = vec![
            filing("20-F", date(2020, 12, 31), "1231"),
            filing("10-K", date(2021, 12, 31), "1231"),
            filing("10-Q", date(2022, 3, 31), "1231"),
            filing("10-Q", date(2022, 6, 30), "1231"),
            filing("10-Q", date(2022, 9, 30), "1231"),
            filing("10-K", date(2022, 12, 31), "1231"),
        ];

        let expected_result: Vec<Finding> = Vec::new();

        let result = missing_reports_of(check_chronology(
            series(Vec::new(), Vec::new()),
            &[],
            &filings,
            Vec::new(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_no_missing_report_when_quarterly_reports_take_the_ends_of_their_fiscal_periods()
     {
        let filings = vec![
            filing("10-K", date(2023, 9, 3), "0930"),
            quarterly_report(date(2023, 11, 26), "Q1"),
            quarterly_report(date(2024, 2, 18), "Q2"),
            quarterly_report(date(2024, 5, 12), "Q3"),
            filing("10-K", date(2024, 9, 1), "0930"),
        ];

        let expected_result: Vec<Finding> = Vec::new();

        let result = missing_reports_of(check_chronology(
            series(Vec::new(), Vec::new()),
            &[],
            &filings,
            Vec::new(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_reason_fiscal_year_change_when_a_filer_changes_its_fiscal_year_end_without_a_transition_report()
     {
        let filings = vec![
            filing("10-K", date(2022, 12, 31), "1231"),
            filing("10-Q", date(2023, 3, 31), "1231"),
            filing("10-K", date(2023, 9, 30), "0930"),
        ];

        let expected_result = vec![missing_report(
            date(2023, 6, 30),
            "Q3",
            Some(MissingReportReason::FiscalYearChange),
        )];

        let result = missing_reports_of(check_chronology(
            series(Vec::new(), Vec::new()),
            &[],
            &filings,
            Vec::new(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_missing_reports_after_gaps_and_before_restatements() {
        let mut restated = value(date(2024, 9, 28), 4);
        restated.restated = true;
        let facts = vec![value(date(2022, 9, 24), 4), restated.clone()];
        let filings = vec![
            filing("10-K", date(2022, 9, 24), "0930"),
            filing("10-K", date(2024, 9, 28), "0930"),
        ];

        let expected_result = vec![
            gap(date(2023, 9, 28), "FY", 4, None),
            missing_report(date(2023, 9, 28), "FY", None),
            Finding::Restatement {
                key: restated.series_key(),
            },
        ];

        let result =
            check_chronology(series(facts, Vec::new()), &[], &filings, Vec::new()).findings;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_no_missing_report_when_a_6_k_lies_after_the_latest_annual_report() {
        let filings = vec![
            filing("20-F", date(2023, 12, 31), "1231"),
            filing("6-K", date(2025, 1, 3), "1231"),
        ];

        let expected_result: Vec<Finding> = Vec::new();

        let result = missing_reports_of(check_chronology(
            series(Vec::new(), Vec::new()),
            &[],
            &filings,
            Vec::new(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_a_missing_report_when_a_20_f_filer_skips_a_year() {
        let filings = vec![
            filing("20-F", date(2021, 12, 31), "1231"),
            filing("20-F", date(2023, 12, 31), "1231"),
        ];

        let expected_result = vec![missing_report(date(2022, 12, 31), "FY", None)];

        let result = missing_reports_of(check_chronology(
            series(Vec::new(), Vec::new()),
            &[],
            &filings,
            Vec::new(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_no_missing_report_when_a_10_q_without_fiscal_period_ends_7_days_after_the_expected_end()
     {
        let filings = vec![
            filing("10-K", date(2023, 9, 30), "0930"),
            filing("10-Q", date(2023, 12, 30), "0930"),
            filing("10-Q", date(2024, 4, 4), "0930"),
            filing("10-Q", date(2024, 6, 29), "0930"),
            filing("10-K", date(2024, 9, 28), "0930"),
        ];

        let expected_result: Vec<Finding> = Vec::new();

        let result = missing_reports_of(check_chronology(
            series(Vec::new(), Vec::new()),
            &[],
            &filings,
            Vec::new(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_a_missing_report_when_a_10_q_without_fiscal_period_ends_8_days_after_the_expected_end()
     {
        let filings = vec![
            filing("10-K", date(2023, 9, 30), "0930"),
            filing("10-Q", date(2023, 12, 30), "0930"),
            filing("10-Q", date(2024, 4, 5), "0930"),
            filing("10-Q", date(2024, 6, 29), "0930"),
            filing("10-K", date(2024, 9, 28), "0930"),
        ];

        let expected_result = vec![missing_report(date(2024, 3, 28), "Q2", None)];

        let result = missing_reports_of(check_chronology(
            series(Vec::new(), Vec::new()),
            &[],
            &filings,
            Vec::new(),
        ));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_report_the_missing_reports_of_each_entity_in_the_order_of_the_entities() {
        let microsoft = EntityId::new("cik", "0000789019")
            .expect("Given a hardcoded scheme and ID, the creation should always succeed");
        let mut filings = vec![
            filing("10-K", date(2021, 6, 30), "0630"),
            filing("10-K", date(2023, 6, 30), "0630"),
        ];
        for filing in &mut filings {
            filing.entity = microsoft.clone();
        }
        filings.extend([
            filing("10-K", date(2022, 9, 24), "0930"),
            filing("10-K", date(2024, 9, 28), "0930"),
        ]);

        let expected_result = vec![
            missing_report(date(2023, 9, 28), "FY", None),
            missing_report_of(microsoft, date(2022, 6, 30), "FY", None),
        ];

        let result = missing_reports_of(check_chronology(
            series(Vec::new(), Vec::new()),
            &[],
            &filings,
            Vec::new(),
        ));

        assert_eq!(result, expected_result);
    }
}

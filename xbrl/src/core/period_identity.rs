//! # Period Identity
//!
//! Provides [`derive_q4`], the period identity `core/period/q4-from-fy@2`: the fourth quarter is the
//! fiscal year less the first nine months.

use std::collections::BTreeSet;
use std::str::FromStr;

use jiff::civil::Date;

use super::candidate::{Candidate, CandidateValue, SeriesKey};
use super::confidence::Confidence;
use super::dedup::{Coverage, Series, drop_weaker_newer, filing_order, numbers_agree, standardize};
use super::fact::FilingSource;
use super::period::{Duration, Period};
use super::rule::RuleId;
use super::standardized::StandardizedFact;

/// The ID of the rule that derives the fourth quarter from the fiscal year.
pub const Q4_FROM_FY: &str = "core/period/q4-from-fy@2";

/// The length of a fiscal year, in quarters.
pub(super) const YEAR_LENGTH: u16 = 4;

/// The length of the year to date at the end of the third quarter, in quarters.
pub(super) const NINE_MONTHS_LENGTH: u16 = 3;

/// The length of the derived fourth quarter, in quarters.
pub(super) const QUARTER_LENGTH: u16 = 1;

/// The days from start to end under which a fiscal year is short: 51 weeks. A 52-53 week year
/// spans 363 or 370 days, and a calendar year 364 or 365.
const SHORT_YEAR_DAYS: i64 = 357;

/// Applies `core/period/q4-from-fy@2` to the series of one entity after
/// `core/dedup/newest-filing@1`, and returns the derived facts.
///
/// For each fiscal year value, the rule looks for the nine-month value of the same concept and
/// unit, whose end lies one quarter before the end of the year. The year must end 47 to
/// 137 days after the nine-month end, so that the fourth quarter rounds to one quarter. If
/// several nine-month values fit, the rule takes the latest end. The two periods must have the same
/// exact start. The fourth quarter is the year less the nine months. It runs
/// from the day after the nine-month end to the year end.
///
/// `candidates` holds the candidates that `series` comes from. A later annual report can restate the
/// year and leave the nine months as they are, for example for a discontinued operation. The newest
/// two values then have different bases. So if a later annual report changed the year and the nine
/// months did not change, the rule takes the year as originally filed. An amendment of the original
/// report counts as original. In every other case the rule takes the newest year. The four quarters
/// can then differ in total from the restated year.
///
/// If no filing reports the year without a later year, the rule takes the newest year. It also does
/// so if the original year has another scope than the nine months, or if no filing reported the nine
/// months by then. The fourth quarter can then mix two bases.
///
/// The two inputs must cover the same: both are filed totals, both a narrow part or a line total, both a parts
/// total, or both confirmed values (see [`newest_filing`](super::dedup::newest_filing)). Nine months that report none of
/// the line fit every year, but they never replace newer nine months. A pretax income of the alias rule and one of a
/// proven part do not fit, because the standard element of the part leaves out the income of equity method investments.
/// A net income of the parent of the alias rule and one that replaces a filed total do not fit, because the filed one can hold
/// the net income of all owners. If the two do not fit, the rule takes the
/// newest other nine months that fit the year. If no filing reports them, it takes the newest year that
/// fits the nine months. Without such a year, it derives nothing.
///
/// The rule reads only fiscal year values without dimensions, in one currency, such as `USD`.
/// Per-share values, share counts, and ratios do not add over periods. The rule derives nothing for a fourth quarter that the
/// series already holds or that a conflict blocks.
///
/// The rule derives nothing from a short year, a year that spans under 357 days, because its fourth
/// quarter is not the year less nine months. A first fiscal year from inception and a transition
/// period are such years.
///
/// The confidence is [`Confidence::Derived`], or the weaker confidence of an input. The fact has
/// `restated` if an input has it. An original year has no `restated`. The fact carries the release
/// of the fiscal year value that the rule took, and the scope of the inputs. If the two inputs
/// differ in scope, the rule derives nothing, because the difference of two scopes is a value of
/// neither. No finding reports such a quarter, and the gap check does not see it, because the
/// fiscal year value fills its end.
#[must_use]
pub fn derive_q4(series: &Series, candidates: &[Candidate]) -> Vec<StandardizedFact> {
    let known: BTreeSet<SeriesKey> = series
        .facts
        .iter()
        .map(StandardizedFact::series_key)
        .chain(series.blocked.iter().cloned())
        .collect();
    series
        .facts
        .iter()
        .filter(|year| {
            year.dimensions.is_empty()
                && year.unit.is_currency()
                && year.period.quarters() == YEAR_LENGTH
        })
        .filter(|year| !is_short_year(year))
        .filter_map(|year| {
            let mut key = year.series_key();
            key.quarters = QUARTER_LENGTH;
            if known.contains(&key) {
                return None;
            }
            series
                .facts
                .iter()
                .filter_map(|nine_months| fourth_quarter(year, nine_months))
                .max_by_key(|(quarter, _)| quarter.start())
                .and_then(|(quarter, nine_months)| {
                    let original = original_year(year, nine_months, candidates);
                    let year = original.as_ref().unwrap_or(year);
                    let (year, nine_months) = fitting_pair(year, nine_months, candidates)?;
                    (nine_months.scope == year.scope)
                        .then(|| subtract(&year, &nine_months, quarter))
                })
        })
        .collect()
}

/// Returns the year as originally filed if only the year changed after that filing, or `None` if the
/// newest `year` counts.
///
/// The original year is the newest value from a filing that reports no later year. So an
/// amendment of the annual report corrects it, and the next annual report does not. If every filing
/// with the year reports a later year, there is no original year, and the result is `None`. The nine months
/// changed if their newest value disagrees with the newest value known at the filing of the original
/// year. If no filing reported them by then, their basis is unknown, and the result is `None`. An
/// original year with another scope than `nine_months` also gives `None`.
fn original_year(
    year: &StandardizedFact,
    nine_months: &StandardizedFact,
    candidates: &[Candidate],
) -> Option<StandardizedFact> {
    if !year.restated {
        return None;
    }
    let years = standing_reports_of(year, candidates);
    let original = years
        .iter()
        .rfind(|report| !reports_later_year(&report.source, year, candidates))?;
    if agree(original, years.last()?) {
        return None;
    }
    let nine_month_reports = standing_reports_of(nine_months, candidates);
    let known = nine_month_reports
        .iter()
        .rfind(|report| filing_order(&report.source, &original.source).is_le())?;
    if !agree(known, nine_month_reports.last()?) {
        return None;
    }
    standardize(&[original]).filter(|original| original.scope == nine_months.scope)
}

/// Returns a year and nine months that fit, or `None` if no filing gives such a pair.
///
/// [`Coverage::can_subtract`] says which values fit. If the two do not fit, the newest nine months that fit `year`
/// replace `nine_months`. A zero of a statement without the line never replaces newer nine months, because these have a
/// value. If no filing gives such nine months, the newest year that fits `nine_months` replaces `year`. The new value
/// has `restated` if an older value that fits differs. If a conflict blocks the newest value that fits, no older value
/// counts.
fn fitting_pair(
    year: &StandardizedFact,
    nine_months: &StandardizedFact,
    candidates: &[Candidate],
) -> Option<(StandardizedFact, StandardizedFact)> {
    let coverage = |fact: &StandardizedFact| Coverage::of(&fact.rule);
    let newest = |fact: &StandardizedFact, is_match: &dyn Fn(Coverage) -> bool| {
        let mut reports = candidates_of(fact, candidates);
        reports.retain(|report| is_match(Coverage::of(&report.rule)));
        standardize(&reports)
    };
    if coverage(year).can_subtract(coverage(nine_months)) {
        return Some((year.clone(), nine_months.clone()));
    }
    newest(nine_months, &|earlier| {
        coverage(year).can_subtract(earlier) && !earlier.is_none_reported()
    })
    .map(|nine_months| (year.clone(), nine_months))
    .or_else(|| {
        newest(year, &|later| later.can_subtract(coverage(nine_months)))
            .map(|year| (year, nine_months.clone()))
    })
}

/// Returns `true` if the filing `source` reports a year of the concept of `year` that ends later.
fn reports_later_year(
    source: &FilingSource,
    year: &StandardizedFact,
    candidates: &[Candidate],
) -> bool {
    candidates.iter().any(|candidate| {
        candidate.source.filing == source.filing
            && candidate.concept == year.concept
            && candidate.entity == year.entity
            && matches!(&candidate.period, Period::Duration(duration)
                if duration.quarters() == YEAR_LENGTH && duration.end() > year.period.end())
    })
}

/// Returns the candidates that report a value for the series and the exact period of `fact`, from
/// the oldest filing to the newest. The list leaves out the newer candidates that give way to a filed
/// total, as in `core/dedup/newest-filing@1`.
fn standing_reports_of<'a>(
    fact: &StandardizedFact,
    candidates: &'a [Candidate],
) -> Vec<&'a Candidate> {
    let mut reports = candidates_of(fact, candidates);
    drop_weaker_newer(&mut reports);
    reports.retain(|report| is_reported(report));
    reports
}

/// Returns the candidates of the series and the exact period of `fact`, blocked ones included, from
/// the oldest filing to the newest.
fn candidates_of<'a>(fact: &StandardizedFact, candidates: &'a [Candidate]) -> Vec<&'a Candidate> {
    let mut found: Vec<&Candidate> = candidates
        .iter()
        .filter(|candidate| {
            candidate.concept == fact.concept
                && candidate.period == fact.period
                && candidate.entity == fact.entity
                && candidate.unit == fact.unit
                && candidate.dimensions == fact.dimensions
        })
        .collect();
    found.sort_by(|left, right| filing_order(&left.source, &right.source));
    found
}

const fn is_reported(candidate: &Candidate) -> bool {
    matches!(candidate.value, CandidateValue::Reported { .. })
}

/// Returns `true` if both candidates report a value and the values agree, as
/// `core/dedup/newest-filing@1` compares them.
fn agree(left: &Candidate, right: &Candidate) -> bool {
    match (&left.value, &right.value) {
        (
            CandidateValue::Reported {
                value: left_value,
                decimals: left_decimals,
                ..
            },
            CandidateValue::Reported {
                value: right_value,
                decimals: right_decimals,
                ..
            },
        ) => numbers_agree(left_value, *left_decimals, right_value, *right_decimals),
        _ => false,
    }
}

/// Returns `true` if `year` spans under 357 days.
fn is_short_year(year: &StandardizedFact) -> bool {
    match year.period {
        Period::Duration(period) => is_short_span(period.start(), period.end()),
        Period::Instant { .. } => false,
    }
}

/// Returns `true` if the span from `start` to `end` lasts under 357 days.
fn is_short_span(start: Date, end: Date) -> bool {
    i64::from((end - start).get_days()) < SHORT_YEAR_DAYS
}

/// Returns the fourth quarter between `nine_months` and `year`, or `None` if `nine_months` is not
/// the first nine months of `year`.
fn fourth_quarter<'a>(
    year: &StandardizedFact,
    nine_months: &'a StandardizedFact,
) -> Option<(Duration, &'a StandardizedFact)> {
    let (Period::Duration(year_period), Period::Duration(nine_months_period)) =
        (year.period, nine_months.period)
    else {
        return None;
    };
    let same_series = nine_months.entity == year.entity
        && nine_months.concept == year.concept
        && nine_months.unit == year.unit
        && nine_months.dimensions == year.dimensions;
    let same_start = year_period.start() == nine_months_period.start();
    if !same_series || !same_start || nine_months_period.quarters() != NINE_MONTHS_LENGTH {
        return None;
    }
    let start = nine_months_period.end().tomorrow().ok()?;
    let quarter = Duration::from_dates(start, year_period.end()).ok()?;
    (quarter.quarters() == QUARTER_LENGTH).then_some((quarter, nine_months))
}

fn subtract(
    year: &StandardizedFact,
    nine_months: &StandardizedFact,
    quarter: Duration,
) -> StandardizedFact {
    let mut inputs = year.inputs.clone();
    inputs.extend(nine_months.inputs.iter().cloned());
    StandardizedFact {
        entity: year.entity.clone(),
        concept: year.concept,
        period: Period::Duration(quarter),
        unit: year.unit.clone(),
        dimensions: year.dimensions.clone(),
        value: &year.value - &nine_months.value,
        confidence: Confidence::Derived
            .max(year.confidence)
            .max(nine_months.confidence),
        rule: q4_rule(),
        release: year.release.clone(),
        inputs,
        restated: year.restated || nine_months.restated,
        scope: year.scope,
    }
}

fn q4_rule() -> RuleId {
    RuleId::from_str(Q4_FROM_FY).expect(
        "Given the hardcoded rule ID in the documented form, the parse should always succeed",
    )
}

#[cfg(test)]
mod tests {
    use bigdecimal::BigDecimal;
    use jiff::civil::Date;
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::dedup::newest_filing;
    use crate::core::elements::{IncomeStatementConcept, ShareCountConcept};
    use crate::core::fact::Dimensions;
    use crate::core::filing::FilingId;
    use crate::core::scope::Scope;
    use crate::core::unit::Unit;
    use crate::tests::fixtures::sample_fact::{
        candidate, date, in_cloud_segment, source, standardized,
    };

    fn span(start: Date, end: Date) -> Period {
        Period::Duration(
            Duration::from_dates(start, end)
                .expect("Given an end after the start, the creation should always succeed"),
        )
    }

    fn fiscal_year() -> Period {
        span(date(2023, 10, 1), date(2024, 9, 28))
    }

    fn nine_months() -> Period {
        span(date(2023, 10, 1), date(2024, 6, 29))
    }

    fn fourth_quarter() -> Period {
        span(date(2024, 6, 30), date(2024, 9, 28))
    }

    fn series(facts: Vec<StandardizedFact>) -> Series {
        Series {
            facts,
            blocked: Vec::new(),
        }
    }

    fn summary(facts: Vec<StandardizedFact>) -> Vec<(Period, BigDecimal, Confidence, String)> {
        facts
            .into_iter()
            .map(|fact| {
                (
                    fact.period,
                    fact.value,
                    fact.confidence,
                    fact.rule.to_string(),
                )
            })
            .collect()
    }

    #[test]
    fn should_derive_the_fourth_quarter_when_the_year_and_nine_months_are_known() {
        let facts = series(vec![
            standardized(fiscal_year(), "391035000000"),
            standardized(nine_months(), "296105000000"),
        ]);

        let expected_result = vec![(
            fourth_quarter(),
            BigDecimal::from(94_930_000_000_i64),
            Confidence::Derived,
            "core/period/q4-from-fy@2".to_string(),
        )];

        let result = summary(derive_q4(&facts, &[]));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_nothing_when_the_year_is_a_short_year_of_eleven_months() {
        let facts = series(vec![
            standardized(span(date(2023, 2, 1), date(2023, 12, 31)), "330000000"),
            standardized(span(date(2023, 2, 1), date(2023, 10, 31)), "270000000"),
        ]);

        let expected_result: Vec<StandardizedFact> = Vec::new();

        let result = derive_q4(&facts, &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_the_fourth_quarter_when_the_year_has_53_weeks() {
        let facts = series(vec![
            standardized(span(date(2022, 9, 25), date(2023, 9, 30)), "383285000000"),
            standardized(span(date(2022, 9, 25), date(2023, 7, 1)), "293787000000"),
        ]);

        let expected_result = vec![BigDecimal::from(89_498_000_000_i64)];

        let result: Vec<BigDecimal> = derive_q4(&facts, &[])
            .into_iter()
            .map(|fact| fact.value)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_the_fourth_quarter_when_the_year_spans_357_days() {
        let facts = series(vec![
            standardized(span(date(2023, 1, 1), date(2023, 12, 24)), "400000000"),
            standardized(span(date(2023, 1, 1), date(2023, 9, 30)), "300000000"),
        ]);

        let expected_result = vec![BigDecimal::from(100_000_000_i64)];

        let result: Vec<BigDecimal> = derive_q4(&facts, &[])
            .into_iter()
            .map(|fact| fact.value)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_nothing_when_the_year_spans_356_days() {
        let facts = series(vec![
            standardized(span(date(2023, 1, 1), date(2023, 12, 23)), "400000000"),
            standardized(span(date(2023, 1, 1), date(2023, 9, 30)), "300000000"),
        ]);

        let expected_result: Vec<StandardizedFact> = Vec::new();

        let result = derive_q4(&facts, &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_join_the_inputs_of_the_year_and_the_nine_months_when_deriving() {
        let year = standardized(fiscal_year(), "391035000000");
        let first_nine_months = standardized(nine_months(), "296105000000");
        let year_key = year.inputs[0].clone();
        let nine_months_key = first_nine_months.inputs[0].clone();
        let facts = series(vec![year, first_nine_months]);

        let expected_result = vec![vec![year_key, nine_months_key]];

        let result: Vec<_> = derive_q4(&facts, &[])
            .into_iter()
            .map(|fact| fact.inputs)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_nothing_when_the_unit_is_per_share() {
        let mut year = standardized(fiscal_year(), "6.11");
        let mut first_nine_months = standardized(nine_months(), "4.47");
        let per_share = Unit::from_str("USD/shares").expect(
            "Given a hardcoded unit with one measure per side, the parse should always succeed",
        );
        year.unit = per_share.clone();
        first_nine_months.unit = per_share;
        let facts = series(vec![year, first_nine_months]);

        let expected_result: Vec<StandardizedFact> = Vec::new();

        let result = derive_q4(&facts, &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_nothing_when_the_unit_is_shares() {
        let mut year = standardized(fiscal_year(), "15000000000");
        let mut first_nine_months = standardized(nine_months(), "15100000000");
        let shares = Unit::from_str("shares")
            .expect("Given a hardcoded unit with one measure, the parse should always succeed");
        year.unit = shares.clone();
        first_nine_months.unit = shares;
        year.concept = ShareCountConcept::SharesBoughtBack.element();
        first_nine_months.concept = ShareCountConcept::SharesBoughtBack.element();
        let facts = series(vec![year, first_nine_months]);

        let expected_result: Vec<StandardizedFact> = Vec::new();

        let result = derive_q4(&facts, &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_mark_the_fourth_quarter_restated_when_an_input_is_restated() {
        let year = standardized(fiscal_year(), "391035000000");
        let mut first_nine_months = standardized(nine_months(), "296105000000");
        first_nine_months.restated = true;
        let facts = series(vec![year, first_nine_months]);

        let expected_result = vec![true];

        let result: Vec<bool> = derive_q4(&facts, &[])
            .into_iter()
            .map(|fact| fact.restated)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_carry_the_scope_of_the_inputs_when_both_carry_the_same_scope() {
        let mut year = standardized(fiscal_year(), "391035000000");
        year.scope = Some(Scope::ExcludesRestrictedCash);
        let mut first_nine_months = standardized(nine_months(), "296105000000");
        first_nine_months.scope = Some(Scope::ExcludesRestrictedCash);
        let facts = series(vec![year, first_nine_months]);

        let expected_result = vec![Some(Scope::ExcludesRestrictedCash)];

        let result: Vec<Option<Scope>> = derive_q4(&facts, &[])
            .into_iter()
            .map(|fact| fact.scope)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_nothing_when_only_the_year_carries_a_scope() {
        let mut year = standardized(fiscal_year(), "391035000000");
        year.scope = Some(Scope::ExcludesRestrictedCash);
        let first_nine_months = standardized(nine_months(), "296105000000");
        let facts = series(vec![year, first_nine_months]);

        let expected_result: Vec<Option<Scope>> = Vec::new();

        let result: Vec<Option<Scope>> = derive_q4(&facts, &[])
            .into_iter()
            .map(|fact| fact.scope)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_nothing_when_only_the_nine_months_carry_a_scope() {
        let year = standardized(fiscal_year(), "391035000000");
        let mut first_nine_months = standardized(nine_months(), "296105000000");
        first_nine_months.scope = Some(Scope::ExcludesRestrictedCash);
        let facts = series(vec![year, first_nine_months]);

        let expected_result: Vec<Option<Scope>> = Vec::new();

        let result: Vec<Option<Scope>> = derive_q4(&facts, &[])
            .into_iter()
            .map(|fact| fact.scope)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_weaker_confidence_when_an_input_is_computed() {
        let mut year = standardized(fiscal_year(), "391035000000");
        year.confidence = Confidence::Computed;
        let first_nine_months = standardized(nine_months(), "296105000000");
        let facts = series(vec![year, first_nine_months]);

        let expected_result = vec![Confidence::Computed];

        let result: Vec<Confidence> = derive_q4(&facts, &[])
            .into_iter()
            .map(|fact| fact.confidence)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_nothing_when_the_series_holds_the_fourth_quarter() {
        let facts = series(vec![
            standardized(fiscal_year(), "391035000000"),
            standardized(nine_months(), "296105000000"),
            standardized(fourth_quarter(), "94930000000"),
        ]);

        let expected_result: Vec<StandardizedFact> = Vec::new();

        let result = derive_q4(&facts, &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_nothing_when_a_conflict_blocks_the_fourth_quarter() {
        let blocked = standardized(fourth_quarter(), "94930000000").series_key();
        let facts = Series {
            facts: vec![
                standardized(fiscal_year(), "391035000000"),
                standardized(nine_months(), "296105000000"),
            ],
            blocked: vec![blocked],
        };

        let expected_result: Vec<StandardizedFact> = Vec::new();

        let result = derive_q4(&facts, &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_nothing_when_the_nine_months_start_in_another_fiscal_year() {
        let facts = series(vec![
            standardized(fiscal_year(), "391035000000"),
            standardized(span(date(2023, 9, 24), date(2024, 6, 29)), "296105000000"),
        ]);

        let expected_result: Vec<StandardizedFact> = Vec::new();

        let result = derive_q4(&facts, &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_nothing_when_the_year_is_an_instant() {
        let facts = series(vec![
            standardized(
                Period::Instant {
                    end: date(2024, 9, 28),
                },
                "391035000000",
            ),
            standardized(nine_months(), "296105000000"),
        ]);

        let expected_result: Vec<StandardizedFact> = Vec::new();

        let result = derive_q4(&facts, &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_nothing_when_the_nine_months_are_another_concept() {
        let mut first_nine_months = standardized(nine_months(), "296105000000");
        first_nine_months.concept = IncomeStatementConcept::CostOfRevenue.element();
        let facts = series(vec![
            standardized(fiscal_year(), "391035000000"),
            first_nine_months,
        ]);

        let expected_result: Vec<StandardizedFact> = Vec::new();

        let result = derive_q4(&facts, &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_nothing_when_the_nine_months_have_another_unit() {
        let mut first_nine_months = standardized(nine_months(), "296105000000");
        first_nine_months.unit = Unit::from_str("EUR")
            .expect("Given a hardcoded unit with one measure, the parse should always succeed");
        let facts = series(vec![
            standardized(fiscal_year(), "391035000000"),
            first_nine_months,
        ]);

        let expected_result: Vec<StandardizedFact> = Vec::new();

        let result = derive_q4(&facts, &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_nothing_when_the_fiscal_year_value_carries_a_business_segment() {
        let facts = series(in_cloud_segment(vec![
            standardized(fiscal_year(), "391035000000"),
            standardized(nine_months(), "296105000000"),
        ]));

        let expected_result: Vec<StandardizedFact> = Vec::new();

        let result = derive_q4(&facts, &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_nothing_when_the_nine_months_have_other_dimensions() {
        let mut first_nine_months = standardized(nine_months(), "296105000000");
        first_nine_months.dimensions =
            Dimensions::new([("StatementGeographicalAxis", "AmericasSegmentMember")])
                .expect("Given one hardcoded axis and member, the creation should always succeed");
        let facts = series(vec![
            standardized(fiscal_year(), "391035000000"),
            first_nine_months,
        ]);

        let expected_result: Vec<StandardizedFact> = Vec::new();

        let result = derive_q4(&facts, &[]);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_latest_nine_month_end_when_two_nine_month_values_fit() {
        let facts = series(vec![
            standardized(fiscal_year(), "391035000000"),
            standardized(span(date(2023, 10, 1), date(2024, 6, 1)), "250000000000"),
            standardized(nine_months(), "296105000000"),
        ]);

        let expected_result = vec![BigDecimal::from(94_930_000_000_i64)];

        let result: Vec<BigDecimal> = derive_q4(&facts, &[])
            .into_iter()
            .map(|fact| fact.value)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_mark_the_fourth_quarter_restated_when_the_year_is_restated() {
        let mut year = standardized(fiscal_year(), "391035000000");
        year.restated = true;
        let facts = series(vec![year, standardized(nine_months(), "296105000000")]);

        let expected_result = vec![true];

        let result: Vec<bool> = derive_q4(&facts, &[])
            .into_iter()
            .map(|fact| fact.restated)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_weaker_confidence_when_the_nine_months_are_computed() {
        let mut first_nine_months = standardized(nine_months(), "296105000000");
        first_nine_months.confidence = Confidence::Computed;
        let facts = series(vec![
            standardized(fiscal_year(), "391035000000"),
            first_nine_months,
        ]);

        let expected_result = vec![Confidence::Computed];

        let result: Vec<Confidence> = derive_q4(&facts, &[])
            .into_iter()
            .map(|fact| fact.confidence)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_the_fourth_quarter_when_the_year_ends_137_days_after_the_nine_months() {
        let facts = series(vec![
            standardized(span(date(2023, 9, 25), date(2024, 9, 28)), "391035000000"),
            standardized(span(date(2023, 9, 25), date(2024, 5, 14)), "296105000000"),
        ]);

        let expected_result = vec![BigDecimal::from(94_930_000_000_i64)];

        let result: Vec<BigDecimal> = derive_q4(&facts, &[])
            .into_iter()
            .map(|fact| fact.value)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_nothing_when_the_year_ends_138_days_after_the_nine_months() {
        let facts = series(vec![
            standardized(span(date(2023, 9, 25), date(2024, 9, 28)), "391035000000"),
            standardized(span(date(2023, 9, 25), date(2024, 5, 13)), "296105000000"),
        ]);

        let expected_result: Vec<StandardizedFact> = Vec::new();

        let result = derive_q4(&facts, &[]);

        assert_eq!(result, expected_result);
    }

    /// Returns the candidate of the year of Dollar Tree to 2023-01-28 from `filing`.
    fn dollar_tree_year(filing: &FilingSource, value: &str) -> Candidate {
        Candidate {
            period: span(date(2022, 1, 30), date(2023, 1, 28)),
            ..candidate(filing, value)
        }
    }

    /// Returns the candidate of the year of Dollar Tree to 2024-02-03 from `filing`.
    fn dollar_tree_next_year(filing: &FilingSource, value: &str) -> Candidate {
        Candidate {
            period: span(date(2023, 1, 29), date(2024, 2, 3)),
            ..candidate(filing, value)
        }
    }

    /// Returns the candidate of the nine months of Dollar Tree to 2022-10-29 from `filing`.
    fn dollar_tree_nine_months(filing: &FilingSource, value: &str) -> Candidate {
        Candidate {
            period: span(date(2022, 1, 30), date(2022, 10, 29)),
            ..candidate(filing, value)
        }
    }

    /// Returns the 10-Q of Dollar Tree for the third quarter of fiscal year 2022.
    fn first_quarterly_report() -> FilingSource {
        source("0000935703-22-000073", date(2022, 11, 22))
    }

    /// Returns the 10-K of Dollar Tree for fiscal year 2022.
    fn first_annual_report() -> FilingSource {
        source("0000935703-23-000016", date(2023, 3, 10))
    }

    /// Returns the 10-Q of Dollar Tree for the third quarter of fiscal year 2023.
    fn later_quarterly_report() -> FilingSource {
        source("0000935703-23-000063", date(2023, 11, 29))
    }

    /// Returns the 10-K of Dollar Tree for fiscal year 2024.
    fn later_annual_report() -> FilingSource {
        source("0000935703-25-000015", date(2025, 3, 26))
    }

    /// Returns the candidates of Dollar Tree as filed. The 10-K of 2025 restates the year to
    /// 15,411.5M, and no filing restates the nine months.
    fn dollar_tree_as_filed() -> Vec<Candidate> {
        vec![
            dollar_tree_nine_months(&first_quarterly_report(), "20611000000"),
            dollar_tree_year(&first_annual_report(), "28331700000"),
            dollar_tree_nine_months(&later_quarterly_report(), "20611000000"),
            dollar_tree_year(&later_annual_report(), "15411500000"),
            dollar_tree_next_year(&later_annual_report(), "16770000000"),
        ]
    }

    /// Returns the values that [`derive_q4`] gives for the newest filings of `candidates`.
    fn fourth_quarter_values(candidates: &[Candidate]) -> Vec<BigDecimal> {
        derive_q4(&newest_filing(candidates), candidates)
            .into_iter()
            .map(|fact| fact.value)
            .collect()
    }

    #[test]
    fn should_take_the_year_as_originally_filed_when_only_the_year_changed() {
        let candidates = dollar_tree_as_filed();

        let expected_result = vec![BigDecimal::from(7_720_700_000_i64)];

        let result = fourth_quarter_values(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_newest_values_when_only_the_nine_months_changed() {
        let candidates = vec![
            dollar_tree_nine_months(&first_quarterly_report(), "20611000000"),
            dollar_tree_year(&first_annual_report(), "28331700000"),
            dollar_tree_nine_months(&later_quarterly_report(), "20000000000"),
        ];

        let expected_result = vec![BigDecimal::from(8_331_700_000_i64)];

        let result = fourth_quarter_values(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_newest_values_when_the_year_and_the_nine_months_changed() {
        let candidates = vec![
            dollar_tree_nine_months(&first_quarterly_report(), "20611000000"),
            dollar_tree_year(&first_annual_report(), "28331700000"),
            dollar_tree_nine_months(&later_quarterly_report(), "11000000000"),
            dollar_tree_year(&later_annual_report(), "15411500000"),
            dollar_tree_next_year(&later_annual_report(), "16770000000"),
        ];

        let expected_result = vec![BigDecimal::from(4_411_500_000_i64)];

        let result = fourth_quarter_values(&candidates);

        assert_eq!(result, expected_result);
    }

    /// Returns `candidate` with the rule of a narrow part.
    fn as_narrow_part(candidate: Candidate) -> Candidate {
        Candidate {
            rule: RuleId::from_str("us-gaap/narrow-part/revenue@1").expect(
                "Given a hardcoded rule ID in the documented form, the parse should always succeed",
            ),
            ..candidate
        }
    }

    #[test]
    fn should_take_the_original_year_when_a_newer_narrow_part_of_the_nine_months_gives_way() {
        let last_quarterly_report = source("0000935703-25-000090", date(2025, 12, 3));
        let mut candidates = dollar_tree_as_filed();
        candidates.push(as_narrow_part(dollar_tree_nine_months(
            &last_quarterly_report,
            "11000000000",
        )));

        let expected_result = vec![BigDecimal::from(7_720_700_000_i64)];

        let result = fourth_quarter_values(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_nine_months_of_the_kind_of_the_year_when_the_year_is_a_narrow_part() {
        let candidates = vec![
            dollar_tree_nine_months(&first_quarterly_report(), "460000000"),
            as_narrow_part(dollar_tree_year(&first_annual_report(), "167000000")),
            as_narrow_part(dollar_tree_nine_months(
                &later_quarterly_report(),
                "125000000",
            )),
        ];

        let expected_result = vec![BigDecimal::from(42_000_000)];

        let result = fourth_quarter_values(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_nothing_when_the_year_is_a_parts_total_and_the_nine_months_a_line_total() {
        let nine_months = dollar_tree_nine_months(&first_quarterly_report(), "460000000");
        let year = dollar_tree_year(&first_annual_report(), "621000000");
        let candidates = vec![
            with_rule(nine_months, "us-gaap/total/capital-expenditures@1"),
            with_rule(year, "us-gaap/parts-total/capital-expenditures@1"),
        ];

        let expected_result: Vec<BigDecimal> = Vec::new();

        let result = fourth_quarter_values(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_year_of_the_kind_of_the_nine_months_when_they_are_only_a_narrow_part() {
        let candidates = vec![
            as_narrow_part(dollar_tree_nine_months(
                &first_quarterly_report(),
                "125000000",
            )),
            dollar_tree_year(&first_annual_report(), "621000000"),
            as_narrow_part(dollar_tree_year(&later_annual_report(), "167000000")),
        ];

        let expected_result = vec![BigDecimal::from(42_000_000)];

        let result = fourth_quarter_values(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_original_year_when_a_blocked_year_precedes_a_narrow_part() {
        let earlier_quarterly_report = source("0000935703-22-000070", date(2022, 11, 21));
        let blocked_year = Candidate {
            value: CandidateValue::Blocked,
            ..dollar_tree_year(&later_quarterly_report(), "0")
        };
        let candidates = vec![
            as_narrow_part(dollar_tree_nine_months(
                &earlier_quarterly_report,
                "125000000",
            )),
            dollar_tree_nine_months(&first_quarterly_report(), "460000000"),
            dollar_tree_year(&first_annual_report(), "621000000"),
            blocked_year,
            as_narrow_part(dollar_tree_year(&later_annual_report(), "167000000")),
            dollar_tree_next_year(&later_annual_report(), "700000000"),
        ];

        let expected_result = vec![BigDecimal::from(161_000_000)];

        let result = fourth_quarter_values(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_nothing_when_only_the_year_is_a_line_total_of_revenue() {
        let line_total_year = Candidate {
            rule: RuleId::from_str("us-gaap/total/revenue@1").expect(
                "Given a hardcoded rule ID in the documented form, the parse should always succeed",
            ),
            ..dollar_tree_year(&first_annual_report(), "167000000")
        };
        let candidates = vec![
            dollar_tree_nine_months(&first_quarterly_report(), "460000000"),
            line_total_year,
        ];

        let expected_result: Vec<BigDecimal> = Vec::new();

        let result = fourth_quarter_values(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_nothing_when_a_conflict_blocks_the_newest_nine_months_of_the_kind_of_the_year()
    {
        let earliest_quarterly_report = source("0000935703-22-000068", date(2022, 11, 18));
        let earlier_quarterly_report = source("0000935703-22-000070", date(2022, 11, 21));
        let blocked_nine_months = Candidate {
            value: CandidateValue::Blocked,
            ..as_narrow_part(dollar_tree_nine_months(&earlier_quarterly_report, "0"))
        };
        let candidates = vec![
            as_narrow_part(dollar_tree_nine_months(
                &earliest_quarterly_report,
                "125000000",
            )),
            blocked_nine_months,
            dollar_tree_nine_months(&first_quarterly_report(), "460000000"),
            as_narrow_part(dollar_tree_year(&first_annual_report(), "167000000")),
        ];

        let expected_result: Vec<BigDecimal> = Vec::new();

        let result = fourth_quarter_values(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_mark_the_quarter_as_restated_when_the_replacing_nine_months_changed() {
        let earlier_quarterly_report = source("0000935703-22-000070", date(2022, 11, 21));
        let candidates = vec![
            as_narrow_part(dollar_tree_nine_months(
                &earlier_quarterly_report,
                "120000000",
            )),
            dollar_tree_nine_months(&first_quarterly_report(), "460000000"),
            as_narrow_part(dollar_tree_year(&first_annual_report(), "167000000")),
            as_narrow_part(dollar_tree_nine_months(
                &later_quarterly_report(),
                "125000000",
            )),
        ];

        let expected_result = vec![true];

        let result: Vec<bool> = derive_q4(&newest_filing(&candidates), &candidates)
            .into_iter()
            .map(|fact| fact.restated)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_nothing_when_no_filing_gives_the_year_and_the_nine_months_of_fitting_kinds() {
        let candidates = vec![
            dollar_tree_nine_months(&first_quarterly_report(), "460000000"),
            as_narrow_part(dollar_tree_year(&first_annual_report(), "167000000")),
        ];

        let expected_result: Vec<BigDecimal> = Vec::new();

        let result = fourth_quarter_values(&candidates);

        assert_eq!(result, expected_result);
    }

    fn with_rule(candidate: Candidate, rule: &str) -> Candidate {
        Candidate {
            rule: RuleId::from_str(rule).expect(
                "Given a hardcoded rule ID in the documented form, the parse should always succeed",
            ),
            ..candidate
        }
    }

    #[test]
    fn should_derive_no_pretax_income_when_only_the_nine_months_leave_the_equity_income_out() {
        let candidates = vec![
            with_rule(
                dollar_tree_nine_months(&first_quarterly_report(), "67000000"),
                "us-gaap/proven-part/pretax-income@2",
            ),
            with_rule(
                dollar_tree_year(&first_annual_report(), "100000000"),
                "us-gaap/alias/pretax-income@1",
            ),
        ];

        let expected_result: Vec<BigDecimal> = Vec::new();

        let result = fourth_quarter_values(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_no_pretax_income_when_the_nine_months_leave_the_equity_income_out_of_a_reversed_year()
     {
        let candidates = vec![
            with_rule(
                dollar_tree_nine_months(&first_quarterly_report(), "67000000"),
                "us-gaap/proven-part/pretax-income@2",
            ),
            with_rule(
                dollar_tree_year(&first_annual_report(), "100000000"),
                "us-gaap/reversed-sign/pretax-income@1",
            ),
        ];

        let expected_result: Vec<BigDecimal> = Vec::new();

        let result = fourth_quarter_values(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_no_net_income_of_the_parent_when_only_the_nine_months_replace_the_filed_total()
    {
        let candidates = vec![
            with_rule(
                dollar_tree_nine_months(&first_quarterly_report(), "67000000"),
                "us-gaap/replaced-total/net-income-attributable-to-parent@1",
            ),
            with_rule(
                dollar_tree_year(&first_annual_report(), "100000000"),
                "us-gaap/alias/net-income-attributable-to-parent@1",
            ),
        ];

        let expected_result: Vec<BigDecimal> = Vec::new();

        let result = fourth_quarter_values(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_the_net_income_of_the_parent_when_both_values_replace_the_filed_total() {
        let candidates = vec![
            with_rule(
                dollar_tree_nine_months(&first_quarterly_report(), "67000000"),
                "us-gaap/replaced-total/net-income-attributable-to-parent@1",
            ),
            with_rule(
                dollar_tree_year(&first_annual_report(), "100000000"),
                "us-gaap/replaced-total/net-income-attributable-to-parent@1",
            ),
        ];

        let expected_result: Vec<BigDecimal> = vec![BigDecimal::from(33_000_000)];

        let result = fourth_quarter_values(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_the_net_income_of_the_parent_when_the_nine_months_fill_a_gap() {
        let candidates = vec![
            with_rule(
                dollar_tree_nine_months(&first_quarterly_report(), "67000000"),
                "us-gaap/proven-part/net-income-attributable-to-parent@1",
            ),
            with_rule(
                dollar_tree_year(&first_annual_report(), "100000000"),
                "us-gaap/alias/net-income-attributable-to-parent@1",
            ),
        ];

        let expected_result: Vec<BigDecimal> = vec![BigDecimal::from(33_000_000)];

        let result = fourth_quarter_values(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_the_quarter_when_the_nine_months_report_none_of_the_line() {
        let candidates = vec![
            with_rule(
                dollar_tree_nine_months(&first_quarterly_report(), "0"),
                "us-gaap/none-reported/capital-expenditures@1",
            ),
            dollar_tree_year(&first_annual_report(), "167000000"),
        ];

        let expected_result = vec![BigDecimal::from(167_000_000)];

        let result = fourth_quarter_values(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_the_quarter_when_filed_sums_confirm_values_of_two_kinds() {
        let candidates = vec![
            with_rule(
                dollar_tree_nine_months(&first_quarterly_report(), "120000000"),
                "us-gaap/confirmed-total/capital-expenditures@1",
            ),
            with_rule(
                dollar_tree_year(&first_annual_report(), "167000000"),
                "us-gaap/filed-sum/capital-expenditures@1",
            ),
        ];

        let expected_result = vec![BigDecimal::from(47_000_000)];

        let result = fourth_quarter_values(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_the_quarter_when_a_filed_sum_confirms_only_one_value_of_a_kind() {
        let candidates = vec![
            with_rule(
                dollar_tree_nine_months(&first_quarterly_report(), "120000000"),
                "us-gaap/confirmed-total/capital-expenditures@1",
            ),
            with_rule(
                dollar_tree_year(&first_annual_report(), "167000000"),
                "us-gaap/total/capital-expenditures@1",
            ),
        ];

        let expected_result = vec![BigDecimal::from(47_000_000)];

        let result = fourth_quarter_values(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_nothing_when_only_older_nine_months_report_none_of_the_line() {
        let newer_nine_months = Candidate {
            source: first_annual_report(),
            ..dollar_tree_nine_months(&first_quarterly_report(), "120000000")
        };
        let candidates = vec![
            with_rule(
                dollar_tree_nine_months(&first_quarterly_report(), "0"),
                "us-gaap/none-reported/capital-expenditures@1",
            ),
            with_rule(newer_nine_months, "us-gaap/total/capital-expenditures@1"),
            dollar_tree_year(&first_annual_report(), "167000000"),
        ];

        let expected_result: Vec<BigDecimal> = Vec::new();

        let result = fourth_quarter_values(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_nothing_when_only_the_year_reports_none_of_the_line() {
        let candidates = vec![
            dollar_tree_nine_months(&first_quarterly_report(), "460000000"),
            with_rule(
                dollar_tree_year(&first_annual_report(), "0"),
                "us-gaap/none-reported/capital-expenditures@1",
            ),
        ];

        let expected_result: Vec<BigDecimal> = Vec::new();

        let result = fourth_quarter_values(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_derive_nothing_when_only_older_nine_months_report_none_of_the_line_like_the_year() {
        let candidates = vec![
            with_rule(
                dollar_tree_nine_months(&first_quarterly_report(), "0"),
                "us-gaap/none-reported/capital-expenditures@1",
            ),
            with_rule(
                dollar_tree_year(&first_annual_report(), "0"),
                "us-gaap/none-reported/capital-expenditures@1",
            ),
            dollar_tree_nine_months(&later_quarterly_report(), "460000000"),
        ];

        let expected_result: Vec<BigDecimal> = Vec::new();

        let result = fourth_quarter_values(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_newest_values_when_no_value_changed() {
        let candidates = vec![
            dollar_tree_nine_months(&first_quarterly_report(), "20611000000"),
            dollar_tree_year(&first_annual_report(), "28331700000"),
            dollar_tree_nine_months(&later_quarterly_report(), "20611000000"),
            dollar_tree_year(&later_annual_report(), "28331700000"),
        ];

        let expected_result = vec![BigDecimal::from(7_720_700_000_i64)];

        let result = fourth_quarter_values(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_original_year_when_the_nine_months_changed_only_before_it() {
        let mut candidates = dollar_tree_as_filed();
        candidates.push(dollar_tree_nine_months(
            &source("0000935703-22-000050", date(2022, 11, 1)),
            "19000000000",
        ));

        let expected_result = vec![BigDecimal::from(7_720_700_000_i64)];

        let result = fourth_quarter_values(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_newest_year_when_the_nine_months_were_filed_only_after_the_original_year() {
        let candidates = vec![
            dollar_tree_year(&first_annual_report(), "28331700000"),
            dollar_tree_nine_months(&later_quarterly_report(), "11000000000"),
            dollar_tree_year(&later_annual_report(), "15411500000"),
            dollar_tree_next_year(&later_annual_report(), "16770000000"),
        ];

        let expected_result = vec![BigDecimal::from(4_411_500_000_i64)];

        let result = fourth_quarter_values(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_corrected_year_when_an_amendment_corrects_the_annual_report() {
        let amendment = source("0000935703-23-000020", date(2023, 4, 10));
        let candidates = vec![
            dollar_tree_nine_months(&first_quarterly_report(), "20611000000"),
            dollar_tree_year(&first_annual_report(), "28331700"),
            dollar_tree_year(&amendment, "28331700000"),
        ];

        let expected_result = vec![BigDecimal::from(7_720_700_000_i64)];

        let result = fourth_quarter_values(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_corrected_year_when_a_later_annual_report_restates_an_amended_year() {
        let amendment = source("0000935703-23-000020", date(2023, 4, 10));
        let mut candidates = dollar_tree_as_filed();
        candidates[1] = dollar_tree_year(&first_annual_report(), "28331700");
        candidates.push(dollar_tree_year(&amendment, "28331700000"));

        let expected_result = vec![BigDecimal::from(7_720_700_000_i64)];

        let result = fourth_quarter_values(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_newest_filing_when_a_later_annual_report_restores_the_original_value() {
        let last_annual_report = source("0000935703-26-000015", date(2026, 3, 26));
        let mut candidates = dollar_tree_as_filed();
        candidates.push(dollar_tree_year(&last_annual_report, "28331700000"));
        candidates.push(dollar_tree_next_year(&last_annual_report, "30000000000"));

        let expected_result = vec![last_annual_report.filing, later_quarterly_report().filing];

        let result: Vec<FilingId> = derive_q4(&newest_filing(&candidates), &candidates)
            .into_iter()
            .flat_map(|fact| fact.inputs)
            .map(|input| input.filing)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_newest_year_when_every_filing_of_the_year_reports_a_later_year() {
        let amendment = source("0000935703-25-000020", date(2025, 4, 10));
        let candidates = vec![
            dollar_tree_nine_months(&later_quarterly_report(), "20611000000"),
            dollar_tree_year(&later_annual_report(), "28331700"),
            dollar_tree_next_year(&later_annual_report(), "16770000000"),
            dollar_tree_year(&amendment, "28331700000"),
            dollar_tree_next_year(&amendment, "16770000000"),
        ];

        let expected_result = vec![BigDecimal::from(7_720_700_000_i64)];

        let result = fourth_quarter_values(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_newest_year_when_the_original_year_has_another_scope() {
        let mut candidates = dollar_tree_as_filed();
        candidates[1].scope = Some(Scope::ExcludesRestrictedCash);

        let expected_result = vec![BigDecimal::from(-5_199_500_000_i64)];

        let result = fourth_quarter_values(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_original_filing_of_the_year_in_the_inputs_when_only_the_year_changed() {
        let candidates = dollar_tree_as_filed();

        let expected_result = vec![
            first_annual_report().filing,
            later_quarterly_report().filing,
        ];

        let result: Vec<FilingId> = derive_q4(&newest_filing(&candidates), &candidates)
            .into_iter()
            .flat_map(|fact| fact.inputs)
            .map(|input| input.filing)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_mark_the_fourth_quarter_restated_when_it_takes_the_year_as_originally_filed() {
        let candidates = dollar_tree_as_filed();

        let expected_result = vec![false];

        let result: Vec<bool> = derive_q4(&newest_filing(&candidates), &candidates)
            .into_iter()
            .map(|fact| fact.restated)
            .collect();

        assert_eq!(result, expected_result);
    }
}

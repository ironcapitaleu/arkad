//! # Restored Year
//!
//! Provides [`with_restored_years`], which gives the amount of a full year the dates of the year, if the
//! filing gives it only the dates of the fourth quarter.
//!
//! An annual report can show some lines of the year only with the dates of its last three months. Another
//! line of the same report can show the error: it has the same amount with the dates of the quarter and with
//! the dates of the year. That line also gives the dates of the year.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use bigdecimal::Signed;
use jiff::civil::Date;

use super::candidate::Candidate;
use super::dedup::numbers_agree;
use super::filing::{EntityId, FilingId};
use super::period::{Duration, Period};
use super::period_identity::YEAR_LENGTH;
use super::year_as_quarter::{
    Amount, Flows, Line, ONE_DIRECTION, amount_of, are_first_nine_months, exceeds_rounding,
    is_amount, line_of,
};

/// Returns `candidates` with the dates of the year for each amount of a year that has only the dates of the
/// fourth quarter.
///
/// A quarter gets the dates of the year if all of these hold:
///
/// - Another amount of money of the same filing holds the amount of the year in the same quarter, as
///   [`without_years_as_quarters`](super::year_as_quarter::without_years_as_quarters) proves. The same filing
///   gives that line the same amount with the dates of the year. An amount per share proves nothing here.
/// - No amount of money and no amount per share of the filing gives the quarter another amount than the year.
///   Such a line shows that the filing also reports the quarter.
/// - The line is an amount of money with one direction, such as a revenue or a cost.
/// - No filing gives a value of the year for the line. A year that a conflict blocks counts as a value.
/// - A filing reports the first nine months of the line, and the quarter is larger than each value of them.
///
/// The last test keeps a line that has only the amount of the quarter, because three months seldom hold more
/// than the nine months before them.
///
/// The inputs of the candidate still name the filed fact with the dates of the quarter.
#[must_use]
pub fn with_restored_years(candidates: &[Candidate]) -> Cow<'_, [Candidate]> {
    let flows = Flows::new(candidates);
    let years = misdated_years(candidates, &flows);
    let filed = filed_years(candidates);
    let year_of = |candidate: &Candidate| {
        years
            .get(&report_of(candidate)?)
            .copied()
            .flatten()
            .filter(|year| !filed.contains(&(line_of(candidate), year.end())))
            .filter(|year| exceeds_the_nine_months(candidate, *year, &flows))
    };
    if !candidates
        .iter()
        .any(|candidate| year_of(candidate).is_some())
    {
        return Cow::Borrowed(candidates);
    }
    let restored = candidates
        .iter()
        .map(|candidate| {
            let mut restored = candidate.clone();
            if let Some(year) = year_of(candidate) {
                restored.period = Period::Duration(year);
            }
            restored
        })
        .collect();
    Cow::Owned(restored)
}

/// The filing, the entity, and the period of an amount.
type Report<'a> = (&'a FilingId, &'a EntityId, Duration);

/// Returns the report of `candidate`, or `None` for an instant and for a value that a conflict blocks.
fn report_of(candidate: &Candidate) -> Option<Report<'_>> {
    amount_of(candidate).map(|amount| (&candidate.source.filing, &candidate.entity, amount.period))
}

/// Returns the year behind each quarter that a filing gives the amounts of the year.
///
/// The value is `None` if an amount of the filing gives the quarter another number than the year.
fn misdated_years<'a>(
    candidates: &'a [Candidate],
    flows: &Flows<'_>,
) -> BTreeMap<Report<'a>, Option<Duration>> {
    let mut filed: BTreeMap<_, Vec<Amount<'_>>> = BTreeMap::new();
    for candidate in candidates {
        if let Some(amount) = amount_of(candidate) {
            let line = (&candidate.source.filing, line_of(candidate));
            filed.entry(line).or_default().push(amount);
        }
    }
    let mut years = BTreeMap::new();
    for candidate in candidates {
        let (Some(report), Some(quarter)) = (report_of(candidate), amount_of(candidate)) else {
            continue;
        };
        let year = filed
            .get(&(&candidate.source.filing, line_of(candidate)))
            .into_iter()
            .flatten()
            .find(|amount| {
                amount.period.quarters() == YEAR_LENGTH
                    && amount.period.end() == quarter.period.end()
            });
        let Some(year) = year else { continue };
        let is_same = numbers_agree(year.value, year.decimals, quarter.value, quarter.decimals);
        if !is_same && is_amount(&candidate.unit) {
            years.insert(report, None);
        } else if is_same && candidate.unit.is_currency() && flows.hold_the_year_of(candidate) {
            years.entry(report).or_insert(Some(year.period));
        }
    }
    years
}

/// Returns the line and the end of each year that a filing gives. A conflict can block its value.
fn filed_years(candidates: &[Candidate]) -> BTreeSet<(Line<'_>, Date)> {
    candidates
        .iter()
        .filter_map(|candidate| match candidate.period {
            Period::Duration(period) if period.quarters() == YEAR_LENGTH => {
                Some((line_of(candidate), period.end()))
            }
            _ => None,
        })
        .collect()
}

/// Returns `true` if `candidate` is an amount of money with one direction, and it is larger than each value
/// of the first nine months of `year`.
fn exceeds_the_nine_months(candidate: &Candidate, year: Duration, flows: &Flows<'_>) -> bool {
    let Some(quarter) = amount_of(candidate) else {
        return false;
    };
    let amounts = flows.of(&line_of(candidate));
    let mut nine_months = amounts
        .iter()
        .filter(|amount| are_first_nine_months(amount.period, year))
        .peekable();
    candidate.unit.is_currency()
        && ONE_DIRECTION.contains(&candidate.concept)
        && nine_months.peek().is_some()
        && nine_months.all(|earlier| {
            let rest = quarter.value - earlier.value;
            rest.is_negative() == earlier.value.is_negative()
                && exceeds_rounding(&rest, [&quarter, &quarter, earlier])
                && exceeds_rounding(earlier.value, [&quarter, &quarter, earlier])
        })
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use jiff::civil::date;
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::candidate::CandidateValue;
    use crate::core::elements::{CanonicalElementKind, IncomeStatementConcept, PerShareConcept};
    use crate::core::fact::{Decimals, Dimensions};
    use crate::core::unit::Unit;
    use crate::tests::fixtures::sample_fact::{candidate, source};

    const REVENUE: CanonicalElementKind = IncomeStatementConcept::Revenue.element();
    const PRETAX_INCOME: CanonicalElementKind = IncomeStatementConcept::PretaxIncome.element();
    const EARNINGS_PER_SHARE: CanonicalElementKind =
        PerShareConcept::EarningsPerShareBasic.element();
    const NET_INCOME: CanonicalElementKind = IncomeStatementConcept::NetIncome.element();

    const NINE_MONTHS: (Date, Date) = (date(2025, 1, 4), date(2025, 10, 3));
    const YEAR: (Date, Date) = (date(2025, 1, 4), date(2026, 1, 2));
    const LAST_QUARTER: (Date, Date) = (date(2025, 10, 4), date(2026, 1, 2));

    /// A concept, its dates, and its amount.
    type Row = (CanonicalElementKind, (Date, Date), &'static str);

    /// The values of `L3Harris` for 2025 in millions of USD. The first two rows are from the last quarterly
    /// report, and the others are from the annual report.
    const L3HARRIS: [Row; 5] = [
        (REVENUE, NINE_MONTHS, "16217"),
        (PRETAX_INCOME, NINE_MONTHS, "1550"),
        (REVENUE, LAST_QUARTER, "21865"),
        (PRETAX_INCOME, LAST_QUARTER, "1932"),
        (PRETAX_INCOME, YEAR, "1932"),
    ];

    /// Returns one candidate per row. The rows of the nine months are from the quarterly report, and the
    /// other rows are from the annual report.
    fn candidates_of(rows: &[Row]) -> Vec<Candidate> {
        let quarterly = source("0000202058-25-000173", date(2025, 10, 30));
        let annual = source("0000202058-26-000015", date(2026, 2, 12));
        rows.iter()
            .map(|(concept, dates, amount)| {
                let filing = if *dates == NINE_MONTHS {
                    &quarterly
                } else {
                    &annual
                };
                let row = candidate(filing, amount);
                let CandidateValue::Reported {
                    value, confidence, ..
                } = row.value
                else {
                    panic!("Given an amount, the fixture should report a value");
                };
                Candidate {
                    concept: *concept,
                    period: Period::Duration(
                        Duration::from_dates(dates.0, dates.1)
                            .expect("Given a start before the end, the creation should succeed"),
                    ),
                    value: CandidateValue::Reported {
                        value,
                        decimals: Some(Decimals::Finite(0)),
                        confidence,
                    },
                    ..row
                }
            })
            .collect()
    }

    /// Returns the dimensions of one segment.
    fn segment() -> Dimensions {
        Dimensions::new([("BusinessSegments", "SpaceAndMissionSystems")])
            .expect("Given one hardcoded pair, the creation should always succeed")
    }

    /// Returns the unit of an amount per share.
    fn per_share() -> Unit {
        Unit::from_str("USD/shares")
            .expect("Given a hardcoded unit, the parse should always succeed")
    }

    /// Returns the length in quarters of each value of `concept`.
    fn quarters_of(concept: CanonicalElementKind, candidates: &[Candidate]) -> Vec<u16> {
        candidates
            .iter()
            .filter(|candidate| candidate.concept == concept)
            .map(|candidate| candidate.period.quarters())
            .collect()
    }

    #[test]
    fn should_give_the_revenue_the_dates_of_the_year_when_another_line_shows_the_error() {
        let candidates = candidates_of(&L3HARRIS);

        let expected_result = vec![3, 4];

        let result = quarters_of(REVENUE, &with_restored_years(&candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_dates_when_no_other_line_shows_the_error() {
        let candidates = candidates_of(&L3HARRIS[..3]);

        let expected_result = vec![3, 1];

        let result = quarters_of(REVENUE, &with_restored_years(&candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_dates_when_another_line_of_the_filing_gives_the_quarter() {
        let mut rows = L3HARRIS.to_vec();
        rows.push((NET_INCOME, LAST_QUARTER, "300"));
        rows.push((NET_INCOME, YEAR, "1606"));
        let candidates = candidates_of(&rows);

        let expected_result = vec![3, 1];

        let result = quarters_of(REVENUE, &with_restored_years(&candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_dates_when_the_quarter_is_lower_than_the_nine_months() {
        let mut rows = L3HARRIS;
        rows[2].2 = "5648";
        let candidates = candidates_of(&rows);

        let expected_result = vec![3, 1];

        let result = quarters_of(REVENUE, &with_restored_years(&candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_dates_when_no_filing_reports_the_nine_months() {
        let candidates = candidates_of(&L3HARRIS[1..]);

        let expected_result = vec![1];

        let result = quarters_of(REVENUE, &with_restored_years(&candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_dates_when_a_filing_gives_the_year() {
        let mut rows = L3HARRIS.to_vec();
        rows.push((REVENUE, YEAR, "21865"));
        let candidates = candidates_of(&rows);

        let expected_result = vec![3, 1, 4];

        let result = quarters_of(REVENUE, &with_restored_years(&candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_dates_when_the_line_can_be_a_gain_or_a_loss() {
        let mut rows = L3HARRIS;
        rows[0].0 = NET_INCOME;
        rows[2].0 = NET_INCOME;
        let candidates = candidates_of(&rows);

        let expected_result = vec![3, 1];

        let result = quarters_of(NET_INCOME, &with_restored_years(&candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_dates_when_only_another_filing_shows_the_error() {
        let mut candidates = candidates_of(&L3HARRIS);
        let other_filing = source("0000202058-27-000001", date(2027, 2, 12));
        for candidate in &mut candidates[3..] {
            candidate.source = other_filing.clone();
        }

        let expected_result = vec![3, 1];

        let result = quarters_of(REVENUE, &with_restored_years(&candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_a_segment_the_dates_of_the_year_when_a_line_of_the_company_shows_the_error() {
        let mut candidates = candidates_of(&L3HARRIS);
        for candidate in &mut candidates {
            if candidate.concept == REVENUE {
                candidate.dimensions = segment();
            }
        }

        let expected_result = vec![3, 4];

        let result = quarters_of(REVENUE, &with_restored_years(&candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_dates_when_the_company_has_the_nine_months_and_the_segment_has_none() {
        let mut candidates = candidates_of(&L3HARRIS);
        candidates[2].dimensions = segment();

        let expected_result = vec![3, 1];

        let result = quarters_of(REVENUE, &with_restored_years(&candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_dates_when_only_an_amount_per_share_shows_the_error() {
        let mut candidates = candidates_of(&L3HARRIS);
        for candidate in &mut candidates {
            if candidate.concept == PRETAX_INCOME {
                candidate.concept = EARNINGS_PER_SHARE;
                candidate.unit = per_share();
            }
        }

        let expected_result = vec![3, 1];

        let result = quarters_of(REVENUE, &with_restored_years(&candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_dates_when_an_amount_per_share_gives_the_quarter() {
        let mut rows = L3HARRIS.to_vec();
        rows.push((EARNINGS_PER_SHARE, LAST_QUARTER, "2"));
        rows.push((EARNINGS_PER_SHARE, YEAR, "9"));
        let mut candidates = candidates_of(&rows);
        for candidate in &mut candidates[5..] {
            candidate.unit = per_share();
        }

        let expected_result = vec![3, 1];

        let result = quarters_of(REVENUE, &with_restored_years(&candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_dates_when_a_conflict_blocks_the_year() {
        let mut rows = L3HARRIS.to_vec();
        rows.push((REVENUE, YEAR, "21865"));
        let mut candidates = candidates_of(&rows);
        candidates[5].value = CandidateValue::Blocked;

        let expected_result = vec![3, 1, 4];

        let result = quarters_of(REVENUE, &with_restored_years(&candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_revenue_the_dates_of_the_year_when_another_line_rounds_the_same_amount() {
        let mut rows = L3HARRIS.to_vec();
        rows.push((NET_INCOME, LAST_QUARTER, "1606.4"));
        rows.push((NET_INCOME, YEAR, "1606"));
        let mut candidates = candidates_of(&rows);
        let CandidateValue::Reported { decimals, .. } = &mut candidates[5].value else {
            panic!("Given an amount, the fixture should report a value");
        };
        *decimals = Some(Decimals::Finite(1));

        let expected_result = vec![3, 4];

        let result = quarters_of(REVENUE, &with_restored_years(&candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_dates_when_the_same_filing_gives_the_year_another_amount() {
        let mut rows = L3HARRIS.to_vec();
        rows[4].2 = "1900";
        rows.push((PRETAX_INCOME, YEAR, "1932"));
        let mut candidates = candidates_of(&rows);
        candidates[5].source = source("0000202058-27-000001", date(2027, 2, 12));

        let expected_result = vec![3, 1];

        let result = quarters_of(REVENUE, &with_restored_years(&candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_dates_when_only_another_filing_gives_the_year_of_the_proof() {
        let mut candidates = candidates_of(&L3HARRIS);
        candidates[4].source = source("0000202058-27-000001", date(2027, 2, 12));

        let expected_result = vec![3, 1];

        let result = quarters_of(REVENUE, &with_restored_years(&candidates));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_dates_when_the_line_with_the_quarter_comes_before_the_proof() {
        let mut rows = vec![
            (NET_INCOME, LAST_QUARTER, "300"),
            (NET_INCOME, YEAR, "1606"),
        ];
        rows.extend(L3HARRIS);
        let candidates = candidates_of(&rows);

        let expected_result = vec![3, 1];

        let result = quarters_of(REVENUE, &with_restored_years(&candidates));

        assert_eq!(result, expected_result);
    }
}

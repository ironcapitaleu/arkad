//! # Mislabeled Total
//!
//! Provides [`without_mislabeled_totals`], which drops an other comprehensive income that is the
//! comprehensive income or the net income, or probably one of them.
//!
//! A filer can put the element of the other comprehensive income on the line "Comprehensive income". The net
//! income plus this value then misses the comprehensive income.

use std::borrow::Cow;
use std::collections::BTreeSet;

use bigdecimal::BigDecimal;
use jiff::civil::Date;

use super::candidate::{Candidate, CandidateValue, SeriesKey};
use super::check_tolerance::{ROLL_UP_TOLERANCE_BASIS_POINTS, exceeds_basis_points};
use super::contradicted_total::PeriodValues;
use super::elements::{CanonicalElementKind, IncomeStatementConcept};
use super::filing::EntityId;
use super::period::Period;
use super::period_identity::{NINE_MONTHS_LENGTH, YEAR_LENGTH};
use super::unit::Unit;

/// The largest gap between the net income and another amount at which the amount is near it, in basis points of the
/// net income: 25%.
///
/// If the gap to the comprehensive income is larger, the comprehensive income is often the wrong value: a filer can also
/// put its element on the line "Other comprehensive income".
const NEAR_NET_INCOME_BASIS_POINTS: u32 = 2_500;

const NET_INCOME: CanonicalElementKind = IncomeStatementConcept::NetIncome.element();
const OTHER_INCOME: CanonicalElementKind =
    IncomeStatementConcept::OtherComprehensiveIncome.element();
const TOTAL: CanonicalElementKind = IncomeStatementConcept::ComprehensiveIncome.element();

/// The entity, the exact start, and the unit of a year.
type YearStart<'a> = (&'a EntityId, Date, &'a Unit);

/// Returns `candidates` without the mislabeled totals and without the values that are probably one.
///
/// A mislabeled total is a value of `OtherComprehensiveIncome` for which all of these hold:
///
/// - It equals the comprehensive income or the net income, within the tolerance of the roll-up check.
/// - The net income plus the value is not the comprehensive income of any filing for the period.
/// - The net income and the comprehensive income differ by at most 25% of the net income, or another filing gives
///   an other comprehensive income that fits both.
///
/// The second test keeps a correct value that equals the comprehensive income because the net income is zero.
///
/// The value of each filing meets the net income and the comprehensive income of that filing. For each one
/// that the filing lacks, the value that [`newest_filing`](super::dedup::newest_filing) gives for the period
/// counts. Values with dimensions never count. If a conflict blocks one of the values, the rule keeps the value.
///
/// If another filing has a correct value, it counts. Otherwise the roll-up of the comprehensive income can derive it.
///
/// A value that differs from the net income by at most 25% also goes if its sum fits no filing and one of these holds:
///
/// - Another filing has a mislabeled total for the same period.
/// - The value is the first nine months of a year with a mislabeled total.
///
/// If a filing gives the comprehensive income of the period with another sign, or not within 25% of any net income, the
/// value stays. That comprehensive income can hold an error.
///
/// If the nine months stayed, [`derive_q4`](super::period_identity::derive_q4) would subtract a total from a correct year.
#[must_use]
pub fn without_mislabeled_totals(candidates: &[Candidate]) -> Cow<'_, [Candidate]> {
    let lines: Vec<Candidate> = candidates
        .iter()
        .filter(|candidate| [NET_INCOME, OTHER_INCOME, TOTAL].contains(&candidate.concept))
        .filter(|candidate| candidate.dimensions.is_empty())
        .cloned()
        .collect();
    let values = PeriodValues::new(&lines);
    let is_mislabeled =
        |candidate: &Candidate| is_mislabeled_total(candidate, &values).unwrap_or(false);
    let mislabeled: Vec<&Candidate> = lines.iter().filter(|line| is_mislabeled(line)).collect();
    if mislabeled.is_empty() {
        return Cow::Borrowed(candidates);
    }
    let years = mislabeled
        .iter()
        .filter_map(|line| start_of(line, YEAR_LENGTH))
        .collect();
    let periods = mislabeled.iter().map(|line| line.series_key()).collect();
    let kept = candidates.iter().filter(|candidate| {
        !is_mislabeled(candidate)
            && !is_doubtful(candidate, &years, &periods, &values).unwrap_or(false)
    });
    Cow::Owned(kept.cloned().collect())
}

/// Returns `None` if `candidate` is no other comprehensive income, or if a value is missing or blocked.
fn is_mislabeled_total(candidate: &Candidate, values: &PeriodValues) -> Option<bool> {
    let CandidateValue::Reported { value, .. } = &candidate.value else {
        return None;
    };
    if candidate.concept != OTHER_INCOME {
        return None;
    }
    let key = candidate.series_key();
    let of_period = values.of_period(&candidate.source, &key)?;
    let net_income = of_period.get(&NET_INCOME)?.as_ref()?;
    let total = of_period.get(&TOTAL)?.as_ref()?;
    if !equals(value, total) && !equals(value, net_income) {
        return Some(false);
    }
    let is_near = is_near_net_income(total, net_income);
    let sum = net_income + value;
    let fits_a_total = values
        .of_all_filings(&key, TOTAL)
        .any(|other| equals(&sum, other));
    let is_replaced = values
        .of_all_filings(&key, OTHER_INCOME)
        .any(|other| equals(&(net_income + other), total));
    Some(!fits_a_total && (is_near || is_replaced))
}

/// Returns `true` if `candidate` is near the net income, and no filing proves it, and one of these holds:
///
/// - It is the first nine months of one of the mislabeled `years`.
/// - Another filing has a mislabeled total for the period, so its key is one of `periods`.
///
/// If the period has a comprehensive income, it must have the sign of `candidate` and be near the net income of a filing.
fn is_doubtful(
    candidate: &Candidate,
    years: &BTreeSet<YearStart<'_>>,
    periods: &BTreeSet<SeriesKey>,
    values: &PeriodValues,
) -> Option<bool> {
    let CandidateValue::Reported { value, .. } = &candidate.value else {
        return None;
    };
    if candidate.concept != OTHER_INCOME {
        return None;
    }
    let key = candidate.series_key();
    let is_of_year =
        start_of(candidate, NINE_MONTHS_LENGTH).is_some_and(|start| years.contains(&start));
    let is_of_period = periods.contains(&key);
    if !is_of_year && !is_of_period {
        return None;
    }
    let of_period = values.of_period(&candidate.source, &key)?;
    let net_income = of_period.get(&NET_INCOME)?.as_ref()?;
    let sum = net_income + value;
    let fits_a_total = values
        .of_all_filings(&key, TOTAL)
        .any(|total| equals(&sum, total));
    let is_unproven = match of_period.get(&TOTAL) {
        Some(total) => {
            let total = total.as_ref()?;
            let has_same_sign = total.sign() == value.sign();
            let is_near_any = values
                .of_all_filings(&key, NET_INCOME)
                .any(|other| is_near_net_income(total, other));
            has_same_sign && is_near_any
        }
        None => true,
    };
    Some(!fits_a_total && is_unproven && is_near_net_income(value, net_income))
}

/// Returns the start of the period of `candidate` if the period lasts `quarters`.
const fn start_of(candidate: &Candidate, quarters: u16) -> Option<YearStart<'_>> {
    match candidate.period {
        Period::Duration(duration) if duration.quarters() == quarters => {
            Some((&candidate.entity, duration.start(), &candidate.unit))
        }
        _ => None,
    }
}

/// Returns `true` if `value` differs from the net income by at most 25% of the net income.
fn is_near_net_income(value: &BigDecimal, net_income: &BigDecimal) -> bool {
    !exceeds_basis_points(
        &(value - net_income),
        &net_income.abs(),
        NEAR_NET_INCOME_BASIS_POINTS,
    )
}

/// Returns `true` if two amounts are equal within the tolerance of the roll-up check.
fn equals(left: &BigDecimal, right: &BigDecimal) -> bool {
    let base = left.abs().max(right.abs());
    !exceeds_basis_points(&(left - right), &base, ROLL_UP_TOLERANCE_BASIS_POINTS)
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::period::Duration;
    use crate::tests::fixtures::sample_fact::{candidate, date, source};

    use IncomeStatementConcept::{ComprehensiveIncome, NetIncome, OtherComprehensiveIncome};

    /// The number of the filing, from the oldest to the newest, the concept, and the amount. An amount
    /// of `None` is a conflict.
    type Row = (i8, IncomeStatementConcept, Option<&'static str>);

    fn candidates_of(rows: &[Row]) -> Vec<Candidate> {
        rows.iter()
            .map(|(number, concept, amount)| {
                let filing = source(
                    &format!("0000000000-24-00000{number}"),
                    date(2024, 11, *number),
                );
                let row = candidate(&filing, amount.unwrap_or("0"));
                let value = if amount.is_some() {
                    row.value
                } else {
                    CandidateValue::Blocked
                };
                Candidate {
                    concept: concept.element(),
                    value,
                    ..row
                }
            })
            .collect()
    }

    /// Returns the amount of each other comprehensive income in `candidates`.
    fn amounts(candidates: &[Candidate]) -> Vec<String> {
        candidates
            .iter()
            .filter(|candidate| candidate.concept == OTHER_INCOME)
            .map(|candidate| match &candidate.value {
                CandidateValue::Reported { value, .. } => value.to_string(),
                CandidateValue::Blocked => "blocked".to_owned(),
            })
            .collect()
    }

    #[test]
    fn should_drop_the_value_when_a_later_filing_of_xencor_gives_it_as_the_comprehensive_income() {
        // 0001558370-15-001384 labels the value "Comprehensive loss". 0001558370-16-007152 has the right element.
        // The amounts are in thousand USD.
        let candidates = candidates_of(&[
            (1, NetIncome, Some("-8868")),
            (1, OtherComprehensiveIncome, Some("-8923")),
            (2, NetIncome, Some("-8868")),
            (2, ComprehensiveIncome, Some("-8923")),
        ]);

        let expected_result: Vec<String> = vec![];

        let result = without_mislabeled_totals(&candidates);

        assert_eq!(amounts(&result), expected_result);
    }

    #[test]
    fn should_drop_the_value_when_it_equals_the_net_income_and_not_the_comprehensive_income() {
        let candidates = candidates_of(&[
            (1, NetIncome, Some("4369")),
            (1, OtherComprehensiveIncome, Some("4369")),
            (1, ComprehensiveIncome, Some("3550")),
        ]);

        let expected_result: Vec<String> = vec![];

        let result = without_mislabeled_totals(&candidates);

        assert_eq!(amounts(&result), expected_result);
    }

    #[test]
    fn should_keep_the_value_of_the_filing_whose_sum_fits() {
        let candidates = candidates_of(&[
            (1, NetIncome, Some("1000")),
            (1, OtherComprehensiveIncome, Some("1050")),
            (1, ComprehensiveIncome, Some("1050")),
            (2, NetIncome, Some("1000")),
            (2, OtherComprehensiveIncome, Some("50")),
            (2, ComprehensiveIncome, Some("1050")),
        ]);

        let expected_result = vec!["50".to_owned()];

        let result = without_mislabeled_totals(&candidates);

        assert_eq!(amounts(&result), expected_result);
    }

    #[test]
    fn should_keep_the_value_when_it_equals_the_comprehensive_income_and_the_net_income_is_zero() {
        let candidates = candidates_of(&[
            (1, NetIncome, Some("0")),
            (1, OtherComprehensiveIncome, Some("1050")),
            (1, ComprehensiveIncome, Some("1050")),
        ]);

        let expected_result = vec!["1050".to_owned()];

        let result = without_mislabeled_totals(&candidates);

        assert_eq!(amounts(&result), expected_result);
    }

    #[test]
    fn should_keep_the_value_when_it_equals_the_net_income_and_the_sum_fits() {
        let candidates = candidates_of(&[
            (1, NetIncome, Some("1000")),
            (1, OtherComprehensiveIncome, Some("1000")),
            (1, ComprehensiveIncome, Some("2000")),
        ]);

        let expected_result = vec!["1000".to_owned()];

        let result = without_mislabeled_totals(&candidates);

        assert_eq!(amounts(&result), expected_result);
    }

    #[test]
    fn should_keep_the_value_when_an_older_filing_gives_the_sum_as_the_comprehensive_income() {
        // The filings 0000889331-24-000191 and 0001628280-25-047026, in thousand USD. The newer one repeats the other
        // comprehensive income as the comprehensive income.
        let candidates = candidates_of(&[
            (1, NetIncome, Some("58058")),
            (1, OtherComprehensiveIncome, Some("56393")),
            (1, ComprehensiveIncome, Some("114451")),
            (2, NetIncome, Some("58058")),
            (2, OtherComprehensiveIncome, Some("56393")),
            (2, ComprehensiveIncome, Some("56393")),
        ]);

        let expected_result = vec!["56393".to_owned(), "56393".to_owned()];

        let result = without_mislabeled_totals(&candidates);

        assert_eq!(amounts(&result), expected_result);
    }

    #[test]
    fn should_drop_the_value_when_the_comprehensive_income_is_25_percent_above_the_net_income() {
        let candidates = candidates_of(&[
            (1, NetIncome, Some("1000")),
            (1, OtherComprehensiveIncome, Some("1250")),
            (1, ComprehensiveIncome, Some("1250")),
        ]);

        let expected_result: Vec<String> = vec![];

        let result = without_mislabeled_totals(&candidates);

        assert_eq!(amounts(&result), expected_result);
    }

    #[test]
    fn should_keep_the_value_when_the_comprehensive_income_is_more_than_25_percent_above_the_net_income()
     {
        let candidates = candidates_of(&[
            (1, NetIncome, Some("1000")),
            (1, OtherComprehensiveIncome, Some("1251")),
            (1, ComprehensiveIncome, Some("1251")),
        ]);

        let expected_result = vec!["1251".to_owned()];

        let result = without_mislabeled_totals(&candidates);

        assert_eq!(amounts(&result), expected_result);
    }

    #[test]
    fn should_drop_only_the_total_when_the_gap_is_large_and_an_older_filing_gives_a_value_that_fits()
     {
        // The filings 0000897077-19-000012 and 0000897077-20-000011 for the year 2017, in thousand USD.
        let candidates = candidates_of(&[
            (1, NetIncome, Some("44315")),
            (1, OtherComprehensiveIncome, Some("17590")),
            (1, ComprehensiveIncome, Some("61905")),
            (2, NetIncome, Some("44315")),
            (2, OtherComprehensiveIncome, Some("61905")),
            (2, ComprehensiveIncome, Some("61905")),
        ]);

        let expected_result = vec!["17590".to_owned()];

        let result = without_mislabeled_totals(&candidates);

        assert_eq!(amounts(&result), expected_result);
    }

    #[test]
    fn should_keep_the_value_when_it_differs_from_both_incomes_by_more_than_the_tolerance() {
        let candidates = candidates_of(&[
            (1, NetIncome, Some("9000")),
            (1, OtherComprehensiveIncome, Some("10020")),
            (1, ComprehensiveIncome, Some("10000")),
        ]);

        let expected_result = vec!["10020".to_owned()];

        let result = without_mislabeled_totals(&candidates);

        assert_eq!(amounts(&result), expected_result);
    }

    #[test]
    fn should_drop_the_value_when_the_sum_fits_only_the_comprehensive_income_of_another_year() {
        let mut candidates = candidates_of(&[
            (1, NetIncome, Some("1000")),
            (1, OtherComprehensiveIncome, Some("1050")),
            (1, ComprehensiveIncome, Some("1050")),
            (1, ComprehensiveIncome, Some("2050")),
        ]);
        candidates[3].period = Period::Duration(
            Duration::from_dates(date(2022, 10, 2), date(2023, 9, 30))
                .expect("Given an end after the start, the creation should always succeed"),
        );

        let expected_result: Vec<String> = vec![];

        let result = without_mislabeled_totals(&candidates);

        assert_eq!(amounts(&result), expected_result);
    }

    /// Returns `rows` with the dates of the first nine months of the fiscal year 2024.
    fn nine_months_of(rows: &[Row]) -> Vec<Candidate> {
        let period = Period::Duration(
            Duration::from_dates(date(2023, 10, 1), date(2024, 6, 29))
                .expect("Given an end after the start, the creation should always succeed"),
        );
        let rows = candidates_of(rows).into_iter();
        rows.map(|row| Candidate { period, ..row }).collect()
    }

    /// The year 2012 of M&T Bank in thousand USD, from 0001193125-13-071824 and 0001193125-15-056342.
    const MISLABELED_YEAR: [Row; 5] = [
        (2, NetIncome, Some("1029498")),
        (2, OtherComprehensiveIncome, Some("1145675")),
        (3, NetIncome, Some("1029498")),
        (3, OtherComprehensiveIncome, Some("116177")),
        (3, ComprehensiveIncome, Some("1145675")),
    ];

    #[test]
    fn should_drop_the_nine_months_near_the_net_income_when_their_year_is_mislabeled() {
        // 0001193125-12-454853 gives the nine months.
        let mut candidates = candidates_of(&MISLABELED_YEAR);
        candidates.extend(nine_months_of(&[
            (1, NetIncome, Some("733305")),
            (1, OtherComprehensiveIncome, Some("859671")),
        ]));

        let expected_result = vec!["116177".to_owned()];

        let result = without_mislabeled_totals(&candidates);

        assert_eq!(amounts(&result), expected_result);
    }

    #[test]
    fn should_keep_the_nine_months_far_from_the_net_income_when_their_year_is_mislabeled() {
        let mut candidates = candidates_of(&MISLABELED_YEAR);
        candidates.extend(nine_months_of(&[
            (1, NetIncome, Some("733305")),
            (1, OtherComprehensiveIncome, Some("126366")),
        ]));

        let expected_result = vec!["116177".to_owned(), "126366".to_owned()];

        let result = without_mislabeled_totals(&candidates);

        assert_eq!(amounts(&result), expected_result);
    }

    #[test]
    fn should_keep_the_nine_months_near_the_net_income_when_a_filing_gives_their_comprehensive_income()
     {
        let mut candidates = candidates_of(&MISLABELED_YEAR);
        candidates.extend(nine_months_of(&[
            (1, NetIncome, Some("733305")),
            (1, OtherComprehensiveIncome, Some("859671")),
            (1, ComprehensiveIncome, Some("1592976")),
        ]));

        let expected_result = vec!["116177".to_owned(), "859671".to_owned()];

        let result = without_mislabeled_totals(&candidates);

        assert_eq!(amounts(&result), expected_result);
    }

    #[test]
    fn should_drop_an_older_value_near_the_net_income_when_a_newer_filing_mislabels_the_period() {
        // The first nine months of 2013 in thousand USD, from 0001144204-13-062080, 0001144204-14-019847, and
        // 0001514732-14-000014.
        let candidates = candidates_of(&[
            (1, NetIncome, Some("-24079")),
            (1, OtherComprehensiveIncome, Some("-26416")),
            (2, NetIncome, Some("-25559")),
            (2, OtherComprehensiveIncome, Some("-27896")),
            (3, NetIncome, Some("-25559")),
            (3, ComprehensiveIncome, Some("-27896")),
        ]);

        let expected_result: Vec<String> = vec![];

        let result = without_mislabeled_totals(&candidates);

        assert_eq!(amounts(&result), expected_result);
    }

    #[test]
    fn should_keep_a_value_near_the_net_income_when_the_comprehensive_income_of_its_filing_is_wrong()
     {
        // The year 2021 from 0001493152-23-016035 and 0001493152-23-021506. The second one lost a digit of the total.
        let candidates = candidates_of(&[
            (1, NetIncome, Some("-52910646")),
            (1, OtherComprehensiveIncome, Some("-52911301")),
            (1, ComprehensiveIncome, Some("-53048225")),
            (2, NetIncome, Some("-52910646")),
            (2, OtherComprehensiveIncome, Some("-52911301")),
            (2, ComprehensiveIncome, Some("-5456034")),
        ]);

        let expected_result = vec!["-52911301".to_owned()];

        let result = without_mislabeled_totals(&candidates);

        assert_eq!(amounts(&result), expected_result);
    }

    #[test]
    fn should_drop_an_older_value_when_the_comprehensive_income_is_near_only_the_restated_net_income()
     {
        let candidates = candidates_of(&[
            (1, NetIncome, Some("1000")),
            (1, OtherComprehensiveIncome, Some("1050")),
            (2, NetIncome, Some("1500")),
            (2, OtherComprehensiveIncome, Some("1550")),
            (2, ComprehensiveIncome, Some("1550")),
        ]);

        let expected_result: Vec<String> = vec![];

        let result = without_mislabeled_totals(&candidates);

        assert_eq!(amounts(&result), expected_result);
    }

    #[test]
    fn should_keep_the_nine_months_when_a_conflict_blocks_their_comprehensive_income() {
        let mut candidates = candidates_of(&MISLABELED_YEAR);
        candidates.extend(nine_months_of(&[
            (1, NetIncome, Some("733305")),
            (1, OtherComprehensiveIncome, Some("859671")),
            (1, ComprehensiveIncome, None),
        ]));

        let expected_result = vec!["116177".to_owned(), "859671".to_owned()];

        let result = without_mislabeled_totals(&candidates);

        assert_eq!(amounts(&result), expected_result);
    }

    #[test]
    fn should_keep_a_value_near_the_net_income_when_the_comprehensive_income_has_the_other_sign() {
        // The year 2015 in thousand USD from 0001213900-16-011299, 0001213900-16-013072, and 0001213900-16-015222.
        let candidates = candidates_of(&[
            (1, NetIncome, Some("1477")),
            (1, OtherComprehensiveIncome, Some("1613")),
            (2, NetIncome, Some("-1477")),
            (2, OtherComprehensiveIncome, Some("-1613")),
            (3, NetIncome, Some("-1477")),
            (3, ComprehensiveIncome, Some("-1613")),
        ]);

        let expected_result = vec!["1613".to_owned()];

        let result = without_mislabeled_totals(&candidates);

        assert_eq!(amounts(&result), expected_result);
    }

    #[test]
    fn should_keep_the_nine_months_near_the_net_income_when_only_another_year_is_mislabeled() {
        let earlier = Period::Duration(
            Duration::from_dates(date(2022, 10, 2), date(2023, 7, 1))
                .expect("Given an end after the start, the creation should always succeed"),
        );
        let nine_months = nine_months_of(&[
            (1, NetIncome, Some("733305")),
            (1, OtherComprehensiveIncome, Some("859671")),
        ]);
        let mut candidates = candidates_of(&MISLABELED_YEAR);
        candidates.extend(nine_months.into_iter().map(|row| Candidate {
            period: earlier,
            ..row
        }));

        let expected_result = vec!["116177".to_owned(), "859671".to_owned()];

        let result = without_mislabeled_totals(&candidates);

        assert_eq!(amounts(&result), expected_result);
    }

    #[test]
    fn should_keep_a_value_near_the_net_income_when_an_older_filing_gives_its_sum() {
        let candidates = candidates_of(&[
            (1, NetIncome, Some("1000")),
            (1, ComprehensiveIncome, Some("1900")),
            (2, NetIncome, Some("1000")),
            (2, OtherComprehensiveIncome, Some("900")),
            (3, NetIncome, Some("1000")),
            (3, OtherComprehensiveIncome, Some("1050")),
            (3, ComprehensiveIncome, Some("1050")),
        ]);

        let expected_result = vec!["900".to_owned()];

        let result = without_mislabeled_totals(&candidates);

        assert_eq!(amounts(&result), expected_result);
    }

    #[test]
    fn should_drop_the_nine_months_when_a_later_filing_gives_another_total_near_the_net_income() {
        let mut candidates = candidates_of(&MISLABELED_YEAR);
        candidates.extend(nine_months_of(&[
            (1, NetIncome, Some("733305")),
            (1, OtherComprehensiveIncome, Some("859671")),
            (2, NetIncome, Some("733305")),
            (2, ComprehensiveIncome, Some("861000")),
        ]));

        let expected_result = vec!["116177".to_owned()];

        let result = without_mislabeled_totals(&candidates);

        assert_eq!(amounts(&result), expected_result);
    }

    #[test]
    fn should_keep_the_value_when_no_filing_gives_the_comprehensive_income() {
        let candidates = candidates_of(&[
            (1, NetIncome, Some("1000")),
            (1, OtherComprehensiveIncome, Some("1000")),
        ]);

        let expected_result = vec!["1000".to_owned()];

        let result = without_mislabeled_totals(&candidates);

        assert_eq!(amounts(&result), expected_result);
    }

    #[test]
    fn should_keep_the_value_when_a_conflict_blocks_the_net_income_of_the_filing() {
        let candidates = candidates_of(&[
            (1, NetIncome, Some("1000")),
            (2, NetIncome, None),
            (2, OtherComprehensiveIncome, Some("1050")),
            (2, ComprehensiveIncome, Some("1050")),
        ]);

        let expected_result = vec!["1050".to_owned()];

        let result = without_mislabeled_totals(&candidates);

        assert_eq!(amounts(&result), expected_result);
    }
}

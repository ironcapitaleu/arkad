//! # Year as Quarter
//!
//! Provides [`without_years_as_quarters`], which drops the amount of a full year that a filing gives the
//! dates of the fourth quarter.
//!
//! An annual report can show the year with the dates of its last three months. The first nine months of the
//! same line then show the error. The rule reads the values of all filings, because the nine months are in
//! the quarterly report of another filing.

use std::borrow::Cow;
use std::collections::BTreeMap;

use bigdecimal::{BigDecimal, Signed, Zero};

use super::candidate::{Candidate, CandidateValue};
use super::dedup::numbers_agree;
use super::elements::{CanonicalElementKind, CashFlowConcept, IncomeStatementConcept};
use super::fact::{Decimals, Dimensions};
use super::filing::EntityId;
use super::period::{Duration, Period, is_near};
use super::period_identity::{NINE_MONTHS_LENGTH, QUARTER_LENGTH, YEAR_LENGTH};
use super::unit::Unit;

/// The nine months of an amount per share must be more than one of this many parts of the quarter.
///
/// The count of shares changes in a year, so an amount per share does not add exactly.
const PARTS_PER_SHARE: u32 = 3;

/// The lines that a filer reports as an amount in one direction. If such a line has a year below its nine
/// months, the year or the nine months are wrong.
pub(super) const ONE_DIRECTION: [CanonicalElementKind; 30] = [
    IncomeStatementConcept::Revenue.element(),
    IncomeStatementConcept::CustomerRevenue.element(),
    IncomeStatementConcept::LeaseIncome.element(),
    IncomeStatementConcept::OperatingInterestIncome.element(),
    IncomeStatementConcept::PremiumsEarned.element(),
    IncomeStatementConcept::CostOfRevenue.element(),
    IncomeStatementConcept::OperatingExpenses.element(),
    IncomeStatementConcept::SellingGeneralAdmin.element(),
    IncomeStatementConcept::ResearchDevelopment.element(),
    IncomeStatementConcept::CompensationExpense.element(),
    IncomeStatementConcept::OccupancyExpense.element(),
    IncomeStatementConcept::InterestExpense.element(),
    IncomeStatementConcept::OperatingInterestExpense.element(),
    IncomeStatementConcept::NoninterestExpense.element(),
    IncomeStatementConcept::BenefitsLossesAndExpenses.element(),
    IncomeStatementConcept::PolicyholderBenefitsAndClaims.element(),
    IncomeStatementConcept::PolicyAcquisitionCostAmortization.element(),
    IncomeStatementConcept::InterestCreditedToPolicyholders.element(),
    CashFlowConcept::DepreciationAmortization.element(),
    CashFlowConcept::ShareBasedCompensation.element(),
    CashFlowConcept::CapitalExpenditures.element(),
    CashFlowConcept::InvestmentPurchases.element(),
    CashFlowConcept::InvestmentProceeds.element(),
    CashFlowConcept::PolicyholderDeposits.element(),
    CashFlowConcept::PolicyholderWithdrawals.element(),
    CashFlowConcept::DividendsPaid.element(),
    CashFlowConcept::ShareRepurchases.element(),
    CashFlowConcept::DebtIssued.element(),
    CashFlowConcept::DebtRepaid.element(),
    CashFlowConcept::StockIssued.element(),
];

/// Returns `candidates` without the amounts of a full year that have the dates of a fourth quarter.
///
/// A quarter gives way if all of these hold for its entity, concept, unit, and dimensions:
///
/// - It is not zero, and it equals a value of the year that ends on the same day.
/// - A filing reports the first nine months of that year.
/// - Each value of the nine months is larger than the rounding of the values can explain.
/// - The quarter lies nearer to each value of the year than to that value less each value of the nine
///   months.
/// - If the line has one direction, such as a revenue or a cost, the year that equals the quarter is not lower
///   than the nine months. Otherwise that year can be the wrong value, and nothing proves the quarter wrong.
/// - If the amount is per share, the nine months are more than a third of the quarter, and more than 1.5
///   cents. The count of shares changes in a year, so a correct quarter can equal the year if the nine months
///   are small.
///
/// A filing can give a correct quarter the dates of the year. The quarter then stays if another filing gives
/// the year its correct amount. Without such a filing, the rule can drop a correct quarter, for example of a
/// net income or an amount per share. The rule also keeps each quarter without nine months, because nothing
/// proves it wrong.
///
/// The rule reads amounts of money and amounts per share. It keeps every count of shares, because an
/// average of the year can equal the average of the quarter.
///
/// The rule changes no value of a year. For an amount of money without dimensions,
/// [`derive_q4`](super::period_identity::derive_q4) can then derive the quarter. It needs a year and nine
/// months with the same start. If nothing gives another value, the quarter stays empty.
#[must_use]
pub fn without_years_as_quarters(candidates: &[Candidate]) -> Cow<'_, [Candidate]> {
    let flows = Flows::new(candidates);
    let is_full_year = |candidate: &Candidate| flows.hold_the_year_of(candidate);
    if !candidates.iter().any(is_full_year) {
        return Cow::Borrowed(candidates);
    }
    let kept = candidates
        .iter()
        .filter(|candidate| !is_full_year(candidate))
        .cloned()
        .collect();
    Cow::Owned(kept)
}

/// The entity, the concept, the unit, and the dimensions of the amounts that one test compares.
pub(super) type Line<'a> = (&'a EntityId, CanonicalElementKind, &'a Unit, &'a Dimensions);

/// The value of one candidate and the period it covers.
pub(super) struct Amount<'a> {
    pub(super) period: Duration,
    pub(super) value: &'a BigDecimal,
    pub(super) decimals: Option<Decimals>,
}

/// The amounts of each line that cover a year or nine months.
pub(super) struct Flows<'a>(BTreeMap<Line<'a>, Vec<Amount<'a>>>);

impl<'a> Flows<'a> {
    pub(super) fn new(candidates: &'a [Candidate]) -> Self {
        let mut lines: BTreeMap<Line<'a>, Vec<Amount<'a>>> = BTreeMap::new();
        for candidate in candidates {
            if let Some(amount) = amount_of(candidate)
                && [YEAR_LENGTH, NINE_MONTHS_LENGTH].contains(&amount.period.quarters())
            {
                lines.entry(line_of(candidate)).or_default().push(amount);
            }
        }
        Self(lines)
    }

    /// Returns the amounts of `line` that cover a year or nine months.
    pub(super) fn of<'s>(&'s self, line: &Line<'s>) -> &'s [Amount<'s>] {
        self.0.get(line).map_or(&[], Vec::as_slice)
    }

    /// Returns `true` if `candidate` has the dates of a quarter and the amount of the year.
    pub(super) fn hold_the_year_of(&self, candidate: &Candidate) -> bool {
        let Some(quarter) = amount_of(candidate) else {
            return false;
        };
        if quarter.period.quarters() != QUARTER_LENGTH
            || quarter.value.is_zero()
            || !is_amount(&candidate.unit)
        {
            return false;
        }
        let amounts = self.of(&line_of(candidate));
        let years: Vec<&Amount<'_>> = amounts
            .iter()
            .filter(|amount| {
                amount.period.quarters() == YEAR_LENGTH
                    && amount.period.end() == quarter.period.end()
            })
            .collect();
        let is_equal = |year: &Amount<'_>| {
            numbers_agree(year.value, year.decimals, quarter.value, quarter.decimals)
        };
        let mut pairs = years
            .iter()
            .flat_map(|year| {
                amounts
                    .iter()
                    .filter(|amount| are_first_nine_months(amount.period, year.period))
                    .map(move |nine_months| (*year, nine_months))
            })
            .peekable();
        years.iter().any(|year| is_equal(year))
            && pairs.peek().is_some()
            && pairs.all(|(year, nine_months)| {
                is_year_not_rest(&quarter, year, nine_months)
                    && !(ONE_DIRECTION.contains(&candidate.concept)
                        && is_equal(year)
                        && is_below(year, nine_months))
                    && (candidate.unit.is_currency() || is_large_per_share(nine_months, &quarter))
            })
    }
}

/// Returns `true` if `quarter` lies nearer to `year` than to `year` less `nine_months`.
fn is_year_not_rest(quarter: &Amount<'_>, year: &Amount<'_>, nine_months: &Amount<'_>) -> bool {
    let to_year = year.value - quarter.value;
    let to_rest = &to_year - nine_months.value;
    to_year.abs() < to_rest.abs()
        && exceeds_rounding(nine_months.value, [quarter, year, nine_months])
}

/// Returns `true` if `year` less `nine_months` has another sign than `nine_months`.
fn is_below(year: &Amount<'_>, nine_months: &Amount<'_>) -> bool {
    let rest = year.value - nine_months.value;
    !rest.is_zero() && rest.is_negative() != nine_months.value.is_negative()
}

/// Returns `true` if `nine_months` is more than a third of `quarter`, and more than the rounding of three
/// amounts to the cent. Both are amounts per share.
fn is_large_per_share(nine_months: &Amount<'_>, quarter: &Amount<'_>) -> bool {
    let nine_months = nine_months.value.abs();
    nine_months > BigDecimal::new(15.into(), 3)
        && nine_months * BigDecimal::from(PARTS_PER_SHARE) > quarter.value.abs()
}

/// Returns `true` if `unit` is a currency or a ratio, such as an amount per share, and no count.
pub(super) fn is_amount(unit: &Unit) -> bool {
    unit.is_currency() || !unit.denominator().is_empty()
}

/// Returns `true` if `value` is larger than the rounding of `amounts` can explain.
pub(super) fn exceeds_rounding(value: &BigDecimal, amounts: [&Amount<'_>; 3]) -> bool {
    let rounding: BigDecimal = amounts
        .iter()
        .filter_map(|amount| match amount.decimals? {
            Decimals::Finite(places) => Some(BigDecimal::new(5.into(), i64::from(places) + 1)),
            Decimals::Infinite => None,
        })
        .sum();
    value.abs() > rounding
}

/// Returns the line of `candidate`.
pub(super) const fn line_of(candidate: &Candidate) -> Line<'_> {
    (
        &candidate.entity,
        candidate.concept,
        &candidate.unit,
        &candidate.dimensions,
    )
}

/// Returns the amount of `candidate`, or `None` for an instant and for a value that a conflict blocks.
pub(super) const fn amount_of(candidate: &Candidate) -> Option<Amount<'_>> {
    match (&candidate.period, &candidate.value) {
        (
            Period::Duration(period),
            CandidateValue::Reported {
                value, decimals, ..
            },
        ) => Some(Amount {
            period: *period,
            value,
            decimals: *decimals,
        }),
        _ => None,
    }
}

/// Returns `true` if `nine_months` starts with `year` and leaves one quarter of it.
pub(super) fn are_first_nine_months(nine_months: Duration, year: Duration) -> bool {
    nine_months.quarters() == NINE_MONTHS_LENGTH
        && is_near(nine_months.start(), year.start())
        && nine_months
            .end()
            .tomorrow()
            .ok()
            .and_then(|start| Duration::from_dates(start, year.end()).ok())
            .is_some_and(|rest| rest.quarters() == QUARTER_LENGTH)
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use jiff::civil::Date;
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::tests::fixtures::sample_fact::{candidate, date, source};

    const YEAR_START: Date = date(2024, 1, 1);
    const LAST_QUARTER_START: Date = date(2024, 10, 1);
    const NINE_MONTHS_END: Date = date(2024, 9, 30);
    const YEAR_END: Date = date(2024, 12, 31);

    /// The start, the end, and the amount of a value.
    type Row = (Date, Date, &'static str);

    /// The revenue from customers of `NiSource` for 2024 in units of 100,000 USD. The annual report gives
    /// the year the dates of the last quarter.
    const NISOURCE: [Row; 3] = [
        (YEAR_START, NINE_MONTHS_END, "37432"),
        (YEAR_START, YEAR_END, "52829"),
        (LAST_QUARTER_START, YEAR_END, "52829"),
    ];

    /// Returns one candidate per row, each from its own filing, with values that are exact to `decimals`.
    fn candidates_of(rows: &[Row], unit: &str, decimals: Decimals) -> Vec<Candidate> {
        (1..)
            .zip(rows)
            .map(|(number, (start, end, amount))| {
                let filing = source(
                    &format!("0000000000-25-00000{number}"),
                    date(2025, 2, number),
                );
                let row = candidate(&filing, amount);
                let CandidateValue::Reported {
                    value, confidence, ..
                } = row.value
                else {
                    panic!("Given an amount, the fixture should report a value");
                };
                Candidate {
                    period: Period::Duration(
                        Duration::from_dates(*start, *end)
                            .expect("Given a start before the end, the creation should succeed"),
                    ),
                    unit: Unit::from_str(unit)
                        .expect("Given a hardcoded unit, the parse should always succeed"),
                    value: CandidateValue::Reported {
                        value,
                        decimals: Some(decimals),
                        confidence,
                    },
                    ..row
                }
            })
            .collect()
    }

    /// Returns the amount of each quarter that the rule keeps.
    fn kept_quarters(candidates: &[Candidate]) -> Vec<String> {
        without_years_as_quarters(candidates)
            .iter()
            .filter_map(amount_of)
            .filter(|amount| amount.period.quarters() == QUARTER_LENGTH)
            .map(|amount| amount.value.to_string())
            .collect()
    }

    #[test]
    fn should_drop_the_quarter_when_it_holds_the_amount_of_the_year() {
        let candidates = candidates_of(&NISOURCE, "USD", Decimals::Finite(0));

        let expected_result: Vec<String> = vec![];

        let result = kept_quarters(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_drop_the_quarter_when_a_later_report_restates_the_year() {
        let rows = [
            (YEAR_START, NINE_MONTHS_END, "37432"),
            (YEAR_START, YEAR_END, "52829"),
            (LAST_QUARTER_START, YEAR_END, "52829"),
            (YEAR_START, YEAR_END, "51000"),
        ];
        let candidates = candidates_of(&rows, "USD", Decimals::Finite(0));

        let expected_result: Vec<String> = vec![];

        let result = kept_quarters(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_drop_the_quarter_when_a_gain_after_nine_months_of_loss_makes_the_year() {
        let rows = [
            (YEAR_START, NINE_MONTHS_END, "-40"),
            (YEAR_START, YEAR_END, "10"),
            (LAST_QUARTER_START, YEAR_END, "10"),
        ];
        let mut candidates = candidates_of(&rows, "USD", Decimals::Finite(0));
        for candidate in &mut candidates {
            candidate.concept = IncomeStatementConcept::NetIncome.element();
        }

        let expected_result: Vec<String> = vec![];

        let result = kept_quarters(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_drop_the_earnings_per_share_when_the_quarter_holds_the_amount_of_the_year() {
        let rows = [
            (YEAR_START, NINE_MONTHS_END, "1.20"),
            (YEAR_START, YEAR_END, "1.65"),
            (LAST_QUARTER_START, YEAR_END, "1.65"),
        ];
        let candidates = candidates_of(&rows, "USD/shares", Decimals::Finite(2));

        let expected_result: Vec<String> = vec![];

        let result = kept_quarters(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_quarter_when_another_filing_gives_its_amount_the_dates_of_the_year() {
        let rows = [
            (YEAR_START, NINE_MONTHS_END, "1318"),
            (YEAR_START, YEAR_END, "1780"),
            (LAST_QUARTER_START, YEAR_END, "462"),
            (YEAR_START, YEAR_END, "462"),
        ];
        let candidates = candidates_of(&rows, "USD", Decimals::Finite(0));

        let expected_result = vec!["462".to_owned()];

        let result = kept_quarters(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_quarter_when_the_nine_months_are_zero() {
        let rows = [
            (YEAR_START, NINE_MONTHS_END, "0"),
            (YEAR_START, YEAR_END, "500"),
            (LAST_QUARTER_START, YEAR_END, "500"),
        ];
        let candidates = candidates_of(&rows, "USD", Decimals::Finite(0));

        let expected_result = vec!["500".to_owned()];

        let result = kept_quarters(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_quarter_when_no_filing_reports_the_nine_months() {
        let rows = [
            (YEAR_START, YEAR_END, "500"),
            (LAST_QUARTER_START, YEAR_END, "500"),
        ];
        let candidates = candidates_of(&rows, "USD", Decimals::Finite(0));

        let expected_result = vec!["500".to_owned()];

        let result = kept_quarters(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_quarter_when_rounding_explains_the_nine_months() {
        let rows = [
            (YEAR_START, NINE_MONTHS_END, "1000000"),
            (YEAR_START, YEAR_END, "3000000"),
            (LAST_QUARTER_START, YEAR_END, "3000000"),
        ];
        let candidates = candidates_of(&rows, "USD", Decimals::Finite(-6));

        let expected_result = vec!["3000000".to_owned()];

        let result = kept_quarters(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_quarter_when_the_values_count_shares() {
        let rows = [
            (YEAR_START, NINE_MONTHS_END, "900"),
            (YEAR_START, YEAR_END, "900"),
            (LAST_QUARTER_START, YEAR_END, "900"),
        ];
        let candidates = candidates_of(&rows, "shares", Decimals::Finite(0));

        let expected_result = vec!["900".to_owned()];

        let result = kept_quarters(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_quarter_when_it_is_zero() {
        let rows = [
            (YEAR_START, NINE_MONTHS_END, "70"),
            (YEAR_START, YEAR_END, "0"),
            (LAST_QUARTER_START, YEAR_END, "0"),
        ];
        let candidates = candidates_of(&rows, "USD", Decimals::Finite(0));

        let expected_result = vec!["0".to_owned()];

        let result = kept_quarters(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_quarter_when_the_nine_months_have_other_dimensions() {
        let mut candidates = candidates_of(&NISOURCE, "USD", Decimals::Finite(0));
        candidates[0].dimensions = Dimensions::new([("BusinessSegments", "Cloud")])
            .expect("Given one hardcoded axis and member, the creation should always succeed");

        let expected_result = vec!["52829".to_owned()];

        let result = kept_quarters(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_quarter_when_the_year_of_a_cost_is_lower_than_its_nine_months() {
        let rows = [
            (YEAR_START, NINE_MONTHS_END, "1318"),
            (YEAR_START, YEAR_END, "462"),
            (LAST_QUARTER_START, YEAR_END, "462"),
        ];
        let mut candidates = candidates_of(&rows, "USD", Decimals::Finite(0));
        for candidate in &mut candidates {
            candidate.concept = IncomeStatementConcept::CostOfRevenue.element();
        }

        let expected_result = vec!["462".to_owned()];

        let result = kept_quarters(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_drop_the_quarter_when_only_another_value_of_the_year_is_lower_than_the_nine_months() {
        let rows = [
            (YEAR_START, NINE_MONTHS_END, "37432"),
            (YEAR_START, YEAR_END, "52829"),
            (LAST_QUARTER_START, YEAR_END, "52829"),
            (YEAR_START, YEAR_END, "15397"),
        ];
        let candidates = candidates_of(&rows, "USD", Decimals::Finite(0));

        let expected_result: Vec<String> = vec![];

        let result = kept_quarters(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_earnings_per_share_when_the_nine_months_are_small() {
        let rows = [
            (YEAR_START, NINE_MONTHS_END, "0.02"),
            (YEAR_START, YEAR_END, "1.00"),
            (LAST_QUARTER_START, YEAR_END, "1.00"),
        ];
        let candidates = candidates_of(&rows, "USD/shares", Decimals::Finite(2));

        let expected_result = vec!["1.00".to_owned()];

        let result = kept_quarters(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_loss_per_share_when_each_value_is_one_cent() {
        let rows = [
            (YEAR_START, NINE_MONTHS_END, "-0.01"),
            (YEAR_START, YEAR_END, "-0.01"),
            (LAST_QUARTER_START, YEAR_END, "-0.01"),
        ];
        let candidates = candidates_of(&rows, "USD/shares", Decimals::Infinite);

        let expected_result = vec!["-0.01".to_owned()];

        let result = kept_quarters(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_quarter_when_the_year_of_the_proceeds_is_lower_than_its_nine_months() {
        let rows = [
            (YEAR_START, NINE_MONTHS_END, "1318"),
            (YEAR_START, YEAR_END, "462"),
            (LAST_QUARTER_START, YEAR_END, "462"),
        ];
        let mut candidates = candidates_of(&rows, "USD", Decimals::Finite(0));
        for candidate in &mut candidates {
            candidate.concept = CashFlowConcept::InvestmentProceeds.element();
        }

        let expected_result = vec!["462".to_owned()];

        let result = kept_quarters(&candidates);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_quarter_when_the_nine_months_start_in_another_month() {
        let rows = [
            (date(2023, 12, 1), date(2024, 8, 31), "37432"),
            (YEAR_START, YEAR_END, "52829"),
            (LAST_QUARTER_START, YEAR_END, "52829"),
        ];
        let candidates = candidates_of(&rows, "USD", Decimals::Finite(0));

        let expected_result = vec!["52829".to_owned()];

        let result = kept_quarters(&candidates);

        assert_eq!(result, expected_result);
    }
}

//! # Index Date
//!
//! Provides the [`IndexDate`] type for the date of one EDGAR daily index.
//!
//! The SEC publishes the daily index of a date at
//! `https://www.sec.gov/Archives/edgar/daily-index/YYYY/QTRn/index.YYYYMMDD.json`. An
//! [`IndexDate`] gives the three date parts of that URL: [`IndexDate::year`],
//! [`IndexDate::quarter`], and [`IndexDate::basic_format`].
//!
//! ## Modules
//!
//! - [`constants`]: The [`FIRST_INDEX_DATE`].
//! - [`index_date_error`]: The [`IndexDateError`] returned when validation fails, and its
//!   [`InvalidIndexDateReason`].
//! - [`listing`]: The parser for the dates in the listing of a quarter folder.

use std::fmt::{self, Display, Formatter};

use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use serde::{Serialize, Serializer};

use crate::shared::quarter::Quarter;

pub mod constants;
pub mod index_date_error;
pub mod listing;

pub use constants::FIRST_INDEX_DATE;
pub use index_date_error::{IndexDateError, InvalidIndexDateReason};

/// The date of one EDGAR daily index.
///
/// Only [`IndexDate::new`] and the [`TryFrom`] impl create values. The date is never before
/// [`FIRST_INDEX_DATE`], and never after the current UTC date at the time of validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct IndexDate(Date);

impl IndexDate {
    /// Validates a string of the form `YYYY-MM-DD` into an [`IndexDate`].
    ///
    /// Trims surrounding whitespace before validation. Today is the current UTC date.
    ///
    /// # Errors
    ///
    /// Returns an [`IndexDateError`] if the input is not a calendar date of the form `YYYY-MM-DD`
    /// ([`InvalidIndexDateReason::InvalidIndexDateFormat`]), the date is before
    /// [`FIRST_INDEX_DATE`] ([`InvalidIndexDateReason::EarlyIndexDate`]), or the date is after
    /// today ([`InvalidIndexDateReason::FutureIndexDate`]).
    ///
    /// # Examples
    ///
    /// ```
    /// use sec::shared::index_date::IndexDate;
    ///
    /// let date = IndexDate::new(" 2026-10-27 ").expect("A hardcoded past date should always parse");
    ///
    /// let expected_result = "2026-10-27";
    ///
    /// let result = date.to_string();
    ///
    /// assert_eq!(result, expected_result);
    /// ```
    pub fn new(date: &str) -> Result<Self, IndexDateError> {
        validate(date, today_in_utc())
    }

    /// Returns the year of the date, the `YYYY` part of the URL.
    ///
    /// # Examples
    ///
    /// ```
    /// use sec::shared::index_date::IndexDate;
    ///
    /// let date = IndexDate::new("2026-10-27").expect("A hardcoded past date should always parse");
    ///
    /// let expected_result = 2026;
    ///
    /// let result = date.year();
    ///
    /// assert_eq!(result, expected_result);
    /// ```
    #[must_use]
    pub fn year(&self) -> i16 {
        self.0.year()
    }

    /// Returns the quarter folder of the date, `QTR1` to `QTR4`, the `QTRn` part of the URL.
    ///
    /// # Examples
    ///
    /// ```
    /// use sec::shared::index_date::IndexDate;
    ///
    /// let date = IndexDate::new("2026-10-27").expect("A hardcoded past date should always parse");
    ///
    /// let expected_result = "QTR4";
    ///
    /// let result = date.quarter();
    ///
    /// assert_eq!(result, expected_result);
    /// ```
    #[must_use]
    pub fn quarter(&self) -> &'static str {
        Quarter::of(self.0).folder()
    }

    /// Returns the date in the ISO 8601 basic format `YYYYMMDD`, the date part of the file name.
    ///
    /// # Examples
    ///
    /// ```
    /// use sec::shared::index_date::IndexDate;
    ///
    /// let date = IndexDate::new("2026-03-02").expect("A hardcoded past date should always parse");
    ///
    /// let expected_result = "20260302";
    ///
    /// let result = date.basic_format();
    ///
    /// assert_eq!(result, expected_result);
    /// ```
    #[must_use]
    pub fn basic_format(&self) -> String {
        self.0.strftime("%Y%m%d").to_string()
    }

    /// Returns the date as a [`Date`].
    #[must_use]
    pub const fn date(&self) -> Date {
        self.0
    }

    /// Returns the first day of the next quarter, or `None` if that day is after the current UTC
    /// date.
    #[must_use]
    pub fn first_day_of_next_quarter(&self) -> Option<Self> {
        first_day_of_next_quarter(self.0, today_in_utc())
    }
}

/// Returns the current UTC date.
fn today_in_utc() -> Date {
    TimeZone::UTC.to_datetime(Timestamp::now()).date()
}

/// Validates a date string against `today`.
fn validate(date: &str, today: Date) -> Result<IndexDate, IndexDateError> {
    let error = |reason| IndexDateError::new(reason, date);
    let parsed =
        parse(date.trim()).ok_or_else(|| error(InvalidIndexDateReason::InvalidIndexDateFormat))?;
    if parsed < FIRST_INDEX_DATE {
        return Err(error(InvalidIndexDateReason::EarlyIndexDate));
    }
    if parsed > today {
        return Err(error(InvalidIndexDateReason::FutureIndexDate { today }));
    }
    Ok(IndexDate(parsed))
}

/// Parses a trimmed `YYYY-MM-DD` string, or returns `None` if it has another form or names no
/// calendar date.
///
/// Checks the shape first, because the parser of [`Date`] also accepts other forms, such as a
/// sign or the basic format `YYYYMMDD`.
fn parse(date: &str) -> Option<Date> {
    let is_well_formed = date.len() == 10
        && date.bytes().enumerate().all(|(index, byte)| match index {
            4 | 7 => byte == b'-',
            _ => byte.is_ascii_digit(),
        });
    if !is_well_formed {
        return None;
    }
    date.parse().ok()
}

/// Returns the first day of the quarter after `date`, or `None` if that day is after `today`.
fn first_day_of_next_quarter(date: Date, today: Date) -> Option<IndexDate> {
    let next_quarter_start = Quarter::of(date).next().first_day()?;
    (next_quarter_start <= today).then_some(IndexDate(next_quarter_start))
}

impl Display for IndexDate {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl Serialize for IndexDate {
    /// Serializes the date in the form `YYYY-MM-DD`, for example `"2026-10-27"`.
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl TryFrom<&str> for IndexDate {
    type Error = IndexDateError;

    /// Delegates to [`IndexDate::new`].
    ///
    /// # Errors
    ///
    /// Returns an [`IndexDateError`] in the same cases as [`IndexDate::new`].
    fn try_from(date: &str) -> Result<Self, Self::Error> {
        Self::new(date)
    }
}

#[cfg(test)]
mod tests {
    use std::fmt::{Debug, Display};
    use std::hash::Hash;

    use jiff::civil::date;
    use pretty_assertions::assert_eq;
    use serde::Serialize;

    use super::*;

    /// A fixed today, so that the tests do not depend on the clock.
    fn today() -> Date {
        date(2026, 10, 30)
    }

    fn index_date(date: &str) -> IndexDate {
        validate(date, today())
            .expect("Given a hardcoded date before today, validation should always succeed")
    }

    fn quarters(dates: [&str; 2]) -> [&'static str; 2] {
        dates.map(|date| index_date(date).quarter())
    }

    fn rejection_reason(date: &str) -> Option<InvalidIndexDateReason> {
        validate(date, today()).err().map(|error| error.reason)
    }

    const fn implements_request_input_traits<
        T: Debug + Display + Clone + Eq + Ord + Hash + Serialize + Send + Sync + Unpin,
    >() {
    }
    #[test]
    const fn should_implement_request_input_traits_for_index_date() {
        implements_request_input_traits::<IndexDate>();
    }

    #[test]
    fn should_return_the_first_day_of_the_next_quarter_when_it_is_not_after_today() {
        let date = index_date("2026-05-15").0;
        let today = today();

        let expected_result = Some(index_date("2026-07-01"));

        let result = first_day_of_next_quarter(date, today);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_january_first_of_the_next_year_for_a_date_in_qtr4() {
        let date = index_date("2025-12-31").0;
        let today = today();

        let expected_result = Some(index_date("2026-01-01"));

        let result = first_day_of_next_quarter(date, today);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_first_day_of_the_next_quarter_when_it_is_today() {
        let date = index_date("2026-09-30").0;
        let today = index_date("2026-10-01").0;

        let expected_result = Some(index_date("2026-10-01"));

        let result = first_day_of_next_quarter(date, today);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_next_quarter_starts_after_today() {
        let date = index_date("2026-10-27").0;
        let today = today();

        let expected_result = None;

        let result = first_day_of_next_quarter(date, today);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_parse_the_date_when_input_has_the_form_yyyy_mm_dd() {
        let date_string = "2026-10-27";

        let expected_result = Ok(IndexDate(date(2026, 10, 27)));

        let result = validate(date_string, today());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_parse_the_date_when_input_has_surrounding_whitespace() {
        let date_string = " \t2026-10-27\n";

        let expected_result = validate("2026-10-27", today());

        let result = validate(date_string, today());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_accept_the_date_when_date_is_today() {
        let date_string = "2026-10-30";

        let expected_result = Ok(IndexDate(today()));

        let result = validate(date_string, today());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_reject_with_future_index_date_when_date_is_after_today() {
        let date_string = "2026-10-31";

        let expected_result = Some(InvalidIndexDateReason::FutureIndexDate { today: today() });

        let result = rejection_reason(date_string);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_reject_with_future_index_date_when_new_gets_a_date_in_year_9999() {
        let date_string = "9999-12-31";

        let expected_result = true;

        // The reason holds today's date, so the test checks only the variant.
        let result = matches!(
            IndexDate::new(date_string).map_err(|error| error.reason),
            Err(InvalidIndexDateReason::FutureIndexDate { .. })
        );

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_reject_with_invalid_format_when_input_is_not_a_yyyy_mm_dd_date() {
        let malformed_dates = [
            "",
            "2026",
            "20261027",
            "2026-1-27",
            "2026-10-7",
            "26-10-27",
            "2026/10/27",
            "+026-10-27",
            "2026-10-27T00:00",
            "２6-10-27",
            "2026-13-01",
            "2026-00-10",
            "2026-04-31",
            "2025-02-29",
        ];

        let expected_result =
            vec![Some(InvalidIndexDateReason::InvalidIndexDateFormat); malformed_dates.len()];

        let result: Vec<_> = malformed_dates.into_iter().map(rejection_reason).collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_accept_the_date_when_date_is_the_first_index_date() {
        let date_string = "1998-05-18";

        let expected_result = Ok(IndexDate(FIRST_INDEX_DATE));

        let result = validate(date_string, today());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_reject_with_early_index_date_when_date_is_before_the_first_index_date() {
        let date_string = "1998-05-17";

        let expected_result = Some(InvalidIndexDateReason::EarlyIndexDate);

        let result = rejection_reason(date_string);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_reject_with_early_index_date_when_year_is_0000() {
        let date_string = "0000-01-01";

        let expected_result = Some(InvalidIndexDateReason::EarlyIndexDate);

        let result = rejection_reason(date_string);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_accept_february_29_when_year_is_a_leap_year() {
        let date_string = "2024-02-29";

        let expected_result = None;

        let result = validate(date_string, today()).err();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_switch_from_qtr1_to_qtr2_when_date_crosses_april_1() {
        let date_strings = ["2026-03-31", "2026-04-01"];

        let expected_result = ["QTR1", "QTR2"];

        let result = quarters(date_strings);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_switch_from_qtr2_to_qtr3_when_date_crosses_july_1() {
        let date_strings = ["2026-06-30", "2026-07-01"];

        let expected_result = ["QTR2", "QTR3"];

        let result = quarters(date_strings);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_switch_from_qtr3_to_qtr4_when_date_crosses_october_1() {
        let date_strings = ["2026-09-30", "2026-10-01"];

        let expected_result = ["QTR3", "QTR4"];

        let result = quarters(date_strings);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_switch_from_qtr4_to_qtr1_when_date_crosses_january_1() {
        let date_strings = ["2025-12-31", "2026-01-01"];

        let expected_result = ["QTR4", "QTR1"];

        let result = quarters(date_strings);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_year_when_date_is_on_new_years_eve() {
        let date = index_date("2025-12-31");

        let expected_result = 2025;

        let result = date.year();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_zero_padded_basic_format_when_month_and_day_have_one_digit() {
        let date = index_date("2026-01-02");

        let expected_result = "20260102";

        let result = date.basic_format();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_serialize_the_yyyy_mm_dd_form_for_index_dates() {
        let date = index_date("2026-01-02");

        let expected_result = "\"2026-01-02\"";

        let result = serde_json::to_string(&date)
            .expect("Serializing a date as a JSON string should always succeed");

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_order_earlier_date_first_for_index_dates() {
        let earlier_date = index_date("2025-12-31");
        let later_date = index_date("2026-01-01");

        let expected_result = true;

        let result = earlier_date < later_date;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_parse_the_same_date_when_try_from_is_called() {
        let date_string = "2026-10-27";

        let expected_result = IndexDate::new(date_string);

        let result = IndexDate::try_from(date_string);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_parse_the_serialized_string_back_to_the_same_index_date() {
        let date = index_date("2026-01-02");
        let serialized: String = serde_json::from_value(
            serde_json::to_value(date)
                .expect("Serializing a date as a JSON string should always succeed"),
        )
        .expect(
            "Given a date serialized as a JSON string, reading the string should always succeed",
        );

        let expected_result = Ok(date);

        let result = validate(&serialized, today());

        assert_eq!(result, expected_result);
    }
}

//! # Answer Header
//!
//! Provides [`AnswerHeader`], the keys that every answer with figures of a company starts with, and
//! the rules that the tools for figures share.

use std::ops::RangeInclusive;

use jiff::ToSpan;
use jiff::civil::Date;
use serde::Serialize;

use super::ToolError;
use crate::shared::company_file::{CompanyFile, Figures};
use crate::shared::listed_company::ListedCompany;

/// How many periods a call can ask for.
pub const PERIODS: RangeInclusive<u32> = 1..=12;

/// How many periods an answer holds if the call names no number.
pub const DEFAULT_PERIODS: u32 = 5;

/// Says what an empty figure means.
pub const EMPTY_FIGURE_NOTE: &str = "null means that we have no value. It does not mean 0.";

/// The age in months above which the latest fiscal year of an answer is old.
///
/// A company that files on time shows a year until the next annual report, which comes at most
/// about 16 months after the year ends. If the company changes its fiscal year, the
/// next annual report can come later.
pub const OLD_YEAR_MONTHS: i32 = 18;

/// The age in months above which the latest fiscal quarter of an answer is old.
///
/// A company that files on time shows a third quarter until the annual report, which comes at most
/// about 7 months after the quarter ends.
pub const OLD_QUARTER_MONTHS: i32 = 9;

/// Names the company, the currency, and the date of the figures of an answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AnswerHeader {
    /// The company of the figures.
    pub company: ListedCompany,
    /// The currency of each amount, such as `USD`.
    pub currency: String,
    /// The date of the data.
    pub data_date: Date,
    /// The address of the page of the company on our website.
    pub company_page: String,
}

impl AnswerHeader {
    /// Returns the header for the figures of `file`. The page of the company is on `site_url`.
    #[must_use]
    pub fn new(file: &CompanyFile, site_url: &str) -> Self {
        Self {
            company: ListedCompany {
                cik: file.company.cik.clone(),
                name: file.company.name.clone(),
                tickers: file.company.tickers.clone(),
            },
            currency: file.company.currency.clone(),
            data_date: file.as_of,
            company_page: format!("{site_url}/companies/{}", file.company.cik),
        }
    }
}

/// Returns how many periods the answer holds: the number of the call, or [`DEFAULT_PERIODS`].
///
/// # Errors
///
/// Returns [`ToolError::InvalidPeriods`] if the number is outside [`PERIODS`].
pub fn period_count(periods: Option<u32>) -> Result<usize, ToolError> {
    let periods = periods.unwrap_or(DEFAULT_PERIODS);
    if PERIODS.contains(&periods) {
        usize::try_from(periods).map_err(|_| ToolError::InvalidPeriods)
    } else {
        Err(ToolError::InvalidPeriods)
    }
}

/// Returns the last `count` entries of `values`, or all of them if there are fewer.
#[must_use]
pub fn latest<T>(values: &[T], count: usize) -> &[T] {
    &values[values.len().saturating_sub(count)..]
}

/// Returns `true` if a figure is empty.
#[must_use]
pub fn has_an_empty_figure(figures: &Figures) -> bool {
    figures.iter().any(Option::is_none)
}

/// Returns a note if the last of `period_ends` lies more than `months` before `data_date`.
///
/// If the month of the limit lacks the day, the last day of that month counts.
///
/// A file does not say why newer figures are missing, so the note gives no reason.
#[must_use]
pub fn old_figures_note(period_ends: &[Date], months: i32, data_date: Date) -> Option<String> {
    let latest_end = period_ends.last()?;
    let is_old = latest_end.saturating_add(months.months()) < data_date;
    is_old.then(|| {
        format!(
            "These figures are old. The latest period ends on {latest_end}, more than {months} \
             months before the date of the data. We have no newer figures of this kind, so do not \
             present these as current."
        )
    })
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn should_say_that_the_figures_are_old_when_the_latest_year_is_the_one_of_toyota() {
        let period_ends = [date(2019, 3, 31), date(2020, 3, 31)];
        let data_date = date(2026, 12, 28);

        let expected_result = Some(
            "These figures are old. The latest period ends on 2020-03-31, more than 18 months \
             before the date of the data. We have no newer figures of this kind, so do not present \
             these as current."
                .to_owned(),
        );

        let result = old_figures_note(&period_ends, OLD_YEAR_MONTHS, data_date);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_note_when_the_latest_year_ends_exactly_at_the_limit() {
        let period_ends = [date(2025, 6, 28)];
        let data_date = date(2026, 12, 28);

        let expected_result = None;

        let result = old_figures_note(&period_ends, OLD_YEAR_MONTHS, data_date);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_a_note_when_the_latest_year_ends_one_day_past_the_limit() {
        let period_ends = [date(2025, 6, 27)];
        let data_date = date(2026, 12, 28);

        let expected_result = Some(
            "These figures are old. The latest period ends on 2025-06-27, more than 18 months \
             before the date of the data. We have no newer figures of this kind, so do not present \
             these as current."
                .to_owned(),
        );

        let result = old_figures_note(&period_ends, OLD_YEAR_MONTHS, data_date);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_note_when_the_limit_falls_on_the_last_day_of_a_short_month() {
        let period_ends = [date(2025, 8, 31)];
        let data_date = date(2027, 2, 28);

        let expected_result = None;

        let result = old_figures_note(&period_ends, OLD_YEAR_MONTHS, data_date);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_a_note_when_the_data_is_one_day_past_the_limit_in_a_short_month() {
        let period_ends = [date(2025, 8, 31)];
        let data_date = date(2027, 3, 1);

        let expected_result = Some(
            "These figures are old. The latest period ends on 2025-08-31, more than 18 months \
             before the date of the data. We have no newer figures of this kind, so do not present \
             these as current."
                .to_owned(),
        );

        let result = old_figures_note(&period_ends, OLD_YEAR_MONTHS, data_date);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_note_when_the_answer_has_no_period() {
        let period_ends = [];
        let data_date = date(2026, 12, 28);

        let expected_result = None;

        let result = old_figures_note(&period_ends, OLD_YEAR_MONTHS, data_date);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_default_when_the_call_names_no_number_of_periods() {
        let periods = None;

        let expected_result = Ok(5);

        let result = period_count(periods);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_accept_the_most_periods_when_the_call_asks_for_twelve() {
        let periods = Some(12);

        let expected_result = Ok(12);

        let result = period_count(periods);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_call_asks_for_thirteen_periods() {
        let periods = Some(13);

        let expected_result = Err(ToolError::InvalidPeriods);

        let result = period_count(periods);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_call_asks_for_no_period() {
        let periods = Some(0);

        let expected_result = Err(ToolError::InvalidPeriods);

        let result = period_count(periods);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_every_entry_when_the_company_has_fewer_periods() {
        let values = [2025, 2026];

        let expected_result = [2025, 2026].as_slice();

        let result = latest(&values, 5);

        assert_eq!(result, expected_result);
    }
}

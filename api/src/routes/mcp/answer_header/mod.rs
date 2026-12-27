//! # Answer Header
//!
//! Provides [`AnswerHeader`], the keys that every answer with figures of a company starts with, and
//! the rules that the tools for figures share.

use std::ops::RangeInclusive;

use jiff::civil::Date;
use serde::Serialize;

use super::ToolError;
use crate::shared::cik::Cik;
use crate::shared::company_file::{CompanyFile, Figures};
use crate::shared::listed_company::ListedCompany;

/// How many periods a call can ask for.
pub const PERIODS: RangeInclusive<u32> = 1..=12;

/// How many periods an answer holds if the call names no number.
pub const DEFAULT_PERIODS: u32 = 5;

/// Says what an empty figure means.
pub const EMPTY_FIGURE_NOTE: &str = "null means that we have no value. It does not mean 0.";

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

/// Reads the CIK of a call.
///
/// # Errors
///
/// Returns [`ToolError::InvalidCik`] if `cik` is not 1 to 10 digits.
pub fn parse_cik(cik: &str) -> Result<Cik, ToolError> {
    Cik::parse(cik).map_err(|_| ToolError::InvalidCik)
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

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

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

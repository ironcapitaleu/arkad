//! # Unexpected Daily Index Format Error
//!
//! Provides the [`UnexpectedDailyIndexFormat`] error: the SEC sent no daily index
//! `index.YYYYMMDD.json` of a date, but the quarter listing names other daily files of that date.
//! The SEC publishes the day in a format that the job does not read. A rerun reads the same files,
//! so the error fails the run, unlike a missing daily index.
//!
//! [`ListedFileNames`] is the list of those file names in the error.

use std::fmt::{self, Display, Formatter};

use thiserror::Error;

use super::State as StateError;
use crate::shared::index_date::IndexDate;

/// Error for a date whose quarter listing names other daily files but not the daily index the job
/// reads, tagged with the state it occurred in.
#[derive(Error, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[error(
    "[UnexpectedDailyIndexFormat] The quarter listing names other daily files of the date but not the daily index the job reads, Date: '{index_date}', Expected: 'index.{}.json', Listed: '{listed_files}'",
    index_date.basic_format()
)]
pub struct UnexpectedDailyIndexFormat {
    /// The name of the state where the error occurred.
    pub state_name: String,
    /// The date of the daily index.
    pub index_date: IndexDate,
    /// The names of the daily files of the date in the quarter listing.
    pub listed_files: ListedFileNames,
}

impl UnexpectedDailyIndexFormat {
    /// Creates a new state-level [`UnexpectedDailyIndexFormat`] error.
    #[must_use]
    pub fn new(
        state_name: impl Into<String>,
        index_date: IndexDate,
        listed_files: Vec<String>,
    ) -> Self {
        Self {
            state_name: state_name.into(),
            index_date,
            listed_files: ListedFileNames(listed_files),
        }
    }
}

impl From<UnexpectedDailyIndexFormat> for StateError {
    /// Converts an [`UnexpectedDailyIndexFormat`] into a
    /// [`StateError::UnexpectedDailyIndexFormat`] variant.
    fn from(error: UnexpectedDailyIndexFormat) -> Self {
        Self::UnexpectedDailyIndexFormat(error)
    }
}

/// The names of the files that a quarter listing names for one date, in listing order.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ListedFileNames(pub Vec<String>);

impl Display for ListedFileNames {
    /// Writes the names separated by `, `.
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        write!(f, "{}", self.0.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn sample_error() -> UnexpectedDailyIndexFormat {
        let index_date = IndexDate::new("2026-12-07")
            .expect("Given a hardcoded past date, validation should always succeed");
        UnexpectedDailyIndexFormat::new(
            "Download Daily Index",
            index_date,
            vec![
                "company.20261207.idx".to_string(),
                "form.20261207.idx".to_string(),
            ],
        )
    }

    #[test]
    fn should_convert_to_state_error_when_into_is_called() {
        let error = sample_error();

        let expected_result = StateError::UnexpectedDailyIndexFormat(sample_error());

        let result: StateError = error.into();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_date_the_expected_file_and_the_listed_files_when_displayed() {
        let error = sample_error();

        let expected_result = "[UnexpectedDailyIndexFormat] The quarter listing names other daily files of the date but not the daily index the job reads, Date: '2026-12-07', Expected: 'index.20261207.json', Listed: 'company.20261207.idx, form.20261207.idx'";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_unexpected_daily_index_format() {
        implements_auto_traits::<UnexpectedDailyIndexFormat>();
    }
}

//! # Form Index Errors
//!
//! Provides the [`FormIndexError`] returned by
//! [`parse_form_index`](super::parse_form_index) and
//! [`parse_daily_index_json`](super::parse_daily_index_json), and the
//! [`InvalidFormIndexLineReason`] describing why a line or an entry is malformed.

use std::fmt::{self, Display, Formatter};

use thiserror::Error;

use crate::shared::cik::CikError;

/// Error indicating that a daily index or a full index could not be parsed into rows.
#[non_exhaustive]
#[derive(Debug, Error, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FormIndexError {
    /// No line of the text starts with `---`, so the parser cannot find where the rows start.
    #[error(
        "[MissingFormIndexHeader] The index has no line that starts with '---' before its rows"
    )]
    MissingFormIndexHeader,
    /// A row line does not hold a form, a CIK, a date filed, and a file name.
    #[error(
        "[InvalidFormIndexLine] Line {line_number} of the index is malformed, Reason: '{reason}'"
    )]
    InvalidFormIndexLine {
        /// The number of the line in the whole text, counted from 1.
        line_number: usize,
        /// The reason why the line is malformed.
        reason: InvalidFormIndexLineReason,
    },
    /// The CIK field of a row line fails [`Cik`](crate::shared::cik::Cik) validation.
    #[error(
        "[InvalidFormIndexCik] Line {line_number} of the index has an invalid CIK, Caused by: {source}"
    )]
    InvalidFormIndexCik {
        /// The number of the line in the whole text, counted from 1.
        line_number: usize,
        /// The error of the CIK validation.
        #[source]
        source: CikError,
    },
    /// The bytes of a JSON daily index are not a JSON list of entries with the fields `cik`,
    /// `formType`, `dateFiled`, and `fileName`.
    #[error("[InvalidJsonIndex] The index is not a JSON list of filings, Reason: '{reason}'")]
    InvalidJsonIndex {
        /// The error text of the JSON parser.
        reason: String,
    },
    /// An entry of a JSON daily index has a date filed or a file name of the wrong shape.
    #[error(
        "[InvalidJsonIndexEntry] Entry {entry_number} of the index is malformed, Reason: '{reason}'"
    )]
    InvalidJsonIndexEntry {
        /// The number of the entry in the list, counted from 1.
        entry_number: usize,
        /// The reason why the entry is malformed.
        reason: InvalidFormIndexLineReason,
    },
    /// The `cik` field of an entry of a JSON daily index fails [`Cik`](crate::shared::cik::Cik)
    /// validation.
    #[error(
        "[InvalidJsonIndexCik] Entry {entry_number} of the index has an invalid CIK, Caused by: {source}"
    )]
    InvalidJsonIndexCik {
        /// The number of the entry in the list, counted from 1.
        entry_number: usize,
        /// The error of the CIK validation.
        #[source]
        source: CikError,
    },
}

/// Enum representing the reason why a line of a form index, or an entry of a JSON daily index, is
/// malformed.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum InvalidFormIndexLineReason {
    /// The line has fewer fields than a row.
    MissingField,
    /// The date filed field is not a date of the form `YYYYMMDD` or `YYYY-MM-DD`.
    InvalidFiledDate {
        /// The text of the date filed field.
        filed_date: String,
    },
    /// The file name does not end in an accession number of the form `0000000000-00-000000.txt`.
    InvalidFileName {
        /// The text of the file name field.
        file_name: String,
    },
}

impl Display for InvalidFormIndexLineReason {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        match self {
            Self::MissingField => write!(
                f,
                "Expected a form, a company name, a CIK, a date filed, and a file name"
            ),
            Self::InvalidFiledDate { filed_date } => write!(
                f,
                "The date filed '{filed_date}' is not a date of the form YYYYMMDD or YYYY-MM-DD"
            ),
            Self::InvalidFileName { file_name } => write!(
                f,
                "The file name '{file_name}' does not end in an accession number and '.txt'"
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error;

    use pretty_assertions::assert_eq;

    use super::*;
    use crate::shared::cik::InvalidCikReason;

    fn invalid_cik_error() -> FormIndexError {
        FormIndexError::InvalidFormIndexCik {
            line_number: 12,
            source: CikError::new(InvalidCikReason::ContainsNonNumericCharacters, "12A"),
        }
    }

    #[test]
    fn should_format_display_when_header_is_missing() {
        let error = FormIndexError::MissingFormIndexHeader;

        let expected_result =
            "[MissingFormIndexHeader] The index has no line that starts with '---' before its rows";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_format_display_with_line_number_and_reason_when_field_is_missing() {
        let error = FormIndexError::InvalidFormIndexLine {
            line_number: 12,
            reason: InvalidFormIndexLineReason::MissingField,
        };

        let expected_result = "[InvalidFormIndexLine] Line 12 of the index is malformed, Reason: 'Expected a form, a company name, a CIK, a date filed, and a file name'";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_chain_cik_error_after_caused_by_when_cik_is_invalid() {
        let error = invalid_cik_error();

        let expected_result = format!(
            "[InvalidFormIndexCik] Line 12 of the index has an invalid CIK, Caused by: {}",
            CikError::new(InvalidCikReason::ContainsNonNumericCharacters, "12A")
        );

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_expose_cik_error_as_source_when_cik_is_invalid() {
        let error = invalid_cik_error();

        let expected_result = Some(CikError::new(
            InvalidCikReason::ContainsNonNumericCharacters,
            "12A",
        ));

        let result = error
            .source()
            .and_then(|source| source.downcast_ref::<CikError>())
            .cloned();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_format_display_with_the_reason_when_the_json_index_does_not_parse() {
        let error = FormIndexError::InvalidJsonIndex {
            reason: "expected `,` or `]` at line 1 column 9".to_string(),
        };

        let expected_result = "[InvalidJsonIndex] The index is not a JSON list of filings, Reason: 'expected `,` or `]` at line 1 column 9'";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_format_display_with_entry_number_and_reason_when_a_json_entry_is_malformed() {
        let error = FormIndexError::InvalidJsonIndexEntry {
            entry_number: 3,
            reason: InvalidFormIndexLineReason::InvalidFiledDate {
                filed_date: "2026-12-7".to_string(),
            },
        };

        let expected_result = "[InvalidJsonIndexEntry] Entry 3 of the index is malformed, Reason: 'The date filed '2026-12-7' is not a date of the form YYYYMMDD or YYYY-MM-DD'";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_chain_cik_error_after_caused_by_when_a_json_entry_has_an_invalid_cik() {
        let error = FormIndexError::InvalidJsonIndexCik {
            entry_number: 3,
            source: CikError::new(InvalidCikReason::ContainsNonNumericCharacters, "12A"),
        };

        let expected_result = format!(
            "[InvalidJsonIndexCik] Entry 3 of the index has an invalid CIK, Caused by: {}",
            CikError::new(InvalidCikReason::ContainsNonNumericCharacters, "12A")
        );

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_format_display_with_filed_date_when_filed_date_is_invalid() {
        let reason = InvalidFormIndexLineReason::InvalidFiledDate {
            filed_date: "20261332".to_string(),
        };

        let expected_result =
            "The date filed '20261332' is not a date of the form YYYYMMDD or YYYY-MM-DD";

        let result = reason.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_format_display_with_file_name_when_file_name_is_invalid() {
        let reason = InvalidFormIndexLineReason::InvalidFileName {
            file_name: "edgar/data/1/x.htm".to_string(),
        };

        let expected_result =
            "The file name 'edgar/data/1/x.htm' does not end in an accession number and '.txt'";

        let result = reason.to_string();

        assert_eq!(result, expected_result);
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_form_index_error() {
        implements_auto_traits::<FormIndexError>();
    }
}

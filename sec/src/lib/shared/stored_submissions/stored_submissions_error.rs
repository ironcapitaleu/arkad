//! # Stored Submissions Error
//!
//! Provides [`StoredSubmissionsError`], the error of a read of the SIC from a stored `submissions`
//! document.

use thiserror::Error;
use xbrl::core::invalid_value::InvalidValue;

/// The reason a read of the SIC from a stored `submissions` document fails.
#[non_exhaustive]
#[derive(Debug, Error, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StoredSubmissionsError {
    /// The document is not a JSON object with at most one `sic` field, or a JSON array with at most
    /// one element.
    #[error("[InvalidSubmissionsJson] Failed to parse the submissions JSON, Reason: '{reason}'")]
    InvalidSubmissionsJson {
        /// The message of the JSON parser.
        reason: String,
    },

    /// The `sic` field holds a JSON value that is neither a string nor `null`.
    #[error("[UnexpectedSicType] The field 'sic' holds a JSON {json_type}, not a string")]
    UnexpectedSicType {
        /// The JSON type of the value, for example `number`.
        json_type: &'static str,
    },

    /// The `sic` field breaks a rule of an industry code.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    InvalidIndustryCode(#[from] InvalidValue),
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_stored_submissions_error() {
        implements_auto_traits::<StoredSubmissionsError>();
    }

    #[test]
    fn should_display_the_json_type_when_the_sic_is_not_a_string() {
        let error = StoredSubmissionsError::UnexpectedSicType {
            json_type: "number",
        };

        let expected_result =
            "[UnexpectedSicType] The field 'sic' holds a JSON number, not a string";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_display_the_reason_when_the_json_does_not_parse() {
        let error = StoredSubmissionsError::InvalidSubmissionsJson {
            reason: "EOF while parsing an object at line 1 column 9".to_owned(),
        };

        let expected_result = "[InvalidSubmissionsJson] Failed to parse the submissions JSON, Reason: 'EOF while parsing an object at line 1 column 9'";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }
}

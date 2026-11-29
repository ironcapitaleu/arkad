//! # Stored Submissions
//!
//! Provides [`submissions_key`], the key of the stored `submissions` document of a company, and
//! [`industry_code`], which reads the SIC of the company from that document.
//!
//! ## Modules
//!
//! - [`constants`]: The parts of the key, [`SUBMISSIONS_KEY_PREFIX`] and
//!   [`SUBMISSIONS_KEY_SUFFIX`].
//! - [`stored_submissions_error`]: The [`StoredSubmissionsError`] of a read of the SIC.

use serde::Deserialize;
use serde_json::Value;
use storage::implementations::repository::filesystem::DocumentKey;
use xbrl::core::filing::IndustryCode;

use crate::shared::cik::Cik;

pub mod constants;
pub mod stored_submissions_error;

pub use constants::{SUBMISSIONS_KEY_PREFIX, SUBMISSIONS_KEY_SUFFIX};
pub use stored_submissions_error::StoredSubmissionsError;

/// The fields of a `submissions` document that the transform reads.
#[derive(Deserialize)]
struct SubmissionsFields {
    #[serde(default)]
    sic: Value,
}

/// Returns the key `sec/submissions/CIK##########.json` of the stored `submissions` document of a
/// company.
///
/// # Panics
///
/// Never panics: a CIK of 10 digits holds no path separator, so the key path is always valid.
///
/// # Examples
///
/// ```
/// use sec::shared::cik::Cik;
/// use sec::shared::stored_submissions::submissions_key;
///
/// let cik = Cik::new("1067983").expect("A hardcoded valid CIK should always parse");
///
/// let expected_result = "sec/submissions/CIK0001067983.json";
///
/// let result = submissions_key(&cik).as_path().display().to_string();
///
/// assert_eq!(result, expected_result);
/// ```
#[must_use]
pub fn submissions_key(cik: &Cik) -> DocumentKey {
    DocumentKey::new(format!(
        "{SUBMISSIONS_KEY_PREFIX}{cik}{SUBMISSIONS_KEY_SUFFIX}"
    ))
    .expect("Given a CIK of 10 digits, the relative key path should always be valid")
}

/// Reads the SIC of the company from the bytes of its `submissions` document.
///
/// Returns `None` if the document has no `sic` field, or if the field is `null` or empty. The SEC
/// sends an empty `sic` for a company without an industry.
///
/// # Errors
///
/// Returns [`StoredSubmissionsError::InvalidSubmissionsJson`] if the bytes are not a JSON object
/// with at most one `sic` field, or a JSON array with at most one element. Returns
/// [`StoredSubmissionsError::UnexpectedSicType`] if `sic` is neither a string nor `null`, and
/// [`StoredSubmissionsError::InvalidIndustryCode`] if `sic` holds whitespace.
///
/// # Examples
///
/// ```
/// use sec::shared::stored_submissions::industry_code;
/// use xbrl::core::filing::IndustryCode;
///
/// let document = br#"{"cik":"1067983","sic":"6331","name":"BERKSHIRE HATHAWAY INC"}"#;
///
/// let expected_result = Some(
///     IndustryCode::new(IndustryCode::SIC_SCHEME, "6331")
///         .expect("Given a hardcoded SIC of four digits, the code should always build"),
/// );
///
/// let result = industry_code(document)
///     .expect("Given a JSON object with a SIC string, the read should always succeed");
///
/// assert_eq!(result, expected_result);
/// ```
pub fn industry_code(document: &[u8]) -> Result<Option<IndustryCode>, StoredSubmissionsError> {
    let fields: SubmissionsFields = serde_json::from_slice(document).map_err(|error| {
        StoredSubmissionsError::InvalidSubmissionsJson {
            reason: error.to_string(),
        }
    })?;
    let json_type = match fields.sic {
        Value::Null => return Ok(None),
        Value::String(sic) if sic.is_empty() => return Ok(None),
        Value::String(sic) => {
            return Ok(Some(IndustryCode::new(IndustryCode::SIC_SCHEME, sic)?));
        }
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    };
    Err(StoredSubmissionsError::UnexpectedSicType { json_type })
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use xbrl::core::invalid_value::{InvalidValue, InvalidValueReason};

    use super::*;
    use crate::tests::fixtures::data::submissions::SAMPLE_SUBMISSIONS_JSON;

    #[test]
    fn should_read_the_sic_for_the_sample_submissions_document() {
        let document = SAMPLE_SUBMISSIONS_JSON;

        let expected_result = Ok(Some(
            IndustryCode::new("sic", "6331")
                .expect("Given a hardcoded SIC of four digits, the code should always build"),
        ));

        let result = industry_code(document);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_sic_is_empty() {
        let document = br#"{"cik":"1067983","sic":""}"#;

        let expected_result = Ok(None);

        let result = industry_code(document);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_document_has_no_sic() {
        let document = br#"{"cik":"1067983"}"#;

        let expected_result = Ok(None);

        let result = industry_code(document);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_sic_is_null() {
        let document = br#"{"sic":null}"#;

        let expected_result = Ok(None);

        let result = industry_code(document);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_unexpected_sic_type_when_the_sic_is_a_number() {
        let document = br#"{"sic":6331}"#;

        let expected_result = Err(StoredSubmissionsError::UnexpectedSicType {
            json_type: "number",
        });

        let result = industry_code(document);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_invalid_submissions_json_when_the_document_is_cut_off() {
        let document = br#"{"sic":"#;

        let expected_result = Err(StoredSubmissionsError::InvalidSubmissionsJson {
            reason: "EOF while parsing a value at line 1 column 7".to_owned(),
        });

        let result = industry_code(document);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_invalid_industry_code_when_the_sic_holds_whitespace() {
        let document = br#"{"sic":"63 31"}"#;

        let expected_result = Err(StoredSubmissionsError::InvalidIndustryCode(InvalidValue {
            type_name: "IndustryCode",
            reason: InvalidValueReason::ContainsWhitespace,
            input: "63 31".to_owned(),
        }));

        let result = industry_code(document);

        assert_eq!(result, expected_result);
    }
}

//! # Parsing Errors
//!
//! Error types for failures during the parse of SEC JSON, of Notes rows, and of instance documents.

use thiserror::Error;

use crate::core::filing::FilingId;
use crate::core::invalid_value::InvalidValue;

pub mod invalid_data_point;
pub mod invalid_json;
pub mod missing_top_level_key;

/// Specific parsing failure variants.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Error)]
pub enum ParseErrorKind {
    /// The input cannot be parsed as valid JSON (malformed bytes).
    #[error("[InvalidJson] Failed to parse JSON body, Reason: '{reason}'")]
    InvalidJson {
        /// Description of the deserialization failure.
        reason: String,
    },

    /// The JSON is valid but does not match the expected schema. Keys may be missing or their values may have the wrong type.
    #[error("[UnexpectedJsonSchema] Unexpected JSON schema, Reason: '{reason}'")]
    UnexpectedJsonSchema {
        /// Description of what was expected vs what was found.
        reason: String,
    },

    /// A required top-level key is missing from the response.
    #[error("[MissingTopLevelKey] Required key '{key}' not found in response")]
    MissingTopLevelKey {
        /// The name of the missing key.
        key: String,
    },

    /// A data point within a concept could not be parsed.
    #[error("[InvalidDataPoint] Invalid data point for concept '{concept}', Reason: '{reason}'")]
    InvalidDataPoint {
        /// The concept name the data point belongs to.
        concept: String,
        /// Description of what went wrong.
        reason: String,
    },

    /// A key or a value of a data point breaks a rule of its core type, for example an end before
    /// the start.
    #[error(
        "[InvalidDataPointValue] Invalid value in a data point of concept '{concept}', Caused by: {source}"
    )]
    InvalidDataPointValue {
        /// The concept name the data point belongs to.
        concept: String,
        /// The rule the value breaks.
        #[source]
        source: InvalidValue,
    },

    /// The `sub` row of a Notes filing breaks a rule of a core type, so the filing has no
    /// [`Filing`](crate::core::filing::Filing).
    #[error(
        "[InvalidSubmissionRow] Invalid sub row of the Notes filing '{adsh}', Caused by: {source}"
    )]
    InvalidSubmissionRow {
        /// The accession number of the filing.
        adsh: String,
        /// The rule the row breaks.
        #[source]
        source: InvalidValue,
    },

    /// The text of an instance document is not well-formed XML.
    #[error(
        "[InvalidXml] Failed to parse the instance document of the filing '{filing}', Reason: '{reason}'"
    )]
    InvalidXml {
        /// The filing.
        filing: FilingId,
        /// The error of the XML parser.
        reason: String,
    },

    /// The label file `lab.xml` of a filing is not well-formed XML.
    #[error(
        "[InvalidLabelXml] Failed to parse the label file of the filing '{filing}', Reason: '{reason}'"
    )]
    InvalidLabelXml {
        /// The filing.
        filing: FilingId,
        /// The error of the XML parser.
        reason: String,
    },

    /// The calculation file `cal.xml` of a filing is not well-formed XML, or one of its arcs does not
    /// give a parent, a child, and a weight.
    #[error(
        "[InvalidCalculationFile] Failed to parse the calculation file of the filing '{filing}', Reason: '{reason}'"
    )]
    InvalidCalculationFile {
        /// The filing.
        filing: FilingId,
        /// The error of the XML parser, or the rule that the arc breaks.
        reason: String,
    },

    /// A cover fact of an instance document is missing or breaks a rule of a core type, so the
    /// filing has no [`Filing`](crate::core::filing::Filing).
    #[error(
        "[InvalidInstanceFiling] Invalid cover facts in the instance document of the filing '{filing}', Caused by: {source}"
    )]
    InvalidInstanceFiling {
        /// The filing.
        filing: FilingId,
        /// The rule the cover facts break.
        #[source]
        source: InvalidValue,
    },
}

#[cfg(test)]
mod tests {
    use std::hash::Hash;

    use super::*;

    const fn is_value_type<T: Clone + Eq + Ord + Hash>() {}

    #[test]
    const fn should_be_a_value_type_for_parse_error_kind() {
        is_value_type::<ParseErrorKind>();
    }
}

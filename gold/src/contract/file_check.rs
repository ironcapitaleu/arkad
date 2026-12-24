//! # File Check
//!
//! Provides the [`FileCheck`] that names a check of a file, and the [`CheckFailure`] of a file
//! that fails one.

use std::fmt::{self, Display, Formatter};

/// A check that the export runs on each file before it writes a release. The variants follow the
/// order in which the export runs the checks.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FileCheck {
    /// The kind of the row is `companies`, `screener`, `company`, or `layouts`.
    Kind,
    /// The path fits the kind and the CIK of the row, such as `companies/<cik>.json`.
    Path,
    /// No other row has the same path.
    UniquePath,
    /// The body is JSON text.
    Json,
    /// The body passes the JSON Schema of its kind.
    Schema,
    /// All arrays of each table of the body have the same length.
    TableLengths,
    /// Each fiscal year end of the segments is an annual period end of the financials.
    SegmentYears,
    /// The filed facts of each value with provenance give the value.
    Provenance,
    /// The schema version of the row is the `schema_version` of the body.
    SchemaVersion,
    /// The body of a company file names the CIK of its row.
    BodyCik,
    /// The company list names each company file, and each company of the list has a file.
    CompanyListing,
}

impl Display for FileCheck {
    /// Writes the name of the check in `snake_case`, such as `table_lengths`.
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Kind => "kind",
            Self::Path => "path",
            Self::UniquePath => "unique_path",
            Self::Json => "json",
            Self::Schema => "schema",
            Self::TableLengths => "table_lengths",
            Self::SegmentYears => "segment_years",
            Self::Provenance => "provenance",
            Self::SchemaVersion => "schema_version",
            Self::BodyCik => "body_cik",
            Self::CompanyListing => "company_listing",
        })
    }
}

/// The check that a file failed, and why.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CheckFailure {
    /// The check that failed.
    pub check: FileCheck,
    /// What in the file breaks the check.
    pub reason: String,
}

impl CheckFailure {
    /// Creates a [`CheckFailure`] of the check with the reason.
    #[must_use]
    pub fn new(check: FileCheck, reason: impl Into<String>) -> Self {
        Self {
            check,
            reason: reason.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn should_write_the_name_in_snake_case_when_displaying_a_check() {
        let check = FileCheck::TableLengths;

        let expected_result = "table_lengths";

        let result = check.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_body_cik_when_displaying_the_body_cik_check() {
        let check = FileCheck::BodyCik;

        let expected_result = "body_cik";

        let result = check.to_string();

        assert_eq!(result, expected_result);
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_check_failure() {
        implements_auto_traits::<CheckFailure>();
    }
}

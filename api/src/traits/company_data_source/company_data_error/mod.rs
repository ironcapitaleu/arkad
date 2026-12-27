//! # Company Data Error
//!
//! Provides the [`CompanyDataError`] for a read of the company data that gives no figures.

use thiserror::Error;

use crate::shared::cik::Cik;

/// Separates the reasons why a read of the company data gives no figures.
#[non_exhaustive]
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum CompanyDataError {
    /// The list of companies lacks this company.
    #[error("[UnknownCompany] The list of companies lacks CIK '{cik}'")]
    UnknownCompany {
        /// The CIK that the caller asked for.
        cik: Cik,
    },

    /// The source did not answer, lacks a file that it must have, or gave a file of another shape.
    #[error("[FailedCompanyDataRead] Reading '{file}' failed, Reason: '{reason}'")]
    FailedCompanyDataRead {
        /// The file that the source read, relative to its base.
        file: String,
        /// Why the read failed.
        reason: String,
    },

    /// The file has a version of the schema that this code does not know.
    #[error(
        "[UnsupportedSchemaVersion] File '{file}' has schema version {version}, supported is {supported}"
    )]
    UnsupportedSchemaVersion {
        /// The file that the source read, relative to its base.
        file: String,
        /// The version that the file names.
        version: u32,
        /// The version that this code reads.
        supported: u32,
    },
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_company_data_error() {
        implements_auto_traits::<CompanyDataError>();
    }

    #[test]
    fn should_name_the_cik_when_displaying_unknown_company() {
        let cik = Cik::parse("1").expect("Given a hardcoded digit, parsing it should succeed");
        let error = CompanyDataError::UnknownCompany { cik };

        let expected_result = "[UnknownCompany] The list of companies lacks CIK '0000000001'";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_file_and_the_reason_when_displaying_failed_company_data_read() {
        let error = CompanyDataError::FailedCompanyDataRead {
            file: "companies.json".to_owned(),
            reason: "no connection to the server".to_owned(),
        };

        let expected_result = "[FailedCompanyDataRead] Reading 'companies.json' failed, Reason: 'no connection to the server'";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_both_versions_when_displaying_unsupported_schema_version() {
        let error = CompanyDataError::UnsupportedSchemaVersion {
            file: "companies.json".to_owned(),
            version: 3,
            supported: 2,
        };

        let expected_result =
            "[UnsupportedSchemaVersion] File 'companies.json' has schema version 3, supported is 2";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }
}

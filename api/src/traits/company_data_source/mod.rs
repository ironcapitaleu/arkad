//! # Company Data Source
//!
//! Provides [`CompanyDataSource`], the port that reads the list of companies and the figures of
//! one company.
//!
//! ## Modules
//!
//! - [`company_data_error`]: The [`CompanyDataError`] for a read that gives no figures.

use std::sync::Arc;

use async_trait::async_trait;

use crate::shared::cik::Cik;
use crate::shared::company_file::CompanyFile;
use crate::shared::listed_company::ListedCompany;

pub mod company_data_error;

pub use company_data_error::CompanyDataError;

/// Reads the list of companies and the figures of one company.
///
/// Both methods return an [`Arc`], so an implementor can share one copy between its callers.
#[async_trait]
pub trait CompanyDataSource: Send + Sync {
    /// Reads the list of every company that has a file.
    ///
    /// # Errors
    ///
    /// - Returns [`CompanyDataError::FailedCompanyDataRead`] if the list cannot be read.
    /// - Returns [`CompanyDataError::UnsupportedSchemaVersion`] if its schema is not known.
    async fn companies(&self) -> Result<Arc<[ListedCompany]>, CompanyDataError>;

    /// Reads the figures of the company `cik`.
    ///
    /// # Errors
    ///
    /// - Returns [`CompanyDataError::UnknownCompany`] if the source has no file for `cik`, and the
    ///   list of companies lacks it.
    /// - Returns [`CompanyDataError::FailedCompanyDataRead`] if the file cannot be read, or if the
    ///   source has no file for `cik` and the list names it or cannot be read.
    /// - Returns [`CompanyDataError::UnsupportedSchemaVersion`] if the schema of a file that it
    ///   reads is not known.
    async fn company(&self, cik: &Cik) -> Result<Arc<CompanyFile>, CompanyDataError>;
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::tests::fixtures::fake_company_data_source::{
        FakeCompanyDataSource, sample_company_file,
    };

    fn cik(value: &str) -> Cik {
        Cik::parse(value).expect("Given a hardcoded CIK of digits, parsing it should succeed")
    }

    #[tokio::test]
    async fn should_return_the_file_when_the_source_holds_the_company() {
        let source = FakeCompanyDataSource::holding([sample_company_file()]);
        let known = cik("1");

        let expected_result = Ok(Arc::new(sample_company_file()));

        let result = source.company(&known).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_fail_with_unknown_company_when_the_source_lacks_the_company() {
        let source = FakeCompanyDataSource::holding([sample_company_file()]);
        let unknown = cik("2");

        let expected_result = Err(CompanyDataError::UnknownCompany { cik: cik("2") });

        let result = source.company(&unknown).await;

        assert_eq!(result, expected_result);
    }
}

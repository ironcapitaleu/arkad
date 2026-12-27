//! # Fake Company Data Source
//!
//! Provides [`FakeCompanyDataSource`], an in-memory [`CompanyDataSource`] for tests, and
//! [`sample_company_file`], a small company file with made-up figures.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use serde_json::json;

use crate::shared::cik::Cik;
use crate::shared::company_file::CompanyFile;
use crate::shared::listed_company::ListedCompany;
use crate::traits::company_data_source::{CompanyDataError, CompanyDataSource};

/// An in-memory [`CompanyDataSource`] that holds the files a test gives it.
///
/// The list of companies has one entry per file, in the order of the files.
/// [`FakeCompanyDataSource::reads`] counts the calls of both methods.
#[derive(Debug, Default)]
pub struct FakeCompanyDataSource {
    files: Vec<CompanyFile>,
    error: Option<CompanyDataError>,
    reads: AtomicUsize,
}

impl FakeCompanyDataSource {
    /// Creates a source that holds `files`.
    #[must_use]
    pub fn holding(files: impl IntoIterator<Item = CompanyFile>) -> Self {
        Self {
            files: files.into_iter().collect(),
            ..Self::default()
        }
    }

    /// Creates a source whose every read returns `error`.
    #[must_use]
    pub fn failing(error: CompanyDataError) -> Self {
        Self {
            error: Some(error),
            ..Self::default()
        }
    }

    /// Returns how many reads the source got.
    #[must_use]
    pub fn reads(&self) -> usize {
        self.reads.load(Ordering::SeqCst)
    }

    /// Counts one read, and returns the error of a failing source.
    fn read(&self) -> Result<(), CompanyDataError> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        self.error.clone().map_or(Ok(()), Err)
    }
}

#[async_trait]
impl CompanyDataSource for FakeCompanyDataSource {
    async fn companies(&self) -> Result<Arc<[ListedCompany]>, CompanyDataError> {
        self.read()?;
        let companies = self.files.iter().map(|file| ListedCompany {
            cik: file.company.cik.clone(),
            name: file.company.name.clone(),
            tickers: file.company.tickers.clone(),
        });
        Ok(companies.collect())
    }

    async fn company(&self, cik: &Cik) -> Result<Arc<CompanyFile>, CompanyDataError> {
        self.read()?;
        let file = self.files.iter().find(|file| file.company.cik == *cik);
        file.cloned()
            .map(Arc::new)
            .ok_or_else(|| CompanyDataError::UnknownCompany { cik: cik.clone() })
    }
}

/// Returns the file of a made-up company with the CIK 1, two years, one quarter, and one segment.
///
/// # Panics
///
/// Panics if the hardcoded JSON is not a [`CompanyFile`].
#[must_use]
pub fn sample_company_file() -> CompanyFile {
    serde_json::from_value(json!({
        "as_of": "2026-12-27",
        "company": {
            "cik": "0000000001", "name": "Sample Corp", "tickers": ["SMPL"], "currency": "USD"
        },
        "financials": {
            "annual": {
                "period_ends": ["2024-12-31", "2025-12-31"],
                "lines": { "Revenue": [100, 120], "Goodwill": [null, 7] },
                "derived": {},
                "metrics": { "gross_margin": [0.25, 0.5] }
            },
            "quarterly": {
                "period_ends": ["2026-09-30"],
                "lines": { "Revenue": [31] },
                "derived": { "Revenue": [true] },
                "metrics": { "gross_margin": [null] }
            }
        },
        "segments": {
            "fiscal_year_ends": ["2024-12-31", "2025-12-31"],
            "segments": [{
                "axis": "business", "member": "ToolsSegment", "name": "Tools",
                "full_name": "Tools", "parent_member": null,
                "revenue": [60, 70], "operating_income": [null, 9]
            }]
        }
    }))
    .expect("Given a hardcoded company file with every key, reading it should succeed")
}

//! # HTTP Company Data Source
//!
//! Provides [`HttpCompanyDataSource`], which reads the company data files over HTTP and caches
//! them.
//!
//! ## Modules
//!
//! - [`constants`]: The supported versions of the files, the limits of the cache, and the time
//!   limit of a read.

use std::fmt::Display;
use std::sync::Arc;

use async_trait::async_trait;
use moka::future::Cache;
use reqwest::StatusCode;
use reqwest::header::CONTENT_TYPE;
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::shared::cik::Cik;
use crate::shared::company_file::CompanyFile;
use crate::shared::listed_company::ListedCompany;
use crate::traits::company_data_source::{CompanyDataError, CompanyDataSource};

pub mod constants;

use constants::{
    COMPANIES_SCHEMA_VERSION, COMPANY_SCHEMA_VERSION, FILE_CAPACITY, FILE_TIME_TO_LIVE,
    READ_TIMEOUT,
};

/// The reason of a read whose file the server does not have.
const MISSING_FILE: &str = "the server has no such file";

/// The file that lists every company.
const COMPANIES_FILE: &str = "companies.json";

/// A [`CompanyDataSource`] that reads `companies.json` and `companies/{cik}.json` over HTTP.
///
/// - It keeps a file for [`FILE_TIME_TO_LIVE`] at most, and [`FILE_CAPACITY`] company files at most.
/// - It does not cache a failed read or an unknown company.
/// - Reads of one file at the same time share one request.
#[derive(Debug, Clone)]
pub struct HttpCompanyDataSource {
    client: reqwest::Client,
    base_url: String,
    companies: Cache<(), Arc<[ListedCompany]>>,
    files: Cache<Cik, Arc<CompanyFile>>,
}

impl HttpCompanyDataSource {
    /// Creates a source that reads the files below `base_url` with `client`.
    ///
    /// `base_url` is the address of the folder that holds `companies.json`, such as
    /// `https://example.com/data`. A slash at its end changes nothing.
    #[must_use]
    pub fn new(client: reqwest::Client, base_url: &str) -> Self {
        Self {
            client,
            base_url: base_url.trim_end_matches('/').to_owned(),
            companies: Cache::builder()
                .time_to_live(FILE_TIME_TO_LIVE)
                .max_capacity(1)
                .build(),
            files: Cache::builder()
                .time_to_live(FILE_TIME_TO_LIVE)
                .max_capacity(FILE_CAPACITY)
                .build(),
        }
    }

    async fn read_companies(&self) -> Result<Arc<[ListedCompany]>, CompanyDataError> {
        let body = self
            .fetch(COMPANIES_FILE)
            .await?
            .ok_or_else(|| failed_read(COMPANIES_FILE, MISSING_FILE))?;
        parse_companies(&body)
    }

    async fn read_company(&self, cik: &Cik) -> Result<Arc<CompanyFile>, CompanyDataError> {
        let file = format!("companies/{cik}.json");
        let Some(body) = self.fetch(&file).await? else {
            return Err(self.missing_file(&file, cik).await);
        };
        let company = parse_company(&file, &body)?;
        if company.company.cik != *cik {
            return Err(failed_read(&file, "the file holds another company"));
        }
        Ok(Arc::new(company))
    }

    /// Returns the error for a company without a `file`.
    ///
    /// A server at a wrong address has no file at all. So the company is unknown only if the list of
    /// companies lacks it.
    async fn missing_file(&self, file: &str, cik: &Cik) -> CompanyDataError {
        match self.companies().await {
            Err(error) => error,
            Ok(companies) if companies.iter().any(|company| company.cik == *cik) => {
                failed_read(file, MISSING_FILE)
            }
            Ok(_) => CompanyDataError::UnknownCompany { cik: cik.clone() },
        }
    }

    /// Fetches `file`, or `None` if the server does not have it.
    ///
    /// A web host can answer an unknown path with an HTML page and the status 200, so an HTML page
    /// counts as a missing file too.
    async fn fetch(&self, file: &str) -> Result<Option<Vec<u8>>, CompanyDataError> {
        let failed = |error| failed_request(file, error);
        let response = self
            .client
            .get(format!("{}/{file}", self.base_url))
            .timeout(READ_TIMEOUT)
            .send()
            .await
            .map_err(failed)?;
        if response.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        let response = response.error_for_status().map_err(failed)?;
        if is_html(&response) {
            return Ok(None);
        }
        let body = response.bytes().await.map_err(failed)?;
        Ok(Some(body.into()))
    }
}

#[async_trait]
impl CompanyDataSource for HttpCompanyDataSource {
    async fn companies(&self) -> Result<Arc<[ListedCompany]>, CompanyDataError> {
        self.companies
            .try_get_with((), self.read_companies())
            .await
            .map_err(Arc::unwrap_or_clone)
    }

    async fn company(&self, cik: &Cik) -> Result<Arc<CompanyFile>, CompanyDataError> {
        self.files
            .try_get_with(cik.clone(), self.read_company(cik))
            .await
            .map_err(Arc::unwrap_or_clone)
    }
}

fn is_html(response: &reqwest::Response) -> bool {
    response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.to_ascii_lowercase().starts_with("text/html"))
}

fn parse_company(file: &str, body: &[u8]) -> Result<CompanyFile, CompanyDataError> {
    let company: CompanyFile = parse(file, body, COMPANY_SCHEMA_VERSION)?;
    if !company.has_a_figure_per_period() {
        return Err(failed_read(
            file,
            "a list does not have one figure per period",
        ));
    }
    Ok(company)
}

fn parse_companies(body: &[u8]) -> Result<Arc<[ListedCompany]>, CompanyDataError> {
    let CompanyColumns { cik, name, tickers } =
        parse::<CompaniesFile>(COMPANIES_FILE, body, COMPANIES_SCHEMA_VERSION)?.columns;
    if cik.len() != name.len() || cik.len() != tickers.len() {
        return Err(failed_read(COMPANIES_FILE, "the columns differ in length"));
    }
    let rows = cik.into_iter().zip(name).zip(tickers);
    Ok(rows
        .map(|((cik, name), tickers)| ListedCompany { cik, name, tickers })
        .collect())
}

/// Reads `body` as a `T`, if its `schema_version` is `supported`.
fn parse<T: DeserializeOwned>(
    file: &str,
    body: &[u8],
    supported: u32,
) -> Result<T, CompanyDataError> {
    let failed = |error: serde_json::Error| failed_read(file, error);
    let Versioned { schema_version } = serde_json::from_slice(body).map_err(failed)?;
    if schema_version != supported {
        return Err(CompanyDataError::UnsupportedSchemaVersion {
            file: file.to_owned(),
            version: schema_version,
            supported,
        });
    }
    serde_json::from_slice(body).map_err(failed)
}

/// Returns the error of a request that failed. It names no address, and it tells a timeout from a
/// failed connection, which the text of [`reqwest::Error`] does not.
fn failed_request(file: &str, error: reqwest::Error) -> CompanyDataError {
    if error.is_timeout() {
        failed_read(file, "the server did not answer in time")
    } else if error.is_connect() {
        failed_read(file, "no connection to the server")
    } else {
        failed_read(file, error.without_url())
    }
}

fn failed_read(file: &str, reason: impl Display) -> CompanyDataError {
    CompanyDataError::FailedCompanyDataRead {
        file: file.to_owned(),
        reason: reason.to_string(),
    }
}

/// The key that every file has.
#[derive(Deserialize)]
struct Versioned {
    schema_version: u32,
}

/// `companies.json`, with one list per column.
#[derive(Deserialize)]
struct CompaniesFile {
    columns: CompanyColumns,
}

#[derive(Deserialize)]
struct CompanyColumns {
    cik: Vec<Cik>,
    name: Vec<String>,
    tickers: Vec<Vec<String>>,
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_http_company_data_source() {
        implements_auto_traits::<HttpCompanyDataSource>();
    }

    #[test]
    fn should_return_one_company_per_row_when_the_columns_have_equal_lengths() {
        let body = br#"{ "schema_version": 2,
            "columns": { "cik": ["0000320193"], "name": ["Apple Inc."], "tickers": [["AAPL"]] } }"#;

        let expected_result = Ok(Arc::from([ListedCompany {
            cik: Cik::parse("320193").expect("Given a hardcoded CIK, parsing it should succeed"),
            name: "Apple Inc.".to_owned(),
            tickers: vec!["AAPL".to_owned()],
        }]));

        let result = parse_companies(body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_columns_differ_in_length() {
        let body = br#"{ "schema_version": 2,
            "columns": { "cik": ["0000320193"], "name": [], "tickers": [["AAPL"]] } }"#;

        let expected_result = Err(failed_read(
            "companies.json",
            "the columns differ in length",
        ));

        let result = parse_companies(body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_unsupported_schema_version_when_the_file_names_a_new_version() {
        let body = br#"{ "schema_version": 5, "a_new_shape": true }"#;

        let expected_result = Err(CompanyDataError::UnsupportedSchemaVersion {
            file: "companies/0000320193.json".to_owned(),
            version: 5,
            supported: 4,
        });

        let result = parse_company("companies/0000320193.json", body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_a_line_of_a_company_file_lacks_a_period() {
        let body = br#"{ "schema_version": 4, "as_of": "2026-12-27",
            "company": { "cik": "0000000001", "name": "Sample", "tickers": [], "currency": "USD" },
            "financials": {
                "annual": { "period_ends": ["2025-12-31"], "lines": { "Revenue": [] },
                    "derived": {}, "metrics": {} },
                "quarterly": { "period_ends": [], "lines": {}, "derived": {}, "metrics": {} } },
            "segments": { "fiscal_year_ends": [], "segments": [] } }"#;

        let file = "companies/0000000001.json";

        let expected_result = Err(failed_read(
            file,
            "a list does not have one figure per period",
        ));

        let result = parse_company(file, body);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_file_has_no_schema_version() {
        let body = b"{}";

        let expected_result = Err(failed_read(
            "companies/0000320193.json",
            "missing field `schema_version` at line 1 column 2",
        ));

        let result = parse_company("companies/0000320193.json", body);

        assert_eq!(result, expected_result);
    }
}

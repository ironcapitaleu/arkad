//! # Raw Company Tickers
//!
//! Provides [`RawCompanyTickers`], the [`RawSource`] marker for the SEC file
//! `company_tickers.json`.

use crate::shared::raw_source::traits::RawSource;

/// Marks the SEC file `company_tickers.json`, as the SEC returns it.
///
/// The file lists the CIK, the ticker, and the title of each company with a ticker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RawCompanyTickers;

impl RawSource for RawCompanyTickers {
    const DOCUMENT_TYPE: &'static str = "raw_company_tickers";
    const DOCUMENT_TYPE_VERSION: u32 = 1;
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    const fn implements_raw_source<T: RawSource>() {}
    #[test]
    const fn should_implement_raw_source_for_raw_company_tickers() {
        implements_raw_source::<RawCompanyTickers>();
    }

    #[test]
    fn should_name_the_raw_company_tickers_document_type_for_raw_company_tickers() {
        let expected_result = "raw_company_tickers";

        let result = RawCompanyTickers::DOCUMENT_TYPE;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_document_type_version_one_for_raw_company_tickers() {
        let expected_result = 1;

        let result = RawCompanyTickers::DOCUMENT_TYPE_VERSION;

        assert_eq!(result, expected_result);
    }
}

//! # Listed Company
//!
//! Provides [`ListedCompany`], one entry of the list of companies.

use serde::Serialize;

use crate::shared::cik::Cik;

/// One entry of the list of companies: the names by which a user can find a company.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct ListedCompany {
    /// The CIK, the key of the company file.
    pub cik: Cik,
    /// The name of the company.
    pub name: String,
    /// The tickers, the main one first. Empty if the company has none.
    pub tickers: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_listed_company() {
        implements_auto_traits::<ListedCompany>();
    }
}

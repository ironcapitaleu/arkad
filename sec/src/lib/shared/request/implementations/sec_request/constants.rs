//! # SEC Request Constants
//!
//! URL fragments for SEC endpoints. The company-facts and submissions URLs put a CIK between their
//! prefix and suffix.
//! The Notes URL puts a Notes file name after its prefix. The daily-index URLs put the year and the
//! quarter folder after their prefix. The full-index URL does the same. The filing-folder URL puts the CIK and the accession number
//! after its prefix. The URL of `company_tickers.json` takes no input.

/// The company-facts URL prefix, placed before the CIK.
pub const SEC_COMPANY_FACTS_URL_PREFIX: &str = "https://data.sec.gov/api/xbrl/companyfacts/CIK";

/// The company-facts URL suffix, placed after the CIK (the data is served as JSON).
pub const SEC_COMPANY_FACTS_URL_SUFFIX: &str = ".json";

/// The submissions URL prefix, placed before the CIK.
pub const SEC_SUBMISSIONS_URL_PREFIX: &str = "https://data.sec.gov/submissions/CIK";

/// The submissions URL suffix, placed after the CIK (the data is served as JSON).
pub const SEC_SUBMISSIONS_URL_SUFFIX: &str = ".json";

/// The URL of the SEC file `company_tickers.json`.
pub const SEC_COMPANY_TICKERS_URL: &str = "https://www.sec.gov/files/company_tickers.json";

/// The Notes URL prefix, placed before the file name of a Notes file.
pub const SEC_NOTES_URL_PREFIX: &str =
    "https://www.sec.gov/files/dera/data/financial-statement-notes-data-sets/";

/// The daily-index URL prefix, placed before `YYYY/QTRn/`.
pub const SEC_DAILY_INDEX_URL_PREFIX: &str = "https://www.sec.gov/Archives/edgar/daily-index/";

/// The file name of the listing of a daily-index quarter folder.
pub const SEC_DAILY_INDEX_LISTING_FILE_NAME: &str = "index.json";

/// The full-index URL prefix, placed before `YYYY/QTRn/`.
pub const SEC_FULL_INDEX_URL_PREFIX: &str = "https://www.sec.gov/Archives/edgar/full-index/";

/// The file name of the full index of one quarter, with one row per filing, sorted by form.
pub const SEC_FULL_INDEX_FILE_NAME: &str = "form.idx";

/// The filing-folder URL prefix, placed before `<cik>/<accession number without dashes>/`.
pub const SEC_FILING_FOLDER_URL_PREFIX: &str = "https://www.sec.gov/Archives/edgar/data/";

/// The file name of the folder index of one filing.
pub const SEC_FILING_INDEX_FILE_NAME: &str = "index.json";

//! # File Source
//!
//! Provides the [`FileSource`] port that gives the rows of the files table page by page, the
//! [`FileRow`] and [`FilePage`] it returns, and its adapters.
//!
//! The export depends on the port, not on `BigQuery`, so its tests run on a fake source.
//!
//! ## Modules
//!
//! - [`file_source_error`]: The [`FileSourceError`] of a failed read.
//! - [`implementations`]: The [`TableDataSource`] that reads the table through the `BigQuery` API.
//! - [`traits`]: The [`FileSource`] trait.

pub mod file_source_error;
pub mod implementations;
pub mod traits;

pub use file_source_error::FileSourceError;
pub use implementations::{TableDataSource, TableId};
pub use traits::FileSource;

/// One row of the files table: one file of the release.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileRow {
    /// The path at which the frontend serves the file, such as `companies/0000320193.json`.
    pub path: String,
    /// The CIK of the company of a company file, or `None` for every other file.
    pub cik: Option<String>,
    /// The kind of the file: `companies`, `screener`, `company`, or `layouts`.
    pub kind: String,
    /// The version of the schema that the body follows.
    pub schema_version: Option<i64>,
    /// The JSON text of the file.
    pub body: String,
}

/// One page of rows, and the token of the next page.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FilePage {
    /// The rows of the page.
    pub rows: Vec<FileRow>,
    /// The token that [`FileSource::page`] takes for the next page, or `None` on the last page.
    pub next_page_token: Option<String>,
}

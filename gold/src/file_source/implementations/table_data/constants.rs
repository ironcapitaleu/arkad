//! # Table Data Constants
//!
//! Provides the endpoint and the page settings that
//! [`TableDataSource`](super::TableDataSource) uses.

/// The base URL of the `BigQuery` API.
pub const BIGQUERY_API_URL: &str = "https://bigquery.googleapis.com";

/// The most rows that one page asks for. A company file holds about 65 KB, so a page holds about
/// 3 MB. `BigQuery` can return fewer rows if a page grows too large, and then names the next page.
pub const ROWS_PER_PAGE: u32 = 50;

/// The columns that a page returns. `BigQuery` returns the cells of a row in the order of the table
/// schema, which is this order.
pub const SELECTED_FIELDS: &str = "path,cik,kind,schema_version,body";

/// The number of cells of a row: one per field of [`SELECTED_FIELDS`].
pub const CELLS_PER_ROW: usize = 5;

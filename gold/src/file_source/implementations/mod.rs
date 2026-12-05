//! # File Source Implementations
//!
//! Provides the adapters of the [`FileSource`](super::FileSource) port.
//!
//! ## Modules
//!
//! - [`table_data`]: The [`TableDataSource`] that pages through the table with the `BigQuery` API.

pub mod table_data;

pub use table_data::{TableDataSource, TableId};

//! # Frontend Data Files
//!
//! Provides the export of the static JSON files that the screener and the company page of the
//! frontend read.
//!
//! A SQL build writes each file as one row of a table: its path, its kind, its schema version, and
//! its JSON text. The export reads those rows, checks each file against its contract, and writes
//! one release to a bucket: an archive of all files, a manifest, and a pointer to the release. If
//! one check fails, the export writes no pointer, so readers keep the last good release.
//!
//! ## Modules
//!
//! - [`contract`]: The JSON Schemas of the four kinds of file and the checks that JSON Schema
//!   cannot express.
//! - [`export`]: The [`export()`](export::export) run, its [`Manifest`](export::Manifest), and its
//!   errors.
//! - [`file_source`]: The [`FileSource`](file_source::FileSource) port that gives the rows of the
//!   files table, and its `BigQuery` adapter.
//! - [`layouts`]: The file of the statement rows of each industry template, which no table holds.
//! - [`plausibility`]: The checks that find suspect values in a company file, and their report.
//! - [`release_store`]: The [`ReleaseStore`](release_store::ReleaseStore) port that writes the
//!   objects of a release, the [`ReleaseReader`](release_store::ReleaseReader) port that reads
//!   them, and their GCS adapter.
//! - [`shared`]: The value types that more than one module uses, such as
//!   [`BuildId`](shared::BuildId).

pub mod contract;
pub mod export;
pub mod file_source;
pub mod layouts;
pub mod plausibility;
pub mod release_store;
pub mod shared;

#[cfg(test)]
pub mod tests;

//! # Gold
//!
//! Provides the gold files: the static JSON files that the screener and the company page read.
//!
//! The daily build writes the body of each file into the table `gold.files`. The binary
//! `gold-export` reads that table, checks each body against its schema in `gold/contract/`, and
//! writes the files to the bucket that the frontend build downloads.
//!
//! ## See Also
//!
//! - `gold/DESIGN.md`: The paths, fields, and sources of the gold files.
//! - `gold/design/daily_build.md`: The daily build of the gold tables.

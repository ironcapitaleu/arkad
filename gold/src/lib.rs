//! # Frontend Data Files
//!
//! Provides the static JSON files that the screener and the company page of the frontend read.
//!
//! The daily build writes the body of each file into the table `files`. The binary `gold-export`
//! reads that table, checks each body against its JSON Schema, and writes the files to the bucket
//! that the frontend build downloads.

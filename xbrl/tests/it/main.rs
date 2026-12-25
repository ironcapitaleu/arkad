//! # Integration Tests of `xbrl`
//!
//! This binary holds every integration test of the crate, except a test that sets its own
//! `#[global_allocator]`. Each module is one test file. Its own `//!` docstring lists its
//! external dependencies.

mod acceptance_balance_sheet_identity;
mod acceptance_cash_identity;
mod acceptance_coregistrant;
mod acceptance_fourth_quarter;
mod acceptance_gaps;
mod acceptance_more_precise;
mod acceptance_open_roll_ups;
mod acceptance_roll_ups;
mod acceptance_segment_gaps;
mod acceptance_segment_sums;
mod acceptance_short_year;
mod dedup_real_filing;
mod fixture_set;
mod generated_tables;
mod instance_parser;
mod missing_required;
mod notes_parser;
mod parser_comparison;
mod roll_up_real_filing;
mod segment_candidate;
mod segment_reconciliation_real_filing;
mod segment_sum_real_filing;
mod statement_real_filing;
mod suspicious_period_real_filing;
mod us_gaap_2026_labels;
mod us_gaap_2026_schema;
mod us_gaap_manifest;

//! # Integration Tests of `sec`
//!
//! This binary holds every integration test of the crate, except a test that sets its own
//! `#[global_allocator]`. Each module is one test file. Its own `//!` docstring lists its
//! external dependencies.

mod backfill_all;
mod backfill_submissions;
mod content_digest_golden;
mod daily_filings;
mod daily_filings_full_index;
mod daily_filings_live;
mod extract_filing;
mod extraction_idempotency;
mod gzip_bodies;
mod json_log;
mod notes_backfill;
mod notes_retry;
mod pipeline_coverage;
mod rate_limiter;
mod raw_to_silver;
mod reqwest_client;
mod sec_client;
mod sec_request_retry;
mod sec_response;
mod silver_run;

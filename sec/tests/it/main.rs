//! # Integration Tests of `sec`
//!
//! One binary holds every integration test of the crate, so the crate links one test binary.
//! Each module is one test file. Its own `//!` docstring lists its external dependencies.

mod backfill_all;
mod backfill_submissions;
mod content_digest_golden;
mod daily_filings;
mod daily_filings_full_index;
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

//! # Constants
//!
//! Provides the versions, the limits, and the time limit of
//! [`HttpCompanyDataSource`](super::HttpCompanyDataSource).

use std::time::Duration;

/// The version of the schema of `companies.json` that this code reads.
pub const COMPANIES_SCHEMA_VERSION: u32 = 2;

/// The version of the schema of a company file that this code reads.
pub const COMPANY_SCHEMA_VERSION: u32 = 4;

/// How long the cache keeps a file: 15 minutes. The files change once a day.
pub const FILE_TIME_TO_LIVE: Duration = Duration::from_mins(15);

/// How many company files the cache keeps at most: 100. A file has about 100 KB.
pub const FILE_CAPACITY: u64 = 100;

/// How long one read of a file can take: 10 seconds.
pub const READ_TIMEOUT: Duration = Duration::from_secs(10);

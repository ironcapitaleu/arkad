//! # Constants
//!
//! Provides the time to live and the size of each [`CachedRepository`](super::CachedRepository).

use std::time::Duration;

/// How long a cache keeps a record: 60 seconds.
///
/// A key revoked in the store stays valid for this long at most, on an instance that cached it. A
/// changed plan takes effect within this time too.
pub const CACHE_TIME_TO_LIVE: Duration = Duration::from_secs(60);

/// How many records a cache keeps at most: 10,000.
pub const CACHE_CAPACITY: u64 = 10_000;

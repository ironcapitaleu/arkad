//! # Quota Constants
//!
//! Provides the names of the rate-limit headers, the lengths of the two windows, the weight of a
//! call, and the longest wait for the count per source.

use std::num::NonZeroU32;
use std::time::Duration;

use axum::http::HeaderName;

/// How much a call counts against both limits if its request holds no
/// [`CallWeight`](super::CallWeight).
pub const CALL_WEIGHT: NonZeroU32 = NonZeroU32::MIN;

/// The longest time that a response waits for the count of its call per source: 250 ms.
pub const SOURCE_COUNT_WAIT: Duration = Duration::from_millis(250);

/// The header that names each limit of the caller: `RateLimit-Policy`.
pub const RATE_LIMIT_POLICY: HeaderName = HeaderName::from_static("ratelimit-policy");

/// The header that holds the state of each limit of the caller: `RateLimit`.
pub const RATE_LIMIT: HeaderName = HeaderName::from_static("ratelimit");

/// The seconds of the day window. The window resets at 00:00 UTC.
pub const SECONDS_PER_DAY: i64 = 86_400;

/// The seconds of the minute window. The window resets at the start of each clock minute.
pub const SECONDS_PER_MINUTE: i64 = 60;

//! # Failed Dates Constants
//!
//! Holds the key, the lookback limit, and the producer name of the list of failed dates.

/// The key of the list of failed dates in the raw store.
pub const FAILED_DATES_KEY: &str = "sec/failed-dates.json";

/// The most days that a run counts back from its `as_of` date to reach a listed date.
pub const MAX_LOOKBACK_DAYS: i64 = 60;

/// The producer name that the metadata of the list records.
pub const PRODUCER_NAME: &str = "Update Failed Dates";

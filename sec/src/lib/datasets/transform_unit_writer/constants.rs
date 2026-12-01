//! # Constants
//!
//! The threshold of rejected filings at which the writer fails a transform unit.

/// The share of the selected filings of a unit, in percent, that the rejected filings must pass
/// to fail the unit.
pub const REJECTED_FILINGS_MAX_PERCENT: u64 = 5;

/// The least number of rejected filings that fails a unit by the share
/// [`REJECTED_FILINGS_MAX_PERCENT`].
pub const REJECTED_FILINGS_FLOOR: u64 = 3;

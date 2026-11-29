//! # Constants
//!
//! The margin a worker task keeps before the expiry of its lease.

use jiff::SignedDuration;

/// The time a lease must cover beyond one task timeout: the clock skew between the task and the
/// next plan step.
pub const CLOCK_SKEW_MARGIN: SignedDuration = SignedDuration::from_mins(1);

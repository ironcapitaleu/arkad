//! # Constants
//!
//! The folder of the plans, and the margin of a lease.

use jiff::SignedDuration;

/// The folder of the control store that holds the plans of every job kind.
pub const PLANS_FOLDER: &str = "plans";

/// The time a lease covers after the last task: the rest of the plan step, at most 10 minutes,
/// and the start of the worker step.
pub const LEASE_MARGIN: SignedDuration = SignedDuration::from_mins(20);

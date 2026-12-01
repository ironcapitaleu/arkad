//! # Rejection Hook
//!
//! Provides [`RejectionHook`], which receives each filing that the filing machine rejects in a
//! unit.

use std::fmt::{self, Debug, Formatter};

use crate::implementations::filing_machine::RejectedFiling;

/// The receiver of each filing that the filing machine rejects, with the key of its unit.
///
/// The writer loop of the pipeline calls it once per rejected filing, as the filing arrives, so it also sees the
/// filings of a unit that fails. A library does not log, so the binary passes a hook that logs the filing and counts it.
#[derive(Clone, Copy)]
pub struct RejectionHook<'h>(pub &'h (dyn Fn(&str, &RejectedFiling) + Sync));

impl RejectionHook<'_> {
    /// Calls the hook with the key of the unit and the rejected filing.
    pub fn report(&self, unit_key: &str, rejected: &RejectedFiling) {
        (self.0)(unit_key, rejected);
    }
}

impl Debug for RejectionHook<'_> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RejectionHook")
            .finish_non_exhaustive()
    }
}

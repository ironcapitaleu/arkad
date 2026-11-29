//! # Unit Work
//!
//! Provides [`UnitWork`], the port through which a worker task writes the unit of its plan, and
//! [`UnitOutcome`], how the write ended.

use std::error::Error;

use async_trait::async_trait;

use crate::jobs::transform::PlannedUnit;

/// How the write of one unit ended. Both count as a success of the task.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UnitOutcome {
    /// The work wrote the unit and its list file (rule 4 of a write).
    Written,
    /// The current unit of the key has the same inputs and `transform_version`, so the work wrote
    /// nothing (rule 2 of a write).
    Skipped,
}

/// The work of a worker task: it builds one unit of a plan from the stored raw documents of its
/// key, and writes it.
#[async_trait]
pub trait UnitWork: Send + Sync {
    /// The error of a unit that the work did not write or skip.
    type Error: Error + Send + Sync + 'static;

    /// Writes the unit, or skips it by rule 2 of a write.
    ///
    /// # Errors
    ///
    /// Returns [`Self::Error`] if the work neither wrote nor skipped the unit.
    async fn write_unit(&self, unit: &PlannedUnit) -> Result<UnitOutcome, Self::Error>;
}

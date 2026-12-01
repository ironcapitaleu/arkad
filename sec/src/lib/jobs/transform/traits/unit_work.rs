//! # Unit Work
//!
//! Provides [`UnitWork`], the port through which a worker task writes the unit of its plan, and
//! [`UnitOutcome`], how the write ended.

use std::collections::BTreeMap;
use std::error::Error;

use async_trait::async_trait;

use crate::datasets::WrittenUnit;
use crate::jobs::transform::PlannedUnit;

/// How the write of one unit ended. Both count as a success of the task.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UnitOutcome {
    /// The work wrote the unit and its list file (rule 4 of a write).
    Written {
        /// The rows of each written unit, by the name of its dataset, for example `as_is_facts`.
        rows_written: BTreeMap<String, u64>,
    },
    /// The current unit of the key has the same inputs and `transform_version`, so the work wrote
    /// nothing (rule 2 of a write).
    Skipped,
}

impl UnitOutcome {
    /// Returns [`UnitOutcome::Written`] with the rows of each of `units`.
    #[must_use]
    pub fn written(units: &[WrittenUnit]) -> Self {
        Self::Written {
            rows_written: units
                .iter()
                .map(|unit| (unit.row.dataset.clone(), unit.row.row_count))
                .collect(),
        }
    }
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

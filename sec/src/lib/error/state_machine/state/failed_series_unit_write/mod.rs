//! # Failed Series Unit Write Error
//!
//! Provides the [`FailedSeriesUnitWrite`] error: a series task failed to write its units.

use thiserror::Error;

use super::State as StateError;
use crate::datasets::UnitWriteError;

/// Error for the units of a series task that the task failed to write, tagged with the state it
/// occurred in.
#[derive(Error, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[error(
    "[FailedSeriesUnitWrite] Failed to write the units '{unit_key}' of the task, Caused by: {source}"
)]
pub struct FailedSeriesUnitWrite {
    /// The name of the state where the error occurred.
    pub state_name: String,
    /// The key of the units of the task.
    pub unit_key: String,
    /// The error of the write.
    #[source]
    pub source: UnitWriteError,
}

impl From<FailedSeriesUnitWrite> for StateError {
    /// Wraps the error in the [`StateError::FailedSeriesUnitWrite`] variant.
    fn from(error: FailedSeriesUnitWrite) -> Self {
        Self::FailedSeriesUnitWrite(Box::new(error))
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::datasets::UnitReadError;

    #[test]
    fn should_name_the_unit_key_and_chain_the_write_error_when_displayed() {
        let error = FailedSeriesUnitWrite {
            state_name: "Write Series Unit".to_owned(),
            unit_key: "base-t0".to_owned(),
            source: UnitWriteError::FailedCurrentUnitRead(UnitReadError::MissingManifestFile {
                path: "unit_manifests/task=0-0.parquet".to_owned(),
            }),
        };

        let expected_result = "[FailedSeriesUnitWrite] Failed to write the units 'base-t0' of the task, Caused by: [MissingManifestFile] Unit manifest 'unit_manifests/task=0-0.parquet' was listed but not found";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_failed_series_unit_write() {
        implements_auto_traits::<FailedSeriesUnitWrite>();
    }
}

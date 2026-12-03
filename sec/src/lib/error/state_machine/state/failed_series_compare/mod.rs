//! # Failed Series Compare Error
//!
//! Provides the [`FailedSeriesCompare`] error: a series task failed to compare the new rows of an
//! entity with its current rows.

use thiserror::Error;
use xbrl::core::filing::EntityId;

use super::State as StateError;
use crate::datasets::SeriesCompareError;

/// Error for an entity whose rows a series task failed to compare, tagged with the state it
/// occurred in.
#[derive(Error, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[error(
    "[FailedSeriesCompare] Failed to compare the rows of the entity '{}', Caused by: {source}",
    .entity.id()
)]
pub struct FailedSeriesCompare {
    /// The name of the state where the error occurred.
    pub state_name: String,
    /// The entity whose rows the compare rejected.
    pub entity: EntityId,
    /// The error of the compare.
    #[source]
    pub source: SeriesCompareError,
}

impl From<FailedSeriesCompare> for StateError {
    /// Wraps the error in the [`StateError::FailedSeriesCompare`] variant.
    fn from(error: FailedSeriesCompare) -> Self {
        Self::FailedSeriesCompare(Box::new(error))
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn should_name_the_entity_and_chain_the_compare_error_when_displayed() {
        let error = FailedSeriesCompare {
            state_name: "Compare With Current".to_owned(),
            entity: EntityId::new("http://www.sec.gov/CIK", "0000320193")
                .expect("Given a hardcoded scheme and ID, the creation should always succeed"),
            source: SeriesCompareError::DuplicateRowKey {
                row_key: "00ff".to_owned(),
            },
        };

        let expected_result = "[FailedSeriesCompare] Failed to compare the rows of the entity '0000320193', Caused by: [DuplicateRowKey] Two new rows have the row key '00ff'";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_failed_series_compare() {
        implements_auto_traits::<FailedSeriesCompare>();
    }
}

//! # Plan Step Error
//!
//! Provides [`SeriesPlanStepError`], the error when the series plan step writes no plan, and
//! [`FailedAfterLease`], an error of the step after it took the lease.

use std::error::Error;
use std::fmt;

use storage::{LeaseError, LeaseGeneration};
use thiserror::Error;

use crate::datasets::UnitReadError;
use crate::jobs::plan::{PlanError, PlanId};

/// Error of a series plan step that wrote no plan.
#[non_exhaustive]
#[derive(Debug, Error, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SeriesPlanStepError {
    /// The step failed to read the `unit_manifests` rows, or the entities of a unit.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    FailedUnitRead(UnitReadError),

    /// The step failed to find, read, or write a plan.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    FailedPlanStorage(PlanError),

    /// A series run counts, but the control store holds no plan at the plan ID of its
    /// `computed_at`. The control store keeps every plan, so the store is damaged.
    #[error(
        "[MissingCountedPlan] The plan '{plan_id}' of the latest run that counts is not stored"
    )]
    MissingCountedPlan {
        /// The plan ID of the latest run that counts.
        plan_id: PlanId,
    },

    /// After the step took the lease, the control store holds a plan at or after the plan ID of
    /// the step, or the series runs that count differ from those the step read. Another run
    /// planned or finished during the reads, so the reads are stale. The step writes no plan and
    /// keeps the lease until the caller deletes it or it expires.
    #[error(
        "[StaleSeriesPlan] Another series run planned or finished during the reads of the plan '{plan_id}'"
    )]
    StaleSeriesPlan {
        /// The plan ID of the step.
        plan_id: PlanId,
        /// The generation of the lease, which the caller needs to delete the lease.
        generation: LeaseGeneration,
    },

    /// The lease terms give no valid expiry, for example because the task timeout is zero.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    InvalidLeaseTerms(PlanError),

    /// The step failed to take the lease, for example because another plan holds it.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    FailedLeaseAcquisition(LeaseError),

    /// The step failed to read or write after it took the lease. The step writes no plan and
    /// keeps the lease until the caller deletes it or it expires.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    FailedAfterLease(FailedAfterLease),
}

impl SeriesPlanStepError {
    /// Returns the generation of the lease that the step took, or `None` if the step failed
    /// before it took the lease. The caller needs the generation to delete the lease.
    #[must_use]
    pub const fn lease_generation(&self) -> Option<LeaseGeneration> {
        match self {
            Self::StaleSeriesPlan { generation, .. }
            | Self::FailedAfterLease(FailedAfterLease { generation, .. }) => Some(*generation),
            _ => None,
        }
    }
}

/// An error of the series plan step after it took the lease, with the generation of the lease.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FailedAfterLease {
    /// The generation of the lease, which the caller needs to delete the lease.
    pub generation: LeaseGeneration,
    /// The error of the read or the write. It is boxed, because the type holds itself.
    pub error: Box<SeriesPlanStepError>,
}

// Deviation: `Display` and `source()` are written by hand, because `#[error(transparent)]` of
// `thiserror` takes one field, and this type holds the generation as well.
impl fmt::Display for FailedAfterLease {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.error, f)
    }
}

impl Error for FailedAfterLease {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        self.error.source()
    }
}

impl From<FailedAfterLease> for SeriesPlanStepError {
    /// Wraps the error in the [`SeriesPlanStepError::FailedAfterLease`] variant.
    fn from(error: FailedAfterLease) -> Self {
        Self::FailedAfterLease(error)
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use storage::{BackendError, ReadError};

    use super::*;

    fn failed_listing() -> UnitReadError {
        UnitReadError::FailedManifestListing {
            source: ReadError::Backend(BackendError::unreachable_storage("bucket offline")),
        }
    }

    fn after_lease() -> SeriesPlanStepError {
        SeriesPlanStepError::from(FailedAfterLease {
            generation: LeaseGeneration(7),
            error: Box::new(SeriesPlanStepError::FailedUnitRead(failed_listing())),
        })
    }

    #[test]
    fn should_print_the_inner_error_when_the_step_failed_after_the_lease() {
        let error = after_lease();

        let expected_result = "[FailedManifestListing] Failed to list the unit manifests, Caused by: [UnreachableStorage] Storage backend is not reachable, Reason: 'bucket offline'";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_expose_the_source_of_the_inner_error_when_the_step_failed_after_the_lease() {
        let error = after_lease();

        let expected_result = Some(&ReadError::Backend(BackendError::unreachable_storage(
            "bucket offline",
        )));

        let result = error
            .source()
            .and_then(|source| source.downcast_ref::<ReadError>());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_generation_when_the_step_failed_after_the_lease() {
        let error = after_lease();

        let expected_result = Some(LeaseGeneration(7));

        let result = error.lease_generation();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_generation_when_the_plan_is_stale() {
        let error = SeriesPlanStepError::StaleSeriesPlan {
            plan_id: PlanId::new("2026-11-29T080000.000Z")
                .expect("Given a valid hardcoded plan ID, parsing should always succeed"),
            generation: LeaseGeneration(3),
        };

        let expected_result = Some(LeaseGeneration(3));

        let result = error.lease_generation();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_generation_when_the_step_failed_before_the_lease() {
        let error = SeriesPlanStepError::FailedUnitRead(failed_listing());

        let expected_result = None;

        let result = error.lease_generation();

        assert_eq!(result, expected_result);
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_series_plan_step_error() {
        implements_auto_traits::<SeriesPlanStepError>();
    }

    #[test]
    const fn should_implement_auto_traits_for_failed_after_lease() {
        implements_auto_traits::<FailedAfterLease>();
    }
}

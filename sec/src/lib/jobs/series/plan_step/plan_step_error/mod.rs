//! # Plan Step Error
//!
//! Provides [`SeriesPlanStepError`], the error when the series plan step writes no plan.

use storage::LeaseError;
use thiserror::Error;

use crate::datasets::UnitReadError;
use crate::jobs::plan::{PlanError, PlanId};

/// Error of a series plan step that wrote no plan.
#[non_exhaustive]
#[derive(Debug, Error, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SeriesPlanStepError {
    /// The step does not read the `unit_manifests` rows, or the entities of a unit.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    FailedUnitRead(UnitReadError),

    /// The step does not read or write a plan.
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

    /// The lease terms give no valid expiry, for example because the task timeout is zero.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    InvalidLeaseTerms(PlanError),

    /// The step does not take the lease, for example because another plan holds it.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    FailedLeaseAcquisition(LeaseError),
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_series_plan_step_error() {
        implements_auto_traits::<SeriesPlanStepError>();
    }
}

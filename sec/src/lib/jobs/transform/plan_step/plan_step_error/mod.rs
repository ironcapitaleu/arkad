//! # Plan Step Error
//!
//! Provides [`PlanStepError`], the error when the transform plan step writes no plan, or does not
//! acknowledge the references of its plan.

use storage::LeaseError;
use thiserror::Error;

use crate::jobs::plan::{PlanError, PlanId};
use crate::jobs::transform::RawDocumentSourceError;

/// Error of a transform plan step that wrote no plan, or did not acknowledge its references.
#[non_exhaustive]
#[derive(Debug, Error, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PlanStepError {
    /// The source does not hand out its references.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    FailedTake(RawDocumentSourceError),

    /// The step does not find, read, or write a plan, or does not compute the lease expiry.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    FailedPlanStorage(PlanError),

    /// The step does not take the lease, for example because another plan holds it.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    FailedLeaseAcquisition(LeaseError),

    /// The source does not record the acknowledgement after the step wrote the plan. The plan
    /// holds the work, so the source hands out the same references again.
    #[error(
        "[FailedAcknowledgement] Failed to acknowledge the references of the plan '{plan_id}', Caused by: {source}"
    )]
    FailedAcknowledgement {
        /// The ID of the written plan.
        plan_id: PlanId,
        /// The error of the source.
        #[source]
        source: RawDocumentSourceError,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_plan_step_error() {
        implements_auto_traits::<PlanStepError>();
    }
}

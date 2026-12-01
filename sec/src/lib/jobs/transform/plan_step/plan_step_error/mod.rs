//! # Plan Step Error
//!
//! Provides [`PlanStepError`], the error when the transform plan step writes no plan, or does not
//! acknowledge the references it took.

use storage::LeaseError;
use thiserror::Error;

use crate::jobs::plan::{PlanError, PlanId};
use crate::jobs::transform::RawDocumentSourceError;
use crate::jobs::transform::plan_step::WrittenPlan;

/// Error of a transform plan step that wrote no plan, or did not acknowledge its references.
#[non_exhaustive]
#[derive(Debug, Error, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PlanStepError {
    /// The source does not hand out its references.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    FailedTake(RawDocumentSourceError),

    /// The step does not find, read, or write a plan, or a done object.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    FailedPlanStorage(PlanError),

    /// The store lists the latest plan, but holds no plan at its key. The write-once store never
    /// removes a plan, so the store is damaged.
    #[error("[MissingLatestPlan] The latest plan '{plan_id}' is listed but not stored")]
    MissingLatestPlan {
        /// The ID of the latest plan.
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

    /// The source does not record the acknowledgement after the step wrote the plan and took the
    /// lease. The plan holds the work, and the source hands out the same references again.
    #[error(
        "[FailedAcknowledgement] Failed to acknowledge the references of the plan '{}', Caused by: {source}",
        .written.plan_id
    )]
    FailedAcknowledgement {
        /// The written plan, so the caller can still run it or delete its lease. It is boxed, as it
        /// is larger than every other variant.
        written: Box<WrittenPlan>,
        /// The error of the source.
        #[source]
        source: RawDocumentSourceError,
    },

    /// The source does not record the acknowledgement of a run without units. The step wrote no
    /// plan and took no lease.
    #[error(
        "[FailedEmptyRunAcknowledgement] Failed to acknowledge the references of a run without units, Caused by: {source}"
    )]
    FailedEmptyRunAcknowledgement {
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

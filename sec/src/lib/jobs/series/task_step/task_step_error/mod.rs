//! # Task Step Error
//!
//! Provides [`SeriesTaskStepError`], the error of one task of the worker step of the series job.

use storage::{JobKind, LeaseError};
use thiserror::Error;

use crate::error::StateMachine as StateMachineError;
use crate::jobs::plan::{PlanError, PlanId};
use crate::jobs::transform::task_runner::LostLeaseReason;
use crate::shared::series_task::InvalidSeriesTask;

/// Error of a series task that wrote no unit.
#[non_exhaustive]
#[derive(Debug, Error, Clone, PartialEq)]
pub enum SeriesTaskStepError {
    /// The lease of the job kind does not cover the task, so the task writes nothing.
    #[error(
        "[LostLease] The lease of '{kind}' does not cover the plan '{plan_id}', Reason: '{reason}'"
    )]
    LostLease {
        /// The job kind of the task.
        kind: JobKind,
        /// The plan of the task.
        plan_id: PlanId,
        /// Why the lease does not cover the task.
        reason: LostLeaseReason,
    },

    /// The task fails to read the lease.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    FailedLeaseRead(LeaseError),

    /// The task fails to read the plan.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    FailedPlanStorage(PlanError),

    /// The store holds no plan of the ID.
    #[error("[MissingPlan] The plan '{plan_id}' is not stored")]
    MissingPlan {
        /// The ID of the plan.
        plan_id: PlanId,
    },

    /// The plan gives no task at the index, or holds an invalid entity or input unit.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    InvalidSeriesTask(InvalidSeriesTask),

    /// A state or a transition of the series machine fails.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    FailedTask(StateMachineError),
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn should_name_the_kind_the_plan_and_the_reason_when_a_lost_lease_is_displayed() {
        let plan_id = PlanId::at(
            "2026-11-29T11:02:08.713Z"
                .parse()
                .expect("Given a valid hardcoded time, the parse should always succeed"),
        );
        let error = SeriesTaskStepError::LostLease {
            kind: JobKind::new("series")
                .expect("Given a valid hardcoded job kind, the creation should always succeed"),
            plan_id,
            reason: LostLeaseReason::MissingLease,
        };

        let expected_result = format!(
            "[LostLease] The lease of 'series' does not cover the plan '{plan_id}', Reason: 'no lease is stored'"
        );

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_series_task_step_error() {
        implements_auto_traits::<SeriesTaskStepError>();
    }
}

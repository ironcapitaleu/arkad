//! # Task Error
//!
//! Provides [`TaskError`], the error of a worker task that did not record its unit, and
//! [`LostLeaseReason`], why the lease does not cover the task.

use std::fmt::{self, Display, Formatter};

use jiff::Timestamp;
use storage::{JobKind, LeaseError};
use thiserror::Error;

use crate::jobs::plan::{PlanError, PlanId};
use crate::jobs::transform::{FailureKind, UnitFailure};

/// Error of a worker task that did not record its unit. `E` is the error of its
/// [`UnitWork`](crate::jobs::transform::UnitWork).
#[non_exhaustive]
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum TaskError<E> {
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

    /// The task does not read the plan or the done object of its unit, or does not write the done
    /// object.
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

    /// The plan holds no ingestion mode, but the work of the job kind writes every unit in the mode
    /// of its plan.
    #[error("[MissingIngestionMode] The plan '{plan_id}' holds no ingestion mode")]
    MissingIngestionMode {
        /// The ID of the plan.
        plan_id: PlanId,
    },

    /// The plan has no unit at the index of the task.
    #[error("[MissingUnit] Task {task_index} has no unit in the plan '{plan_id}' of {units} units")]
    MissingUnit {
        /// The ID of the plan.
        plan_id: PlanId,
        /// The index of the task.
        task_index: usize,
        /// The number of units of the plan.
        units: usize,
    },

    /// The work neither wrote nor skipped the unit.
    #[error("[FailedUnitWork] Failed to write the unit '{unit_key}', Caused by: {source}")]
    FailedUnitWork {
        /// The key of the unit.
        unit_key: String,
        /// The error of the work.
        #[source]
        source: E,
    },
}

impl<E: UnitFailure> TaskError<E> {
    /// Returns the kind of the failure for the run summary.
    ///
    /// The kind is [`FailureKind::Lease`] for a lost lease, and [`FailureKind::Transient`] for a
    /// failed read of the lease or a store that fails to read, list, or write a plan or a done
    /// object. It is [`FailureKind::BadUnit`] for a missing plan, unit, or ingestion mode and for every other plan
    /// error, which fails the same way in each attempt. A failed unit work gives the kind of its
    /// error.
    pub fn failure_kind(&self) -> FailureKind {
        match self {
            Self::LostLease { .. } => FailureKind::Lease,
            Self::FailedLeaseRead(_) => FailureKind::Transient,
            Self::FailedPlanStorage(error) => plan_failure_kind(error),
            Self::MissingPlan { .. }
            | Self::MissingIngestionMode { .. }
            | Self::MissingUnit { .. } => FailureKind::BadUnit,
            Self::FailedUnitWork { source, .. } => source.failure_kind(),
        }
    }
}

/// Returns [`FailureKind::Transient`] if the store fails to read, list, or write a plan or a done
/// object, and [`FailureKind::BadUnit`] for every other plan error.
const fn plan_failure_kind(error: &PlanError) -> FailureKind {
    match error {
        PlanError::FailedPlanRead { .. }
        | PlanError::FailedPlanListing { .. }
        | PlanError::FailedPlanWrite { .. }
        | PlanError::FailedDoneObjectRead { .. }
        | PlanError::FailedDoneObjectWrite { .. } => FailureKind::Transient,
        PlanError::InvalidPlanJson { .. }
        | PlanError::InvalidUnitKey { .. }
        | PlanError::FailedPlanEncoding { .. }
        | PlanError::InvalidTaskTimeout { .. }
        | PlanError::InvalidLeaseExpiry { .. } => FailureKind::BadUnit,
    }
}

/// Why the lease of a job kind does not cover a worker task.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LostLeaseReason {
    /// The store holds no lease of the job kind.
    MissingLease,
    /// The lease names another plan.
    OtherPlan {
        /// The plan that the lease names.
        plan_id: String,
    },
    /// Less than one task timeout plus 1 minute remains before the expiry.
    NearExpiry {
        /// The expiry of the lease.
        expires_at: Timestamp,
    },
}

impl Display for LostLeaseReason {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingLease => write!(f, "no lease is stored"),
            Self::OtherPlan { plan_id } => write!(f, "the lease names the plan {plan_id}"),
            Self::NearExpiry { expires_at } => write!(
                f,
                "the lease expires at {expires_at}, less than one task timeout plus 1 minute from now"
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use storage::{BackendError, ReadError};

    use super::*;
    use crate::jobs::plan::done_key;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_task_error() {
        implements_auto_traits::<TaskError<PlanError>>();
    }

    #[test]
    fn should_name_the_plan_of_the_lease_when_the_lease_names_another_plan() {
        let error: TaskError<PlanError> = TaskError::LostLease {
            kind: JobKind::new("transform-notes")
                .expect("Given a valid hardcoded job kind, the creation should always succeed"),
            plan_id: PlanId::new("2026-11-29T111500.250Z")
                .expect("Given a hardcoded valid plan ID, parsing should always succeed"),
            reason: LostLeaseReason::OtherPlan {
                plan_id: "2026-11-30T080000.000Z".to_owned(),
            },
        };

        let expected_result = "[LostLease] The lease of 'transform-notes' does not cover the plan '2026-11-29T111500.250Z', Reason: 'the lease names the plan 2026-11-30T080000.000Z'";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_expiry_when_the_lease_expires_too_soon() {
        let reason = LostLeaseReason::NearExpiry {
            expires_at: Timestamp::UNIX_EPOCH,
        };

        let expected_result = "the lease expires at 1970-01-01T00:00:00Z, less than one task timeout plus 1 minute from now";

        let result = reason.to_string();

        assert_eq!(result, expected_result);
    }

    /// A unit work error whose kind is always [`FailureKind::Transient`].
    #[derive(Debug, Clone, PartialEq, Eq)]
    struct TransientWork;

    impl UnitFailure for TransientWork {
        fn failure_kind(&self) -> FailureKind {
            FailureKind::Transient
        }
    }

    fn plan_id() -> PlanId {
        PlanId::new("2026-11-29T111500.250Z")
            .expect("Given a hardcoded valid plan ID, parsing should always succeed")
    }

    #[test]
    fn should_return_bad_unit_when_the_plan_has_no_unit_for_the_task() {
        let error: TaskError<TransientWork> = TaskError::MissingUnit {
            plan_id: plan_id(),
            task_index: 3,
            units: 2,
        };

        let expected_result = FailureKind::BadUnit;

        let result = error.failure_kind();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_bad_unit_when_the_plan_is_not_stored() {
        let error: TaskError<TransientWork> = TaskError::MissingPlan { plan_id: plan_id() };

        let expected_result = FailureKind::BadUnit;

        let result = error.failure_kind();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_bad_unit_when_the_plan_holds_no_ingestion_mode() {
        let error: TaskError<TransientWork> =
            TaskError::MissingIngestionMode { plan_id: plan_id() };

        let expected_result = FailureKind::BadUnit;

        let result = error.failure_kind();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_kind_of_the_work_error_when_the_work_fails() {
        let error = TaskError::FailedUnitWork {
            unit_key: "2024q1".to_owned(),
            source: TransientWork,
        };

        let expected_result = FailureKind::Transient;

        let result = error.failure_kind();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_transient_when_the_store_fails_to_read_the_plan() {
        let error: TaskError<TransientWork> =
            TaskError::FailedPlanStorage(PlanError::FailedPlanRead {
                key: "transform-notes/plans/2026-11-29T111500.250Z.json".to_owned(),
                source: ReadError::Backend(BackendError::unreachable_storage("timeout")),
            });

        let expected_result = FailureKind::Transient;

        let result = error.failure_kind();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_bad_unit_when_the_stored_plan_is_no_json() {
        let error: TaskError<TransientWork> =
            TaskError::FailedPlanStorage(PlanError::InvalidPlanJson {
                key: "transform-notes/plans/2026-11-29T111500.250Z.json".to_owned(),
                reason: "EOF while parsing".to_owned(),
            });

        let expected_result = FailureKind::BadUnit;

        let result = error.failure_kind();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_bad_unit_when_the_unit_key_names_no_done_object() {
        let kind = JobKind::new("transform-notes")
            .expect("Given a hardcoded valid job kind, the creation should always succeed");
        let source = done_key(&kind, plan_id(), "..")
            .expect_err("Given the unit key '..', the done key should always be invalid");
        let error: TaskError<TransientWork> =
            TaskError::FailedPlanStorage(PlanError::InvalidUnitKey {
                unit_key: "..".to_owned(),
                source,
            });

        let expected_result = FailureKind::BadUnit;

        let result = error.failure_kind();

        assert_eq!(result, expected_result);
    }
}

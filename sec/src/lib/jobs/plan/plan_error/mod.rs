//! # Plan Error
//!
//! Provides [`PlanError`], the error when a job cannot write, read, or find a plan or a done
//! object, or cannot compute the expiry of its lease.

use storage::implementations::repository::filesystem::InvalidDocumentKey;
use storage::{ReadError, WriteError};
use thiserror::Error;

/// Error of a plan or a done object that a job did not write, read, or find, or of a lease expiry
/// it did not compute.
#[non_exhaustive]
#[derive(Debug, Error, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PlanError {
    /// `serde_json` rejects the plan.
    #[error("[FailedPlanEncoding] Failed to encode the plan as JSON, Reason: '{reason}'")]
    FailedPlanEncoding {
        /// The text of the `serde_json` error.
        reason: String,
    },

    /// The store rejects the write of the plan, for example because the plan exists.
    #[error("[FailedPlanWrite] Failed to write the plan '{key}', Caused by: {source}")]
    FailedPlanWrite {
        /// The key of the plan, for example `plans/transform-notes/2026-11-29T111500.250Z.json`.
        key: String,
        /// The error of the store.
        #[source]
        source: WriteError,
    },

    /// The store fails to read the plan.
    #[error("[FailedPlanRead] Failed to read the plan '{key}', Caused by: {source}")]
    FailedPlanRead {
        /// The key of the plan.
        key: String,
        /// The error of the store.
        #[source]
        source: ReadError,
    },

    /// The stored plan is no JSON of the plan type.
    #[error("[InvalidPlanJson] Failed to parse the plan '{key}', Reason: '{reason}'")]
    InvalidPlanJson {
        /// The key of the plan.
        key: String,
        /// The text of the `serde_json` error.
        reason: String,
    },

    /// The store fails to list the plans of a job kind.
    #[error("[FailedPlanListing] Failed to list the plans under '{folder}', Caused by: {source}")]
    FailedPlanListing {
        /// The folder of the plans, for example `plans/transform-notes`.
        folder: String,
        /// The error of the store.
        #[source]
        source: ReadError,
    },

    /// The unit key gives no valid key of a done object, for example `..`.
    #[error("[InvalidUnitKey] Unit key '{unit_key}' names no done object, Caused by: {source}")]
    InvalidUnitKey {
        /// The unit key.
        unit_key: String,
        /// The error of the key path.
        #[source]
        source: InvalidDocumentKey,
    },

    /// The store fails to read the done object of a unit.
    #[error("[FailedDoneObjectRead] Failed to read the done object '{key}', Caused by: {source}")]
    FailedDoneObjectRead {
        /// The key of the done object.
        key: String,
        /// The error of the store.
        #[source]
        source: ReadError,
    },

    /// The store rejects the write of the done object of a unit for another reason than an
    /// existing done object.
    #[error("[FailedDoneObjectWrite] Failed to write the done object '{key}', Caused by: {source}")]
    FailedDoneObjectWrite {
        /// The key of the done object.
        key: String,
        /// The error of the store.
        #[source]
        source: WriteError,
    },

    /// The task timeout is zero or negative, so the lease would end before the tasks do.
    #[error("[InvalidTaskTimeout] Task timeout '{timeout}' is not positive")]
    InvalidTaskTimeout {
        /// The task timeout, for example `-PT1H`.
        timeout: String,
    },

    /// The lease of a plan of this many units ends after the last time a timestamp can hold.
    #[error("[InvalidLeaseExpiry] The lease expiry of {units} units is out of range")]
    InvalidLeaseExpiry {
        /// The number of units of the plan.
        units: usize,
    },
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_plan_error() {
        implements_auto_traits::<PlanError>();
    }

    #[test]
    fn should_name_the_key_and_the_cause_when_the_plan_write_fails() {
        let error = PlanError::FailedPlanWrite {
            key: "plans/transform-notes/2026-11-29T111500.250Z.json".to_owned(),
            source: WriteError::conflicting_write("the blob exists"),
        };

        let expected_result = "[FailedPlanWrite] Failed to write the plan 'plans/transform-notes/2026-11-29T111500.250Z.json', Caused by: [ConflictingWrite] Write conflicts with existing data, Reason: 'the blob exists'";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }
}

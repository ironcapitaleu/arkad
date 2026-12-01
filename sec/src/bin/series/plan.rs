//! # Plan
//!
//! Provides [`plan_with_one_retry`], the plan step of the binary. It runs `plan_series`, deletes
//! the lease after a failure under the lease, and plans once more after a stale read.

use sec::jobs::plan::LeaseTerms;
use sec::jobs::series::{SeriesPlanStepError, WrittenSeriesPlan, plan_series};
use storage::implementations::repository::filesystem::{DocumentKey, KeyPrefix};
use storage::implementations::repository::write_once::Blob;
use storage::{
    JobKind, LeaseDeletion, LeaseError, LeaseGeneration, LeaseRepository, ListRepository,
    ReadRepository, WriteRepository,
};
use thiserror::Error;

/// The number of times the plan step runs `plan_series`: the first time, and once more after a
/// stale read.
const PLAN_ATTEMPTS: u8 = 2;

/// Error of a plan step that wrote no plan.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum PlanFailure {
    /// `plan_series` failed. If the step held the lease, it deleted the lease.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    FailedPlanStep(Box<SeriesPlanStepError>),

    /// The step fails to delete the lease after `plan_series` fails under the lease.
    #[error(
        "[FailedLeaseDeletion] Failed to delete the lease of generation '{generation}' after the plan step failed, Caused by: {source}"
    )]
    FailedLeaseDeletion {
        /// The generation of the lease.
        generation: LeaseGeneration,
        /// The error of the delete.
        #[source]
        source: LeaseError,
        /// The error of `plan_series`.
        step: Box<SeriesPlanStepError>,
    },
}

/// Runs `plan_series` and returns the written plan.
///
/// If `plan_series` fails while it holds the lease, the step deletes the lease with the
/// generation of the error. After a first `StaleSeriesPlan`, the step plans once more. Each
/// other error, and a second `StaleSeriesPlan`, fails the step.
///
/// # Errors
///
/// Returns [`PlanFailure::FailedPlanStep`] if `plan_series` fails, or
/// [`PlanFailure::FailedLeaseDeletion`] if the delete of the lease fails after that.
pub async fn plan_with_one_retry<C, D, L>(
    control: &C,
    data: &D,
    leases: &L,
    kind: &JobKind,
    terms: LeaseTerms,
    asks_for_base: bool,
) -> Result<WrittenSeriesPlan, PlanFailure>
where
    C: ReadRepository<Key = DocumentKey, Record = Blob>
        + WriteRepository<Record = Blob>
        + ListRepository<Key = DocumentKey, Filter = KeyPrefix>,
    D: ReadRepository<Key = DocumentKey, Record = Blob>
        + ListRepository<Key = DocumentKey, Filter = KeyPrefix>,
    L: LeaseRepository + LeaseDeletion,
{
    let mut attempt = 1;
    loop {
        let error = match plan_series(control, data, leases, kind, terms, asks_for_base).await {
            Ok(written) => return Ok(written),
            Err(error) => error,
        };
        if let Some(generation) = error.lease_generation()
            && let Err(source) = leases.delete(kind, generation).await
        {
            return Err(PlanFailure::FailedLeaseDeletion {
                generation,
                source,
                step: Box::new(error),
            });
        }
        if attempt == PLAN_ATTEMPTS || !matches!(error, SeriesPlanStepError::StaleSeriesPlan { .. })
        {
            return Err(PlanFailure::FailedPlanStep(Box::new(error)));
        }
        tracing::warn!(
            event = "series_plan_stale",
            message = %error,
            context = %serde_json::json!({
                "job_kind": kind.as_str(),
                "asks_for_base": asks_for_base,
                "attempt": attempt,
            }),
        );
        attempt += 1;
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU8, Ordering};

    use async_trait::async_trait;
    use jiff::Timestamp;
    use pretty_assertions::assert_eq;
    use sec::jobs::plan::{PlanId, write_plan};
    use storage::Lease;
    use storage::implementations::repository::lease::FilesystemLeaseRepository;
    use storage::implementations::repository::write_once::WriteOnceFilesystemRepository;
    use tempfile::TempDir;

    use super::*;
    use crate::constants::SERIES_JOB_KIND;
    use crate::settings::lease_terms;

    /// A lease repository that stores a plan at the plan ID of the first `remaining`
    /// acquires, as another plan step that read the clock in the same millisecond does. With
    /// `breaks_plans`, each acquire puts a file where the folder of the plans goes, so the
    /// write of the plan after the lease fails.
    struct StaleAcquires {
        control: WriteOnceFilesystemRepository,
        control_root: PathBuf,
        leases: FilesystemLeaseRepository,
        remaining: AtomicU8,
        acquires: AtomicU8,
        delete_fails: bool,
        breaks_plans: bool,
    }

    #[async_trait]
    impl LeaseRepository for StaleAcquires {
        async fn acquire(
            &self,
            kind: &JobKind,
            plan_id: &str,
            expires_at: Timestamp,
        ) -> Result<LeaseGeneration, LeaseError> {
            self.acquires.fetch_add(1, Ordering::SeqCst);
            if self.breaks_plans {
                std::fs::create_dir_all(self.control_root.join("plans"))
                    .and_then(|()| std::fs::write(self.control_root.join("plans/series"), b""))
                    .expect("Given a writable temp directory, the write should always succeed");
            }
            if self.remaining.load(Ordering::SeqCst) > 0 {
                self.remaining.fetch_sub(1, Ordering::SeqCst);
                let same_id = PlanId::new(plan_id).expect(
                    "Given the plan ID that the step printed, parsing should always succeed",
                );
                write_plan(&self.control, kind, same_id, &"a plan of another run")
                    .await
                    .expect("Given a new plan ID, the write of the plan should always succeed");
                // The next plan ID is then later than this one.
                tokio::time::sleep(std::time::Duration::from_millis(2)).await;
            }
            self.leases.acquire(kind, plan_id, expires_at).await
        }

        async fn current(
            &self,
            kind: &JobKind,
        ) -> Result<Option<(Lease, LeaseGeneration)>, LeaseError> {
            self.leases.current(kind).await
        }
    }

    #[async_trait]
    impl LeaseDeletion for StaleAcquires {
        async fn delete(
            &self,
            kind: &JobKind,
            generation: LeaseGeneration,
        ) -> Result<(), LeaseError> {
            if self.delete_fails {
                return Err(LeaseError::StaleLeaseGeneration {
                    kind: kind.clone(),
                    generation,
                });
            }
            self.leases.delete(kind, generation).await
        }
    }

    /// The stores of a test, with their directories.
    struct Stores {
        data: WriteOnceFilesystemRepository,
        leases: StaleAcquires,
        _control_root: TempDir,
        _data_root: TempDir,
    }

    fn stores(remaining: u8, delete_fails: bool, breaks_plans: bool) -> Stores {
        let control_root = TempDir::new()
            .expect("Given a writable system temp directory, creating a directory should succeed");
        let data_root = TempDir::new()
            .expect("Given a writable system temp directory, creating a directory should succeed");
        Stores {
            data: WriteOnceFilesystemRepository::new(data_root.path()),
            leases: StaleAcquires {
                control: WriteOnceFilesystemRepository::new(control_root.path()),
                control_root: control_root.path().to_path_buf(),
                leases: FilesystemLeaseRepository::new(control_root.path()),
                remaining: AtomicU8::new(remaining),
                acquires: AtomicU8::new(0),
                delete_fails,
                breaks_plans,
            },
            _control_root: control_root,
            _data_root: data_root,
        }
    }

    fn series() -> JobKind {
        JobKind::new(SERIES_JOB_KIND)
            .expect("Given a valid hardcoded job kind, the creation should always succeed")
    }

    async fn plan(stores: &Stores) -> Result<WrittenSeriesPlan, PlanFailure> {
        let control = &stores.leases.control;
        plan_with_one_retry(
            control,
            &stores.data,
            &stores.leases,
            &series(),
            lease_terms(),
            false,
        )
        .await
    }

    /// Returns the generation of a stale plan, or `None` for any other result.
    fn stale_generation(
        result: &Result<WrittenSeriesPlan, PlanFailure>,
    ) -> Option<LeaseGeneration> {
        match result {
            Err(PlanFailure::FailedPlanStep(error)) => match error.as_ref() {
                SeriesPlanStepError::StaleSeriesPlan { generation, .. } => Some(*generation),
                _ => None,
            },
            _ => None,
        }
    }

    #[tokio::test]
    async fn should_write_the_plan_under_a_new_lease_when_the_first_plan_is_stale() {
        let stores = stores(1, false, false);

        let expected_result = Ok(LeaseGeneration(2));

        let result = plan(&stores).await.map(|written| written.generation);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_fail_when_the_second_plan_is_stale() {
        let stores = stores(2, false, false);

        let expected_result = Some(LeaseGeneration(2));

        let result = stale_generation(&plan(&stores).await);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_delete_the_lease_when_the_second_plan_is_stale() {
        let stores = stores(2, false, false);
        plan(&stores)
            .await
            .expect_err("Given two stale acquires, the plan step should fail");

        let expected_result = None;

        let result =
            stores.leases.current(&series()).await.expect(
                "Given a control store on disk, the read of the lease should always succeed",
            );

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_lease_deletion_when_the_delete_fails() {
        let stores = stores(1, true, false);

        let expected_result = Some(LeaseGeneration(1));

        let result = match plan(&stores).await {
            Err(PlanFailure::FailedLeaseDeletion {
                generation, step, ..
            }) if matches!(*step, SeriesPlanStepError::StaleSeriesPlan { .. }) => Some(generation),
            _ => None,
        };

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_delete_the_lease_when_the_step_fails_after_the_lease() {
        let stores = stores(0, false, true);
        plan(&stores)
            .await
            .expect_err("Given a broken plan folder, the plan step should fail");

        let expected_result = None;

        let result =
            stores.leases.current(&series()).await.expect(
                "Given a control store on disk, the read of the lease should always succeed",
            );

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_plan_once_when_the_step_fails_after_the_lease() {
        let stores = stores(0, false, true);
        plan(&stores)
            .await
            .expect_err("Given a broken plan folder, the plan step should fail");

        let expected_result = 1;

        let result = stores.leases.acquires.load(Ordering::SeqCst);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_after_lease_when_the_plan_write_fails() {
        let stores = stores(0, false, true);

        let expected_result = Some(LeaseGeneration(1));

        let result = match plan(&stores).await {
            Err(PlanFailure::FailedPlanStep(error)) => match *error {
                SeriesPlanStepError::FailedAfterLease(failed) => Some(failed.generation),
                _ => None,
            },
            _ => None,
        };

        assert_eq!(result, expected_result);
    }
}

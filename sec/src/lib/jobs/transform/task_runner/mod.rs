//! # Task Runner
//!
//! Provides [`run_task`], which runs one task of the worker step of a transform job. Task `i`
//! checks the lease of its job kind, reads unit `i` of the plan, writes the unit through its
//! [`UnitWork`], and records the result as the done object of the unit. [`read_plan_run`] checks
//! the lease and reads the [`PlanRun`] of the plan of a task: its ingestion mode and its range. A
//! unit work that writes every unit in one mode gets the mode from this function.
//!
//! ## Modules
//!
//! - [`task_error`]: The [`TaskError`] of a task and the [`LostLeaseReason`].
//! - [`constants`]: The margin a task keeps before the expiry of its lease.

use jiff::{SignedDuration, Timestamp};
use storage::implementations::repository::filesystem::{DocumentKey, IngestionMode};
use storage::implementations::repository::write_once::Blob;
use storage::{JobKind, LeaseRepository, ReadRepository, WriteRepository};

use constants::CLOCK_SKEW_MARGIN;

use crate::jobs::plan::{PlanId, is_unit_done, read_plan, record_unit_done};
use crate::jobs::transform::{FiledDateRange, TransformPlan, UnitOutcome, UnitWork};

pub mod constants;
pub mod task_error;

pub use task_error::{LostLeaseReason, TaskError};

/// What a worker task knows about itself before it starts: its job kind, its plan, its index,
/// and the task timeout of its step.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TaskSpec {
    /// The job kind of the task, for example `transform-notes`.
    pub kind: JobKind,
    /// The plan of the worker step.
    pub plan_id: PlanId,
    /// The index of the task. Task `i` takes unit `i` of the plan.
    pub task_index: usize,
    /// The time after which the platform stops an attempt of the task.
    pub task_timeout: SignedDuration,
}

/// The fields of the run of a plan, for a unit work that writes every unit in the mode of its
/// plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PlanRun {
    /// The ingestion mode in which the work writes every unit.
    pub ingestion_mode: IngestionMode,
    /// The range of the days of the daily indexes that the plan step listed, or `None` if it
    /// listed no range.
    pub filed_date_range: Option<FiledDateRange>,
}

/// How a worker task ended.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TaskOutcome {
    /// The task wrote or skipped its unit, and recorded the result.
    Finished {
        /// The key of the unit.
        unit_key: String,
        /// How the write of the unit ended.
        outcome: UnitOutcome,
    },
    /// The done object of the unit existed before the task ran, so the task did no work.
    AlreadyRecorded {
        /// The key of the unit.
        unit_key: String,
    },
}

/// Runs task `task.task_index` of the worker step of the plan `task.plan_id`.
///
/// The task runs in this order:
///
/// 1. It reads the lease of its job kind through [`LeaseRepository::current`], and the system
///    clock.
/// 2. It reads unit `i` of the plan.
/// 3. If the done object of the unit exists, it returns [`TaskOutcome::AlreadyRecorded`].
/// 4. It writes the unit through `work`.
/// 5. It writes the done object of the unit. If the done object exists by then, the result counts
///    as recorded.
///
/// # Errors
///
/// Returns:
/// - [`TaskError::LostLease`] if the store holds no lease of the job kind, the lease names
///   another plan, or less than one task timeout plus 1 minute remains before its expiry. The
///   task then writes nothing.
/// - [`TaskError::FailedLeaseRead`] if the lease repository fails.
/// - [`TaskError::FailedPlanStorage`] if the store fails to read the plan or the done object, or
///   to write the done object.
/// - [`TaskError::MissingPlan`] if the store holds no plan of the ID.
/// - [`TaskError::MissingUnit`] if the plan has no unit at the index of the task.
/// - [`TaskError::FailedUnitWork`] if `work` neither writes nor skips the unit. The task then
///   writes no done object, so the next plan carries the unit over.
pub async fn run_task<L, S, W>(
    leases: &L,
    store: &S,
    work: &W,
    task: &TaskSpec,
) -> Result<TaskOutcome, TaskError<W::Error>>
where
    L: LeaseRepository,
    S: ReadRepository<Key = DocumentKey, Record = Blob> + WriteRepository<Record = Blob>,
    W: UnitWork,
{
    check_lease(leases, task, Timestamp::now()).await?;
    let plan: TransformPlan = read_plan(store, &task.kind, task.plan_id)
        .await
        .map_err(TaskError::FailedPlanStorage)?
        .ok_or(TaskError::MissingPlan {
            plan_id: task.plan_id,
        })?;
    let units = plan.units.len();
    let unit = plan
        .units
        .into_iter()
        .nth(task.task_index)
        .ok_or(TaskError::MissingUnit {
            plan_id: task.plan_id,
            task_index: task.task_index,
            units,
        })?;
    if is_unit_done(store, &task.kind, task.plan_id, &unit.unit_key)
        .await
        .map_err(TaskError::FailedPlanStorage)?
    {
        return Ok(TaskOutcome::AlreadyRecorded {
            unit_key: unit.unit_key,
        });
    }
    let outcome = work
        .write_unit(&unit)
        .await
        .map_err(|source| TaskError::FailedUnitWork {
            unit_key: unit.unit_key.clone(),
            source,
        })?;
    record_unit_done(store, &task.kind, task.plan_id, &unit.unit_key)
        .await
        .map_err(TaskError::FailedPlanStorage)?;
    Ok(TaskOutcome::Finished {
        unit_key: unit.unit_key,
        outcome,
    })
}

/// Checks the lease as [`run_task`] does, then reads the [`PlanRun`] of the plan of `task`.
///
/// # Errors
///
/// Returns:
/// - [`TaskError::LostLease`] or [`TaskError::FailedLeaseRead`] as [`run_task`] does.
/// - [`TaskError::FailedPlanStorage`] if the store fails to read the plan.
/// - [`TaskError::MissingPlan`] if the store holds no plan of the ID.
/// - [`TaskError::MissingIngestionMode`] if the plan holds no ingestion mode.
pub async fn read_plan_run<L, S, E>(
    leases: &L,
    store: &S,
    task: &TaskSpec,
) -> Result<PlanRun, TaskError<E>>
where
    L: LeaseRepository,
    S: ReadRepository<Key = DocumentKey, Record = Blob>,
{
    check_lease(leases, task, Timestamp::now()).await?;
    let plan: TransformPlan = read_plan(store, &task.kind, task.plan_id)
        .await
        .map_err(TaskError::FailedPlanStorage)?
        .ok_or(TaskError::MissingPlan {
            plan_id: task.plan_id,
        })?;
    let ingestion_mode = plan.ingestion_mode.ok_or(TaskError::MissingIngestionMode {
        plan_id: task.plan_id,
    })?;
    Ok(PlanRun {
        ingestion_mode,
        filed_date_range: plan.filed_date_range,
    })
}

/// Checks that the lease of the job kind names the plan of the task, and that at least one task
/// timeout plus [`CLOCK_SKEW_MARGIN`] remains after `now` before its expiry.
///
/// # Errors
///
/// Returns [`TaskError::LostLease`] if the lease does not cover the task, or
/// [`TaskError::FailedLeaseRead`] if the lease repository fails.
async fn check_lease<L, E>(leases: &L, task: &TaskSpec, now: Timestamp) -> Result<(), TaskError<E>>
where
    L: LeaseRepository,
{
    let lease = leases
        .current(&task.kind)
        .await
        .map_err(TaskError::FailedLeaseRead)?;
    let reason = match lease {
        None => LostLeaseReason::MissingLease,
        Some((lease, _)) if PlanId::new(&lease.plan_id).ok() != Some(task.plan_id) => {
            LostLeaseReason::OtherPlan {
                plan_id: lease.plan_id,
            }
        }
        Some((lease, _)) => {
            let deadline = task
                .task_timeout
                .checked_add(CLOCK_SKEW_MARGIN)
                .and_then(|duration| now.checked_add(duration).ok());
            match deadline {
                Some(deadline) if lease.expires_at >= deadline => return Ok(()),
                _ => LostLeaseReason::NearExpiry {
                    expires_at: lease.expires_at,
                },
            }
        }
    };
    Err(TaskError::LostLease {
        kind: task.kind.clone(),
        plan_id: task.plan_id,
        reason,
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use async_trait::async_trait;
    use pretty_assertions::assert_eq;
    use storage::implementations::repository::lease::FilesystemLeaseRepository;
    use storage::implementations::repository::lease::filesystem::LEASES_DIRECTORY;
    use storage::implementations::repository::write_once::WriteOnceFilesystemRepository;
    use tempfile::TempDir;
    use thiserror::Error;

    use super::*;
    use crate::jobs::plan::write_plan;
    use crate::jobs::transform::PlannedUnit;

    /// The error of a [`CountingWork`] that fails.
    #[derive(Debug, Error, Clone, PartialEq, Eq)]
    #[error("[FailedTestUnit] The test unit fails")]
    struct FailedTestUnit;

    /// A work that counts its calls, and fails or returns its outcome.
    #[derive(Debug)]
    struct CountingWork {
        calls: AtomicUsize,
        result: Result<UnitOutcome, FailedTestUnit>,
    }

    impl CountingWork {
        fn new(result: Result<UnitOutcome, FailedTestUnit>) -> Self {
            Self {
                calls: AtomicUsize::new(0),
                result,
            }
        }

        fn calls(&self) -> usize {
            self.calls.load(Ordering::SeqCst)
        }
    }

    #[async_trait]
    impl UnitWork for CountingWork {
        type Error = FailedTestUnit;

        async fn write_unit(&self, _unit: &PlannedUnit) -> Result<UnitOutcome, FailedTestUnit> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.result.clone()
        }
    }

    /// The outcome of a work that wrote 10 rows of `as_is_facts`.
    fn written() -> UnitOutcome {
        UnitOutcome::Written {
            rows_written: BTreeMap::from([("as_is_facts".to_owned(), 10)]),
        }
    }

    struct Stores {
        leases_root: TempDir,
        _store_root: TempDir,
        leases: FilesystemLeaseRepository,
        store: WriteOnceFilesystemRepository,
    }

    fn temp_dir() -> TempDir {
        TempDir::new()
            .expect("Given a writable system temp directory, creating a directory should succeed")
    }

    fn transform_notes() -> JobKind {
        JobKind::new("transform-notes")
            .expect("Given a valid hardcoded job kind, the creation should always succeed")
    }

    fn plan_id() -> PlanId {
        PlanId::new("2026-11-29T111500.250Z")
            .expect("Given a hardcoded valid plan ID, parsing should always succeed")
    }

    fn task(task_index: usize) -> TaskSpec {
        TaskSpec {
            kind: transform_notes(),
            plan_id: plan_id(),
            task_index,
            task_timeout: SignedDuration::from_hours(1),
        }
    }

    /// Returns stores that hold a plan of the units `2024q2` and `2024q1`, and no lease.
    async fn stores() -> Stores {
        let leases_root = temp_dir();
        let store_root = temp_dir();
        let stores = Stores {
            leases: FilesystemLeaseRepository::new(leases_root.path()),
            store: WriteOnceFilesystemRepository::new(store_root.path()),
            leases_root,
            _store_root: store_root,
        };
        let plan = TransformPlan {
            units: vec![
                PlannedUnit {
                    unit_key: "2024q2".to_owned(),
                    size_in_bytes: 200,
                },
                PlannedUnit {
                    unit_key: "2024q1".to_owned(),
                    size_in_bytes: 100,
                },
            ],
            ingestion_mode: None,
            filed_date_range: None,
        };
        write_plan(&stores.store, &transform_notes(), plan_id(), &plan)
            .await
            .expect("Given an empty store, the write of the plan should always succeed");
        stores
    }

    /// Returns task 0 of the plan of `transform-daily`.
    fn daily_task() -> TaskSpec {
        TaskSpec {
            kind: JobKind::new("transform-daily")
                .expect("Given a valid hardcoded job kind, the creation should always succeed"),
            ..task(0)
        }
    }

    /// Takes the lease of the job kind of `task` for its plan, for 3 hours.
    async fn take_daily_lease(stores: &Stores, task: &TaskSpec) {
        let expires_at = Timestamp::now() + SignedDuration::from_hours(3);
        stores
            .leases
            .acquire(&task.kind, &plan_id().to_string(), expires_at)
            .await
            .expect("Given a job kind without a lease, the acquire should always succeed");
    }

    /// Writes the plan of `task`, one day with `ingestion_mode` and `filed_date_range`.
    async fn write_daily_plan(
        stores: &Stores,
        task: &TaskSpec,
        ingestion_mode: Option<IngestionMode>,
        filed_date_range: Option<FiledDateRange>,
    ) {
        let plan = TransformPlan {
            units: vec![PlannedUnit {
                unit_key: "2026-10-27".to_owned(),
                size_in_bytes: 0,
            }],
            ingestion_mode,
            filed_date_range,
        };
        write_plan(&stores.store, &task.kind, plan_id(), &plan)
            .await
            .expect("Given an empty store, the write of the plan should always succeed");
    }

    async fn take_lease(stores: &Stores, plan_id: &str, expires_at: Timestamp) {
        stores
            .leases
            .acquire(&transform_notes(), plan_id, expires_at)
            .await
            .expect("Given a job kind without a lease, the acquire should always succeed");
    }

    async fn take_valid_lease(stores: &Stores) {
        take_lease(stores, &plan_id().to_string(), Timestamp::MAX).await;
    }

    async fn is_done(stores: &Stores, unit_key: &str) -> bool {
        is_unit_done(&stores.store, &transform_notes(), plan_id(), unit_key)
            .await
            .expect("Given a store in a temp directory, the read should always succeed")
    }

    #[tokio::test]
    async fn should_write_nothing_when_the_lease_names_another_plan() {
        let stores = stores().await;
        take_lease(&stores, "2026-11-30T080000.000Z", Timestamp::MAX).await;
        let work = CountingWork::new(Ok(written()));
        let task = task(1);

        let expected_result = (0, false);

        // The test checks what the task wrote, not its error.
        let _ = run_task(&stores.leases, &stores.store, &work, &task).await;
        let result = (work.calls(), is_done(&stores, "2024q1").await);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_lost_lease_when_the_lease_names_another_plan() {
        let stores = stores().await;
        take_lease(&stores, "2026-11-30T080000.000Z", Timestamp::MAX).await;
        let work = CountingWork::new(Ok(written()));
        let task = task(1);

        let expected_result = Err(TaskError::LostLease {
            kind: transform_notes(),
            plan_id: plan_id(),
            reason: LostLeaseReason::OtherPlan {
                plan_id: "2026-11-30T080000.000Z".to_owned(),
            },
        });

        let result = run_task(&stores.leases, &stores.store, &work, &task).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_lost_lease_when_the_store_holds_no_lease() {
        let stores = stores().await;
        let work = CountingWork::new(Ok(written()));
        let task = task(1);

        let expected_result = Err(TaskError::LostLease {
            kind: transform_notes(),
            plan_id: plan_id(),
            reason: LostLeaseReason::MissingLease,
        });

        let result = run_task(&stores.leases, &stores.store, &work, &task).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_lost_lease_when_less_than_one_task_timeout_remains() {
        let stores = stores().await;
        let expires_at = Timestamp::now() + SignedDuration::from_mins(60);
        take_lease(&stores, &plan_id().to_string(), expires_at).await;
        let work = CountingWork::new(Ok(written()));
        let task = task(1);

        let expected_result = Err(TaskError::LostLease {
            kind: transform_notes(),
            plan_id: plan_id(),
            reason: LostLeaseReason::NearExpiry { expires_at },
        });

        let result = run_task(&stores.leases, &stores.store, &work, &task).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_run_the_unit_when_more_than_one_task_timeout_plus_1_minute_remains() {
        let stores = stores().await;
        let expires_at = Timestamp::now() + SignedDuration::from_mins(62);
        take_lease(&stores, &plan_id().to_string(), expires_at).await;
        let work = CountingWork::new(Ok(written()));
        let task = task(1);

        let expected_result = Ok(TaskOutcome::Finished {
            unit_key: "2024q1".to_owned(),
            outcome: written(),
        });

        let result = run_task(&stores.leases, &stores.store, &work, &task).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_lost_lease_when_only_the_clock_skew_margin_is_missing() {
        let stores = stores().await;
        let now = Timestamp::UNIX_EPOCH;
        let expires_at = now + SignedDuration::from_secs(60 * 60 + 59);
        take_lease(&stores, &plan_id().to_string(), expires_at).await;
        let task = task(1);

        let expected_result: Result<(), TaskError<FailedTestUnit>> = Err(TaskError::LostLease {
            kind: transform_notes(),
            plan_id: plan_id(),
            reason: LostLeaseReason::NearExpiry { expires_at },
        });

        let result = check_lease(&stores.leases, &task, now).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_accept_the_lease_when_exactly_one_task_timeout_plus_1_minute_remains() {
        let stores = stores().await;
        let now = Timestamp::UNIX_EPOCH;
        let expires_at = now + SignedDuration::from_mins(61);
        take_lease(&stores, &plan_id().to_string(), expires_at).await;
        let task = task(1);

        let expected_result: Result<(), TaskError<FailedTestUnit>> = Ok(());

        let result = check_lease(&stores.leases, &task, now).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_lost_lease_when_the_lease_of_the_plan_expired() {
        let stores = stores().await;
        let now = Timestamp::UNIX_EPOCH + SignedDuration::from_hours(2);
        let expires_at = Timestamp::UNIX_EPOCH;
        take_lease(&stores, &plan_id().to_string(), expires_at).await;
        let task = task(1);

        let expected_result: Result<(), TaskError<FailedTestUnit>> = Err(TaskError::LostLease {
            kind: transform_notes(),
            plan_id: plan_id(),
            reason: LostLeaseReason::NearExpiry { expires_at },
        });

        let result = check_lease(&stores.leases, &task, now).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_lease_read_when_the_lease_file_is_no_lease() {
        let stores = stores().await;
        let directory = stores
            .leases_root
            .path()
            .join(LEASES_DIRECTORY)
            .join(transform_notes().as_str());
        std::fs::create_dir_all(&directory)
            .expect("Given a temp directory, creating a folder in it should always succeed");
        std::fs::write(directory.join("1"), b"not a lease")
            .expect("Given a new folder, writing a file in it should always succeed");
        let work = CountingWork::new(Ok(written()));
        let task = task(1);

        let expected_result = true;

        // Compares only the variant: the inner `LeaseError` holds a serde position and a temp path.
        let result = matches!(
            run_task(&stores.leases, &stores.store, &work, &task).await,
            Err(TaskError::FailedLeaseRead(_))
        );

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_count_the_result_as_recorded_when_the_done_object_exists() {
        let stores = stores().await;
        take_valid_lease(&stores).await;
        record_unit_done(&stores.store, &transform_notes(), plan_id(), "2024q1")
            .await
            .expect("Given an empty done folder, the write should always succeed");
        let work = CountingWork::new(Ok(written()));
        let task = task(1);

        let expected_result = Ok(TaskOutcome::AlreadyRecorded {
            unit_key: "2024q1".to_owned(),
        });

        let result = run_task(&stores.leases, &stores.store, &work, &task).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_not_run_the_unit_when_the_done_object_exists() {
        let stores = stores().await;
        take_valid_lease(&stores).await;
        record_unit_done(&stores.store, &transform_notes(), plan_id(), "2024q1")
            .await
            .expect("Given an empty done folder, the write should always succeed");
        let work = CountingWork::new(Ok(written()));
        let task = task(1);

        let expected_result = 0;

        run_task(&stores.leases, &stores.store, &work, &task)
            .await
            .expect("Given a valid lease and a recorded unit, the task should always succeed");
        let result = work.calls();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_record_the_unit_of_the_task_index_when_the_unit_is_skipped() {
        let stores = stores().await;
        take_valid_lease(&stores).await;
        let work = CountingWork::new(Ok(UnitOutcome::Skipped));
        let task = task(1);

        let expected_result = (true, false);

        run_task(&stores.leases, &stores.store, &work, &task)
            .await
            .expect("Given a valid lease and a skipped unit, the task should always succeed");
        let result = (
            is_done(&stores, "2024q1").await,
            is_done(&stores, "2024q2").await,
        );

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_write_no_done_object_when_the_work_fails() {
        let stores = stores().await;
        take_valid_lease(&stores).await;
        let work = CountingWork::new(Err(FailedTestUnit));
        let task = task(1);

        let expected_result = false;

        // The test checks what the task wrote, not its error.
        let _ = run_task(&stores.leases, &stores.store, &work, &task).await;
        let result = is_done(&stores, "2024q1").await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_unit_work_when_the_work_fails() {
        let stores = stores().await;
        take_valid_lease(&stores).await;
        let work = CountingWork::new(Err(FailedTestUnit));
        let task = task(1);

        let expected_result = Err(TaskError::FailedUnitWork {
            unit_key: "2024q1".to_owned(),
            source: FailedTestUnit,
        });

        let result = run_task(&stores.leases, &stores.store, &work, &task).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_missing_unit_when_the_task_index_is_past_the_plan() {
        let stores = stores().await;
        take_valid_lease(&stores).await;
        let work = CountingWork::new(Ok(written()));
        let task = task(2);

        let expected_result = Err(TaskError::MissingUnit {
            plan_id: plan_id(),
            task_index: 2,
            units: 2,
        });

        let result = run_task(&stores.leases, &stores.store, &work, &task).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_missing_plan_when_the_store_holds_no_plan_of_the_id() {
        let stores = stores().await;
        let other_plan = "2026-11-30T080000.000Z";
        take_lease(&stores, other_plan, Timestamp::MAX).await;
        let work = CountingWork::new(Ok(written()));
        let task = TaskSpec {
            plan_id: PlanId::new(other_plan)
                .expect("Given a hardcoded valid plan ID, parsing should always succeed"),
            ..task(0)
        };

        let expected_result = Err(TaskError::MissingPlan {
            plan_id: task.plan_id,
        });

        let result = run_task(&stores.leases, &stores.store, &work, &task).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_the_ingestion_mode_of_the_plan_when_the_plan_holds_a_mode() {
        let stores = stores().await;
        let task = daily_task();
        take_daily_lease(&stores, &task).await;
        write_daily_plan(&stores, &task, Some(IngestionMode::Backfill), None).await;

        let expected_result = Ok(PlanRun {
            ingestion_mode: IngestionMode::Backfill,
            filed_date_range: None,
        });

        let result =
            read_plan_run::<_, _, FailedTestUnit>(&stores.leases, &stores.store, &task).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_the_range_of_the_plan_when_the_plan_holds_a_range() {
        let stores = stores().await;
        let task = daily_task();
        take_daily_lease(&stores, &task).await;
        let range = FiledDateRange {
            first_day: jiff::civil::date(2026, 10, 1),
            last_day: jiff::civil::date(2026, 10, 30),
        };
        write_daily_plan(
            &stores,
            &task,
            Some(IngestionMode::Incremental),
            Some(range),
        )
        .await;

        let expected_result = Ok(PlanRun {
            ingestion_mode: IngestionMode::Incremental,
            filed_date_range: Some(FiledDateRange {
                first_day: jiff::civil::date(2026, 10, 1),
                last_day: jiff::civil::date(2026, 10, 30),
            }),
        });

        let result =
            read_plan_run::<_, _, FailedTestUnit>(&stores.leases, &stores.store, &task).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_missing_ingestion_mode_when_the_plan_holds_no_mode() {
        let stores = stores().await;
        let task = daily_task();
        take_daily_lease(&stores, &task).await;
        write_daily_plan(&stores, &task, None, None).await;

        let expected_result = Err(TaskError::MissingIngestionMode { plan_id: plan_id() });

        let result =
            read_plan_run::<_, _, FailedTestUnit>(&stores.leases, &stores.store, &task).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_missing_plan_when_the_store_holds_no_plan_of_the_task() {
        let stores = stores().await;
        let task = daily_task();
        take_daily_lease(&stores, &task).await;

        let expected_result = Err(TaskError::MissingPlan { plan_id: plan_id() });

        let result =
            read_plan_run::<_, _, FailedTestUnit>(&stores.leases, &stores.store, &task).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_lost_lease_when_the_plan_holds_no_mode_and_no_lease_is_stored() {
        let stores = stores().await;
        let task = daily_task();
        write_daily_plan(&stores, &task, None, None).await;

        let expected_result = Err(TaskError::LostLease {
            kind: task.kind.clone(),
            plan_id: plan_id(),
            reason: LostLeaseReason::MissingLease,
        });

        let result =
            read_plan_run::<_, _, FailedTestUnit>(&stores.leases, &stores.store, &task).await;

        assert_eq!(result, expected_result);
    }
}

//! # Task Step
//!
//! Provides [`run_series_job_task`], which runs one task of the worker step of the series job.
//! Task `t` checks the lease of its job kind, reads the plan, and runs the series machine on the
//! entities of task `t`.
//!
//! ## Modules
//!
//! - [`task_step_error`]: The [`SeriesTaskStepError`] of a task.

use std::fmt;
use std::hash::Hash;

use jiff::{SignedDuration, Timestamp};
use storage::implementations::repository::filesystem::{DocumentKey, KeyPrefix};
use storage::implementations::repository::write_once::Blob;
use storage::{JobKind, LeaseRepository, ListRepository, ReadRepository, WriteRepository};

use crate::implementations::series_machine::run_series_task;
use crate::jobs::plan::{PlanId, read_plan};
use crate::jobs::series::SeriesPlan;
use crate::jobs::transform::task_runner::LostLeaseReason;
use crate::jobs::transform::task_runner::constants::CLOCK_SKEW_MARGIN;
use crate::shared::series_task::{SeriesTask, SeriesTaskContext};
use crate::shared::written_series_task::WrittenSeriesTask;

pub mod task_step_error;

pub use task_step_error::SeriesTaskStepError;

/// What a series task knows about itself before it starts: its job kind, its plan, its index,
/// and the task timeout of its step.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SeriesTaskSpec {
    /// The job kind of the task, for example `series`.
    pub kind: JobKind,
    /// The plan of the worker step.
    pub plan_id: PlanId,
    /// The index of the task. Task `t` takes the entities whose bucket `b` gives
    /// `b mod run_tasks = t`.
    pub task_index: u16,
    /// The time after which the platform stops an attempt of the task.
    pub task_timeout: SignedDuration,
}

/// Runs task `spec.task_index` of the worker step of the plan `spec.plan_id`.
///
/// The task runs in this order:
///
/// 1. It reads the lease of its job kind through [`LeaseRepository::current`], and the system
///    clock.
/// 2. It reads the [`SeriesPlan`] from `control`.
/// 3. It takes the entities of the task from the plan.
/// 4. It runs the series machine, which writes the `standardized_facts` and `findings` units of
///    the task to `context.data`.
///
/// A task needs no done object: a later attempt skips the units that an earlier attempt wrote.
///
/// # Errors
///
/// Returns:
/// - [`SeriesTaskStepError::LostLease`] if the store holds no lease of the job kind, the lease
///   names another plan, or less than one task timeout plus 1 minute remains before its expiry.
///   The task then writes nothing.
/// - [`SeriesTaskStepError::FailedLeaseRead`] if the lease repository fails.
/// - [`SeriesTaskStepError::FailedPlanStorage`] if the store fails to read the plan.
/// - [`SeriesTaskStepError::MissingPlan`] if the store holds no plan of the ID.
/// - [`SeriesTaskStepError::InvalidSeriesTask`] if the plan has no task at the index, or holds an
///   invalid entity or input unit.
/// - [`SeriesTaskStepError::FailedTask`] if a state or a transition of the series machine fails.
pub async fn run_series_job_task<L, C, D>(
    leases: &L,
    control: &C,
    spec: &SeriesTaskSpec,
    context: SeriesTaskContext<D>,
) -> Result<WrittenSeriesTask, SeriesTaskStepError>
where
    L: LeaseRepository,
    C: ReadRepository<Key = DocumentKey, Record = Blob>,
    D: WriteRepository<Record = Blob>
        + ReadRepository<Key = DocumentKey, Record = Blob>
        + ListRepository<Key = DocumentKey, Filter = KeyPrefix>
        + fmt::Debug
        + Clone
        + Ord
        + Hash
        + Unpin
        + 'static,
{
    check_lease(leases, spec, Timestamp::now()).await?;
    let plan: SeriesPlan = read_plan(control, &spec.kind, spec.plan_id)
        .await
        .map_err(SeriesTaskStepError::FailedPlanStorage)?
        .ok_or(SeriesTaskStepError::MissingPlan {
            plan_id: spec.plan_id,
        })?;
    let task =
        SeriesTask::new(plan, spec.task_index).map_err(SeriesTaskStepError::InvalidSeriesTask)?;
    run_series_task(task, context)
        .await
        .map_err(SeriesTaskStepError::FailedTask)
}

/// Checks that the lease of the job kind names the plan of the task, and that at least one task
/// timeout plus [`CLOCK_SKEW_MARGIN`] remains after `now` before its expiry.
///
/// # Errors
///
/// Returns [`SeriesTaskStepError::LostLease`] if the lease does not cover the task, or
/// [`SeriesTaskStepError::FailedLeaseRead`] if the lease repository fails.
async fn check_lease<L>(
    leases: &L,
    spec: &SeriesTaskSpec,
    now: Timestamp,
) -> Result<(), SeriesTaskStepError>
where
    L: LeaseRepository,
{
    let lease = leases
        .current(&spec.kind)
        .await
        .map_err(SeriesTaskStepError::FailedLeaseRead)?;
    let reason = match lease {
        None => LostLeaseReason::MissingLease,
        Some((lease, _)) if PlanId::new(&lease.plan_id).ok() != Some(spec.plan_id) => {
            LostLeaseReason::OtherPlan {
                plan_id: lease.plan_id,
            }
        }
        Some((lease, _)) => {
            let deadline = spec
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
    Err(SeriesTaskStepError::LostLease {
        kind: spec.kind.clone(),
        plan_id: spec.plan_id,
        reason,
    })
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroUsize;

    use async_trait::async_trait;
    use pretty_assertions::assert_eq;
    use serde::Serialize;
    use storage::implementations::repository::lease::FilesystemLeaseRepository;
    use storage::implementations::repository::write_once::WriteOnceFilesystemRepository;
    use storage::{Lease, LeaseError, LeaseGeneration};
    use tempfile::TempDir;
    use xbrl::core::filing::EntityId;

    use super::*;
    use crate::datasets::implementations::run_columns::sample_run_columns;
    use crate::datasets::unit_reader::fixtures::notes_unit;
    use crate::datasets::{UnitManifestRow, UnitReadError};
    use crate::error::StateMachine as StateMachineError;
    use crate::error::state_machine::state::{FailedSeriesInputRead, State as StateError};
    use crate::implementations::states::series::read_series_inputs::STATE_NAME as READ_STATE_NAME;
    use crate::jobs::plan::{PlanError, plan_key, write_plan};
    use crate::jobs::series::{InputUnit, PlannedEntity};
    use crate::shared::filing_context::RegistryHandle;
    use crate::shared::series_task::InvalidSeriesTask;
    use crate::shared::series_task::fixtures::empty_plan;

    /// The control store, the data store, and the leases of a test, with their directories.
    struct Stores {
        control: WriteOnceFilesystemRepository,
        data: WriteOnceFilesystemRepository,
        leases: FilesystemLeaseRepository,
        _control_root: TempDir,
        _data_root: TempDir,
    }

    fn stores() -> Stores {
        let control_root = TempDir::new()
            .expect("Given a writable system temp directory, creating a directory should succeed");
        let data_root = TempDir::new()
            .expect("Given a writable system temp directory, creating a directory should succeed");
        Stores {
            control: WriteOnceFilesystemRepository::new(control_root.path()),
            data: WriteOnceFilesystemRepository::new(data_root.path()),
            leases: FilesystemLeaseRepository::new(control_root.path()),
            _control_root: control_root,
            _data_root: data_root,
        }
    }

    fn series() -> JobKind {
        JobKind::new("series")
            .expect("Given a valid hardcoded job kind, the creation should always succeed")
    }

    fn planned_at() -> Timestamp {
        "2026-11-29T11:02:08.713Z"
            .parse()
            .expect("Given a valid hardcoded time, the parse should always succeed")
    }

    /// Returns the spec of the task at the index of the plan, with a task timeout of 1 hour.
    fn spec(task_index: u16) -> SeriesTaskSpec {
        SeriesTaskSpec {
            kind: series(),
            plan_id: PlanId::at(planned_at()),
            task_index,
            task_timeout: SignedDuration::from_hours(1),
        }
    }

    fn context(
        data: &WriteOnceFilesystemRepository,
    ) -> SeriesTaskContext<WriteOnceFilesystemRepository> {
        SeriesTaskContext {
            data: data.clone(),
            run: sample_run_columns(),
            attempt: 0,
            workers: NonZeroUsize::MIN,
            required: Vec::new(),
            registry: RegistryHandle::us_gaap(),
        }
    }

    /// Returns a time 3 hours from now. A lease to this time leaves room for the task.
    fn in_three_hours() -> Timestamp {
        Timestamp::now()
            .checked_add(SignedDuration::from_hours(3))
            .expect("Given a lease of hours, the expiry should always be in range")
    }

    /// Takes the lease of the plan until `expires_at`.
    async fn leased(stores: &Stores, plan_id: &str, expires_at: Timestamp) {
        stores
            .leases
            .acquire(&series(), plan_id, expires_at)
            .await
            .expect("Given a free lease, the acquire should always succeed");
    }

    /// Takes the lease of the plan for 3 hours, and writes `plan` at its plan ID.
    async fn planned<P: Serialize + Sync>(stores: &Stores, plan: &P) {
        let plan_id = PlanId::at(planned_at());
        leased(stores, &plan_id.to_string(), in_three_hours()).await;
        write_plan(&stores.control, &series(), plan_id, plan)
            .await
            .expect("Given an empty control store, the write of the plan should always succeed");
    }

    /// Runs the task at the index with the leases, and returns its unit key, its row counts, and
    /// its skipped units, or its error.
    async fn run<L: LeaseRepository>(
        stores: &Stores,
        leases: &L,
        task_index: u16,
    ) -> Result<(String, u64, u64, usize), SeriesTaskStepError> {
        run_series_job_task(
            leases,
            &stores.control,
            &spec(task_index),
            context(&stores.data),
        )
        .await
        .map(|w| (w.unit_key, w.fact_rows, w.finding_rows, w.skipped_units))
    }

    #[tokio::test]
    async fn should_write_the_units_of_the_task_when_the_lease_covers_the_task() {
        let stores = stores();
        planned(&stores, &empty_plan()).await;

        let expected_result = Ok(("base-t0".to_owned(), 0, 0, 0));

        let result = run(&stores, &stores.leases, 0).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_name_the_kind_the_plan_and_the_reason_when_no_lease_is_stored() {
        let stores = stores();

        let expected_result = Err("[LostLease] The lease of 'series' does not cover the plan \
            '2026-11-29T110208.713Z', Reason: 'no lease is stored'"
            .to_owned());

        let result = run(&stores, &stores.leases, 0)
            .await
            .map_err(|error| error.to_string());

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_lost_lease_when_the_lease_names_another_plan() {
        let stores = stores();
        let other_plan = PlanId::at(planned_at() + SignedDuration::from_hours(5)).to_string();
        leased(&stores, &other_plan, in_three_hours()).await;

        let expected_result = Err(SeriesTaskStepError::LostLease {
            kind: series(),
            plan_id: PlanId::at(planned_at()),
            reason: LostLeaseReason::OtherPlan {
                plan_id: other_plan,
            },
        });

        let result = run(&stores, &stores.leases, 0).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_lost_lease_when_only_the_task_timeout_remains() {
        let stores = stores();
        let expires_at = planned_at() + SignedDuration::from_hours(1);
        leased(&stores, &PlanId::at(planned_at()).to_string(), expires_at).await;

        let expected_result = Err(SeriesTaskStepError::LostLease {
            kind: series(),
            plan_id: PlanId::at(planned_at()),
            reason: LostLeaseReason::NearExpiry { expires_at },
        });

        let result = check_lease(&stores.leases, &spec(0), planned_at()).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_accept_the_lease_when_the_task_timeout_and_the_margin_remain() {
        let stores = stores();
        let expires_at = planned_at() + SignedDuration::from_mins(61);
        leased(&stores, &PlanId::at(planned_at()).to_string(), expires_at).await;

        let expected_result = Ok(());

        let result = check_lease(&stores.leases, &spec(0), planned_at()).await;

        assert_eq!(result, expected_result);
    }

    /// A lease repository whose reads fail.
    struct BrokenLeases;

    #[async_trait]
    impl LeaseRepository for BrokenLeases {
        async fn acquire(
            &self,
            _kind: &JobKind,
            _plan_id: &str,
            _expires_at: Timestamp,
        ) -> Result<LeaseGeneration, LeaseError> {
            unreachable!("Given a task step, the task never acquires a lease")
        }

        async fn current(
            &self,
            kind: &JobKind,
        ) -> Result<Option<(Lease, LeaseGeneration)>, LeaseError> {
            Err(held(kind))
        }
    }

    fn held(kind: &JobKind) -> LeaseError {
        LeaseError::LeaseHeld {
            kind: kind.clone(),
            lease: Lease {
                plan_id: "a plan of another run".to_owned(),
                expires_at: planned_at(),
            },
        }
    }

    #[tokio::test]
    async fn should_return_failed_lease_read_when_the_lease_read_fails() {
        let stores = stores();

        let expected_result = Err(SeriesTaskStepError::FailedLeaseRead(held(&series())));

        let result = run(&stores, &BrokenLeases, 0).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_missing_plan_when_the_store_holds_no_plan() {
        let stores = stores();
        let plan_id = PlanId::at(planned_at());
        leased(&stores, &plan_id.to_string(), in_three_hours()).await;

        let expected_result = Err(SeriesTaskStepError::MissingPlan { plan_id });

        let result = run(&stores, &stores.leases, 0).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_plan_storage_when_the_plan_is_no_series_plan() {
        let stores = stores();
        planned(&stores, &"not a plan").await;

        let expected_result = Err(SeriesTaskStepError::FailedPlanStorage(
            PlanError::InvalidPlanJson {
                key: plan_key(&series(), PlanId::at(planned_at()))
                    .as_path()
                    .display()
                    .to_string(),
                reason: "invalid type: string \"not a plan\", expected struct SeriesPlanFields at line 1 column 12".to_owned(),
            },
        ));

        let result = run(&stores, &stores.leases, 0).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_invalid_series_task_when_the_plan_has_fewer_tasks() {
        let stores = stores();
        planned(&stores, &empty_plan()).await;

        let expected_result = Err(SeriesTaskStepError::InvalidSeriesTask(
            InvalidSeriesTask::InvalidTaskIndex {
                task_index: 1,
                run_tasks: 1,
            },
        ));

        let result = run(&stores, &stores.leases, 1).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_task_when_the_plan_names_another_dataset() {
        let stores = stores();
        let entity = EntityId::new("cik", "0000320193")
            .expect("Given a valid hardcoded CIK, the creation should always succeed");
        let unit = UnitManifestRow {
            dataset: "as_is_facts".to_owned(),
            ..notes_unit("2024q4", 1)
        };
        let plan = SeriesPlan {
            inputs: vec![InputUnit::from(&unit)],
            entities: vec![PlannedEntity::from(&entity)],
            ..empty_plan()
        };
        planned(&stores, &plan).await;

        let expected_result = Err(SeriesTaskStepError::FailedTask(StateMachineError::State(
            StateError::FailedSeriesInputRead(Box::new(FailedSeriesInputRead {
                state_name: READ_STATE_NAME.to_owned(),
                unit_key: "2024q4".to_owned(),
                source: UnitReadError::UnexpectedDataset {
                    dataset: "as_is_facts".to_owned(),
                    expected: "candidates, filings, filing_templates, findings, or standardized_facts",
                },
            })),
        )));

        let result = run(&stores, &stores.leases, 0).await;

        assert_eq!(result, expected_result);
    }
}

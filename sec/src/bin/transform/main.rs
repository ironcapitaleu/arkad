mod constants;
mod settings;
mod task_events;

// Each binary is its own crate root, so it cannot import another binary's modules. `#[path]`
// compiles each shared file into this binary as a private module.
#[path = "../shared/json_log.rs"]
mod json_log;
#[path = "../shared/lease_store.rs"]
mod lease_store;
#[path = "../shared/new_york_clock.rs"]
mod new_york_clock;
// This binary uses only `run_range`, so `run_dates` would fire `dead_code`.
#[allow(dead_code)]
#[path = "../shared/run_dates.rs"]
mod run_dates;
// This binary uses only `root_or_default` and the variable of the raw store, so the raw writers
// would fire `dead_code`.
#[allow(dead_code)]
#[path = "../shared/storage_root.rs"]
mod storage_root;

use std::env;
use std::error::Error;
use std::fmt::Display;
use std::fs;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;

use jiff::Timestamp;
use sec::datasets::TaskAttempt;
use sec::implementations::filing_machine::RejectedFiling;
use sec::jobs::transform::{
    FiledDateRange, FilingDayStores, FilingDayUnitError, FilingDayUnitWork, Listing, NotesUnitWork,
    PlanStepError, RawStoreListing, RejectionHook, TaskError, TaskOutcome, TaskSpec, UnitFailure,
    UnitOutcome, UnitWork, WrittenPlan, plan_transform, read_plan_run, run_task,
};
use sec::shared::filing_context::{FilingContext, RegistryHandle};
use sec::shared::raw_document::RawDocument;
use sec::shared::raw_source::RawSource;
use sec::shared::transform_version::TRANSFORM_VERSION;
use serde_json::{Value, json};
use storage::JobKind;
use storage::implementations::repository::filesystem::{FilesystemRepository, IngestionMode, Read};
use storage::implementations::repository::write_once::WriteOnceFilesystemRepository;
use uuid::Uuid;
use xbrl::core::taxonomy::Taxonomy;
use xbrl::core::taxonomy::registry::Registry;
use xbrl::us_gaap::UsGaap;

use constants::{
    CONTROL_ROOT_ENV_VAR, DATASET_ROOT_ENV_VAR, DEFAULT_CONTROL_ROOT, DEFAULT_DATASET_ROOT,
    JOB_KIND_ENV_VAR, JOB_STEP_ENV_VAR, PLAN_ENV_VAR, TASK_ATTEMPT_ENV_VAR, TASK_COUNT_ENV_VAR,
    TASK_INDEX_ENV_VAR, TASK_TIMEOUT, UNIT_SLOW_AFTER, UNITS_ENV_VAR,
};
use json_log::init_logger;
use lease_store::{CLOUD_RUN_JOB_ENV_VAR, CONTROL_BUCKET_ENV_VAR, LeaseStore, bucket_of};
use new_york_clock::previous_day_in_new_york;
use run_dates::{FROM_ENV_VAR, TO_ENV_VAR};
use settings::{JobStep, PlanUnits, SettingError, TransformJob, Variables, WorkTask, plan_units};
use storage_root::{DEFAULT_STORAGE_ROOT, STORAGE_ROOT_ENV_VAR, root_or_default};
use task_events::{TimedWork, UnitTime, summary_context, unit_context};

/// The roots of the three stores of a run.
struct Roots {
    raw: PathBuf,
    datasets: PathBuf,
    control: PathBuf,
}

/// The job and the step of a run, as the variables name them.
struct Run {
    job: TransformJob,
    step: Step,
}

/// The step of a run. Only the plan step reads `ARKAD_UNITS`, `ARKAD_FROM`, and `ARKAD_TO`.
enum Step {
    /// The plan step, and what it lists.
    Plan(PlanUnits),
    /// One task of the worker step.
    Work(WorkTask),
}

/// Runs the plan step or one task of the worker step of `transform-notes` or `transform-daily`, as
/// `ARKAD_JOB_KIND` and `ARKAD_JOB_STEP` name them, and logs the result.
///
/// `ARKAD_STORAGE_ROOT` names the raw store, `ARKAD_DATASET_ROOT` the datasets, and
/// `ARKAD_CONTROL_ROOT` the plans. `ARKAD_CONTROL_BUCKET` names the bucket of the leases. If it is
/// unset or empty, a local run keeps the leases as files under `ARKAD_CONTROL_ROOT`, and a run on
/// Cloud Run fails at startup.
#[tokio::main]
async fn main() -> ExitCode {
    let _guard = init_logger();
    let variables = Variables {
        job_kind: env::var(JOB_KIND_ENV_VAR).ok(),
        job_step: env::var(JOB_STEP_ENV_VAR).ok(),
        units: env::var(UNITS_ENV_VAR).ok(),
        from: env::var(FROM_ENV_VAR).ok(),
        to: env::var(TO_ENV_VAR).ok(),
        plan: env::var(PLAN_ENV_VAR).ok(),
        task_index: env::var(TASK_INDEX_ENV_VAR).ok(),
        task_count: env::var(TASK_COUNT_ENV_VAR).ok(),
        task_attempt: env::var(TASK_ATTEMPT_ENV_VAR).ok(),
    };
    let roots = Roots {
        raw: root_or_default(env::var_os(STORAGE_ROOT_ENV_VAR), DEFAULT_STORAGE_ROOT),
        datasets: root_or_default(env::var_os(DATASET_ROOT_ENV_VAR), DEFAULT_DATASET_ROOT),
        control: root_or_default(env::var_os(CONTROL_ROOT_ENV_VAR), DEFAULT_CONTROL_ROOT),
    };
    let now = Timestamp::now();
    let run = match run_of(&variables, now) {
        Ok(run) => run,
        Err(error) => return startup_failed(&error, &json!({})),
    };
    for root in [&roots.datasets, &roots.control] {
        if let Err(error) = fs::create_dir_all(root) {
            let message = format!(
                "[FailedRootCreation] Failed to create the root directory, Reason: '{error}'"
            );
            return startup_failed(&message, &json!({ "root": root.display().to_string() }));
        }
    }
    let bucket = bucket_of(env::var(CONTROL_BUCKET_ENV_VAR).ok());
    let on_cloud_run = env::var_os(CLOUD_RUN_JOB_ENV_VAR).is_some();
    let bucket_context = json!({ "bucket": bucket });
    let leases = match LeaseStore::new(bucket, on_cloud_run, &roots.control) {
        Ok(leases) => leases,
        Err(error) => return startup_failed(&error, &bucket_context),
    };
    match run.step {
        Step::Plan(units) => plan(&roots, &leases, run.job, units, now).await,
        // Each task names its own execution, so a task never writes into the folder of another.
        Step::Work(task) => work(&roots, &leases, run.job, &task, Uuid::new_v4()).await,
    }
}

/// Returns the job and the step that `variables` name at the time `now`. The plan step also takes
/// the units of `ARKAD_UNITS`, `ARKAD_FROM`, and `ARKAD_TO`.
///
/// # Errors
///
/// Returns the [`SettingError`] of the first variable that is unset or does not parse.
fn run_of(variables: &Variables, now: Timestamp) -> Result<Run, SettingError> {
    let job = TransformJob::from_variables(variables)?;
    let step = match JobStep::from_variables(variables)? {
        JobStep::Plan => Step::Plan(plan_units(variables, now)?),
        JobStep::Work(task) => Step::Work(task),
    };
    Ok(Run { job, step })
}

/// Returns the job kind of `job`.
fn job_kind(job: TransformJob) -> JobKind {
    JobKind::new(job.kind())
        .expect("Given a hardcoded valid job kind, the creation should always succeed")
}

/// Returns what the plan step of `job` takes from the raw store.
///
/// `transform-notes` takes every stored Notes file, whatever `units` say. `transform-daily` takes
/// every stored filing, the filed dates of a range, or the filed dates of the window of
/// `daily_filings`, which ends yesterday in New York at the time `now`.
fn listing_of(job: TransformJob, units: PlanUnits, now: Timestamp) -> Listing {
    match (job, units) {
        (TransformJob::Notes, _) => Listing::NotesFiles,
        (TransformJob::Daily, PlanUnits::All) => Listing::AllFilings,
        (TransformJob::Daily, PlanUnits::Range(range)) => Listing::FilingRange(range),
        (TransformJob::Daily, PlanUnits::Window) => Listing::FilingWindow {
            last_day: previous_day_in_new_york(now),
        },
    }
}

/// Returns the ingestion mode that the plan of `job` holds.
///
/// `transform-notes` holds none, as each unit takes the mode of its Notes file. `transform-daily`
/// holds `backfill` for all units, and `incremental` for the window or a range.
const fn plan_ingestion_mode(job: TransformJob, units: PlanUnits) -> Option<IngestionMode> {
    match (job, units) {
        (TransformJob::Notes, _) => None,
        (TransformJob::Daily, PlanUnits::All) => Some(IngestionMode::Backfill),
        (TransformJob::Daily, PlanUnits::Window | PlanUnits::Range(_)) => {
            Some(IngestionMode::Incremental)
        }
    }
}

/// Returns the name of `units` in the logs: `all`, `window`, or `range`.
const fn units_name(units: PlanUnits) -> &'static str {
    match units {
        PlanUnits::All => "all",
        PlanUnits::Window => "window",
        PlanUnits::Range(_) => "range",
    }
}

/// Returns the range of filed dates that the plan of `job` holds: the range of `units` for
/// `transform-daily`, and none otherwise.
const fn plan_range(job: TransformJob, units: PlanUnits) -> Option<FiledDateRange> {
    match (job, units) {
        (TransformJob::Daily, PlanUnits::Range(range)) => Some(range),
        _ => None,
    }
}

/// Runs the plan step. A run without units ends with success. A plan whose acknowledgement failed
/// also ends with success, so the worker step runs it.
async fn plan(
    roots: &Roots,
    leases: &LeaseStore,
    job: TransformJob,
    units: PlanUnits,
    now: Timestamp,
) -> ExitCode {
    let kind = job_kind(job);
    let source = RawStoreListing::new(&roots.raw, listing_of(job, units, now));
    let store = WriteOnceFilesystemRepository::new(&roots.control);
    let ingestion_mode = plan_ingestion_mode(job, units);
    let filed_date_range = plan_range(job, units);
    let context = json!({
        "job_kind": kind.as_str(),
        "units": units_name(units),
        "ingestion_mode": ingestion_mode.map(|mode| mode.to_string()),
        "filed_date_range": filed_date_range,
    });
    let terms = job.lease_terms();
    match plan_transform(
        &source,
        leases,
        &store,
        &kind,
        terms,
        ingestion_mode,
        filed_date_range,
    )
    .await
    {
        Ok(Some(written)) => {
            tracing::info!(
                event = "transform_plan_written",
                message = "Wrote the plan",
                context = %plan_context(context, &written),
            );
            ExitCode::SUCCESS
        }
        Ok(None) => {
            tracing::info!(
                event = "transform_plan_empty",
                message = "The run has no unit, so the step wrote no plan and took no lease",
                context = %context,
            );
            ExitCode::SUCCESS
        }
        Err(PlanStepError::FailedAcknowledgement { written, source }) => {
            let context = plan_context(context, &written);
            let error = PlanStepError::FailedAcknowledgement { written, source };
            tracing::warn!(
                event = "transform_plan_unacknowledged",
                message = %error,
                context = %context,
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            tracing::error!(
                event = "transform_plan_failed",
                message = %error,
                context = %context,
            );
            ExitCode::FAILURE
        }
    }
}

/// Runs one task of the worker step with the unit work of `job`.
///
/// A unit of `transform-notes` takes the ingestion mode of its Notes file. A unit of
/// `transform-daily` takes the ingestion mode of the plan, and the task logs the mode and the range
/// of the plan. If the task cannot read the mode, it fails before its unit starts. The task logs one `filing_rejected` event per rejected filing,
/// and counts them.
async fn work(
    roots: &Roots,
    leases: &LeaseStore,
    job: TransformJob,
    task: &WorkTask,
    execution_id: Uuid,
) -> ExitCode {
    let datasets = WriteOnceFilesystemRepository::new(&roots.datasets);
    let plugin: &'static dyn Taxonomy = Box::leak(Box::new(UsGaap::new()));
    let registry = Registry::new(vec![plugin])
        .expect("Given one plug-in, the families of the registry are always distinct");
    let context = FilingContext {
        registry: RegistryHandle::new(Box::leak(Box::new(registry))),
        transform_version: TRANSFORM_VERSION,
        execution_id,
        loaded_at: Timestamp::now(),
    };
    let attempt = TaskAttempt {
        number: task.attempt,
        is_bucket_split: false,
    };
    let workers = thread::available_parallelism().unwrap_or(NonZeroUsize::MIN);
    let rejected_filings = AtomicU64::new(0);
    let log_rejected = |unit_key: &str, rejected: &RejectedFiling| {
        rejected_filings.fetch_add(1, Ordering::Relaxed);
        tracing::warn!(
            event = "filing_rejected",
            message = "The filing machine rejected a filing, so the unit writes no row of it",
            context = %rejection_context(unit_key, &rejected.filing, &rejected.error),
        );
    };
    let on_rejected = RejectionHook(&log_rejected);
    let spec = task_spec(job, task);
    let task_context = json!({
        "job_kind": spec.kind.as_str(),
        "plan_id": task.plan_id.to_string(),
        "task_index": task.task_index,
        "task_count": task.task_count,
        "attempt": task.attempt,
        "execution_id": execution_id.to_string(),
    });
    match job {
        TransformJob::Notes => {
            let raw_store = raw_reader(&roots.raw);
            let work = NotesUnitWork {
                raw_store: &raw_store,
                datasets: &datasets,
                context,
                task_index: task.task_index,
                attempt,
                workers,
                on_rejected,
            };
            run_work(roots, leases, &spec, task_context, &work, &rejected_filings).await
        }
        TransformJob::Daily => {
            let control = WriteOnceFilesystemRepository::new(&roots.control);
            let run = match read_plan_run(leases, &control, &spec).await {
                Ok(run) => run,
                Err(error) => {
                    let result: Result<TaskOutcome, TaskError<FilingDayUnitError>> = Err(error);
                    return report(task_context, &result, None, 0);
                }
            };
            let fields = json!({
                "ingestion_mode": run.ingestion_mode.to_string(),
                "filed_date_range": run.filed_date_range,
            });
            let task_context = merge(task_context, fields);
            let work = FilingDayUnitWork {
                stores: FilingDayStores {
                    daily_indexes: raw_reader(&roots.raw),
                    instances: raw_reader(&roots.raw),
                    submissions: raw_reader(&roots.raw),
                },
                datasets: &datasets,
                context,
                ingestion_mode: run.ingestion_mode,
                task_index: task.task_index,
                attempt,
                workers,
                on_rejected,
            };
            run_work(roots, leases, &spec, task_context, &work, &rejected_filings).await
        }
    }
}

/// Returns the spec of the task `task` of the worker step of `job`.
fn task_spec(job: TransformJob, task: &WorkTask) -> TaskSpec {
    TaskSpec {
        kind: job_kind(job),
        plan_id: task.plan_id,
        task_index: task.task_index as usize,
        task_timeout: TASK_TIMEOUT,
    }
}

/// Runs the task `spec` with `work`, and reports it with [`report`].
///
/// A unit that runs past [`UNIT_SLOW_AFTER`] logs `unit_slow` while it runs. `context` holds the
/// task, and each event of the task holds it.
async fn run_work<W>(
    roots: &Roots,
    leases: &LeaseStore,
    spec: &TaskSpec,
    context: Value,
    work: &W,
    rejected_filings: &AtomicU64,
) -> ExitCode
where
    W: UnitWork,
    W::Error: UnitFailure,
{
    let control = WriteOnceFilesystemRepository::new(&roots.control);
    let log_slow = |unit_key: &str| {
        let mut slow_context = context.clone();
        slow_context["unit_key"] = json!(unit_key);
        slow_context["seconds"] = json!(UNIT_SLOW_AFTER.as_secs());
        tracing::warn!(
            event = "unit_slow",
            message = "The unit runs past its target time",
            context = %slow_context,
        );
    };
    let timed = TimedWork {
        work,
        slow_after: UNIT_SLOW_AFTER,
        on_slow: &log_slow,
        time: Mutex::new(None),
    };
    let result = run_task(leases, &control, &timed, spec).await;
    let time = timed
        .time
        .into_inner()
        .expect("Given no panic while the lock is held, the lock should never poison");
    let rejected_filings = rejected_filings.load(Ordering::Relaxed);
    report(context, &result, time.as_ref(), rejected_filings)
}

/// Logs the unit event and `task_summary` of a task, and fails if the unit failed.
///
/// The unit event is `unit_written`, `unit_skipped`, or `unit_failed`. `task_summary` holds the
/// count of `rejected_filings`.
fn report<E: UnitFailure + Error>(
    context: Value,
    result: &Result<TaskOutcome, TaskError<E>>,
    time: Option<&UnitTime>,
    rejected_filings: u64,
) -> ExitCode {
    let unit = merge(context.clone(), unit_context(result, time));
    match result {
        Ok(TaskOutcome::Finished {
            outcome: UnitOutcome::Written { .. },
            ..
        }) => tracing::info!(
            event = "unit_written",
            message = "The task wrote its unit",
            context = %unit,
        ),
        Ok(TaskOutcome::Finished { .. }) => tracing::info!(
            event = "unit_skipped",
            message = "The task skipped its unit, whose inputs and transform version did not change",
            context = %unit,
        ),
        Ok(TaskOutcome::AlreadyRecorded { .. }) => tracing::info!(
            event = "unit_skipped",
            message = "An earlier attempt recorded the unit",
            context = %unit,
        ),
        Err(error) => tracing::error!(
            event = "unit_failed",
            message = %error,
            context = %unit,
        ),
    }
    tracing::info!(
        event = "task_summary",
        message = "The task ended",
        context = %summary_context(context, result, rejected_filings, time),
    );
    if result.is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Adds every key of the object `extra` to the object `context`.
fn merge(mut context: Value, extra: Value) -> Value {
    if let (Some(context), Value::Object(extra)) = (context.as_object_mut(), extra) {
        context.extend(extra);
    }
    context
}

/// Returns a reader of the raw documents of the source `S` under `root`.
fn raw_reader<S: RawSource>(root: &Path) -> FilesystemRepository<Read, RawDocument<S>> {
    FilesystemRepository::builder()
        .reader()
        .document_type::<RawDocument<S>>()
        .root(root)
        .build()
}

/// Returns the context of a `filing_rejected` event: the unit key, the filing, and the error text.
fn rejection_context(unit_key: &str, filing: &str, error: &dyn Display) -> Value {
    json!({
        "unit_key": unit_key,
        "filing": filing,
        "error": error.to_string(),
    })
}

/// Adds the plan ID, the lease generation, and the number of units of a written plan to the
/// context of the plan step.
fn plan_context(mut context: Value, written: &WrittenPlan) -> Value {
    context["plan_id"] = json!(written.plan_id.to_string());
    context["lease_generation"] = json!(written.generation.0);
    context["units"] = json!(written.plan.units.len());
    context
}

/// Logs a failed start and returns the failure.
fn startup_failed(message: &dyn Display, context: &Value) -> ExitCode {
    tracing::error!(
        event = "transform_startup_failed",
        message = %message,
        context = %context,
    );
    ExitCode::FAILURE
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use sec::jobs::plan::{PlanId, write_plan};
    use sec::jobs::transform::{PlanRun, PlannedUnit, TransformPlan};
    use storage::implementations::repository::lease::FilesystemLeaseRepository;
    use storage::{LeaseGeneration, LeaseRepository};
    use tempfile::TempDir;

    use super::*;

    const NOW: &str = "2026-11-29T03:00:00Z";

    fn now() -> Timestamp {
        NOW.parse()
            .expect("Given a hardcoded valid timestamp, parsing should always succeed")
    }

    /// The range of 1 October through 30 October 2026.
    fn october() -> FiledDateRange {
        FiledDateRange {
            first_day: jiff::civil::date(2026, 10, 1),
            last_day: jiff::civil::date(2026, 10, 30),
        }
    }

    #[test]
    fn should_list_the_notes_files_for_the_notes_job() {
        let units = PlanUnits::Range(october());

        let expected_result = Listing::NotesFiles;

        let result = listing_of(TransformJob::Notes, units, now());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_list_every_filing_when_the_daily_job_takes_all_units() {
        let units = PlanUnits::All;

        let expected_result = Listing::AllFilings;

        let result = listing_of(TransformJob::Daily, units, now());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_end_the_window_yesterday_in_new_york_when_the_daily_job_takes_the_window() {
        // 03:00 UTC is 22:00 of the day before in New York, so yesterday there is 27 November.
        let units = PlanUnits::Window;

        let expected_result = Listing::FilingWindow {
            last_day: jiff::civil::date(2026, 11, 27),
        };

        let result = listing_of(TransformJob::Daily, units, now());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_list_the_range_when_the_daily_job_takes_a_range() {
        let units = PlanUnits::Range(october());

        let expected_result = Listing::FilingRange(FiledDateRange {
            first_day: jiff::civil::date(2026, 10, 1),
            last_day: jiff::civil::date(2026, 10, 30),
        });

        let result = listing_of(TransformJob::Daily, units, now());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_plan_the_mode_backfill_when_the_daily_job_takes_all_units() {
        let units = PlanUnits::All;

        let expected_result = Some(IngestionMode::Backfill);

        let result = plan_ingestion_mode(TransformJob::Daily, units);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_plan_the_mode_incremental_when_the_daily_job_takes_the_window() {
        let units = PlanUnits::Window;

        let expected_result = Some(IngestionMode::Incremental);

        let result = plan_ingestion_mode(TransformJob::Daily, units);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_plan_the_mode_incremental_when_the_daily_job_takes_a_range() {
        let units = PlanUnits::Range(october());

        let expected_result = Some(IngestionMode::Incremental);

        let result = plan_ingestion_mode(TransformJob::Daily, units);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_plan_no_mode_for_the_notes_job() {
        let units = PlanUnits::All;

        let expected_result = None;

        let result = plan_ingestion_mode(TransformJob::Notes, units);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_plan_no_range_for_the_notes_job() {
        let units = PlanUnits::Range(october());

        let expected_result = None;

        let result = plan_range(TransformJob::Notes, units);

        assert_eq!(result, expected_result);
    }

    fn daily_work_variables(units: Option<&str>) -> Variables {
        Variables {
            job_kind: Some("transform-daily".to_owned()),
            job_step: Some("work".to_owned()),
            units: units.map(str::to_owned),
            plan: Some("2026-11-29T111500.250Z".to_owned()),
            task_index: Some("0".to_owned()),
            task_count: Some("1".to_owned()),
            ..Variables::default()
        }
    }

    #[test]
    fn should_return_invalid_setting_when_the_plan_step_names_other_units() {
        let variables = Variables {
            job_step: Some("plan".to_owned()),
            ..daily_work_variables(Some("some"))
        };

        let expected_result = Some(SettingError::InvalidSetting {
            variable: "ARKAD_UNITS",
            value: "some".to_owned(),
        });

        let result = run_of(&variables, now()).err();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_start_the_worker_step_when_it_names_other_units_and_an_invalid_range() {
        let variables = Variables {
            from: Some("someday".to_owned()),
            ..daily_work_variables(Some("some"))
        };

        let expected_result = true;

        let result = matches!(
            run_of(&variables, now()),
            Ok(Run {
                step: Step::Work(_),
                ..
            })
        );

        assert_eq!(result, expected_result);
    }

    /// Writes the plan of `transform-daily` that the plan step writes for `units`, takes its
    /// lease, and returns the [`PlanRun`] that task 0 of the worker step reads from it, or the
    /// text of its error.
    async fn planned_run(units: PlanUnits) -> Result<PlanRun, String> {
        let root = TempDir::new()
            .expect("Given a writable system temp directory, creating a directory should succeed");
        let control = WriteOnceFilesystemRepository::new(root.path());
        let leases = FilesystemLeaseRepository::new(root.path());
        let task = WorkTask {
            plan_id: PlanId::new("2026-11-29T111500.250Z")
                .expect("Given a hardcoded valid plan ID, parsing should always succeed"),
            task_index: 0,
            task_count: 1,
            attempt: 0,
        };
        let spec = task_spec(TransformJob::Daily, &task);
        let plan = TransformPlan {
            units: vec![PlannedUnit {
                unit_key: "2026-10-27".to_owned(),
                size_in_bytes: 0,
            }],
            ingestion_mode: plan_ingestion_mode(TransformJob::Daily, units),
            filed_date_range: plan_range(TransformJob::Daily, units),
        };
        write_plan(&control, &spec.kind, spec.plan_id, &plan)
            .await
            .expect("Given an empty store, the write of the plan should always succeed");
        let expires_at = Timestamp::now() + jiff::SignedDuration::from_hours(3);
        leases
            .acquire(&spec.kind, &spec.plan_id.to_string(), expires_at)
            .await
            .expect("Given a job kind without a lease, the acquire should always succeed");
        read_plan_run(&leases, &control, &spec)
            .await
            .map_err(|error: TaskError<FilingDayUnitError>| error.to_string())
    }

    #[tokio::test]
    async fn should_read_the_mode_backfill_from_the_plan_when_the_plan_step_took_all_units() {
        let units = PlanUnits::All;

        let expected_result = Ok(PlanRun {
            ingestion_mode: IngestionMode::Backfill,
            filed_date_range: None,
        });

        let result = planned_run(units).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_read_the_mode_incremental_from_the_plan_when_the_plan_step_took_the_window() {
        let units = PlanUnits::Window;

        let expected_result = Ok(PlanRun {
            ingestion_mode: IngestionMode::Incremental,
            filed_date_range: None,
        });

        let result = planned_run(units).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_read_the_mode_incremental_and_the_range_from_the_plan_when_the_plan_step_took_a_range()
     {
        let units = PlanUnits::Range(october());

        let expected_result = Ok(PlanRun {
            ingestion_mode: IngestionMode::Incremental,
            filed_date_range: Some(FiledDateRange {
                first_day: jiff::civil::date(2026, 10, 1),
                last_day: jiff::civil::date(2026, 10, 30),
            }),
        });

        let result = planned_run(units).await;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_unit_the_filing_and_the_error_for_a_rejected_filing() {
        let error = "[InvalidXml] The instance is not XML";

        let expected_result = json!({
            "unit_key": "2026-10-29",
            "filing": "0001628280-26-068300",
            "error": "[InvalidXml] The instance is not XML",
        });

        let result = rejection_context("2026-10-29", "0001628280-26-068300", &error);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_the_plan_the_lease_and_the_units_when_the_plan_is_written() {
        let written = WrittenPlan {
            plan_id: PlanId::new("2026-11-29T111500.250Z")
                .expect("Given a hardcoded valid plan ID, parsing should always succeed"),
            generation: LeaseGeneration(3),
            plan: TransformPlan {
                units: vec![PlannedUnit {
                    unit_key: "2024q1".to_owned(),
                    size_in_bytes: 100,
                }],
                ingestion_mode: None,
                filed_date_range: None,
            },
        };

        let expected_result = json!({
            "job_kind": "transform-notes",
            "plan_id": "2026-11-29T111500.250Z",
            "lease_generation": 3,
            "units": 1,
        });

        let result = plan_context(json!({ "job_kind": "transform-notes" }), &written);

        assert_eq!(result, expected_result);
    }
}

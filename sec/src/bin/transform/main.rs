mod constants;
mod settings;

// Each binary is its own crate root, so it cannot import another binary's modules. `#[path]`
// compiles each shared file into this binary as a private module.
#[path = "../shared/json_log.rs"]
mod json_log;
#[path = "../shared/new_york_clock.rs"]
mod new_york_clock;
// This binary uses only `root_or_default` and the variable of the raw store, so the raw writers
// would fire `dead_code`.
#[allow(dead_code)]
#[path = "../shared/storage_root.rs"]
mod storage_root;

use std::env;
use std::fmt::Display;
use std::fs;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::thread;

use jiff::Timestamp;
use sec::datasets::TaskAttempt;
use sec::jobs::transform::{
    FilingDayStores, FilingDayUnitWork, Listing, NotesUnitWork, PlanStepError, RawStoreListing,
    TaskOutcome, TaskSpec, UnitOutcome, UnitWork, WrittenPlan, plan_transform, run_task,
};
use sec::shared::filing_context::{FilingContext, RegistryHandle};
use sec::shared::raw_document::RawDocument;
use sec::shared::raw_source::RawSource;
use sec::shared::transform_version::TRANSFORM_VERSION;
use serde_json::{Value, json};
use storage::JobKind;
use storage::implementations::repository::filesystem::{FilesystemRepository, IngestionMode, Read};
use storage::implementations::repository::lease::FilesystemLeaseRepository;
use storage::implementations::repository::write_once::WriteOnceFilesystemRepository;
use uuid::Uuid;
use xbrl::core::taxonomy::Taxonomy;
use xbrl::core::taxonomy::registry::Registry;
use xbrl::us_gaap::UsGaap;

use constants::{
    CONTROL_ROOT_ENV_VAR, DATASET_ROOT_ENV_VAR, DEFAULT_CONTROL_ROOT, DEFAULT_DATASET_ROOT,
    JOB_KIND_ENV_VAR, JOB_STEP_ENV_VAR, PLAN_ENV_VAR, TASK_ATTEMPT_ENV_VAR, TASK_COUNT_ENV_VAR,
    TASK_INDEX_ENV_VAR, TASK_TIMEOUT, UNITS_ENV_VAR,
};
use json_log::init_logger;
use new_york_clock::previous_day_in_new_york;
use settings::{JobStep, SettingError, TransformJob, Variables, WorkTask, all_units};
use storage_root::{DEFAULT_STORAGE_ROOT, STORAGE_ROOT_ENV_VAR, root_or_default};

/// The roots of the three stores of a run.
struct Roots {
    raw: PathBuf,
    datasets: PathBuf,
    control: PathBuf,
}

/// The job, the step, and the units of a run, as the variables name them.
struct Run {
    job: TransformJob,
    step: JobStep,
    all_units: bool,
}

/// Runs the plan step or one task of the worker step of `transform-notes` or `transform-days`, as
/// `ARKAD_JOB_KIND` and `ARKAD_JOB_STEP` name them, and logs the result.
///
/// `ARKAD_STORAGE_ROOT` names the raw store, `ARKAD_DATASET_ROOT` the datasets, and
/// `ARKAD_CONTROL_ROOT` the plans and the leases.
#[tokio::main]
async fn main() -> ExitCode {
    let _guard = init_logger();
    let variables = Variables {
        job_kind: env::var(JOB_KIND_ENV_VAR).ok(),
        job_step: env::var(JOB_STEP_ENV_VAR).ok(),
        units: env::var(UNITS_ENV_VAR).ok(),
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
    let run = match run_of(&variables) {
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
    match run.step {
        JobStep::Plan => plan(&roots, run.job, run.all_units).await,
        // Each task names its own execution, so a task never writes into the folder of another.
        JobStep::Work(task) => work(&roots, run.job, run.all_units, &task, Uuid::new_v4()).await,
    }
}

/// Returns the job, the step, and the units that `variables` name.
///
/// # Errors
///
/// Returns the [`SettingError`] of the first variable that is unset or does not parse.
fn run_of(variables: &Variables) -> Result<Run, SettingError> {
    Ok(Run {
        job: TransformJob::from_variables(variables)?,
        step: JobStep::from_variables(variables)?,
        all_units: all_units(variables)?,
    })
}

/// Returns the job kind of `job`.
fn job_kind(job: TransformJob) -> JobKind {
    JobKind::new(job.kind())
        .expect("Given a hardcoded valid job kind, the creation should always succeed")
}

/// Returns what the plan step of `job` takes from the raw store.
///
/// `transform-notes` takes every stored Notes file. `transform-days` takes every stored filing with
/// `all_units`, and otherwise the filed dates of the window of `daily_filings`, which ends
/// yesterday in New York at the time `now`.
fn listing_of(job: TransformJob, all_units: bool, now: Timestamp) -> Listing {
    match job {
        TransformJob::Notes => Listing::NotesFiles,
        TransformJob::Days if all_units => Listing::AllFilings,
        TransformJob::Days => Listing::FilingWindow {
            last_day: previous_day_in_new_york(now),
        },
    }
}

/// Runs the plan step. A run without units ends with success. A plan whose acknowledgement failed
/// also ends with success, so the worker step runs it.
async fn plan(roots: &Roots, job: TransformJob, all_units: bool) -> ExitCode {
    let kind = job_kind(job);
    let source = RawStoreListing::new(&roots.raw, listing_of(job, all_units, Timestamp::now()));
    let leases = FilesystemLeaseRepository::new(&roots.control);
    let store = WriteOnceFilesystemRepository::new(&roots.control);
    let context = json!({ "job_kind": kind.as_str(), "all_units": all_units });
    match plan_transform(&source, &leases, &store, &kind, job.lease_terms()).await {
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
/// A unit of `transform-days` has the ingestion mode `backfill` with `all_units`, and
/// `incremental` otherwise. A unit of `transform-notes` takes the mode of its Notes file.
async fn work(
    roots: &Roots,
    job: TransformJob,
    all_units: bool,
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
            };
            run_work(roots, job, all_units, task, execution_id, &work).await
        }
        TransformJob::Days => {
            let work = FilingDayUnitWork {
                stores: FilingDayStores {
                    daily_indexes: raw_reader(&roots.raw),
                    instances: raw_reader(&roots.raw),
                    submissions: raw_reader(&roots.raw),
                },
                datasets: &datasets,
                context,
                ingestion_mode: days_ingestion_mode(all_units),
                task_index: task.task_index,
                attempt,
                workers,
            };
            run_work(roots, job, all_units, task, execution_id, &work).await
        }
    }
}

/// Returns the ingestion mode of the units of `transform-days`: `backfill` with `all_units`, and
/// `incremental` otherwise.
const fn days_ingestion_mode(all_units: bool) -> IngestionMode {
    if all_units {
        IngestionMode::Backfill
    } else {
        IngestionMode::Incremental
    }
}

/// Runs the task with `work`, and logs the outcome with `all_units`, so a log shows a worker step
/// whose `ARKAD_UNITS` differs from the plan step.
async fn run_work<W: UnitWork>(
    roots: &Roots,
    job: TransformJob,
    all_units: bool,
    task: &WorkTask,
    execution_id: Uuid,
    work: &W,
) -> ExitCode {
    let leases = FilesystemLeaseRepository::new(&roots.control);
    let control = WriteOnceFilesystemRepository::new(&roots.control);
    let spec = TaskSpec {
        kind: job_kind(job),
        plan_id: task.plan_id,
        task_index: task.task_index as usize,
        task_timeout: TASK_TIMEOUT,
    };
    let context = json!({
        "job_kind": spec.kind.as_str(),
        "plan_id": task.plan_id.to_string(),
        "task_index": task.task_index,
        "task_count": task.task_count,
        "attempt": task.attempt,
        "execution_id": execution_id.to_string(),
        "all_units": all_units,
    });
    match run_task(&leases, &control, work, &spec).await {
        Ok(outcome) => {
            let message = match outcome {
                TaskOutcome::Finished(UnitOutcome::Written) => "The task wrote its unit",
                TaskOutcome::Finished(UnitOutcome::Skipped) => {
                    "The task skipped its unit, whose inputs did not change"
                }
                TaskOutcome::AlreadyRecorded => "An earlier attempt recorded the unit",
            };
            tracing::info!(
                event = "transform_task_finished",
                message = %message,
                context = %context,
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            tracing::error!(
                event = "transform_task_failed",
                message = %error,
                context = %context,
            );
            ExitCode::FAILURE
        }
    }
}

/// Returns a reader of the raw documents of the source `S` under `root`.
fn raw_reader<S: RawSource>(root: &Path) -> FilesystemRepository<Read, RawDocument<S>> {
    FilesystemRepository::builder()
        .reader()
        .document_type::<RawDocument<S>>()
        .root(root)
        .build()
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
    use sec::jobs::plan::PlanId;
    use sec::jobs::transform::{PlannedUnit, TransformPlan};
    use storage::LeaseGeneration;

    use super::*;

    const NOW: &str = "2026-11-29T03:00:00Z";

    #[test]
    fn should_list_the_notes_files_for_the_notes_job() {
        let now: Timestamp = NOW
            .parse()
            .expect("Given a hardcoded valid timestamp, parsing should always succeed");

        let expected_result = Listing::NotesFiles;

        let result = listing_of(TransformJob::Notes, true, now);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_list_every_filing_when_the_days_job_takes_all_units() {
        let now: Timestamp = NOW
            .parse()
            .expect("Given a hardcoded valid timestamp, parsing should always succeed");

        let expected_result = Listing::AllFilings;

        let result = listing_of(TransformJob::Days, true, now);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_end_the_window_yesterday_in_new_york_when_the_days_job_takes_the_window() {
        // 03:00 UTC is 22:00 of the day before in New York, so yesterday there is 27 November.
        let now: Timestamp = NOW
            .parse()
            .expect("Given a hardcoded valid timestamp, parsing should always succeed");

        let expected_result = Listing::FilingWindow {
            last_day: jiff::civil::date(2026, 11, 27),
        };

        let result = listing_of(TransformJob::Days, false, now);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_in_the_mode_backfill_when_the_days_job_takes_all_units() {
        let all_units = true;

        let expected_result = IngestionMode::Backfill;

        let result = days_ingestion_mode(all_units);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_in_the_mode_incremental_when_the_days_job_takes_the_window() {
        let all_units = false;

        let expected_result = IngestionMode::Incremental;

        let result = days_ingestion_mode(all_units);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_invalid_setting_when_the_worker_step_names_other_units() {
        let variables = Variables {
            job_kind: Some("transform-notes".to_owned()),
            job_step: Some("work".to_owned()),
            units: Some("some".to_owned()),
            plan: Some("2026-11-29T111500.250Z".to_owned()),
            task_index: Some("0".to_owned()),
            task_count: Some("1".to_owned()),
            task_attempt: None,
        };

        let expected_result = Some(SettingError::InvalidSetting {
            variable: "ARKAD_UNITS",
            value: "some".to_owned(),
        });

        let result = run_of(&variables).err();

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

mod constants;
mod settings;

// Each binary is its own crate root, so it cannot import another binary's modules. `#[path]`
// compiles each shared file into this binary as a private module.
#[path = "../shared/json_log.rs"]
mod json_log;
// This binary uses only `root_or_default` and the variable of the raw store, so the raw writers
// would fire `dead_code`.
#[allow(dead_code)]
#[path = "../shared/storage_root.rs"]
mod storage_root;

use std::env;
use std::fmt::Display;
use std::fs;
use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::process::ExitCode;
use std::thread;

use jiff::Timestamp;
use sec::datasets::TaskAttempt;
use sec::jobs::plan::LeaseTerms;
use sec::jobs::transform::{
    Listing, NotesUnitWork, PlanStepError, RawStoreListing, TaskOutcome, TaskSpec, UnitOutcome,
    WrittenPlan, plan_transform, run_task,
};
use sec::shared::filing_context::{FilingContext, RegistryHandle};
use sec::shared::raw_document::RawDocument;
use sec::shared::raw_source::RawNotesArchive;
use sec::shared::transform_version::TRANSFORM_VERSION;
use serde_json::{Value, json};
use storage::JobKind;
use storage::implementations::repository::filesystem::FilesystemRepository;
use storage::implementations::repository::lease::FilesystemLeaseRepository;
use storage::implementations::repository::write_once::WriteOnceFilesystemRepository;
use uuid::Uuid;
use xbrl::core::taxonomy::Taxonomy;
use xbrl::core::taxonomy::registry::Registry;
use xbrl::us_gaap::UsGaap;

use constants::{
    ATTEMPTS_PER_TASK, CONTROL_ROOT_ENV_VAR, DATASET_ROOT_ENV_VAR, DEFAULT_CONTROL_ROOT,
    DEFAULT_DATASET_ROOT, JOB_KIND, JOB_STEP_ENV_VAR, PARALLEL_TASKS, PLAN_ENV_VAR,
    TASK_ATTEMPT_ENV_VAR, TASK_COUNT_ENV_VAR, TASK_INDEX_ENV_VAR, TASK_TIMEOUT, UNITS_ENV_VAR,
};
use json_log::init_logger;
use settings::{JobStep, Variables, WorkTask};
use storage_root::{DEFAULT_STORAGE_ROOT, STORAGE_ROOT_ENV_VAR, root_or_default};

/// The roots of the three stores of a run.
struct Roots {
    raw: PathBuf,
    datasets: PathBuf,
    control: PathBuf,
}

/// Runs the plan step or one task of the worker step of `transform-notes`, as `ARKAD_JOB_STEP`
/// names it, and logs the result.
///
/// `ARKAD_STORAGE_ROOT` names the raw store, `ARKAD_DATASET_ROOT` the datasets, and
/// `ARKAD_CONTROL_ROOT` the plans and the leases.
#[tokio::main]
async fn main() -> ExitCode {
    let _guard = init_logger();
    let variables = Variables {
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
    let step = match JobStep::from_variables(&variables) {
        Ok(step) => step,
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
    let kind = JobKind::new(JOB_KIND)
        .expect("Given a hardcoded valid job kind, the creation should always succeed");
    match step {
        JobStep::Plan { all_units } => plan(&roots, &kind, all_units).await,
        // Each task names its own execution, so a task never writes into the folder of another.
        JobStep::Work(task) => work(&roots, kind, &task, Uuid::new_v4()).await,
    }
}

/// Runs the plan step. A run without units, and a plan whose acknowledgement failed, end with
/// success: the plan holds the work, and the source hands out its references again.
async fn plan(roots: &Roots, kind: &JobKind, all_units: bool) -> ExitCode {
    // The listing hands out every stored Notes file, so `ARKAD_UNITS` changes nothing for Notes.
    let source = RawStoreListing::new(&roots.raw, Listing::NotesFiles);
    let leases = FilesystemLeaseRepository::new(&roots.control);
    let store = WriteOnceFilesystemRepository::new(&roots.control);
    let terms = LeaseTerms {
        parallel_tasks: PARALLEL_TASKS,
        task_timeout: TASK_TIMEOUT,
        attempts_per_task: ATTEMPTS_PER_TASK,
    };
    let context = json!({ "job_kind": kind.as_str(), "all_units": all_units });
    match plan_transform(&source, &leases, &store, kind, terms).await {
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

/// Runs one task of the worker step.
async fn work(roots: &Roots, kind: JobKind, task: &WorkTask, execution_id: Uuid) -> ExitCode {
    let raw_store = FilesystemRepository::builder()
        .reader()
        .document_type::<RawDocument<RawNotesArchive>>()
        .root(&roots.raw)
        .build();
    let datasets = WriteOnceFilesystemRepository::new(&roots.datasets);
    let leases = FilesystemLeaseRepository::new(&roots.control);
    let control = WriteOnceFilesystemRepository::new(&roots.control);
    let plugin: &'static dyn Taxonomy = Box::leak(Box::new(UsGaap::new()));
    let registry = Registry::new(vec![plugin])
        .expect("Given one plug-in, the families of the registry are always distinct");
    let work = NotesUnitWork {
        raw_store: &raw_store,
        datasets: &datasets,
        context: FilingContext {
            registry: RegistryHandle::new(Box::leak(Box::new(registry))),
            transform_version: TRANSFORM_VERSION,
            execution_id,
            loaded_at: Timestamp::now(),
        },
        task_index: task.task_index,
        attempt: TaskAttempt {
            number: task.attempt,
            is_bucket_split: false,
        },
        workers: thread::available_parallelism().unwrap_or(NonZeroUsize::MIN),
    };
    let spec = TaskSpec {
        kind,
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
    });
    match run_task(&leases, &control, &work, &spec).await {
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

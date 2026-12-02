mod constants;
mod plan;
mod settings;

// Each binary is its own crate root, so it cannot import another binary's modules. `#[path]`
// compiles each shared file into this binary as a private module.
// `main` builds no GCS client yet, so `gcs_access` would fire `dead_code`. Its tests run in this
// binary.
#[allow(dead_code)]
#[path = "../shared/gcs_access.rs"]
mod gcs_access;
#[path = "../shared/json_log.rs"]
mod json_log;
#[path = "../shared/lease_store.rs"]
mod lease_store;
#[path = "../shared/setting.rs"]
mod setting;
// `main` does not read the store locations yet, so `store_location` would fire `dead_code`. Its
// tests run in this binary.
#[allow(dead_code)]
#[path = "../shared/store_location.rs"]
mod store_location;
// This binary uses only `root_or_default`, so the raw writers would fire `dead_code`.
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
use sec::datasets::RunColumns;
use sec::jobs::series::{SeriesTaskSpec, run_series_job_task};
use sec::shared::series_task::SeriesTaskContext;
use sec::shared::transform_version::TRANSFORM_VERSION;
use serde_json::{Value, json};
use storage::JobKind;
use storage::implementations::repository::write_once::WriteOnceFilesystemRepository;
use uuid::Uuid;
use xbrl::us_gaap::UsGaap;

use constants::{
    CONTROL_ROOT_ENV_VAR, DATASET_ROOT_ENV_VAR, DEFAULT_CONTROL_ROOT, DEFAULT_DATASET_ROOT,
    JOB_STEP_ENV_VAR, PLAN_ENV_VAR, SERIES_JOB_KIND, SERIES_MODE_ENV_VAR, TASK_ATTEMPT_ENV_VAR,
    TASK_COUNT_ENV_VAR, TASK_INDEX_ENV_VAR, TASK_TIMEOUT,
};
use json_log::init_logger;
use lease_store::{CLOUD_RUN_JOB_ENV_VAR, CONTROL_BUCKET_ENV_VAR, LeaseStore, bucket_of};
use plan::{PlanFailure, plan_with_one_retry};
use settings::{JobStep, Variables, WorkTask, lease_terms};
use storage_root::root_or_default;

/// The roots of the two stores of a run.
struct Roots {
    datasets: PathBuf,
    control: PathBuf,
}

/// Runs the plan step or one task of the worker step of the series job, as `ARKAD_JOB_STEP` names
/// it, and logs the result.
///
/// `ARKAD_DATASET_ROOT` names the datasets, and `ARKAD_CONTROL_ROOT` the plans.
/// `ARKAD_CONTROL_BUCKET` names the bucket of the leases. If it is unset or empty, a local run keeps
/// the leases as files under `ARKAD_CONTROL_ROOT`, and a run on Cloud Run fails at startup.
#[tokio::main]
async fn main() -> ExitCode {
    let _guard = init_logger();
    let variables = Variables {
        job_step: env::var(JOB_STEP_ENV_VAR).ok(),
        plan: env::var(PLAN_ENV_VAR).ok(),
        series_mode: env::var(SERIES_MODE_ENV_VAR).ok(),
        task_index: env::var(TASK_INDEX_ENV_VAR).ok(),
        task_count: env::var(TASK_COUNT_ENV_VAR).ok(),
        task_attempt: env::var(TASK_ATTEMPT_ENV_VAR).ok(),
    };
    let roots = Roots {
        datasets: root_or_default(env::var_os(DATASET_ROOT_ENV_VAR), DEFAULT_DATASET_ROOT),
        control: root_or_default(env::var_os(CONTROL_ROOT_ENV_VAR), DEFAULT_CONTROL_ROOT),
    };
    let step = match JobStep::from_variables(&variables) {
        Ok(step) => step,
        Err(error) => return failed("series_startup_failed", &error, &json!({})),
    };
    for root in [&roots.datasets, &roots.control] {
        if let Err(error) = fs::create_dir_all(root) {
            let message = format!(
                "[FailedRootCreation] Failed to create the root directory, Reason: '{error}'"
            );
            return failed(
                "series_startup_failed",
                &message,
                &json!({ "root": root.display().to_string() }),
            );
        }
    }
    let bucket = bucket_of(env::var(CONTROL_BUCKET_ENV_VAR).ok());
    let on_cloud_run = env::var_os(CLOUD_RUN_JOB_ENV_VAR).is_some();
    let bucket_context = json!({ "bucket": bucket });
    let leases = match LeaseStore::new(bucket, on_cloud_run, &roots.control) {
        Ok(leases) => leases,
        Err(error) => return failed("series_startup_failed", &error, &bucket_context),
    };
    match step {
        JobStep::Plan { asks_for_base } => plan(&roots, &leases, asks_for_base).await,
        // Each task names its own execution, so a task never writes into the folder of another.
        JobStep::Work(task) => work(&roots, &leases, &task, Uuid::new_v4()).await,
    }
}

/// Runs the plan step, and logs the plan with the generation of its lease.
async fn plan(roots: &Roots, leases: &LeaseStore, asks_for_base: bool) -> ExitCode {
    let control = WriteOnceFilesystemRepository::new(&roots.control);
    let data = WriteOnceFilesystemRepository::new(&roots.datasets);
    let context = json!({ "job_kind": SERIES_JOB_KIND, "asks_for_base": asks_for_base });
    match plan_with_one_retry(
        &control,
        &data,
        leases,
        &series(),
        lease_terms(),
        asks_for_base,
    )
    .await
    {
        Ok(written) => {
            let mut context = context;
            context["plan_id"] = json!(written.plan.plan_id.to_string());
            context["lease_generation"] = json!(written.generation.0);
            context["mode"] = json!(written.plan.mode);
            context["run_tasks"] = json!(written.plan.run_tasks);
            context["entities"] = json!(written.plan.entities.len());
            tracing::info!(
                event = "series_plan_written",
                message = "Wrote the plan",
                context = %context,
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            let mut context = context;
            if let PlanFailure::FailedLeaseDeletion { step, .. } = &error {
                context["plan_error"] = json!(step.to_string());
            }
            failed("series_plan_failed", &error, &context)
        }
    }
}

/// Runs one task of the worker step, and logs its unit key and row counts.
async fn work(roots: &Roots, leases: &LeaseStore, task: &WorkTask, execution_id: Uuid) -> ExitCode {
    let control = WriteOnceFilesystemRepository::new(&roots.control);
    let spec = SeriesTaskSpec {
        kind: series(),
        plan_id: task.plan_id,
        task_index: task.task_index,
        task_timeout: TASK_TIMEOUT,
    };
    let context = SeriesTaskContext {
        data: WriteOnceFilesystemRepository::new(&roots.datasets),
        run: RunColumns {
            transform_version: TRANSFORM_VERSION,
            execution_id,
            loaded_at: Timestamp::now(),
        },
        attempt: task.attempt,
        workers: thread::available_parallelism().unwrap_or(NonZeroUsize::MIN),
        required: UsGaap::new().required_concepts(),
    };
    let mut log_context = json!({
        "job_kind": SERIES_JOB_KIND,
        "plan_id": task.plan_id.to_string(),
        "task_index": task.task_index,
        "task_count": task.task_count,
        "attempt": task.attempt,
        "execution_id": execution_id.to_string(),
    });
    match run_series_job_task(leases, &control, &spec, context).await {
        Ok(written) => {
            log_context["unit_key"] = json!(written.unit_key);
            log_context["entities"] = json!(written.task.entities().len());
            log_context["fact_rows"] = json!(written.fact_rows);
            log_context["finding_rows"] = json!(written.finding_rows);
            log_context["skipped_units"] = json!(written.skipped_units);
            tracing::info!(
                event = "series_task_finished",
                message = "The task wrote its units",
                context = %log_context,
            );
            ExitCode::SUCCESS
        }
        Err(error) => failed("series_task_failed", &error, &log_context),
    }
}

/// Returns the job kind of the series job.
fn series() -> JobKind {
    JobKind::new(SERIES_JOB_KIND)
        .expect("Given a hardcoded valid job kind, the creation should always succeed")
}

/// Logs `message` at level error under `event`, and returns the failure.
fn failed(event: &str, message: &dyn Display, context: &Value) -> ExitCode {
    tracing::error!(event = event, message = %message, context = %context);
    ExitCode::FAILURE
}

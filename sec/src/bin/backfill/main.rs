// Each binary is its own crate root, so it cannot import another binary's modules. `#[path]`
// compiles each shared file into this binary as a private module, so all binaries build the
// client and the store the same way.
#[path = "../shared/batch_log.rs"]
mod batch_log;
#[path = "../shared/files_in_flight.rs"]
mod files_in_flight;
#[path = "../shared/gcs_access.rs"]
mod gcs_access;
#[path = "../shared/json_log.rs"]
mod json_log;
#[path = "../shared/new_york_clock.rs"]
mod new_york_clock;
#[path = "../shared/notes_periods.rs"]
mod notes_periods;
#[path = "../shared/sec_client.rs"]
mod sec_client;
// This binary uses only the raw store, so the write-once and lease stores would fire `dead_code`.
#[allow(dead_code)]
#[path = "../shared/run_stores.rs"]
mod run_stores;
// This binary uses only `invalid` and `SettingError`, so the other helpers would fire
// `dead_code`.
#[allow(dead_code)]
#[path = "../shared/setting.rs"]
mod setting;
// This binary uses only the variable and the default root of the raw store, so the raw writers
// would fire `dead_code`.
#[allow(dead_code)]
#[path = "../shared/storage_root.rs"]
mod storage_root;
#[path = "../shared/store_location.rs"]
mod store_location;

use std::env;
use std::error::Error;
use std::fmt::Display;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use sec::implementations::extraction::{
    BackfillRepositories, DailyFilingsRepositories, Extraction, FailedNotesProbe, NotesRunSummary,
    RunEvent, SubmissionsMode,
};
use sec::shared::http_client::implementations::sec_client::SecClient;
use sec::shared::http_client::implementations::sec_client::error::FailedSecRequest;
use sec::shared::notes_period::NotesPeriod;
use uuid::Uuid;

use batch_log::{
    BatchEvent, daily_summary, log_error, log_item, log_summary, startup_raw_store,
    startup_sec_client,
};
use files_in_flight::{FILES_IN_FLIGHT_ENV_VAR, InvalidFilesInFlight, files_in_flight};
use json_log::init_logger;
use new_york_clock::previous_day_in_new_york;
use notes_periods::notes_periods;

/// The allocator of the binary on `x86_64`. The allocator of musl, the libc of the static build,
/// makes the memory of a run with many threads grow, and slows the run. On another architecture,
/// the binary keeps the allocator of its libc.
#[cfg(target_arch = "x86_64")]
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[tokio::main]
async fn main() -> ExitCode {
    let _guard = init_logger();
    // `run_batch` logs each failure where it happens. A `main` that returns an error prints a second
    // line in `Debug` form, which is not JSON.
    if run_batch().await.is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Runs the batch, and logs each failure before it returns the error.
///
/// # Errors
///
/// Returns the first error that stops the batch.
async fn run_batch() -> Result<(), Box<dyn Error + Send + Sync>> {
    let sec_client = startup_sec_client()?;
    let files_in_flight = files_in_flight_from_env()?;
    let raw_store = startup_raw_store()?;
    let repositories = BackfillRepositories {
        notes: raw_store.writer(),
        daily_filings: DailyFilingsRepositories {
            daily_index: raw_store.writer(),
            filing_index: raw_store.writer(),
            instance: raw_store.writer(),
            labels: raw_store.writer(),
            calculations: raw_store.writer(),
            submissions: raw_store.writer(),
        },
        full_index: raw_store.writer(),
    };
    let backfill = Extraction::backfill();
    let execution_id = backfill.id();
    let now = Timestamp::now();
    let last_date = previous_day_in_new_york(now);
    let periods = notes_periods_of_run(&sec_client, TimeZone::UTC.to_datetime(now).date()).await?;
    let start = Instant::now();

    let summary = backfill
        .all()
        .periods(periods)
        .until(last_date)
        .sec_client(sec_client)
        .repositories(repositories)
        .in_flight(files_in_flight)
        // Silver reads only the industry code from a `submissions` file, and a null industry code
        // is valid. Each company would cost one request at the rate limit of the SEC.
        .submissions(SubmissionsMode::Skip)
        .run(move |unit, event| match event {
            RunEvent::Item(item) => log_item(execution_id, unit, item),
            RunEvent::Error(error, kind) => log_error(execution_id, unit, error, kind),
        })
        .await
        .inspect_err(|error| log_failed(execution_id, error))?;

    log_notes_summary(
        execution_id,
        files_in_flight,
        summary.notes(),
        summary.notes_duration(),
    );
    let (message, mut context) = daily_summary(
        execution_id,
        summary.catch_up_dates(),
        summary.catch_up(),
        summary.catch_up_duration(),
    );
    context["step"] = serde_json::json!("catch_up");
    log_summary(
        &summary.catch_up().result(),
        BatchEvent::StepComplete,
        BatchEvent::StepFailed,
        &message,
        &context,
    );
    summary
        .result()
        .inspect_err(|error| log_failed(execution_id, error))?;
    tracing::info!(
        event = %BatchEvent::Complete,
        message = %format!("Ran the Notes periods and every date up to {last_date} in {:.2?}", start.elapsed()),
        context = %serde_json::json!({ "execution_id": execution_id.to_string() }),
    );
    Ok(())
}

/// Logs `error` as the failure of the batch.
fn log_failed(execution_id: Uuid, error: &impl Display) {
    tracing::error!(
        event = %BatchEvent::Failed,
        message = %error,
        context = %serde_json::json!({ "execution_id": execution_id.to_string() }),
    );
}

/// Logs the summary of the Notes periods.
fn log_notes_summary(
    execution_id: Uuid,
    files_in_flight: usize,
    summary: &NotesRunSummary,
    elapsed: Duration,
) {
    let successes = summary.success_count();
    let already_stored = summary.already_stored_count();
    let failures = summary.failure_count();
    let unpublished = summary.unpublished_count();
    let context = serde_json::json!({
        "execution_id": execution_id.to_string(),
        "step": "notes",
        "files_in_flight": files_in_flight,
        "successes": successes,
        "already_stored": already_stored,
        "failures": failures,
        "unpublished": unpublished,
        "duration_ms": elapsed.as_millis(),
        "periods": summary.entries(),
    });
    let message = format!(
        "{successes} Notes files stored ({already_stored} already stored), {failures} failed, {unpublished} unpublished in {elapsed:.2?}"
    );
    log_summary(
        &summary.result(),
        BatchEvent::StepComplete,
        BatchEvent::StepFailed,
        &message,
        &context,
    );
}

/// Lists the Notes periods of the run, and logs each retry and a failure.
///
/// # Errors
///
/// Returns the [`FailedNotesProbe`] of [`notes_periods`](fn@notes_periods).
async fn notes_periods_of_run(
    sec_client: &SecClient,
    today: Date,
) -> Result<Vec<String>, FailedNotesProbe> {
    let on_retry = |quarter: NotesPeriod, error: &FailedSecRequest| {
        tracing::warn!(
            event = %BatchEvent::NotesProbeRetried,
            message = %error,
            context = %serde_json::json!({ "period": quarter.to_string() }),
        );
    };
    notes_periods(sec_client, today, on_retry)
        .await
        .inspect_err(|error| {
            tracing::error!(
                event = %BatchEvent::StartupFailed,
                message = %error,
                context = %serde_json::json!({ "period": error.period.to_string() }),
            );
        })
}

/// Reads the number of Notes files in flight from `ARKAD_FILES_IN_FLIGHT`, and logs an invalid value.
fn files_in_flight_from_env() -> Result<usize, InvalidFilesInFlight> {
    files_in_flight(env::var_os(FILES_IN_FLIGHT_ENV_VAR)).inspect_err(|error| {
        tracing::error!(
            event = %BatchEvent::StartupFailed,
            message = %error,
            context = %serde_json::json!({ "env_var": FILES_IN_FLIGHT_ENV_VAR }),
        );
    })
}

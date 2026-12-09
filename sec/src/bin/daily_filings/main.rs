// Each binary is its own crate root, so it cannot import another binary's modules. `#[path]`
// compiles each shared file into this binary as a private module, so all binaries build the
// client and the store the same way.
#[path = "../shared/batch_log.rs"]
mod batch_log;
#[path = "../shared/gcs_access.rs"]
mod gcs_access;
#[path = "../shared/json_log.rs"]
mod json_log;
#[path = "../shared/new_york_clock.rs"]
mod new_york_clock;
#[path = "../shared/run_dates.rs"]
mod run_dates;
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

mod company_tickers;
mod failed_dates;

use std::env;
use std::error::Error;
use std::process::ExitCode;
use std::time::Instant;

use jiff::Timestamp;
use sec::implementations::extraction::{
    DailyFilingsRepositories, Extraction, RunEvent, SubmissionsMode,
};

use batch_log::{
    BatchEvent, daily_summary, log_error, log_item, log_summary, startup_raw_store,
    startup_sec_client,
};
use company_tickers::copy_company_tickers_and_log;
use failed_dates::{extended_dates, read_failed_dates, within_lookback, write_failed_dates};
use json_log::init_logger;
use new_york_clock::previous_day_in_new_york;
use run_dates::{FROM_ENV_VAR, TO_ENV_VAR, run_dates};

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
    let now = Timestamp::now();
    let dates = run_dates(env::var_os(FROM_ENV_VAR), env::var_os(TO_ENV_VAR), now).inspect_err(
        |error| {
            tracing::error!(
                event = %BatchEvent::StartupFailed,
                message = %error,
                context = %serde_json::json!({ "env_vars": [FROM_ENV_VAR, TO_ENV_VAR] }),
            );
        },
    )?;
    let sec_client = startup_sec_client()?;
    let raw_store = startup_raw_store()?;
    let repositories = DailyFilingsRepositories {
        daily_index: raw_store.writer(),
        filing_index: raw_store.writer(),
        instance: raw_store.writer(),
        labels: raw_store.writer(),
        submissions: raw_store.writer(),
    };
    let incremental = Extraction::incremental();
    let execution_id = incremental.id();
    let as_of = previous_day_in_new_york(now);
    let listed = read_failed_dates(&raw_store).await.inspect_err(|error| {
        tracing::error!(
            event = %BatchEvent::StartupFailed,
            message = %error,
            context = %serde_json::json!({ "execution_id": execution_id.to_string() }),
        );
    })?;
    let listed = within_lookback(&listed, as_of, execution_id);
    let run_dates = extended_dates(dates, &listed, execution_id);
    let dates = &run_dates.dates;
    let start = Instant::now();

    copy_company_tickers_and_log(&sec_client, &raw_store, execution_id, now).await;

    let mut daily_filings = incremental.daily_filings().dates(dates.iter().copied());
    if let Some(window_start) = run_dates.window_start {
        daily_filings = daily_filings.window_start(window_start);
    }
    let summary = daily_filings
        .as_of(as_of)
        .sec_client(sec_client)
        .repositories(repositories)
        // Silver reads only the industry code from a `submissions` file, and a null industry code
        // is valid. Each company would cost one request at the rate limit of the SEC.
        .submissions(SubmissionsMode::Skip)
        .run(move |unit, event| match event {
            RunEvent::Item(item) => log_item(execution_id, unit, item),
            RunEvent::Error(error, kind) => log_error(execution_id, unit, error, kind),
        })
        .await;

    let failed_in_run = summary.failed_dates();
    let failed_dates = listed.after_run(dates, &failed_in_run);
    // The list must reach the store even if the run failed, so the write comes before the result.
    let written = write_failed_dates(&raw_store, &failed_dates, execution_id, Timestamp::now())
        .await
        .inspect_err(|error| {
            tracing::error!(
                event = %BatchEvent::Failed,
                message = %error,
                context = %serde_json::json!({ "execution_id": execution_id.to_string() }),
            );
        });

    let (message, context) = daily_summary(execution_id, dates, &summary, start.elapsed());
    // A failure on an extended date enters the list and does not fail the run. So a filing that
    // fails on every attempt stops the daily workflow only while its date is in the window.
    let result = if run_dates.fails(&failed_in_run) {
        summary.result()
    } else {
        Ok(())
    };
    log_summary(
        &result,
        BatchEvent::Complete,
        BatchEvent::Failed,
        &message,
        &context,
    );
    result?;
    written?;
    Ok(())
}

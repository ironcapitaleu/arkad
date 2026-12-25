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

use std::env;
use std::error::Error;
use std::process::ExitCode;
use std::time::Instant;

use jiff::Timestamp;
use sec::implementations::extraction::{
    DailyFilingsRepositories, Extraction, FailedDailyRun, RunEvent, SubmissionsMode,
};

use batch_log::{
    BatchEvent, daily_summary, log_error, log_item, log_summary, startup_raw_store,
    startup_sec_client,
};
use company_tickers::copy_company_tickers_and_log;
use json_log::init_logger;
use new_york_clock::previous_day_in_new_york;
use run_dates::{FROM_ENV_VAR, TO_ENV_VAR, run_dates};

/// The allocator of the binary on `x86_64`. The allocator of musl, the libc of the static build,
/// makes the memory of a run with many threads grow, and slows the run. On another architecture,
/// the binary keeps the allocator of its libc.
#[cfg(target_arch = "x86_64")]
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// The exit code of a failed run whose only failures are dates without a daily index. The workflow
/// `daily-run` reads it from the task of the execution, runs silver and gold after it, and fails
/// after the deploy hook.
const MISSING_DAILY_INDEX_EXIT_CODE: u8 = 3;

#[tokio::main]
async fn main() -> ExitCode {
    let _guard = init_logger();
    // `run_batch` logs each failure where it happens. A `main` that returns an error prints a second
    // line in `Debug` form, which is not JSON.
    ExitCode::from(exit_code(&run_batch().await))
}

/// Returns the exit code of a run with `result`.
///
/// The code is 0 if the run succeeded, and [`MISSING_DAILY_INDEX_EXIT_CODE`] if each failure of
/// the run is a date that failed with `MissingDailyIndex`. Every other error gives 1.
fn exit_code(result: &Result<(), Box<dyn Error + Send + Sync>>) -> u8 {
    match result {
        Ok(()) => 0,
        Err(error)
            if error
                .downcast_ref::<FailedDailyRun>()
                .is_some_and(FailedDailyRun::has_only_missing_daily_indexes) =>
        {
            MISSING_DAILY_INDEX_EXIT_CODE
        }
        Err(_) => 1,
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
        calculations: raw_store.writer(),
        submissions: raw_store.writer(),
    };
    let incremental = Extraction::incremental();
    let execution_id = incremental.id();
    let start = Instant::now();

    copy_company_tickers_and_log(&sec_client, &raw_store, execution_id, now).await;

    let summary = incremental
        .daily_filings()
        .dates(dates.iter().copied())
        .as_of(previous_day_in_new_york(now))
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

    let (message, context) = daily_summary(execution_id, &dates, &summary, start.elapsed());
    let result = summary.result();
    log_summary(
        &result,
        BatchEvent::Complete,
        BatchEvent::Failed,
        &message,
        &context,
    );
    result?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::error::Error;

    use pretty_assertions::assert_eq;
    use sec::implementations::extraction::FailedDailyRun;

    use super::{MISSING_DAILY_INDEX_EXIT_CODE, exit_code};

    #[test]
    fn should_return_zero_when_the_run_succeeded() {
        let run_result: Result<(), Box<dyn Error + Send + Sync>> = Ok(());

        let expected_result = 0;

        let result = exit_code(&run_result);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_missing_daily_index_code_when_each_failure_is_a_missing_daily_index() {
        let run_result: Result<(), Box<dyn Error + Send + Sync>> = Err(Box::new(FailedDailyRun {
            failures: 1,
            missing_daily_indexes: 1,
            dates: 4,
        }));

        let expected_result = MISSING_DAILY_INDEX_EXIT_CODE;

        let result = exit_code(&run_result);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_one_when_another_failure_is_in_the_run() {
        let run_result: Result<(), Box<dyn Error + Send + Sync>> = Err(Box::new(FailedDailyRun {
            failures: 2,
            missing_daily_indexes: 1,
            dates: 4,
        }));

        let expected_result = 1;

        let result = exit_code(&run_result);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_one_when_the_run_failed_before_the_dates() {
        let run_result: Result<(), Box<dyn Error + Send + Sync>> = Err("startup failed".into());

        let expected_result = 1;

        let result = exit_code(&run_result);

        assert_eq!(result, expected_result);
    }
}

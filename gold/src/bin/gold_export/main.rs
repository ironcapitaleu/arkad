//! # Export Job
//!
//! Provides the binary `gold-export`, the Cloud Run job that exports the static JSON files of the
//! frontend.
//!
//! The job reads the files table through the `BigQuery` API, checks each file, and writes one
//! release to the bucket of the files. It also reads the plausibility report of the last release,
//! and warns if a count rose. It reads its settings from the environment:
//!
//! - `ARKAD_FILES_TABLE`: the files table, as `project.dataset.table`.
//! - `ARKAD_FILES_BUCKET`: the bucket of the releases.
//! - `GOLD_BUILD_ID`: the ID of the build that wrote the table.
//! - `ARKAD_BENCHMARKS_BUCKET`: the private bucket of the benchmarks, optional.
//!
//! If the bucket of the benchmarks is set, the job scores the release against each answer key. It
//! writes the reports to that bucket, and warns if a figure is wrong or missing. A benchmark never
//! stops a release. The log line with the scores names no company and no figure of the key.
//!
//! On Cloud Run (`CLOUD_RUN_JOB` is set), the job takes its access token from the metadata
//! server. Elsewhere it takes the token of the local `gcloud` login. The job exits with status 1
//! if a setting is missing or if the export fails, and then writes no pointer. It exits with status
//! 3 if it wrote the release, but a required benchmark did not pass. An answer key that the job did
//! not read counts as not passed.

use std::env;
use std::process::ExitCode;
use std::sync::Arc;

use data_quality::PlausibilityReport;
use data_quality::benchmark::{BenchmarkReport, Scores};
use gold::export::{
    Benchmark, LastReportError, Manifest, export, last_report, new_benchmark_report,
    write_benchmark_report, write_plausibility_report,
};
use gold::file_source::TableDataSource;
use gold::file_source::implementations::table_data::constants::BIGQUERY_API_URL;
use gold::release_store::GcsReleaseStore;
use gold::shared::BuildId;
use jiff::Timestamp;
use jiff::tz::TimeZone;
use storage::implementations::repository::gcs::constants::{GCS_STORAGE_URL, METADATA_SERVER_URL};
use storage::implementations::repository::gcs::{
    AccessTokenSource, GcloudToken, MetadataToken, Url,
};

use json_log::init_logger;
use settings::{
    BENCHMARKS_BUCKET_ENV_VAR, BUILD_ID_ENV_VAR, CLOUD_RUN_JOB_ENV_VAR, FILES_BUCKET_ENV_VAR,
    FILES_TABLE_ENV_VAR, Settings,
};

// The binary writes the log lines of the `sec` binaries, so it includes their logger instead of a
// copy.
#[path = "../../../../sec/src/bin/shared/json_log.rs"]
mod json_log;
mod settings;

/// The allocator of the binary on `x86_64`. The allocator of musl, the libc of the static build,
/// makes the memory of a run with many threads grow, and slows the run. On another architecture,
/// the binary keeps the allocator of its libc.
#[cfg(target_arch = "x86_64")]
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// The exit code of a run that wrote the release but did not pass a required benchmark. The workflow
/// `daily-run` reads it from the task of the execution, deploys the release, and fails after the
/// deploy hook.
const BENCHMARK_NOT_PASSED_EXIT_CODE: u8 = 3;

#[tokio::main]
async fn main() -> ExitCode {
    let _guard = init_logger();
    let settings = match Settings::new(
        env::var(FILES_TABLE_ENV_VAR).ok(),
        env::var(FILES_BUCKET_ENV_VAR).ok(),
        env::var(BUILD_ID_ENV_VAR).ok(),
        env::var(BENCHMARKS_BUCKET_ENV_VAR).ok(),
    ) {
        Ok(settings) => settings,
        Err(error) => {
            tracing::error!(
                event = "export_failed",
                message = "The export job did not start",
                error = %error,
            );
            return ExitCode::FAILURE;
        }
    };
    tracing::info!(
        event = "export_started",
        message = "The export job started",
        table = %settings.table,
        bucket = %settings.bucket,
        build_id = %settings.build_id,
    );
    match run(&settings, env::var_os(CLOUD_RUN_JOB_ENV_VAR).is_some()).await {
        Ok(release) => {
            let manifest = &release.manifest;
            tracing::info!(
                event = "export_finished",
                message = "The export job wrote the release and the pointer",
                archive = %manifest.archive,
                as_of = %manifest.as_of,
                files = manifest.files,
                context = %serde_json::json!({
                    "companies_with_segment_excess": manifest.companies_with_segment_excess,
                }),
                sha256 = %manifest.sha256,
            );
            log_plausibility(&release);
            ExitCode::from(exit_code(release.benchmark))
        }
        Err(error) => {
            tracing::error!(
                event = "export_failed",
                message = "The export job wrote no pointer",
                error = %error,
            );
            ExitCode::FAILURE
        }
    }
}

/// The written release, and the report of the release before it.
struct Release {
    manifest: Manifest,
    report: PlausibilityReport,
    last_report: Result<Option<PlausibilityReport>, LastReportError>,
    benchmark: BenchmarkResult,
}

/// The result of the required benchmarks of a release.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BenchmarkResult {
    /// The settings name no bucket of the benchmarks.
    Off,
    /// Every figure of each required answer key is correct.
    Passed,
    /// A figure of a required key is wrong or missing, no figure of such a key counts, or the job did
    /// not read such a key.
    NotPassed,
}

/// Returns the result of the required benchmarks. `scored` holds the scores of each benchmark whose
/// answer key the job read.
fn benchmark_result(scored: &[(Benchmark, Scores)]) -> BenchmarkResult {
    let has_passed = |required: &Benchmark| {
        scored
            .iter()
            .any(|(benchmark, scores)| benchmark == required && scores.is_all_correct())
    };
    if Benchmark::ALL
        .iter()
        .filter(|benchmark| benchmark.is_required())
        .all(has_passed)
    {
        BenchmarkResult::Passed
    } else {
        BenchmarkResult::NotPassed
    }
}

/// Returns the exit code of a run that wrote the release.
///
/// The code is [`BENCHMARK_NOT_PASSED_EXIT_CODE`] if a required benchmark did not pass, and 0
/// otherwise. A run without a release exits with 1.
const fn exit_code(benchmark: BenchmarkResult) -> u8 {
    match benchmark {
        BenchmarkResult::Off | BenchmarkResult::Passed => 0,
        BenchmarkResult::NotPassed => BENCHMARK_NOT_PASSED_EXIT_CODE,
    }
}

/// Logs the companies of each plausibility check, and warns about each check that hits more
/// companies than in the last release.
fn log_plausibility(release: &Release) {
    for (check, hits) in &release.report.checks {
        tracing::info!(
            event = "plausibility_check_finished",
            message = "A plausibility check counted the companies with a suspect value",
            check = %check,
            count = hits.count,
            context = %serde_json::json!({ "companies": hits.companies }),
        );
    }
    match &release.last_report {
        Ok(Some(last_report)) => {
            for rise in release.report.rises_since(last_report) {
                tracing::warn!(
                    event = "plausibility_count_rose",
                    message = "A plausibility check hits more companies than in the last release",
                    check = %rise.check,
                    count = rise.count,
                    last_count = rise.last_count,
                    context = %serde_json::json!({ "new_companies": rise.new_companies }),
                );
            }
        }
        Ok(None) => tracing::info!(
            event = "last_plausibility_report_missing",
            message = "The store has no plausibility report of a last release, so the job compares no count",
        ),
        Err(error) => tracing::warn!(
            event = "last_plausibility_report_failed",
            message = "The export job did not read the last plausibility report, so the job compares no count",
            error = %error,
        ),
    }
}

/// Reads the answer key of the benchmark and returns an empty report. If the read fails, the job
/// warns and does not run this benchmark.
async fn start_benchmark(
    store: &GcsReleaseStore,
    bucket: &str,
    benchmark: Benchmark,
) -> Option<BenchmarkReport> {
    new_benchmark_report(store, benchmark)
        .await
        .inspect_err(|error| {
            tracing::warn!(
                event = "answer_key_read_failed",
                message = "The export job did not read an answer key, so it does not run the benchmark",
                benchmark = %benchmark,
                bucket,
                error = %error,
            );
        })
        .ok()
}

/// Writes the benchmark report, and logs its scores. Warns if a figure of the key is wrong or
/// missing, if no figure of the key counts, or if the write fails.
async fn finish_benchmark(
    store: &GcsReleaseStore,
    bucket: &str,
    benchmark: Benchmark,
    build_id: &BuildId,
    report: &BenchmarkReport,
) {
    let today = TimeZone::UTC.to_datetime(Timestamp::now()).date();
    let folder = match write_benchmark_report(store, benchmark, build_id, today, report).await {
        Ok(folder) => folder,
        Err(error) => {
            tracing::warn!(
                event = "benchmark_report_write_failed",
                message = "The export job did not write the benchmark report",
                benchmark = %benchmark,
                error = %error,
            );
            "none".to_owned()
        }
    };
    let scores = report.scores();
    if scores.is_all_correct() {
        tracing::info!(
            event = "benchmark_passed",
            message = "Every figure of the answer key is correct in the release",
            benchmark = %benchmark,
            scores = %scores,
            bucket,
            report = %folder,
        );
    } else {
        tracing::warn!(
            event = "benchmark_failed",
            message = "A figure of the answer key is wrong, missing, or not read yet, or no figure counts",
            benchmark = %benchmark,
            scores = %scores,
            bucket,
            report = %folder,
        );
    }
}

/// Builds the source and the stores of the run, reads the last plausibility report and the answer
/// keys, exports the release, and writes the reports.
async fn run(
    settings: &Settings,
    on_cloud_run: bool,
) -> Result<Release, Box<dyn std::error::Error>> {
    let token_source: Arc<dyn AccessTokenSource> = if on_cloud_run {
        let metadata_url = Url::parse(METADATA_SERVER_URL)
            .expect("Given the hardcoded metadata server URL, the parse should always succeed");
        Arc::new(MetadataToken::new(&metadata_url)?)
    } else {
        Arc::new(GcloudToken::new())
    };
    let api_url = Url::parse(BIGQUERY_API_URL)
        .expect("Given the hardcoded BigQuery API URL, the parse should always succeed");
    let storage_url = Url::parse(GCS_STORAGE_URL)
        .expect("Given the hardcoded GCS storage URL, the parse should always succeed");
    let source = TableDataSource::new(&api_url, settings.table.clone(), Arc::clone(&token_source))?;
    let benchmarks = match &settings.benchmarks_bucket {
        Some(bucket) => {
            let token_source = Arc::clone(&token_source);
            let benchmark_store =
                GcsReleaseStore::new(bucket.clone(), storage_url.clone(), token_source)?;
            Some((benchmark_store, bucket))
        }
        None => None,
    };
    let store = GcsReleaseStore::new(settings.bucket.clone(), storage_url, token_source)?;
    // The export replaces the pointer, so the read of the last release comes first.
    let last_report = last_report(&store).await;
    let (mut started, mut benchmark_reports) = (Vec::new(), Vec::new());
    if let Some((benchmark_store, bucket)) = &benchmarks {
        for benchmark in Benchmark::ALL {
            if let Some(report) = start_benchmark(benchmark_store, bucket, benchmark).await {
                started.push(benchmark);
                benchmark_reports.push(report);
            }
        }
    }
    let (manifest, report) =
        export(&source, &store, &settings.build_id, &mut benchmark_reports).await?;
    // The release is complete without the report, so a failed write only warns.
    if let Err(error) = write_plausibility_report(&store, &manifest, &report).await {
        tracing::warn!(
            event = "plausibility_report_write_failed",
            message = "The export job wrote the release without its plausibility report",
            error = %error,
        );
    }
    let benchmark = match &benchmarks {
        Some((benchmark_store, bucket)) => {
            let mut scored = Vec::new();
            for (benchmark, report) in started.into_iter().zip(&benchmark_reports) {
                finish_benchmark(
                    benchmark_store,
                    bucket,
                    benchmark,
                    &settings.build_id,
                    report,
                )
                .await;
                scored.push((benchmark, report.scores()));
            }
            benchmark_result(&scored)
        }
        None => BenchmarkResult::Off,
    };
    Ok(Release {
        manifest,
        report,
        last_report,
        benchmark,
    })
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    const PASSED: Scores = Scores {
        correct: 10,
        shown: 10,
        in_key: 10,
    };
    const FAILED: Scores = Scores {
        correct: 9,
        shown: 10,
        in_key: 10,
    };

    #[test]
    fn should_pass_when_only_a_benchmark_that_is_not_required_fails() {
        let scored = [(Benchmark::D1, PASSED), (Benchmark::D2, FAILED)];

        let expected_result = BenchmarkResult::Passed;

        let result = benchmark_result(&scored);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_pass_when_a_figure_of_a_required_benchmark_is_wrong() {
        let scored = [(Benchmark::D1, FAILED), (Benchmark::D2, PASSED)];

        let expected_result = BenchmarkResult::NotPassed;

        let result = benchmark_result(&scored);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_pass_when_the_job_did_not_read_a_required_answer_key() {
        let scored = [(Benchmark::D2, PASSED)];

        let expected_result = BenchmarkResult::NotPassed;

        let result = benchmark_result(&scored);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_zero_when_the_job_runs_no_benchmark() {
        let benchmark = BenchmarkResult::Off;

        let expected_result = 0;

        let result = exit_code(benchmark);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_zero_when_the_benchmark_passed() {
        let benchmark = BenchmarkResult::Passed;

        let expected_result = 0;

        let result = exit_code(benchmark);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_three_when_the_benchmark_did_not_pass() {
        let benchmark = BenchmarkResult::NotPassed;

        let expected_result = 3;

        let result = exit_code(benchmark);

        assert_eq!(result, expected_result);
    }
}

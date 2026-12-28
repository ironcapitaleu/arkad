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
//!
//! On Cloud Run (`CLOUD_RUN_JOB` is set), the job takes its access token from the metadata
//! server. Elsewhere it takes the token of the local `gcloud` login. The job exits with status 1
//! if a setting is missing or if the export fails, and then writes no pointer.

use std::env;
use std::process::ExitCode;
use std::sync::Arc;

use data_quality::PlausibilityReport;
use gold::export::{LastReportError, Manifest, export, last_report, write_plausibility_report};
use gold::file_source::TableDataSource;
use gold::file_source::implementations::table_data::constants::BIGQUERY_API_URL;
use gold::release_store::GcsReleaseStore;
use storage::implementations::repository::gcs::constants::{GCS_STORAGE_URL, METADATA_SERVER_URL};
use storage::implementations::repository::gcs::{
    AccessTokenSource, GcloudToken, MetadataToken, Url,
};

use json_log::init_logger;
use settings::{
    BUILD_ID_ENV_VAR, CLOUD_RUN_JOB_ENV_VAR, FILES_BUCKET_ENV_VAR, FILES_TABLE_ENV_VAR, Settings,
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

#[tokio::main]
async fn main() -> ExitCode {
    let _guard = init_logger();
    let settings = match Settings::new(
        env::var(FILES_TABLE_ENV_VAR).ok(),
        env::var(FILES_BUCKET_ENV_VAR).ok(),
        env::var(BUILD_ID_ENV_VAR).ok(),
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
            ExitCode::SUCCESS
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

/// Builds the source and the store of the run, reads the last plausibility report, and exports the
/// release.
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
    let store = GcsReleaseStore::new(settings.bucket.clone(), storage_url, token_source)?;
    // The export replaces the pointer, so the read of the last release comes first.
    let last_report = last_report(&store).await;
    let (manifest, report) = export(&source, &store, &settings.build_id, None).await?;
    // The release is complete without the report, so a failed write only warns.
    if let Err(error) = write_plausibility_report(&store, &manifest, &report).await {
        tracing::warn!(
            event = "plausibility_report_write_failed",
            message = "The export job wrote the release without its plausibility report",
            error = %error,
        );
    }
    Ok(Release {
        manifest,
        report,
        last_report,
    })
}

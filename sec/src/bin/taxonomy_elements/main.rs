mod constants;

// Each binary is its own crate root, so it cannot import another binary's modules. `#[path]`
// compiles each shared file into this binary as a private module.
#[path = "../shared/json_log.rs"]
mod json_log;
// This binary uses only `root_or_default`, so the raw writers would fire `dead_code`.
#[allow(dead_code)]
#[path = "../shared/storage_root.rs"]
mod storage_root;

use std::env;
use std::fmt::{self, Display, Formatter};
use std::fs;
use std::process::ExitCode;

use jiff::Timestamp;
use sec::datasets::{
    ReleaseUnitWrite, TaskAttempt, TaskLocation, release_unit_key, write_release_units,
};
use storage::implementations::repository::filesystem::IngestionMode;
use storage::implementations::repository::write_once::WriteOnceFilesystemRepository;
use uuid::Uuid;
use xbrl::core::taxonomy::Taxonomy;
use xbrl::us_gaap::UsGaap;

use constants::{DEFAULT_ROOT, ROOT_ENV_VAR};
use json_log::init_logger;
use storage_root::root_or_default;

/// The events of a run. `Skipped` and `Written` name a release unit, because a run logs one of them
/// for each dataset it writes.
#[derive(Clone, Copy)]
enum ReleaseEvent {
    Failed,
    Skipped,
    StartupFailed,
    Written,
}

impl Display for ReleaseEvent {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Failed => write!(f, "taxonomy_elements_failed"),
            Self::Skipped => write!(f, "release_unit_skipped"),
            Self::StartupFailed => write!(f, "taxonomy_elements_startup_failed"),
            Self::Written => write!(f, "release_unit_written"),
        }
    }
}

/// The allocator of the binary on `x86_64`. The allocator of musl, the libc of the static build,
/// makes the memory of a run with many threads grow, and slows the run. On another architecture,
/// the binary keeps the allocator of its libc.
#[cfg(target_arch = "x86_64")]
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// Writes the `taxonomy_elements` unit and the `segment_axes` unit of the vendored US GAAP release
/// under the root that `ARKAD_DATASET_ROOT` names, and logs the result of each unit.
///
/// Each run is one task with a new execution ID, so a run never writes into the folder of an
/// earlier run. A run with the same inputs and `transform_version` as the current unit skips it.
#[tokio::main]
async fn main() -> ExitCode {
    let _guard = init_logger();
    let root = root_or_default(env::var_os(ROOT_ENV_VAR), DEFAULT_ROOT);
    let root_text = root.display().to_string();
    if let Err(error) = fs::create_dir_all(&root) {
        tracing::error!(
            event = %ReleaseEvent::StartupFailed,
            message = %format!(
                "[FailedRootCreation] Failed to create the root directory, Reason: '{error}'"
            ),
            context = %serde_json::json!({ "root": root_text, "env_var": ROOT_ENV_VAR }),
        );
        return ExitCode::FAILURE;
    }
    let store = WriteOnceFilesystemRepository::new(root);
    let taxonomy = UsGaap::new();
    let task = TaskLocation {
        execution_id: Uuid::new_v4(),
        task_index: 0,
        attempt: TaskAttempt {
            number: 0,
            is_bucket_split: false,
        },
    };
    let context = serde_json::json!({
        "execution_id": task.execution_id.to_string(),
        "release_id": taxonomy.release().id.as_str(),
        "unit_key": release_unit_key(&taxonomy.release().id),
        "root": root_text,
    });
    // The vendored release is a full load of reference data, as a backfill is.
    let result = write_release_units(
        &store,
        &taxonomy,
        &task,
        IngestionMode::Backfill,
        Timestamp::now(),
    )
    .await;
    match result {
        Ok(write) => {
            log_unit("taxonomy_elements", &write.taxonomy_elements, &context);
            log_unit("segment_axes", &write.segment_axes, &context);
            ExitCode::SUCCESS
        }
        Err(error) => {
            tracing::error!(
                event = %ReleaseEvent::Failed,
                message = %error,
                context = %context,
            );
            ExitCode::FAILURE
        }
    }
}

/// Logs the result `write` of the unit of `dataset`, with the context of the run.
fn log_unit(dataset: &str, write: &ReleaseUnitWrite, context: &serde_json::Value) {
    match write {
        ReleaseUnitWrite::Written { row_count } => {
            tracing::info!(
                event = %ReleaseEvent::Written,
                message = %format!("Wrote {row_count} rows of `{dataset}`"),
                context = %serde_json::json!({ "run": context, "dataset": dataset }),
            );
        }
        ReleaseUnitWrite::Skipped {
            current_execution_id,
        } => {
            tracing::info!(
                event = %ReleaseEvent::Skipped,
                message = %format!(
                    "The current unit of `{dataset}` has the same inputs and transform version"
                ),
                context = %serde_json::json!({
                    "run": context,
                    "dataset": dataset,
                    "current_execution_id": current_execution_id.to_string(),
                }),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn should_return_datasets_when_the_root_variable_is_unset() {
        let value = None;

        let expected_result = PathBuf::from("datasets");

        let result = root_or_default(value, DEFAULT_ROOT);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_release_unit_in_the_event_when_a_unit_is_written() {
        let event = ReleaseEvent::Written;

        let expected_result = "release_unit_written";

        let result = event.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_release_unit_in_the_event_when_a_unit_is_skipped() {
        let event = ReleaseEvent::Skipped;

        let expected_result = "release_unit_skipped";

        let result = event.to_string();

        assert_eq!(result, expected_result);
    }
}

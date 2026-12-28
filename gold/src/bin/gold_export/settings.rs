//! # Settings
//!
//! Provides the [`Settings`] of a run, which the job reads from the environment.

use thiserror::Error;

use gold::file_source::TableId;
use gold::shared::{BuildId, BuildIdError};

/// The environment variable that names the files table, as `project.dataset.table`.
pub const FILES_TABLE_ENV_VAR: &str = "ARKAD_FILES_TABLE";

/// The environment variable that names the bucket of the releases.
pub const FILES_BUCKET_ENV_VAR: &str = "ARKAD_FILES_BUCKET";

// Deviation: the name of the variable names the storage layer, because the workflow that starts
// the job sets it under this name.
/// The environment variable that holds the ID of the build that wrote the files table.
pub const BUILD_ID_ENV_VAR: &str = "GOLD_BUILD_ID";

/// The environment variable that names the private bucket of the benchmarks.
pub const BENCHMARKS_BUCKET_ENV_VAR: &str = "ARKAD_BENCHMARKS_BUCKET";

/// The environment variable that Cloud Run sets in each task of a job.
pub const CLOUD_RUN_JOB_ENV_VAR: &str = "CLOUD_RUN_JOB";

/// The settings of one run of the job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// The files table.
    pub table: TableId,
    /// The bucket of the releases.
    pub bucket: String,
    /// The ID of the build that wrote the files table.
    pub build_id: BuildId,
    /// The bucket of the benchmarks, or `None` if the job runs no benchmark.
    pub benchmarks_bucket: Option<String>,
}

impl Settings {
    /// Creates the settings from the values of [`FILES_TABLE_ENV_VAR`], [`FILES_BUCKET_ENV_VAR`],
    /// [`BUILD_ID_ENV_VAR`], and [`BENCHMARKS_BUCKET_ENV_VAR`]. The last one is optional, and an
    /// empty value counts as unset.
    ///
    /// # Errors
    ///
    /// Returns a [`SettingError`] if a required value is missing or empty, if the table is not
    /// `project.dataset.table`, if the build ID is not valid, or if the bucket of the benchmarks is
    /// the bucket of the releases.
    pub fn new(
        table: Option<String>,
        bucket: Option<String>,
        build_id: Option<String>,
        benchmarks_bucket: Option<String>,
    ) -> Result<Self, SettingError> {
        let table = required(table, FILES_TABLE_ENV_VAR)?;
        let bucket = required(bucket, FILES_BUCKET_ENV_VAR)?;
        let build_id = required(build_id, BUILD_ID_ENV_VAR)?;
        let parts: Vec<&str> = table.split('.').collect();
        let table = match parts.as_slice() {
            [project, dataset, name] if parts.iter().all(|part| !part.is_empty()) => TableId {
                project: (*project).to_owned(),
                dataset: (*dataset).to_owned(),
                table: (*name).to_owned(),
            },
            _ => {
                return Err(SettingError::InvalidTable { value: table });
            }
        };
        let build_id = BuildId::new(&build_id)?;
        let benchmarks_bucket = benchmarks_bucket.filter(|bucket| !bucket.is_empty());
        if benchmarks_bucket.as_ref() == Some(&bucket) {
            return Err(SettingError::SharedBucket { bucket });
        }
        Ok(Self {
            table,
            bucket,
            build_id,
            benchmarks_bucket,
        })
    }
}

/// Returns the value, or a [`SettingError::MissingSetting`] if it is missing or empty.
fn required(value: Option<String>, name: &'static str) -> Result<String, SettingError> {
    value
        .filter(|value| !value.is_empty())
        .ok_or(SettingError::MissingSetting { name })
}

/// The error of a setting that is missing or not valid.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum SettingError {
    /// The environment variable is unset or empty.
    #[error("[MissingSetting] Required environment variable '{name}' is unset or empty")]
    MissingSetting {
        /// The name of the variable.
        name: &'static str,
    },
    /// The value of the table variable does not have three non-empty parts.
    #[error(
        "[InvalidTable] The files table is not 'project.dataset.table', Reason: 'The value is {value}'"
    )]
    InvalidTable {
        /// The value of the variable.
        value: String,
    },
    /// The value of the build ID variable is not a build ID.
    ///
    /// Passes through: prints the inner error as it is, because this layer adds no fact.
    #[error(transparent)]
    InvalidBuildId(#[from] BuildIdError),
    /// The benchmarks and the releases name the same bucket. Anyone can read the releases, and the
    /// benchmarks are private.
    #[error("[SharedBucket] The benchmarks and the releases share the bucket '{bucket}'")]
    SharedBucket {
        /// The name of the bucket.
        bucket: String,
    },
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn should_split_the_table_into_its_parts_when_every_value_is_set() {
        let table = Some("arkad-dev-516509.exports.files".to_owned());
        let bucket = Some("arkad-dev-516509-files".to_owned());
        let build_id = Some("run_1".to_owned());
        let benchmarks_bucket = Some("arkad-dev-516509-benchmarks".to_owned());

        let expected_result = Ok(Settings {
            table: TableId {
                project: "arkad-dev-516509".to_owned(),
                dataset: "exports".to_owned(),
                table: "files".to_owned(),
            },
            bucket: "arkad-dev-516509-files".to_owned(),
            build_id: BuildId::new("run_1")
                .expect("Given a hardcoded valid build ID, the creation should always succeed"),
            benchmarks_bucket: Some("arkad-dev-516509-benchmarks".to_owned()),
        });

        let result = Settings::new(table, bucket, build_id, benchmarks_bucket);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_variable_when_the_build_id_is_unset() {
        let table = Some("arkad-dev-516509.exports.files".to_owned());
        let bucket = Some("arkad-dev-516509-files".to_owned());
        let build_id = None;
        let benchmarks_bucket = None;

        let expected_result = Err(SettingError::MissingSetting {
            name: BUILD_ID_ENV_VAR,
        });

        let result = Settings::new(table, bucket, build_id, benchmarks_bucket);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_a_part_of_the_table_is_empty() {
        let table = Some("arkad-dev-516509..files".to_owned());
        let bucket = Some("arkad-dev-516509-files".to_owned());
        let build_id = Some("run_1".to_owned());
        let benchmarks_bucket = None;

        let expected_result = Err(SettingError::InvalidTable {
            value: "arkad-dev-516509..files".to_owned(),
        });

        let result = Settings::new(table, bucket, build_id, benchmarks_bucket);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_variable_when_the_bucket_is_empty() {
        let table = Some("arkad-dev-516509.exports.files".to_owned());
        let bucket = Some(String::new());
        let build_id = Some("run_1".to_owned());
        let benchmarks_bucket = None;

        let expected_result = Err(SettingError::MissingSetting {
            name: FILES_BUCKET_ENV_VAR,
        });

        let result = Settings::new(table, bucket, build_id, benchmarks_bucket);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_table_has_two_parts() {
        let table = Some("exports.files".to_owned());
        let bucket = Some("arkad-dev-516509-files".to_owned());
        let build_id = Some("run_1".to_owned());
        let benchmarks_bucket = None;

        let expected_result = Err(SettingError::InvalidTable {
            value: "exports.files".to_owned(),
        });

        let result = Settings::new(table, bucket, build_id, benchmarks_bucket);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_benchmarks_share_the_bucket_of_the_releases() {
        let table = Some("arkad-dev-516509.exports.files".to_owned());
        let bucket = Some("arkad-dev-516509-files".to_owned());
        let build_id = Some("run_1".to_owned());
        let benchmarks_bucket = Some("arkad-dev-516509-files".to_owned());

        let expected_result = Err(SettingError::SharedBucket {
            bucket: "arkad-dev-516509-files".to_owned(),
        });

        let result = Settings::new(table, bucket, build_id, benchmarks_bucket);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_bucket_when_displaying_a_shared_bucket() {
        let error = SettingError::SharedBucket {
            bucket: "arkad-dev-516509-files".to_owned(),
        };

        let expected_result = "[SharedBucket] The benchmarks and the releases share the bucket 'arkad-dev-516509-files'";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_no_bucket_of_the_benchmarks_when_its_variable_is_empty() {
        let table = Some("arkad-dev-516509.exports.files".to_owned());
        let bucket = Some("arkad-dev-516509-files".to_owned());
        let build_id = Some("run_1".to_owned());
        let benchmarks_bucket = Some(String::new());

        let expected_result = Ok(None);

        let result = Settings::new(table, bucket, build_id, benchmarks_bucket)
            .map(|settings| settings.benchmarks_bucket);

        assert_eq!(result, expected_result);
    }
}

//! # Constants
//!
//! Provides the environment variable that names the root directory of the datasets, and its
//! default.

/// The environment variable that names the root directory of the datasets.
pub const ROOT_ENV_VAR: &str = "ARKAD_DATASET_ROOT";

/// The root directory of the datasets when `ARKAD_DATASET_ROOT` is unset or empty.
pub const DEFAULT_ROOT: &str = "datasets";

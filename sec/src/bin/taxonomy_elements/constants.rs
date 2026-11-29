//! # Constants
//!
//! Provides the environment variable that names the root directory of the dataset store, and its
//! default.

/// The environment variable that names the root directory of the dataset store.
pub const ROOT_ENV_VAR: &str = "ARKAD_SILVER_ROOT";

/// The root directory of the dataset store when `ARKAD_SILVER_ROOT` is unset or empty.
pub const DEFAULT_ROOT: &str = "silver";

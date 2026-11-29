//! # Constants
//!
//! Provides the environment variable that names the root directory of the silver store, and its
//! default.

/// The environment variable that names the root directory of the silver store.
pub const ROOT_ENV_VAR: &str = "ARKAD_SILVER_ROOT";

/// The root directory of the silver store when `ARKAD_SILVER_ROOT` is unset or empty.
pub const DEFAULT_ROOT: &str = "silver";

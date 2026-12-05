//! # Shared Types
//!
//! Provides the value types that more than one module of the crate uses.
//!
//! ## Modules
//!
//! - [`build_id`]: The [`BuildId`] that names the build of one release.

pub mod build_id;

pub use build_id::{BuildId, BuildIdError, InvalidBuildIdReason};

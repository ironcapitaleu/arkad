//! # Constants
//!
//! Provides the task counts of a series run.

use crate::shared::entity_bucket::ENTITY_BUCKET_COUNT;

/// The most tasks of a series run, and the tasks of a base run: one task per entity bucket.
// `u16::from` is not `const`, and the cast from `u8` to `u16` cannot lose a value.
#[allow(clippy::cast_lossless)]
pub const MAX_RUN_TASKS: u16 = ENTITY_BUCKET_COUNT as u16;

/// The entities of one task of a delta run.
pub const ENTITIES_PER_TASK: usize = 100;

/// The `strftime` format of a plan ID, for example `2026-11-29T110208.713Z`.
pub const PLAN_ID_FORMAT: &str = "%Y-%m-%dT%H%M%S.%3fZ";

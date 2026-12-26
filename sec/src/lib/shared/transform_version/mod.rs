//! # Transform Version
//!
//! Provides [`TRANSFORM_VERSION`], the version of the transform output that this build writes.

/// The version of the transform output that this build writes.
///
/// A counter that starts at 1. A change of the byte form or of the rows of a fixed input adds 1.
/// Before the first release, a change of the schema of a dataset adds nothing.
/// A new dataset adds nothing either: a rerun with the same inputs and version writes only the units
/// of the new dataset.
/// The path of a dataset and the column `transform_version` hold its base-10 text. The golden test of
/// `content_digest` holds the expected digest of its fixture unit for each version.
pub const TRANSFORM_VERSION: u32 = 42;

//! # Constants
//!
//! Provides the column that [`RowFilter::EntityBuckets`](super::RowFilter::EntityBuckets) reads, and
//! the count of list files that the reader reads at once.

/// The column of the entity bucket of a row, a `uint8` from 0 to 63.
pub const ENTITY_BUCKET_COLUMN: &str = "entity_bucket";

/// The count of `unit_manifests` list files that the reader reads at once.
///
/// The store holds one list file per task that wrote a unit, so the count of files grows with each
/// run. A list file has about 31 KB, so 32 files take about 1 MB of memory.
pub const LIST_FILES_IN_FLIGHT: usize = 32;

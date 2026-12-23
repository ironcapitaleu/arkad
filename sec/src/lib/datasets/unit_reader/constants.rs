//! # Constants
//!
//! Provides the column that [`RowFilter::EntityBuckets`](super::RowFilter::EntityBuckets) reads, and
//! the count of list files that the reader reads at once.

/// The column of the entity bucket of a row, a `uint8` from 0 to 63.
pub const ENTITY_BUCKET_COLUMN: &str = "entity_bucket";

/// The count of `unit_manifests` list files that the reader reads at once.
///
/// It bounds the bytes that a read holds before it decodes them, and the load on the store.
pub const LIST_FILES_IN_FLIGHT: usize = 16;

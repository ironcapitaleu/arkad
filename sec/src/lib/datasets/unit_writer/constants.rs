//! # Constants
//!
//! The size at which the unit writer flushes a part.

/// The bytes of the [`ByteForm`](crate::shared::row_digest::ByteForm) of the rows at which the
/// writer flushes a part: about 64 MB.
///
/// A transform task runs one writer per dataset, and each writer holds up to this size of rows. So
/// the size sets a part of the peak memory of a task.
pub const PART_FLUSH_BYTES: usize = 64_000_000;

//! # Repository Implementations
//!
//! Provides the backends that implement [`ReadRepository`](crate::ReadRepository),
//! [`WriteRepository`](crate::WriteRepository), or both, and the backends that implement
//! [`LeaseRepository`](crate::LeaseRepository). A backend that implements both
//! [`ReadRepository`](crate::ReadRepository) and [`WriteRepository`](crate::WriteRepository) is
//! also a [`ReadWriteRepository`](crate::ReadWriteRepository).
//!
//! ## Modules
//!
//! - [`filesystem`]: The [`FilesystemRepository`](filesystem::FilesystemRepository) storing
//!   documents as files under a root directory.
//! - `gcs`: The `GcsClient` of the GCS JSON API that the GCS backends share. Only the feature
//!   `gcs` compiles it.
//! - [`lease`]: The [`FilesystemLeaseRepository`](lease::FilesystemLeaseRepository) storing each
//!   lease as a file under a root directory.
//! - [`write_once`]: The [`Blob`](write_once::Blob) and two write-once stores.
//!   [`WriteOnceFilesystemRepository`](write_once::WriteOnceFilesystemRepository) stores each
//!   blob once as a file under a root directory. `WriteOnceGcsRepository` stores each blob once as
//!   an object of a GCS bucket. Only the feature `gcs` compiles it.

pub mod filesystem;
#[cfg(feature = "gcs")]
pub mod gcs;
pub mod lease;
pub mod write_once;

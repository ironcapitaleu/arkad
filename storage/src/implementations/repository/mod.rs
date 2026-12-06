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
//! - `document_store`: The `DocumentStore`, which holds a
//!   [`FilesystemRepository`](filesystem::FilesystemRepository) or a `GcsDocumentRepository`
//!   behind one type. Only the feature `gcs` compiles it.
//! - [`filesystem`]: The [`FilesystemRepository`](filesystem::FilesystemRepository) storing
//!   documents as files under a root directory.
//! - `gcs`: The `GcsClient` of the GCS JSON API that the GCS backends share. Only the feature
//!   `gcs` compiles it.
//! - `gcs_document`: The `GcsDocumentRepository` storing documents as objects of a GCS bucket, in
//!   the layout of the [`FilesystemRepository`](filesystem::FilesystemRepository). Only the
//!   feature `gcs` compiles it.
//! - [`lease`]: Two lease stores.
//!   [`FilesystemLeaseRepository`](lease::FilesystemLeaseRepository) stores each lease as a file
//!   under a root directory. `GcsLeaseRepository` stores each lease as an object of a GCS bucket.
//!   Only the feature `gcs` compiles it.
//! - `postgres`: The Postgres client that the Postgres adapters of other crates share: the
//!   `PgPool`, the `PgClient`, the `PgTransaction`, and the mapping from a Postgres error to a
//!   storage error. Only the feature `postgres` compiles it.
//! - [`write_once`]: The [`Blob`](write_once::Blob) and two write-once stores.
//!   [`WriteOnceFilesystemRepository`](write_once::WriteOnceFilesystemRepository) stores each
//!   blob once as a file under a root directory. `WriteOnceGcsRepository` stores each blob once as
//!   an object of a GCS bucket. Only the feature `gcs` compiles it.

#[cfg(feature = "gcs")]
pub mod document_store;
pub mod filesystem;
#[cfg(feature = "gcs")]
pub mod gcs;
#[cfg(feature = "gcs")]
pub mod gcs_document;
pub mod lease;
#[cfg(feature = "postgres")]
pub mod postgres;
pub mod write_once;

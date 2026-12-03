//! # Lease Repository Implementations
//!
//! Provides the backends that implement [`LeaseRepository`](crate::LeaseRepository).
//!
//! ## Modules
//!
//! - [`filesystem`]: The [`FilesystemLeaseRepository`] storing each lease as a file under a root
//!   directory.
//! - `gcs`: The `GcsLeaseRepository` storing the lease of each job kind as an object of a GCS
//!   bucket. Only the feature `gcs` compiles it.

pub mod filesystem;
#[cfg(feature = "gcs")]
pub mod gcs;

pub use filesystem::FilesystemLeaseRepository;
#[cfg(feature = "gcs")]
pub use gcs::GcsLeaseRepository;

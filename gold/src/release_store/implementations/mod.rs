//! # Release Store Implementations
//!
//! Provides the adapters of the [`ReleaseStore`](super::ReleaseStore) and
//! [`ReleaseReader`](super::ReleaseReader) ports.
//!
//! ## Modules
//!
//! - [`gcs_release_store`]: The [`GcsReleaseStore`] that writes to and reads from a GCS bucket.

pub mod gcs_release_store;

pub use gcs_release_store::GcsReleaseStore;

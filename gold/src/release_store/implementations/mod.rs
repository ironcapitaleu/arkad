//! # Release Store Implementations
//!
//! Provides the adapters of the [`ReleaseStore`](super::ReleaseStore) port.
//!
//! ## Modules
//!
//! - [`gcs_release_store`]: The [`GcsReleaseStore`] that writes to a GCS bucket.

pub mod gcs_release_store;

pub use gcs_release_store::GcsReleaseStore;

//! # Release Store
//!
//! Provides the [`ReleaseStore`] port that writes the objects of a release, the [`ReleaseReader`]
//! port that reads them, the [`ReleaseObject`], and the adapters.
//!
//! The export depends on the ports, not on GCS, so its tests check the written objects and their
//! order on a fake store.
//!
//! ## Modules
//!
//! - [`implementations`]: The [`GcsReleaseStore`] of a GCS bucket.
//! - [`release_store_error`]: The [`ReleaseStoreError`] of a failed write or read.
//! - [`traits`]: The [`ReleaseReader`] and [`ReleaseStore`] traits.

use bytes::Bytes;

pub mod implementations;
pub mod release_store_error;
pub mod traits;

pub use implementations::GcsReleaseStore;
pub use release_store_error::ReleaseStoreError;
pub use traits::{ReleaseReader, ReleaseStore};

/// One object of a release: its name in the store, its bytes, and the headers a reader gets.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ReleaseObject {
    /// The name of the object, such as `latest.json`.
    pub name: String,
    /// The bytes of the object.
    pub bytes: Bytes,
    /// The media type of the object, such as `application/json`.
    pub content_type: &'static str,
    /// The `Cache-Control` value that a reader gets, or `None` for the default of the store.
    pub cache_control: Option<&'static str>,
}

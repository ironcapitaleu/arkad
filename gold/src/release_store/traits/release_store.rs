//! # Release Store Port
//!
//! Provides the [`ReleaseStore`] trait.

use async_trait::async_trait;

use crate::release_store::{ReleaseObject, ReleaseStoreError};

/// Writes the objects of a release.
///
/// A write replaces an object of the same name. The export writes the objects one after the
/// other and stops at the first error, so a reader of the last object, the pointer, finds every
/// object before it.
///
/// [`GcsReleaseStore`](crate::release_store::GcsReleaseStore) writes to a GCS bucket. The tests
/// use a fake store that records each write in memory.
#[async_trait]
pub trait ReleaseStore: Send + Sync {
    /// Writes the object, and replaces an object of the same name.
    ///
    /// # Errors
    ///
    /// Returns a [`ReleaseStoreError`] if the store cannot write the object.
    async fn put(&self, object: ReleaseObject) -> Result<(), ReleaseStoreError>;
}

#[cfg(test)]
mod tests {
    use bytes::Bytes;
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::tests::fixtures::RecordingReleaseStore;

    #[tokio::test]
    async fn should_record_the_name_of_the_object_when_the_write_succeeds() {
        let store = RecordingReleaseStore::new();
        let object = ReleaseObject {
            name: "latest.json".to_owned(),
            bytes: Bytes::from_static(b"{}"),
            content_type: "application/json",
            cache_control: Some("no-store"),
        };
        store
            .put(object)
            .await
            .expect("Given a recording store, the write should always succeed");

        let expected_result = vec!["latest.json".to_owned()];

        let result = store.names();

        assert_eq!(result, expected_result);
    }
}

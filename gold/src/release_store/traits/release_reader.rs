//! # Release Reader Port
//!
//! Provides the [`ReleaseReader`] trait.

use async_trait::async_trait;
use bytes::Bytes;

use crate::release_store::ReleaseStoreError;

/// Reads the objects of a release.
///
/// [`GcsReleaseStore`](crate::release_store::GcsReleaseStore) reads from a GCS bucket.
#[async_trait]
pub trait ReleaseReader: Send + Sync {
    /// Returns the bytes of the object of the name, or `None` if the store has no such object.
    ///
    /// # Errors
    ///
    /// Returns a [`ReleaseStoreError`] if the store cannot read the object.
    async fn get(&self, name: &str) -> Result<Option<Bytes>, ReleaseStoreError>;
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::tests::fixtures::RecordingReleaseStore;

    #[tokio::test]
    async fn should_return_none_when_the_store_has_no_object_of_the_name() {
        let store = RecordingReleaseStore::new();

        let expected_result = Ok(None);

        let result = store.get("latest.json").await;

        assert_eq!(result, expected_result);
    }
}

//! # Lease Store
//!
//! Provides [`LeaseStore`], the lease repository of a binary that takes a lease, and the rule that
//! picks its backend from `ARKAD_CONTROL_BUCKET`.

use std::path::Path;
use std::sync::Arc;

use async_trait::async_trait;
use jiff::Timestamp;
use storage::implementations::repository::gcs::constants::{GCS_STORAGE_URL, METADATA_SERVER_URL};
use storage::implementations::repository::gcs::{GcsClient, MetadataToken, Url};
use storage::implementations::repository::lease::{FilesystemLeaseRepository, GcsLeaseRepository};
use storage::{
    BackendError, JobKind, Lease, LeaseDeletion, LeaseError, LeaseGeneration, LeaseRepository,
};

/// The environment variable that names the control bucket, which holds the leases.
pub const CONTROL_BUCKET_ENV_VAR: &str = "ARKAD_CONTROL_BUCKET";

/// The lease repository of a run.
///
/// The workflow `leased-job` reads and deletes the lease as the object `leases/<kind>` of the
/// control bucket. So a run on Cloud Run takes the lease through [`GcsLeaseRepository`]. A local run
/// without a bucket takes it through [`FilesystemLeaseRepository`] under the control root.
#[derive(Debug)]
pub enum LeaseStore {
    /// The leases are files under the control root.
    Filesystem(FilesystemLeaseRepository),
    /// The leases are objects of the control bucket.
    Gcs(GcsLeaseRepository),
}

impl LeaseStore {
    /// Creates the [`GcsLeaseRepository`] of the bucket if `bucket` names one, and the
    /// [`FilesystemLeaseRepository`] of the control root otherwise.
    ///
    /// The GCS client takes its access token from the metadata server of Cloud Run.
    ///
    /// # Errors
    ///
    /// Returns the [`BackendError`] of [`MetadataToken::new`] or [`GcsClient::new`].
    pub fn new(bucket: Option<String>, control_root: &Path) -> Result<Self, BackendError> {
        let Some(bucket) = bucket else {
            return Ok(Self::Filesystem(FilesystemLeaseRepository::new(
                control_root,
            )));
        };
        let metadata_url = Url::parse(METADATA_SERVER_URL)
            .expect("Given the hardcoded metadata server URL, the parse should always succeed");
        let storage_url = Url::parse(GCS_STORAGE_URL)
            .expect("Given the hardcoded GCS base URL, the parse should always succeed");
        let token_source = MetadataToken::new(&metadata_url)?;
        let client = GcsClient::new(bucket, storage_url, Arc::new(token_source))?;
        Ok(Self::Gcs(GcsLeaseRepository::new(client)))
    }
}

#[async_trait]
impl LeaseRepository for LeaseStore {
    /// Takes the lease through the backend of the store.
    ///
    /// # Errors
    ///
    /// Returns the error of [`LeaseRepository::acquire`] of the backend.
    async fn acquire(
        &self,
        kind: &JobKind,
        plan_id: &str,
        expires_at: Timestamp,
    ) -> Result<LeaseGeneration, LeaseError> {
        match self {
            Self::Filesystem(leases) => leases.acquire(kind, plan_id, expires_at).await,
            Self::Gcs(leases) => leases.acquire(kind, plan_id, expires_at).await,
        }
    }

    /// Reads the lease through the backend of the store.
    ///
    /// # Errors
    ///
    /// Returns the error of [`LeaseRepository::current`] of the backend.
    async fn current(
        &self,
        kind: &JobKind,
    ) -> Result<Option<(Lease, LeaseGeneration)>, LeaseError> {
        match self {
            Self::Filesystem(leases) => leases.current(kind).await,
            Self::Gcs(leases) => leases.current(kind).await,
        }
    }
}

#[async_trait]
impl LeaseDeletion for LeaseStore {
    /// Deletes the lease through the backend of the store.
    ///
    /// # Errors
    ///
    /// Returns the error of [`LeaseDeletion::delete`] of the backend.
    async fn delete(&self, kind: &JobKind, generation: LeaseGeneration) -> Result<(), LeaseError> {
        match self {
            Self::Filesystem(leases) => leases.delete(kind, generation).await,
            Self::Gcs(leases) => leases.delete(kind, generation).await,
        }
    }
}

/// Returns the bucket that the value of `ARKAD_CONTROL_BUCKET` names, or `None` if the variable is
/// unset or empty.
pub fn bucket_of(value: Option<String>) -> Option<String> {
    value.filter(|bucket| !bucket.is_empty())
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn should_name_the_bucket_when_the_variable_is_set() {
        let value = Some("control-bucket".to_owned());

        let expected_result = Some("control-bucket".to_owned());

        let result = bucket_of(value);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_no_bucket_when_the_variable_is_empty() {
        let value = Some(String::new());

        let expected_result = None;

        let result = bucket_of(value);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_no_bucket_when_the_variable_is_unset() {
        let value = None;

        let expected_result = None;

        let result = bucket_of(value);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_create_the_filesystem_store_when_no_bucket_is_named() {
        let bucket = None;

        let result = LeaseStore::new(bucket, Path::new("control"));

        // A store has no `PartialEq`, because a GCS client holds a token source. So the test checks
        // the variant alone.
        assert!(matches!(result, Ok(LeaseStore::Filesystem(_))));
    }

    #[test]
    fn should_create_the_gcs_store_when_a_bucket_is_named() {
        let bucket = Some("control-bucket".to_owned());

        let result = LeaseStore::new(bucket, Path::new("control"));

        // A store has no `PartialEq`, because a GCS client holds a token source. So the test checks
        // the variant alone.
        assert!(matches!(result, Ok(LeaseStore::Gcs(_))));
    }
}

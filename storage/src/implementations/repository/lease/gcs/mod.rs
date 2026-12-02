//! # GCS Lease Repository
//!
//! Provides [`GcsLeaseRepository`], which stores the lease of each job kind as an object of a GCS
//! bucket. Only the feature `gcs` compiles this module.
//!
//! ## Usage
//!
//! ```rust,no_run
//! use std::sync::Arc;
//!
//! use jiff::{SignedDuration, Timestamp};
//! use storage::implementations::repository::gcs::constants::{
//!     GCS_STORAGE_URL, METADATA_SERVER_URL,
//! };
//! use storage::implementations::repository::gcs::{GcsClient, MetadataToken, Url};
//! use storage::implementations::repository::lease::GcsLeaseRepository;
//! use storage::{JobKind, LeaseRepository};
//!
//! # #[tokio::main(flavor = "current_thread")]
//! # async fn main() {
//! let metadata_url = Url::parse(METADATA_SERVER_URL)
//!     .expect("Given the hardcoded metadata server URL, the parse should always succeed");
//! let token_source = MetadataToken::new(&metadata_url)
//!     .expect("Given the metadata server URL, the token URL should always form");
//! let storage_url = Url::parse(GCS_STORAGE_URL)
//!     .expect("Given the hardcoded GCS base URL, the parse should always succeed");
//! let client = GcsClient::new("example-control-bucket", storage_url, Arc::new(token_source))
//!     .expect("Given the GCS base URL, the client should always build");
//! let repository = GcsLeaseRepository::new(client);
//! let kind = JobKind::new("transform-notes")
//!     .expect("Given a valid hardcoded job kind, the creation should always succeed");
//! let expires_at = Timestamp::now() + SignedDuration::from_hours(16);
//!
//! repository
//!     .acquire(&kind, "2026-11-21T180000.000Z", expires_at)
//!     .await
//!     .expect("Given a job kind without a lease, the acquire should always succeed");
//! # }
//! ```

use async_trait::async_trait;
use bytes::Bytes;
use jiff::Timestamp;

use crate::error::{BackendError, LeaseError};
use crate::implementations::repository::gcs::{DeleteOutcome, GcsClient, UploadOutcome};
use crate::implementations::repository::lease::filesystem::LEASES_DIRECTORY;
use crate::shared::{JobKind, Lease, LeaseGeneration};
use crate::traits::repository::{LeaseDeletion, LeaseRepository};

/// Stores the lease of each job kind as a JSON object of one GCS bucket.
///
/// The lease of a job kind lives in the object `leases/<kind>`. Its [`LeaseGeneration`] is the
/// generation GCS gave the object. `acquire` writes a new lease with `ifGenerationMatch=0`, and
/// replaces an expired lease with `ifGenerationMatch=<generation>`. So of two acquires at the same
/// time, only one writes. The other reads the new lease again. `delete` deletes the object with
/// `ifGenerationMatch=<generation>`, so it never deletes a lease of another generation.
#[derive(Debug)]
pub struct GcsLeaseRepository {
    client: GcsClient,
}

impl GcsLeaseRepository {
    /// Creates a [`GcsLeaseRepository`] that stores its leases in the bucket of the client.
    #[must_use]
    pub const fn new(client: GcsClient) -> Self {
        Self { client }
    }

    /// Reads the live object of the lease of the job kind.
    ///
    /// It reads the generation of the object, then downloads that generation. If the generation
    /// no longer exists when the download runs, it reads again.
    async fn read_current(
        &self,
        name: &str,
    ) -> Result<Option<(Lease, LeaseGeneration)>, BackendError> {
        loop {
            let Some(generation) = self.client.generation(name).await? else {
                return Ok(None);
            };
            if let Some(bytes) = self.client.download_generation(name, generation).await? {
                let lease = parse_lease(name, generation, &bytes)?;
                return Ok(Some((lease, LeaseGeneration(generation))));
            }
        }
    }
}

#[async_trait]
impl LeaseRepository for GcsLeaseRepository {
    /// Takes the lease of the job kind, as the contract of [`LeaseRepository::acquire`] says.
    ///
    /// # Errors
    ///
    /// Returns:
    /// - [`LeaseError::LeaseHeld`] if the lease of the job kind has not expired.
    /// - [`LeaseError::Backend`] with the error of the [`GcsClient`], or with a
    ///   [`BackendError::FailedOperation`] if the object holds no valid lease.
    async fn acquire(
        &self,
        kind: &JobKind,
        plan_id: &str,
        expires_at: Timestamp,
    ) -> Result<LeaseGeneration, LeaseError> {
        let name = object_name(kind);
        let lease = Lease {
            plan_id: plan_id.to_owned(),
            expires_at,
        };
        let json = Bytes::from(serde_json::to_vec(&lease).expect(
            "Given a lease of a string and a time, the serialization should always succeed",
        ));
        loop {
            let if_generation_match = match self.read_current(&name).await? {
                Some((held, _)) if held.expires_at > Timestamp::now() => {
                    return Err(LeaseError::LeaseHeld {
                        kind: kind.clone(),
                        lease: held,
                    });
                }
                Some((_, LeaseGeneration(generation))) => generation,
                None => 0,
            };
            // A failed precondition means another write changed the lease after the read. The
            // next pass reads the lease that won.
            match self
                .client
                .upload(&name, json.clone(), if_generation_match)
                .await?
            {
                UploadOutcome::Created { generation } => return Ok(LeaseGeneration(generation)),
                UploadOutcome::PreconditionFailed => {}
            }
        }
    }

    /// Returns the lease of the job kind and the generation of its object.
    ///
    /// # Errors
    ///
    /// Returns [`LeaseError::Backend`] with the error of the [`GcsClient`], or with a
    /// [`BackendError::FailedOperation`] if the object holds no valid lease.
    async fn current(
        &self,
        kind: &JobKind,
    ) -> Result<Option<(Lease, LeaseGeneration)>, LeaseError> {
        Ok(self.read_current(&object_name(kind)).await?)
    }
}

#[async_trait]
impl LeaseDeletion for GcsLeaseRepository {
    /// Deletes the lease of the job kind, as the contract of [`LeaseDeletion::delete`] says.
    ///
    /// # Errors
    ///
    /// Returns:
    /// - [`LeaseError::StaleLeaseGeneration`] if GCS answers 412, because the object has another
    ///   generation.
    /// - [`LeaseError::Backend`] with the error of the [`GcsClient`].
    async fn delete(&self, kind: &JobKind, generation: LeaseGeneration) -> Result<(), LeaseError> {
        match self.client.delete(&object_name(kind), generation.0).await? {
            DeleteOutcome::Deleted | DeleteOutcome::Missing => Ok(()),
            DeleteOutcome::PreconditionFailed => Err(LeaseError::StaleLeaseGeneration {
                kind: kind.clone(),
                generation,
            }),
        }
    }
}

/// Returns the name of the object that holds the lease of the job kind.
fn object_name(kind: &JobKind) -> String {
    format!("{LEASES_DIRECTORY}/{kind}")
}

/// Parses the bytes of a generation of a lease object.
fn parse_lease(name: &str, generation: u64, bytes: &[u8]) -> Result<Lease, BackendError> {
    serde_json::from_slice(bytes).map_err(|error| {
        BackendError::failed_operation(format!(
            "Generation {generation} of object '{name}' holds no valid lease: {error}"
        ))
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use pretty_assertions::assert_eq;

    use super::*;
    use crate::tests::fixtures::fake_access_token_source::FakeAccessTokenSource;
    use crate::tests::fixtures::fake_gcs_server::{FakeGcsServer, answer};

    fn transform_notes() -> JobKind {
        JobKind::new("transform-notes")
            .expect("Given a valid hardcoded job kind, the creation should always succeed")
    }

    fn repository_of(server: &FakeGcsServer) -> GcsLeaseRepository {
        let client = GcsClient::new(
            "fake-bucket",
            server.url(),
            Arc::new(FakeAccessTokenSource::valid()),
        )
        .expect("Given the URL of a local server, the client should always build");
        GcsLeaseRepository::new(client)
    }

    fn generation_answer(generation: u64) -> Vec<u8> {
        answer(200, &format!(r#"{{"generation":"{generation}"}}"#))
    }

    fn lease_of(plan_id: &str, expires_at: Timestamp) -> Lease {
        Lease {
            plan_id: plan_id.to_owned(),
            expires_at,
        }
    }

    fn lease_answer(lease: &Lease) -> Vec<u8> {
        let json = serde_json::to_string(lease).expect(
            "Given a lease of a string and a time, the serialization should always succeed",
        );
        answer(200, &json)
    }

    fn expired_lease() -> Lease {
        lease_of("plan-a", Timestamp::UNIX_EPOCH)
    }

    fn held_lease() -> Lease {
        lease_of("plan-a", Timestamp::MAX)
    }

    const fn implements_lease_repository<T: LeaseRepository>() {}
    #[test]
    const fn should_implement_lease_repository_for_gcs_lease_repository() {
        implements_lease_repository::<GcsLeaseRepository>();
    }

    const fn implements_lease_deletion<T: LeaseDeletion>() {}
    #[test]
    const fn should_implement_lease_deletion_for_gcs_lease_repository() {
        implements_lease_deletion::<GcsLeaseRepository>();
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_gcs_lease_repository() {
        implements_auto_traits::<GcsLeaseRepository>();
    }

    #[tokio::test]
    async fn should_read_the_generation_then_download_it_when_reading_the_lease() {
        let server =
            FakeGcsServer::start(vec![generation_answer(7), lease_answer(&held_lease())]).await;
        let repository = repository_of(&server);
        let kind = transform_notes();

        let expected_result = vec![
            "GET /storage/v1/b/fake-bucket/o/leases%2Ftransform-notes?fields=generation HTTP/1.1"
                .to_owned(),
            "GET /storage/v1/b/fake-bucket/o/leases%2Ftransform-notes?alt=media&generation=7 HTTP/1.1"
                .to_owned(),
        ];

        let _lease = repository.current(&kind).await;
        let result: Vec<String> = server
            .requests()
            .iter()
            .map(|request| request.request_line().to_owned())
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_none_when_the_job_kind_has_no_lease_object() {
        let server = FakeGcsServer::start(vec![answer(404, "Not Found")]).await;
        let repository = repository_of(&server);
        let kind = transform_notes();

        let expected_result = Ok(None);

        let result = repository.current(&kind).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_read_again_when_a_write_replaced_the_generation_before_the_download() {
        let server = FakeGcsServer::start(vec![
            generation_answer(7),
            answer(404, "Not Found"),
            generation_answer(8),
            lease_answer(&held_lease()),
        ])
        .await;
        let repository = repository_of(&server);
        let kind = transform_notes();

        let expected_result = Ok(Some((held_lease(), LeaseGeneration(8))));

        let result = repository.current(&kind).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_none_when_the_object_disappears_between_the_two_reads() {
        let server = FakeGcsServer::start(vec![
            generation_answer(7),
            answer(404, "Not Found"),
            answer(404, "Not Found"),
        ])
        .await;
        let repository = repository_of(&server);
        let kind = transform_notes();

        let expected_result = Ok(None);

        let result = repository.current(&kind).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_operation_when_the_object_holds_no_valid_lease() {
        let server = FakeGcsServer::start(vec![generation_answer(7), answer(200, "{}")]).await;
        let repository = repository_of(&server);
        let kind = transform_notes();

        let expected_result = Err(LeaseError::Backend(BackendError::failed_operation(
            "Generation 7 of object 'leases/transform-notes' holds no valid lease: missing field `plan_id` at line 1 column 2",
        )));

        let result = repository.current(&kind).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_the_backend_error_when_gcs_answers_503_to_the_metadata_read() {
        let server = FakeGcsServer::start(vec![answer(503, "busy")]).await;
        let repository = repository_of(&server);
        let kind = transform_notes();

        let expected_result = Err(LeaseError::Backend(BackendError::failed_operation(
            "GCS answered status 503 to the metadata read of object 'leases/transform-notes' in bucket 'fake-bucket', with the body busy",
        )));

        let result = repository.current(&kind).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_upload_with_if_generation_match_zero_when_the_job_kind_has_no_lease() {
        let server =
            FakeGcsServer::start(vec![answer(404, "Not Found"), generation_answer(1700)]).await;
        let repository = repository_of(&server);
        let kind = transform_notes();

        let expected_result = "POST /upload/storage/v1/b/fake-bucket/o?uploadType=media&name=leases%2Ftransform-notes&ifGenerationMatch=0 HTTP/1.1";

        let _generation = repository.acquire(&kind, "plan-b", Timestamp::MAX).await;
        let result = server.requests()[1].request_line().to_owned();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_upload_the_lease_as_json_when_acquiring() {
        let server =
            FakeGcsServer::start(vec![answer(404, "Not Found"), generation_answer(1700)]).await;
        let repository = repository_of(&server);
        let kind = transform_notes();

        let expected_result =
            br#"{"plan_id":"plan-b","expires_at":"1970-01-01T00:00:00Z"}"#.to_vec();

        let _generation = repository
            .acquire(&kind, "plan-b", Timestamp::UNIX_EPOCH)
            .await;
        let result = server.requests()[1].body.clone();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_upload_with_if_generation_match_of_the_lease_when_it_expired() {
        let server = FakeGcsServer::start(vec![
            generation_answer(7),
            lease_answer(&expired_lease()),
            generation_answer(8),
        ])
        .await;
        let repository = repository_of(&server);
        let kind = transform_notes();

        let expected_result = "POST /upload/storage/v1/b/fake-bucket/o?uploadType=media&name=leases%2Ftransform-notes&ifGenerationMatch=7 HTTP/1.1";

        let _generation = repository.acquire(&kind, "plan-b", Timestamp::MAX).await;
        let result = server.requests()[2].request_line().to_owned();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_lease_held_when_the_lease_has_not_expired() {
        let server =
            FakeGcsServer::start(vec![generation_answer(7), lease_answer(&held_lease())]).await;
        let repository = repository_of(&server);
        let kind = transform_notes();

        let expected_result = Err(LeaseError::LeaseHeld {
            kind: transform_notes(),
            lease: held_lease(),
        });

        let result = repository.acquire(&kind, "plan-b", Timestamp::MAX).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_lease_held_when_a_412_follows_and_the_new_lease_has_not_expired() {
        let server = FakeGcsServer::start(vec![
            answer(404, "Not Found"),
            answer(412, "{}"),
            generation_answer(9),
            lease_answer(&held_lease()),
        ])
        .await;
        let repository = repository_of(&server);
        let kind = transform_notes();

        let expected_result = Err(LeaseError::LeaseHeld {
            kind: transform_notes(),
            lease: held_lease(),
        });

        let result = repository.acquire(&kind, "plan-b", Timestamp::MAX).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_replace_the_expired_lease_of_the_second_read_when_a_412_follows() {
        let server = FakeGcsServer::start(vec![
            answer(404, "Not Found"),
            answer(412, "{}"),
            generation_answer(9),
            lease_answer(&expired_lease()),
            generation_answer(10),
        ])
        .await;
        let repository = repository_of(&server);
        let kind = transform_notes();

        let expected_result = Ok(LeaseGeneration(10));

        let result = repository.acquire(&kind, "plan-b", Timestamp::MAX).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_upload_with_if_generation_match_of_the_second_read_when_a_412_follows() {
        let server = FakeGcsServer::start(vec![
            answer(404, "Not Found"),
            answer(412, "{}"),
            generation_answer(9),
            lease_answer(&expired_lease()),
            generation_answer(10),
        ])
        .await;
        let repository = repository_of(&server);
        let kind = transform_notes();

        let expected_result = "POST /upload/storage/v1/b/fake-bucket/o?uploadType=media&name=leases%2Ftransform-notes&ifGenerationMatch=9 HTTP/1.1";

        let _generation = repository.acquire(&kind, "plan-b", Timestamp::MAX).await;
        let result = server.requests()[4].request_line().to_owned();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_delete_with_if_generation_match_of_the_lease_when_deleting() {
        let server = FakeGcsServer::start(vec![answer(204, "")]).await;
        let repository = repository_of(&server);
        let kind = transform_notes();

        let expected_result = "DELETE /storage/v1/b/fake-bucket/o/leases%2Ftransform-notes?ifGenerationMatch=7 HTTP/1.1";

        let _deleted = repository.delete(&kind, LeaseGeneration(7)).await;
        let result = server.requests()[0].request_line().to_owned();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_succeed_when_gcs_deleted_the_lease_of_the_generation() {
        let server = FakeGcsServer::start(vec![answer(204, "")]).await;
        let repository = repository_of(&server);
        let kind = transform_notes();

        let expected_result = Ok(());

        let result = repository.delete(&kind, LeaseGeneration(7)).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_succeed_when_the_job_kind_has_no_lease_object_to_delete() {
        let server = FakeGcsServer::start(vec![answer(404, "Not Found")]).await;
        let repository = repository_of(&server);
        let kind = transform_notes();

        let expected_result = Ok(());

        let result = repository.delete(&kind, LeaseGeneration(7)).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_stale_lease_generation_when_gcs_answers_412_to_the_delete() {
        let server = FakeGcsServer::start(vec![answer(412, "{}")]).await;
        let repository = repository_of(&server);
        let kind = transform_notes();

        let expected_result = Err(LeaseError::StaleLeaseGeneration {
            kind: transform_notes(),
            generation: LeaseGeneration(7),
        });

        let result = repository.delete(&kind, LeaseGeneration(7)).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_the_backend_error_when_gcs_answers_503_to_the_delete() {
        let server = FakeGcsServer::start(vec![answer(503, "busy")]).await;
        let repository = repository_of(&server);
        let kind = transform_notes();

        let expected_result = Err(LeaseError::Backend(BackendError::failed_operation(
            "GCS answered status 503 to the delete of object 'leases/transform-notes' in bucket 'fake-bucket', with the body busy",
        )));

        let result = repository.delete(&kind, LeaseGeneration(7)).await;

        assert_eq!(result, expected_result);
    }
}

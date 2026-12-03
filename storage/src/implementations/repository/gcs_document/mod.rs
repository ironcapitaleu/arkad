//! # GCS Document Repository
//!
//! Provides [`GcsDocumentRepository`], which reads documents and their metadata from the objects
//! of a GCS bucket, in the layout of a
//! [`FilesystemRepository`](crate::implementations::repository::filesystem::FilesystemRepository).
//! Only the feature `gcs` compiles this module.
//!
//! ## Usage
//!
//! ```rust,no_run
//! use std::sync::Arc;
//!
//! use storage::implementations::repository::filesystem::{DocumentKey, Read};
//! use storage::implementations::repository::gcs::constants::{
//!     GCS_STORAGE_URL, METADATA_SERVER_URL,
//! };
//! use storage::implementations::repository::gcs::{GcsClient, MetadataToken, Url};
//! use storage::implementations::repository::gcs_document::GcsDocumentRepository;
//! use storage::ReadRepository;
//! # use std::fmt;
//! #
//! # use serde::{Deserialize, Serialize};
//! # use storage::implementations::repository::filesystem::{Document, DocumentMetadata};
//! #
//! # #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
//! # enum ReportType {
//! #     Summary,
//! # }
//! #
//! # impl fmt::Display for ReportType {
//! #     fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
//! #         write!(f, "summary")
//! #     }
//! # }
//! #
//! # #[derive(Serialize, Deserialize)]
//! # struct SummaryContext;
//! #
//! # struct Summary {
//! #     key: DocumentKey,
//! #     bytes: bytes::Bytes,
//! #     metadata: DocumentMetadata<SummaryContext>,
//! # }
//! #
//! # impl Document for Summary {
//! #     type DocumentType = ReportType;
//! #     const DOCUMENT_TYPE: ReportType = ReportType::Summary;
//! #     const DOCUMENT_TYPE_VERSION: u32 = 1;
//! #     type Context = SummaryContext;
//! #     fn key(&self) -> &DocumentKey { &self.key }
//! #     fn bytes(&self) -> &[u8] { &self.bytes }
//! #     fn metadata(&self) -> &DocumentMetadata<SummaryContext> { &self.metadata }
//! #     fn from_parts(
//! #         key: DocumentKey,
//! #         bytes: impl Into<bytes::Bytes>,
//! #         metadata: DocumentMetadata<SummaryContext>,
//! #     ) -> Self {
//! #         Self { key, bytes: bytes.into(), metadata }
//! #     }
//! # }
//!
//! # #[tokio::main(flavor = "current_thread")]
//! # async fn main() {
//! let metadata_url = Url::parse(METADATA_SERVER_URL)
//!     .expect("Given the hardcoded metadata server URL, the parse should always succeed");
//! let token_source = MetadataToken::new(&metadata_url)
//!     .expect("Given the metadata server URL, the token URL should always form");
//! let storage_url = Url::parse(GCS_STORAGE_URL)
//!     .expect("Given the hardcoded GCS base URL, the parse should always succeed");
//! let client = GcsClient::new("example-bucket", storage_url, Arc::new(token_source))
//!     .expect("Given the GCS base URL, the client should always build");
//! let store = GcsDocumentRepository::<_, Summary>::new(client, "raw", Read);
//! let key = DocumentKey::new("sec/CIK0000320193.json")
//!     .expect("Given a valid hardcoded relative path, the key should always build");
//!
//! let _summary = store
//!     .get(key)
//!     .await
//!     .expect("Given a run on Cloud Run with read access, the read should always complete");
//! # }
//! ```

use std::fmt;
use std::marker::PhantomData;
use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;

use crate::error::{BackendError, ReadError};
use crate::implementations::repository::filesystem::implementations::key_walk::key_text;
use crate::implementations::repository::filesystem::implementations::read_repository::{
    StoredDocumentType, check_stored_document_type, parse_metadata_json,
};
use crate::implementations::repository::filesystem::traits::access::{Access, CanRead};
use crate::implementations::repository::filesystem::{
    Document, DocumentKey, DocumentMetadata, FailedFilesystemOperationReason, METADATA_SUFFIX,
    check_content,
};
use crate::implementations::repository::gcs::GcsClient;
use crate::shared::Sha256Digest;
use crate::traits::repository::ReadRepository;

/// Reads documents of one [`Document`] type `D` from the objects of one GCS bucket, under a
/// prefix, with the access the marker `A` allows.
///
/// The layout is the file layout of a
/// [`FilesystemRepository`](crate::implementations::repository::filesystem::FilesystemRepository)
/// whose root is the prefix. The object of a document is the prefix, a `/`, and the text of its
/// [`DocumentKey`]. Its metadata is the object of the same name with [`METADATA_SUFFIX`] appended.
/// The metadata holds the same JSON as the metadata file. So this repository reads a bucket that a
/// mount of the bucket wrote.
///
/// `get` checks the key, the document type, the size, and the SHA-256 digest as
/// [`FilesystemRepository`](crate::implementations::repository::filesystem::FilesystemRepository)
/// does. GCS answers 404 for a missing bucket as for a missing object. So the first `get` that
/// finds no document checks once that the bucket exists.
pub struct GcsDocumentRepository<A, D> {
    client: GcsClient,
    // Empty, or the prefix followed by a `/`.
    prefix: String,
    access: A,
    // Set once a read found the bucket, so later misses send no bucket check.
    bucket_found: AtomicBool,
    // `fn() -> D` instead of `D`: the repository holds no `D`, so it stays `Send`, `Sync`, and
    // `Unpin` for every `D`.
    document_type: PhantomData<fn() -> D>,
}

impl<A: fmt::Debug, D> fmt::Debug for GcsDocumentRepository<A, D> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GcsDocumentRepository")
            .field("client", &self.client)
            .field("prefix", &self.prefix)
            .field("access", &self.access)
            .finish_non_exhaustive()
    }
}

impl<A: Access, D> GcsDocumentRepository<A, D> {
    /// Creates a [`GcsDocumentRepository`] that reads its documents from the bucket of the client,
    /// under the prefix, with the access of the marker.
    ///
    /// The prefix is a `gs://` location without the bucket, such as `raw` or `a/b`. A leading or
    /// trailing `/` is dropped. An empty prefix stores the documents at the root of the bucket.
    #[must_use]
    pub fn new(client: GcsClient, prefix: &str, access: A) -> Self {
        let prefix = prefix.trim_matches('/');
        let prefix = if prefix.is_empty() {
            String::new()
        } else {
            format!("{prefix}/")
        };
        Self {
            client,
            prefix,
            access,
            bucket_found: AtomicBool::new(false),
            document_type: PhantomData,
        }
    }

    /// Returns the name of the object of the document a key names.
    ///
    /// # Examples
    ///
    /// ```rust
    /// # use std::sync::Arc;
    /// #
    /// # use storage::implementations::repository::gcs::{AccessTokenSource, GcsClient, Url};
    /// # use storage::implementations::repository::gcs_document::GcsDocumentRepository;
    /// # use storage::BackendError;
    /// #
    /// # struct NoToken;
    /// #
    /// # #[async_trait::async_trait]
    /// # impl AccessTokenSource for NoToken {
    /// #     async fn access_token(&self) -> Result<String, BackendError> {
    /// #         Ok(String::new())
    /// #     }
    /// # }
    /// #
    /// use storage::implementations::repository::filesystem::{DocumentKey, Read};
    ///
    /// # let storage_url = Url::parse("http://localhost:4443/")
    /// #     .expect("Given a hardcoded URL, the parse should always succeed");
    /// # let client = GcsClient::new("example-bucket", storage_url, Arc::new(NoToken))
    /// #     .expect("Given a base URL, the client should always build");
    /// let store = GcsDocumentRepository::<_, ()>::new(client, "raw", Read);
    /// let key = DocumentKey::new("sec/CIK0000320193.json")
    ///     .expect("Given a valid hardcoded relative path, the key should always build");
    ///
    /// let expected_result = "raw/sec/CIK0000320193.json";
    ///
    /// let result = store.object_name(&key);
    ///
    /// assert_eq!(result, expected_result);
    /// ```
    #[must_use]
    pub fn object_name(&self, key: &DocumentKey) -> String {
        format!("{}{}", self.prefix, key_text(key.as_path()))
    }

    /// Returns the name of the metadata object beside the document a key names.
    fn metadata_name(&self, key: &DocumentKey) -> String {
        format!("{}{METADATA_SUFFIX}", self.object_name(key))
    }

    /// Checks that the key does not end in [`METADATA_SUFFIX`].
    fn check_key(&self, key: &DocumentKey) -> Result<(), BackendError> {
        let key_bytes = key.as_path().as_os_str().as_encoded_bytes();
        if key_bytes.ends_with(METADATA_SUFFIX.as_bytes()) {
            return Err(failed(
                &FailedFilesystemOperationReason::InvalidKeySuffix,
                &self.object_name(key),
            ));
        }
        Ok(())
    }
}

#[async_trait]
impl<A: CanRead, D: Document> ReadRepository for GcsDocumentRepository<A, D> {
    type Record = D;
    type Key = DocumentKey;

    /// Reads the document a key names, together with its metadata.
    ///
    /// Returns `None` if the bucket exists and holds no object of the document. A miss checks that
    /// the bucket exists, unless an earlier read of the repository found the bucket.
    ///
    /// `get` checks the key, the document type, the size, and the SHA-256 digest as
    /// [`FilesystemRepository`](crate::implementations::repository::filesystem::FilesystemRepository)
    /// does.
    ///
    /// # Errors
    ///
    /// Returns a [`ReadError::Backend`]:
    /// - with [`BackendError::UnreachableStorage`] if the bucket does not exist.
    /// - with [`BackendError::FailedOperation`] if the key ends in the metadata suffix, the
    ///   document has no metadata object, the metadata object holds no valid metadata, the metadata
    ///   holds another document type or document type version than `D`, or the bytes have another
    ///   size or digest than the metadata names.
    /// - with the error of [`GcsClient::download`] or [`GcsClient::bucket_exists`] if a request
    ///   fails.
    async fn get(&self, key: DocumentKey) -> Result<Option<D>, ReadError> {
        self.read_record(key).await.map_err(ReadError::Backend)
    }
}

impl<A: CanRead, D: Document> GcsDocumentRepository<A, D> {
    /// Downloads the document and its metadata, then checks one against the other.
    async fn read_record(&self, key: DocumentKey) -> Result<Option<D>, BackendError> {
        self.check_key(&key)?;
        let document_name = self.object_name(&key);
        let Some(bytes) = self.client.download(&document_name).await? else {
            self.ensure_bucket_exists().await?;
            return Ok(None);
        };
        self.bucket_found.store(true, Ordering::Relaxed);
        // Hashes before the metadata exists, because the future cannot hold a metadata context
        // that is not `Send` across an `await`.
        let (found_digest, bytes) = Sha256Digest::of_owned_async(bytes).await;
        let metadata = self.read_metadata(&key).await?;
        check_content(&bytes, found_digest, &metadata)
            .map_err(|reason| failed(&reason, &document_name))?;
        Ok(Some(D::from_parts(key, bytes, metadata)))
    }

    /// Checks that the bucket exists, until a read of the repository finds it, so a missing bucket
    /// does not read as a missing document.
    async fn ensure_bucket_exists(&self) -> Result<(), BackendError> {
        if self.bucket_found.load(Ordering::Relaxed) {
            return Ok(());
        }
        if !self.client.bucket_exists().await? {
            return Err(BackendError::unreachable_storage(format!(
                "Bucket '{}' does not exist",
                self.client.bucket()
            )));
        }
        self.bucket_found.store(true, Ordering::Relaxed);
        Ok(())
    }

    /// Downloads the metadata beside the key's document, checks its document type, then parses it.
    async fn read_metadata(
        &self,
        key: &DocumentKey,
    ) -> Result<DocumentMetadata<D::Context>, BackendError> {
        let metadata_name = self.metadata_name(key);
        let metadata_json = self.client.download(&metadata_name).await?.ok_or_else(|| {
            failed(
                &FailedFilesystemOperationReason::MissingMetadataFile,
                &metadata_name,
            )
        })?;
        let on_metadata = |reason| failed(&reason, &metadata_name);
        let stored: StoredDocumentType =
            parse_metadata_json(&metadata_json).map_err(on_metadata)?;
        check_stored_document_type::<D>(stored).map_err(on_metadata)?;
        parse_metadata_json(&metadata_json).map_err(on_metadata)
    }
}

/// Returns the [`BackendError::FailedOperation`] of a reason on an object.
fn failed(reason: &FailedFilesystemOperationReason, object_name: &str) -> BackendError {
    BackendError::failed_operation(format!("{reason}, Object: '{object_name}'"))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use pretty_assertions::assert_eq;

    use super::*;
    use crate::implementations::repository::filesystem::Read;
    use crate::tests::fixtures::fake_access_token_source::FakeAccessTokenSource;
    use crate::tests::fixtures::fake_gcs_server::{FakeGcsServer, answer};
    use crate::tests::fixtures::sample_document::{SampleDocument, sample_document};

    const DOCUMENT_NAME: &str = "raw/sec/companyfacts/CIK0000320193.json";

    type Store = GcsDocumentRepository<Read, SampleDocument>;

    fn store_with_prefix(server: &FakeGcsServer, prefix: &str) -> Store {
        let client = GcsClient::new(
            "fake-bucket",
            server.url(),
            Arc::new(FakeAccessTokenSource::valid()),
        )
        .expect("Given the URL of a local server, the client should always build");
        GcsDocumentRepository::new(client, prefix, Read)
    }

    fn store_of(server: &FakeGcsServer) -> Store {
        store_with_prefix(server, "raw")
    }

    fn bucket_answer() -> Vec<u8> {
        answer(200, r#"{"kind":"storage#objects"}"#)
    }

    fn key(path: &str) -> DocumentKey {
        DocumentKey::new(path)
            .expect("Given a valid hardcoded relative path, the key should always build")
    }

    fn metadata_json_of(document: &SampleDocument) -> String {
        serde_json::to_string_pretty(document.metadata())
            .expect("Given the sample metadata, serialization should always succeed")
    }

    const fn implements_read<T: ReadRepository>() {}
    #[test]
    const fn should_implement_read_repository_for_gcs_document_repository() {
        implements_read::<Store>();
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_gcs_document_repository() {
        implements_auto_traits::<Store>();
    }

    #[tokio::test]
    async fn should_name_the_object_by_the_key_when_the_prefix_is_a_slash() {
        let server = FakeGcsServer::start(vec![]).await;
        let store = store_with_prefix(&server, "/");
        let key = key("sec/a.json");

        let expected_result = "sec/a.json";

        let result = store.object_name(&key);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_request_the_document_object_under_the_prefix_when_reading() {
        let document = sample_document();
        let server = FakeGcsServer::start(vec![
            answer(200, "{}"),
            answer(200, &metadata_json_of(&document)),
        ])
        .await;
        let store = store_of(&server);
        let key = document.key().clone();

        let expected_result = "GET /storage/v1/b/fake-bucket/o/raw%2Fsec%2Fcompanyfacts%2FCIK0000320193.json?alt=media HTTP/1.1";

        let _record = store.get(key).await;
        let result = server.requests()[0].request_line().to_owned();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_request_the_metadata_object_beside_the_document_when_reading() {
        let document = sample_document();
        let server = FakeGcsServer::start(vec![
            answer(200, "{}"),
            answer(200, &metadata_json_of(&document)),
        ])
        .await;
        let store = store_of(&server);
        let key = document.key().clone();

        let expected_result = "GET /storage/v1/b/fake-bucket/o/raw%2Fsec%2Fcompanyfacts%2FCIK0000320193.json.meta.json?alt=media HTTP/1.1";

        let _record = store.get(key).await;
        let result = server.requests()[1].request_line().to_owned();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_the_document_when_both_objects_exist() {
        let document = sample_document();
        let server = FakeGcsServer::start(vec![
            answer(200, "{}"),
            answer(200, &metadata_json_of(&document)),
        ])
        .await;
        let store = store_of(&server);
        let key = document.key().clone();

        let expected_result = Ok(Some(document));

        let result = store.get(key).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_send_no_request_when_the_key_ends_in_the_metadata_suffix() {
        let server = FakeGcsServer::start(vec![]).await;
        let store = store_of(&server);
        let key = key("sec/a.json.meta.json");

        let expected_result = Err(ReadError::Backend(BackendError::failed_operation(
            "Key ends in '.meta.json', the suffix of a metadata file, Object: 'raw/sec/a.json.meta.json'",
        )));

        let result = store.get(key).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_none_when_the_bucket_holds_no_object_at_the_key() {
        let server = FakeGcsServer::start(vec![answer(404, ""), bucket_answer()]).await;
        let store = store_of(&server);
        let key = sample_document().key().clone();

        let expected_result = Ok(None);

        let result = store.get(key).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_unreachable_storage_when_the_bucket_does_not_exist() {
        let server = FakeGcsServer::start(vec![answer(404, ""), answer(404, "")]).await;
        let store = store_of(&server);
        let key = sample_document().key().clone();

        let expected_result = Err(ReadError::Backend(BackendError::unreachable_storage(
            "Bucket 'fake-bucket' does not exist",
        )));

        let result = store.get(key).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_check_the_bucket_once_when_two_reads_find_no_document() {
        let server =
            FakeGcsServer::start(vec![answer(404, ""), bucket_answer(), answer(404, "")]).await;
        let store = store_of(&server);
        let key = sample_document().key().clone();

        let expected_result = Ok(None);

        let _first = store.get(key.clone()).await;
        let result = store.get(key).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_send_no_bucket_check_when_a_miss_follows_a_found_document() {
        let document = sample_document();
        let server = FakeGcsServer::start(vec![
            answer(200, "{}"),
            answer(200, &metadata_json_of(&document)),
            answer(404, ""),
        ])
        .await;
        let store = store_of(&server);
        let key = document.key().clone();

        let expected_result = Ok(None);

        let _first = store.get(key.clone()).await;
        let result = store.get(key).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_operation_when_the_metadata_object_holds_no_valid_json() {
        let server = FakeGcsServer::start(vec![answer(200, "{}"), answer(200, "not json")]).await;
        let store = store_of(&server);
        let key = sample_document().key().clone();

        let expected_result = Err(ReadError::Backend(BackendError::failed_operation(format!(
            "Metadata file holds no valid metadata at line 1, column 2, Object: '{DOCUMENT_NAME}.meta.json'"
        ))));

        let result = store.get(key).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_operation_when_the_document_has_no_metadata_object() {
        let server = FakeGcsServer::start(vec![answer(200, "{}"), answer(404, "")]).await;
        let store = store_of(&server);
        let key = sample_document().key().clone();

        let expected_result = Err(ReadError::Backend(BackendError::failed_operation(format!(
            "Metadata file does not exist, Object: '{DOCUMENT_NAME}.meta.json'"
        ))));

        let result = store.get(key).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_operation_when_the_document_does_not_match_its_metadata() {
        let document = sample_document();
        let server = FakeGcsServer::start(vec![
            answer(200, "[]"),
            answer(200, &metadata_json_of(&document)),
        ])
        .await;
        let store = store_of(&server);
        let key = document.key().clone();

        let expected_result = Err(ReadError::Backend(BackendError::failed_operation(format!(
            "Document has SHA-256 '4f53cda18c2baa0c0354bb5f9a3ecbe5ed12ab4d8e11ba873c2f11161202b945', metadata names '44136fa355b3678a1146ad16f7e8649e94fb4fc21fe77e8310c060f61caaff8a', Object: '{DOCUMENT_NAME}'"
        ))));

        let result = store.get(key).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_operation_when_the_metadata_holds_another_document_type() {
        let server = FakeGcsServer::start(vec![
            answer(200, "{}"),
            answer(
                200,
                r#"{"document_type":"other","document_type_version":1}"#,
            ),
        ])
        .await;
        let store = store_of(&server);
        let key = sample_document().key().clone();

        let expected_result = Err(ReadError::Backend(BackendError::failed_operation(format!(
            "Metadata holds document type 'other' version 1, expected document type 'sample_document' version 1, Object: '{DOCUMENT_NAME}.meta.json'"
        ))));

        let result = store.get(key).await;

        assert_eq!(result, expected_result);
    }
}

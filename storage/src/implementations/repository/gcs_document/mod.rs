//! # GCS Document Repository
//!
//! Provides [`GcsDocumentRepository`], which stores documents and their metadata as objects of a
//! GCS bucket, in the layout of a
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

use std::cmp;
use std::collections::{BTreeMap, VecDeque};
use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll, ready};

use async_trait::async_trait;
use bytes::Bytes;
use futures_core::stream::{BoxStream, Stream};
use jiff::Timestamp;
use serde::ser::SerializeStruct;
use serde::{Serialize, Serializer};

use crate::error::{BackendError, ReadError, WriteError};
use crate::implementations::repository::filesystem::implementations::key_walk::key_text;
use crate::implementations::repository::filesystem::implementations::list_repository::OrderedReads;
use crate::implementations::repository::filesystem::implementations::read_repository::{
    StoredDocumentType, check_stored_document_type, parse_metadata_json,
};
use crate::implementations::repository::filesystem::implementations::write_repository::{
    RecordBytes, metadata_matches,
};
use crate::implementations::repository::filesystem::traits::access::{
    Access, CanRead, CanWrite, Read,
};
use crate::implementations::repository::filesystem::{
    Document, DocumentKey, DocumentMetadata, FailedFilesystemOperationReason, KeyPrefix,
    ListedDocument, METADATA_SUFFIX, StoredDocument, check_content,
};
use crate::implementations::repository::gcs::{GcsClient, ListedObject, ObjectPage};
use crate::shared::Sha256Digest;
use crate::traits::repository::{ListRepository, ReadRepository, WriteRepository};

/// Stores documents of one [`Document`] type `D` as objects of one GCS bucket, under a prefix,
/// with the access the marker `A` allows.
///
/// The layout is the file layout of a
/// [`FilesystemRepository`](crate::implementations::repository::filesystem::FilesystemRepository)
/// whose root is the prefix. The object of a document is the prefix, a `/`, and the text of its
/// [`DocumentKey`]. Its metadata is the object of the same name with [`METADATA_SUFFIX`] appended.
/// The metadata holds the same JSON as the metadata file. So this repository reads a bucket that a
/// mount of the bucket wrote, and a mount reads what this repository wrote.
///
/// `get` and `persist` check the key, the document type, the size, and the SHA-256 digest as
/// [`FilesystemRepository`](crate::implementations::repository::filesystem::FilesystemRepository)
/// does. `persist` replaces a stored document. It uploads the metadata first, then the document,
/// and neither upload carries a generation precondition. If the document upload fails, the new
/// metadata stays beside the old document until the next successful write under that key.
///
/// GCS answers 404 for a missing bucket as for a missing object. So the first `get` that finds no
/// document checks once that the bucket exists, and `persist` to a missing bucket fails.
///
/// [`ListRepository`] lists the keys under a [`KeyPrefix`] in the order and with the rules of
/// [`FilesystemRepository`](crate::implementations::repository::filesystem::FilesystemRepository).
/// It pairs each document with its metadata from one listing of the names under the prefix.
///
/// Two repositories compare by bucket, prefix, and access.
// The value traits and `Serialize` below are written by hand. A derive would require `D` to
// implement each of them, although the repository holds no `D`.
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

impl<A, D> GcsDocumentRepository<A, D> {
    /// Returns the bucket, the prefix without its trailing `/`, and the access, by which two
    /// repositories compare.
    fn identity(&self) -> (&str, &str, &A) {
        (self.client.bucket(), self.prefix_text(), &self.access)
    }

    /// Returns the prefix without its trailing `/`, or an empty text for the whole bucket.
    fn prefix_text(&self) -> &str {
        self.prefix.strip_suffix('/').unwrap_or(&self.prefix)
    }
}

/// The clone shares the client of the original. It keeps whether a read found the bucket.
impl<A: Clone, D> Clone for GcsDocumentRepository<A, D> {
    fn clone(&self) -> Self {
        Self {
            client: self.client.clone(),
            prefix: self.prefix.clone(),
            access: self.access.clone(),
            bucket_found: AtomicBool::new(self.bucket_found.load(Ordering::Relaxed)),
            document_type: PhantomData,
        }
    }
}

impl<A: PartialEq, D> PartialEq for GcsDocumentRepository<A, D> {
    fn eq(&self, other: &Self) -> bool {
        self.identity() == other.identity()
    }
}

impl<A: Eq, D> Eq for GcsDocumentRepository<A, D> {}

impl<A: PartialOrd, D> PartialOrd for GcsDocumentRepository<A, D> {
    fn partial_cmp(&self, other: &Self) -> Option<cmp::Ordering> {
        self.identity().partial_cmp(&other.identity())
    }
}

impl<A: Ord, D> Ord for GcsDocumentRepository<A, D> {
    fn cmp(&self, other: &Self) -> cmp::Ordering {
        self.identity().cmp(&other.identity())
    }
}

impl<A: Hash, D> Hash for GcsDocumentRepository<A, D> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.identity().hash(state);
    }
}

/// Formats as `GCS repository at 'gs://bucket/raw' (ReadWrite)`.
///
/// It shows the same fields as the `Serialize` output, and nothing sensitive.
impl<A: Access, D> fmt::Display for GcsDocumentRepository<A, D> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (bucket, prefix, _) = self.identity();
        let separator = if prefix.is_empty() { "" } else { "/" };
        write!(
            f,
            "GCS repository at 'gs://{bucket}{separator}{prefix}' ({})",
            A::NAME
        )
    }
}

/// Serializes as `{ "bucket": "bucket", "prefix": "raw", "access": "ReadWrite" }`.
///
/// The output names the repository for logs only. It leaves out the token and the storage URL,
/// and the type has no `Deserialize`.
impl<A: Access, D> Serialize for GcsDocumentRepository<A, D> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let (bucket, prefix, _) = self.identity();
        let mut state = serializer.serialize_struct("GcsDocumentRepository", 3)?;
        state.serialize_field("bucket", bucket)?;
        state.serialize_field("prefix", prefix)?;
        state.serialize_field("access", A::NAME)?;
        state.end()
    }
}

impl<A: Access, D> GcsDocumentRepository<A, D> {
    /// Returns a repository that reads the documents of this one, in the same bucket and under
    /// the same prefix. It shares the client.
    #[must_use]
    pub fn reader(&self) -> GcsDocumentRepository<Read, D> {
        GcsDocumentRepository::new(self.client.clone(), &self.prefix, Read)
    }

    /// Creates a [`GcsDocumentRepository`] that stores its documents in the bucket of the client,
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
// `D: 'static` lets `persist` move the record to the blocking thread pool for the hash.
impl<A: CanWrite, D: Document + 'static> WriteRepository for GcsDocumentRepository<A, D> {
    type Record = D;

    /// Uploads a document and its metadata, and replaces the objects of the key if they exist.
    ///
    /// Checks the record before it sends a request, as
    /// [`FilesystemRepository`](crate::implementations::repository::filesystem::FilesystemRepository)
    /// does. Then `persist` downloads the stored metadata. It uploads nothing if the stored
    /// metadata equals the new metadata outside the run fields, holds every run field, and the
    /// stored document matches the digest of the new bytes. The stored run fields then stay.
    ///
    /// # Errors
    ///
    /// Returns a [`WriteError::FailedIntegrityCheck`] that names the mismatch if the bytes have
    /// another size or digest than the record's metadata names. The write sends no request.
    ///
    /// Returns a [`WriteError::Backend`]:
    /// - with [`BackendError::FailedOperation`] if the key ends in the metadata suffix, or the
    ///   record's metadata holds another document type or document type version than `D`. The
    ///   write sends no request.
    /// - with the error of [`GcsClient::replace`] if an upload fails.
    async fn persist(&self, record: D) -> Result<(), WriteError> {
        let metadata = self
            .prepare_metadata(&record)
            .map_err(WriteError::Backend)?;
        let (found_digest, RecordBytes(record)) =
            Sha256Digest::of_owned_async(RecordBytes(record)).await;
        check_content(record.bytes(), found_digest, record.metadata())
            .map_err(|reason| WriteError::failed_integrity_check(reason.to_string()))?;
        let digest = record.metadata().sha256().clone();
        let key = record.key().clone();
        let bytes = Bytes::copy_from_slice(record.bytes());
        // The record holds a second copy of the bytes. Dropping it keeps one copy during the
        // uploads.
        drop(record);
        self.write_objects(&key, metadata, bytes, &digest)
            .await
            .map_err(WriteError::Backend)
    }
}

impl<A: CanWrite, D: Document> GcsDocumentRepository<A, D> {
    /// Checks the record's key and document type, then serializes its metadata as the filesystem
    /// backend does.
    fn prepare_metadata(&self, record: &D) -> Result<Vec<u8>, BackendError> {
        self.check_key(record.key())?;
        let metadata_name = self.metadata_name(record.key());
        let metadata = record.metadata();
        let stored = StoredDocumentType {
            document_type: metadata.document_type().to_owned(),
            document_type_version: metadata.document_type_version(),
        };
        check_stored_document_type::<D>(stored)
            .map_err(|reason| failed(&reason, &metadata_name))?;
        serde_json::to_vec_pretty(metadata).map_err(|_| {
            failed(
                &FailedFilesystemOperationReason::UnserializableMetadata,
                &metadata_name,
            )
        })
    }
}

impl<A: CanWrite, D> GcsDocumentRepository<A, D> {
    /// Uploads the metadata, then the document, unless the stored pair matches the new pair.
    async fn write_objects(
        &self,
        key: &DocumentKey,
        metadata: Vec<u8>,
        bytes: Bytes,
        digest: &Sha256Digest,
    ) -> Result<(), BackendError> {
        let metadata_name = self.metadata_name(key);
        let document_name = self.object_name(key);
        if self
            .stored_pair_matches(&metadata_name, &metadata, &document_name, digest)
            .await
        {
            return Ok(());
        }
        self.client
            .replace(&metadata_name, Bytes::from(metadata))
            .await?;
        self.client.replace(&document_name, bytes).await?;
        Ok(())
    }

    /// Returns `true` if the stored metadata matches the new metadata outside the run fields, and
    /// the stored document matches the digest.
    ///
    /// Returns `false` if an object is missing or a download fails, so the write uploads both.
    async fn stored_pair_matches(
        &self,
        metadata_name: &str,
        metadata: &[u8],
        document_name: &str,
        digest: &Sha256Digest,
    ) -> bool {
        let Ok(Some(stored_json)) = self.client.download(metadata_name).await else {
            return false;
        };
        if !metadata_matches(&stored_json, metadata) {
            return false;
        }
        let Ok(Some(document)) = self.client.download(document_name).await else {
            return false;
        };
        let (found_digest, _) = Sha256Digest::of_owned_async(document).await;
        found_digest == *digest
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

impl<A: CanRead, D: Document> ListRepository for GcsDocumentRepository<A, D>
where
    D::Context: Send,
{
    type Key = DocumentKey;
    type Entry = ListedDocument<D::Context>;
    type Filter = KeyPrefix;

    /// Lists the key of each document under the prefix that has a document object and a metadata
    /// object.
    ///
    /// Reads no object, so it yields the keys of every document type under the prefix. A key
    /// comes out sorted by the bytes of the key text, each key once, as
    /// [`FilesystemRepository`](crate::implementations::repository::filesystem::FilesystemRepository)
    /// lists it. It skips a document without metadata, and metadata without its document. If the
    /// filter carries a cursor, it yields only the keys that sort after it.
    ///
    /// # Errors
    ///
    /// Yields a [`ReadError::Backend`] item:
    /// - with the error of [`GcsClient::list_page`]. The stream ends after it.
    /// - for a metadata object whose key text forms no [`DocumentKey`], or is not the canonical
    ///   text of its key. The stream continues after it.
    fn list_keys(&self, filter: KeyPrefix) -> BoxStream<'_, Result<DocumentKey, ReadError>> {
        Box::pin(ListedPairs::new(
            &self.client,
            &self.prefix,
            &filter,
            |pair| matches!(pair.document, StoredDocument::Present { .. }),
        ))
        .map_keys()
    }

    /// Lists each document of type `D` under the prefix, with its metadata.
    ///
    /// Downloads the metadata object of each key. It never downloads a document. The size comes
    /// from the listing, and [`ListedDocument::metadata_modified_at`] is the `updated` time of the
    /// metadata object. It yields metadata without its document as [`StoredDocument::Missing`]. It
    /// skips metadata of another document type. It downloads a fixed number of metadata objects at
    /// once, and yields the entries in the order of [`list_keys`](ListRepository::list_keys).
    ///
    /// # Errors
    ///
    /// Yields a [`ReadError::Backend`] item for each error of
    /// [`list_keys`](ListRepository::list_keys), and for a document whose metadata:
    /// - holds the document type of `D` with another document type version.
    /// - holds no valid metadata.
    /// - fails its download, or no longer exists.
    ///
    /// The stream continues after an error item about one document.
    fn list(&self, filter: KeyPrefix) -> BoxStream<'_, Result<Self::Entry, ReadError>> {
        let pairs = ListedPairs::new(&self.client, &self.prefix, &filter, |_| true);
        Box::pin(OrderedReads::new(Box::pin(pairs), move |pair| {
            Box::pin(async move {
                self.read_listed_document(pair)
                    .await
                    .map_err(ReadError::Backend)
                    .transpose()
            })
        }))
    }
}

impl<A: CanRead, D: Document> GcsDocumentRepository<A, D> {
    /// Downloads the metadata of a listed key. Returns `None` for metadata of another document
    /// type.
    async fn read_listed_document(
        &self,
        pair: ListedPair,
    ) -> Result<Option<ListedDocument<D::Context>>, BackendError> {
        let metadata_name = self.metadata_name(&pair.key);
        let metadata_json = self.client.download(&metadata_name).await?.ok_or_else(|| {
            failed(
                &FailedFilesystemOperationReason::MissingMetadataFile,
                &metadata_name,
            )
        })?;
        let on_metadata = |reason| failed(&reason, &metadata_name);
        let stored: StoredDocumentType =
            parse_metadata_json(&metadata_json).map_err(on_metadata)?;
        if stored.document_type != D::DOCUMENT_TYPE.to_string() {
            return Ok(None);
        }
        check_stored_document_type::<D>(stored).map_err(on_metadata)?;
        let metadata = parse_metadata_json(&metadata_json).map_err(on_metadata)?;
        Ok(Some(ListedDocument::new(
            pair.key,
            metadata,
            pair.metadata_updated_at,
            pair.document,
        )))
    }
}

/// One key of a listing that has a metadata object: what the listing found for its document, and
/// the `updated` time of its metadata object.
struct ListedPair {
    key: DocumentKey,
    document: StoredDocument,
    metadata_updated_at: Timestamp,
}

/// What the listing found so far for one key text.
#[derive(Clone, Copy, Default)]
struct FoundObjects {
    document_size: Option<u64>,
    metadata_updated_at: Option<Timestamp>,
}

/// A future that reads one page of a listing.
type PageRead<'a> = Pin<Box<dyn Future<Output = Result<ObjectPage, BackendError>> + Send + 'a>>;

/// The keys of a listing that have a metadata object, in the order of their key text.
///
/// GCS lists the names in byte order. The metadata name of a key is the key text with
/// [`METADATA_SUFFIX`] appended, so it can come after names that sort after the key. The stream
/// holds each key until no later name can add to it or sort before it.
struct ListedPairs<'a> {
    client: &'a GcsClient,
    repository_prefix: String,
    listing_prefix: String,
    cursor: Option<String>,
    next_page_token: Option<String>,
    page_read: Option<PageRead<'a>>,
    is_last_page: bool,
    found: BTreeMap<String, FoundObjects>,
    ready: VecDeque<Result<ListedPair, ReadError>>,
    keep: fn(&ListedPair) -> bool,
}

impl<'a> ListedPairs<'a> {
    /// Starts a listing of the keys under the filter. A filter with a directory lists the names
    /// that start with the repository prefix, the directory, and a `/`.
    fn new(
        client: &'a GcsClient,
        repository_prefix: &str,
        filter: &KeyPrefix,
        keep: fn(&ListedPair) -> bool,
    ) -> Self {
        let directory = key_text(filter.as_path());
        let listing_prefix = if directory.is_empty() {
            repository_prefix.to_owned()
        } else {
            format!("{repository_prefix}{directory}/")
        };
        Self {
            client,
            repository_prefix: repository_prefix.to_owned(),
            listing_prefix,
            cursor: filter.start_after().map(|key| key_text(key.as_path())),
            next_page_token: None,
            page_read: None,
            is_last_page: false,
            found: BTreeMap::new(),
            ready: VecDeque::new(),
            keep,
        }
    }

    /// Yields only the keys of the pairs.
    fn map_keys(self: Pin<Box<Self>>) -> BoxStream<'a, Result<DocumentKey, ReadError>> {
        Box::pin(PairKeys(self))
    }

    /// Returns the read of the next page, which starts at the name of the cursor.
    fn read_next_page(&self) -> PageRead<'a> {
        let client = self.client;
        let prefix = self.listing_prefix.clone();
        let start_offset = self
            .cursor
            .as_ref()
            .map(|cursor| format!("{}{cursor}", self.repository_prefix));
        let page_token = self.next_page_token.clone();
        Box::pin(async move {
            client
                .list_page(&prefix, start_offset.as_deref(), page_token.as_deref())
                .await
        })
    }

    /// Records one listed object, then releases each key that no later name can change.
    fn add(&mut self, object: &ListedObject) {
        let text = object
            .name
            .strip_prefix(&self.repository_prefix)
            .unwrap_or(&object.name)
            .to_owned();
        match text.strip_suffix(METADATA_SUFFIX) {
            Some(key_text) => {
                self.found
                    .entry(key_text.to_owned())
                    .or_default()
                    .metadata_updated_at = Some(object.updated_at);
            }
            None => {
                self.found.entry(text.clone()).or_default().document_size =
                    Some(object.size_in_bytes);
            }
        }
        let directory_length = self.listing_prefix.len() - self.repository_prefix.len();
        self.release_below(lowest_open_key(&text, directory_length).to_owned().as_str());
    }

    /// Moves each found key that sorts before the bound into the ready queue.
    fn release_below(&mut self, bound: &str) {
        while let Some(entry) = self.found.first_entry() {
            if entry.key().as_str() >= bound {
                return;
            }
            let (text, found) = entry.remove_entry();
            if let Some(pair) = self.pair(&text, found) {
                self.ready.push_back(pair);
            }
        }
    }

    /// Moves every found key into the ready queue. At the end of the listing, no later name can
    /// change a key.
    fn release_all(&mut self) {
        while let Some((text, found)) = self.found.pop_first() {
            if let Some(pair) = self.pair(&text, found) {
                self.ready.push_back(pair);
            }
        }
    }

    /// Returns the pair of a released key, or `None` for a key to skip: one without metadata, at
    /// or before the cursor, or that the filter of the stream drops.
    fn pair(&self, text: &str, found: FoundObjects) -> Option<Result<ListedPair, ReadError>> {
        let metadata_updated_at = found.metadata_updated_at?;
        if self.cursor.as_deref().is_some_and(|cursor| text <= cursor) {
            return None;
        }
        let key = match DocumentKey::new(text) {
            Ok(key) if key_text(key.as_path()) == text => key,
            Ok(_) => return Some(Err(invalid_key_text(text, "the text is not canonical"))),
            Err(error) => return Some(Err(invalid_key_text(text, &error.to_string()))),
        };
        let document = found
            .document_size
            .map_or(StoredDocument::Missing, |size_in_bytes| {
                StoredDocument::Present { size_in_bytes }
            });
        let pair = ListedPair {
            key,
            document,
            metadata_updated_at,
        };
        (self.keep)(&pair).then_some(Ok(pair))
    }
}

impl Stream for ListedPairs<'_> {
    type Item = Result<ListedPair, ReadError>;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let this = self.get_mut();
        loop {
            if let Some(item) = this.ready.pop_front() {
                return Poll::Ready(Some(item));
            }
            if this.is_last_page {
                if this.found.is_empty() {
                    return Poll::Ready(None);
                }
                this.release_all();
                continue;
            }
            if this.page_read.is_none() {
                this.page_read = Some(this.read_next_page());
            }
            let page_read = this
                .page_read
                .as_mut()
                .expect("Given a page read set just above, the stream should always hold it");
            let page = ready!(page_read.as_mut().poll(cx));
            this.page_read = None;
            match page {
                Ok(page) => {
                    this.is_last_page = page.next_page_token.is_none();
                    this.next_page_token = page.next_page_token;
                    for object in &page.objects {
                        this.add(object);
                    }
                }
                Err(error) => {
                    this.is_last_page = true;
                    this.found.clear();
                    return Poll::Ready(Some(Err(ReadError::Backend(error))));
                }
            }
        }
    }
}

/// The keys of the pairs of a listing.
struct PairKeys<'a>(Pin<Box<ListedPairs<'a>>>);

impl Stream for PairKeys<'_> {
    type Item = Result<DocumentKey, ReadError>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.0
            .as_mut()
            .poll_next(cx)
            .map(|item| item.map(|pair| pair.map(|pair| pair.key)))
    }
}

/// Returns the lowest key text that a name after `name` in byte order can still add to.
///
/// A later name adds its own text as a key, which sorts after `name`, or a metadata name adds its
/// text without [`METADATA_SUFFIX`]. That text sorts before `name` only if it is a proper prefix
/// `P` of `name` with `P` + [`METADATA_SUFFIX`] after `name`. The shortest such prefix is the
/// lowest.
///
/// Every listed name starts with the listing directory, whose key text is `directory_length` bytes
/// long with its `/`. A metadata name holds no `/` after its key, so its key holds the whole
/// directory. So a prefix shorter than the directory cannot be a key.
fn lowest_open_key(name: &str, directory_length: usize) -> &str {
    name.char_indices()
        .skip_while(|&(index, _)| index < directory_length)
        .find(|&(index, _)| METADATA_SUFFIX.as_bytes() > &name.as_bytes()[index..])
        .map_or(name, |(index, _)| &name[..index])
}

/// Returns the error of a listed metadata object whose key text names no key.
fn invalid_key_text(text: &str, reason: &str) -> ReadError {
    ReadError::Backend(BackendError::failed_operation(format!(
        "GCS listed the metadata of '{text}', which names no key: {reason}"
    )))
}

/// Returns the [`BackendError::FailedOperation`] of a reason on an object.
fn failed(reason: &FailedFilesystemOperationReason, object_name: &str) -> BackendError {
    BackendError::failed_operation(format!("{reason}, Object: '{object_name}'"))
}

#[cfg(test)]
mod tests {
    use std::future::poll_fn;
    use std::sync::Arc;

    use pretty_assertions::assert_eq;

    use super::*;
    use crate::implementations::repository::filesystem::ReadWrite;
    use crate::tests::fixtures::fake_access_token_source::FakeAccessTokenSource;
    use crate::tests::fixtures::fake_gcs_server::{FakeGcsServer, answer};
    use crate::tests::fixtures::fake_list_repository::collect;
    use crate::tests::fixtures::sample_document::{
        SampleContext, SampleDocument, sample_document, sample_document_holding, sample_metadata,
    };
    use crate::traits::repository::ReadWriteRepository;

    const DOCUMENT_NAME: &str = "raw/sec/companyfacts/CIK0000320193.json";
    const DOCUMENT_LINE: &str = "POST /upload/storage/v1/b/fake-bucket/o?uploadType=media&name=raw%2Fsec%2Fcompanyfacts%2FCIK0000320193.json HTTP/1.1";
    const METADATA_LINE: &str = "POST /upload/storage/v1/b/fake-bucket/o?uploadType=media&name=raw%2Fsec%2Fcompanyfacts%2FCIK0000320193.json.meta.json HTTP/1.1";

    type Store = GcsDocumentRepository<ReadWrite, SampleDocument>;

    fn store_with_prefix(server: &FakeGcsServer, prefix: &str) -> Store {
        let client = GcsClient::new(
            "fake-bucket",
            server.url(),
            Arc::new(FakeAccessTokenSource::valid()),
        )
        .expect("Given the URL of a local server, the client should always build");
        GcsDocumentRepository::new(client, prefix, ReadWrite)
    }

    fn store_of(server: &FakeGcsServer) -> Store {
        store_with_prefix(server, "raw")
    }

    fn created_answer() -> Vec<u8> {
        answer(200, r#"{"generation":"1700"}"#)
    }

    fn request_lines(server: &FakeGcsServer) -> Vec<String> {
        server
            .requests()
            .iter()
            .map(|request| request.request_line().to_owned())
            .collect()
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

    const fn implements_read_write<T: ReadWriteRepository>() {}
    #[test]
    const fn should_implement_read_write_repository_for_gcs_document_repository() {
        implements_read_write::<Store>();
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_gcs_document_repository() {
        implements_auto_traits::<Store>();
    }

    /// A document type with no trait, so the test below holds for every document type.
    struct NoTraits;

    const fn implements_value_traits<
        T: fmt::Debug + fmt::Display + Clone + Eq + Ord + Hash + Unpin + Serialize,
    >() {
    }
    #[test]
    const fn should_implement_value_traits_for_gcs_document_repository() {
        implements_value_traits::<GcsDocumentRepository<ReadWrite, NoTraits>>();
    }

    #[tokio::test]
    async fn should_show_the_bucket_the_prefix_and_the_access_when_formatted() {
        let server = FakeGcsServer::start(vec![]).await;
        let store = store_of(&server);

        let expected_result = "GCS repository at 'gs://fake-bucket/raw' (ReadWrite)";

        let result = store.to_string();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_show_only_the_bucket_when_formatted_with_an_empty_prefix() {
        let server = FakeGcsServer::start(vec![]).await;
        let store = store_with_prefix(&server, "");

        let expected_result = "GCS repository at 'gs://fake-bucket' (ReadWrite)";

        let result = store.to_string();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_serialize_the_bucket_the_prefix_and_the_access_for_a_repository() {
        let server = FakeGcsServer::start(vec![]).await;
        let store = store_of(&server);

        let expected_result = r#"{"bucket":"fake-bucket","prefix":"raw","access":"ReadWrite"}"#;

        let result = serde_json::to_string(&store)
            .expect("Given a repository, serialization should always succeed");

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_be_equal_when_two_repositories_name_the_same_bucket_and_prefix() {
        let server = FakeGcsServer::start(vec![]).await;
        let first = store_with_prefix(&server, "raw");
        let second = store_with_prefix(&server, "/raw/");

        let expected_result = first;

        let result = second;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_not_be_equal_when_two_repositories_name_different_prefixes() {
        let server = FakeGcsServer::start(vec![]).await;
        let first = store_with_prefix(&server, "raw");
        let second = store_with_prefix(&server, "silver");

        let expected_result = false;

        let result = first == second;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_read_under_the_same_prefix_when_reading_through_the_reader() {
        let server = FakeGcsServer::start(vec![answer(404, ""), bucket_answer()]).await;
        let reader = store_of(&server).reader();
        let key = key("sec/a.json");

        let expected_result =
            "GET /storage/v1/b/fake-bucket/o/raw%2Fsec%2Fa.json?alt=media HTTP/1.1";

        let _record = reader.get(key).await;
        let result = server.requests()[0].request_line().to_owned();

        assert_eq!(result, expected_result);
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
    async fn should_upload_the_metadata_then_the_document_when_the_bucket_holds_no_metadata() {
        let server =
            FakeGcsServer::start(vec![answer(404, ""), created_answer(), created_answer()]).await;
        let store = store_of(&server);
        let document = sample_document();

        let expected_result = vec![
            "GET /storage/v1/b/fake-bucket/o/raw%2Fsec%2Fcompanyfacts%2FCIK0000320193.json.meta.json?alt=media HTTP/1.1".to_owned(),
            METADATA_LINE.to_owned(),
            DOCUMENT_LINE.to_owned(),
        ];

        let _outcome = store.persist(document).await;
        let result = request_lines(&server);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_ok_when_both_uploads_succeed() {
        let server =
            FakeGcsServer::start(vec![answer(404, ""), created_answer(), created_answer()]).await;
        let store = store_of(&server);
        let document = sample_document();

        let expected_result = Ok(());

        let result = store.persist(document).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_upload_the_metadata_json_of_the_filesystem_layout_when_persisting() {
        let server =
            FakeGcsServer::start(vec![answer(404, ""), created_answer(), created_answer()]).await;
        let store = store_of(&server);
        let document = sample_document();

        let expected_result = metadata_json_of(&document).into_bytes();

        let _outcome = store.persist(document).await;
        let result = server.requests()[1].body.clone();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_replace_both_objects_when_the_stored_document_differs() {
        let stored = sample_document_holding(b"[1]", "2026-09-21T10:00:00Z");
        let server = FakeGcsServer::start(vec![
            answer(200, &metadata_json_of(&stored)),
            created_answer(),
            created_answer(),
        ])
        .await;
        let store = store_of(&server);
        let document = sample_document_holding(b"[2]", "2026-09-22T10:00:00Z");

        let expected_result = b"[2]".to_vec();

        let _outcome = store.persist(document).await;
        let result = server.requests()[2].body.clone();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_upload_nothing_when_the_stored_pair_differs_only_in_the_run_fields() {
        let stored = sample_document_holding(b"[1]", "2026-09-21T10:00:00Z");
        let server = FakeGcsServer::start(vec![
            answer(200, &metadata_json_of(&stored)),
            answer(200, "[1]"),
        ])
        .await;
        let store = store_of(&server);
        let document = sample_document_holding(b"[1]", "2026-09-22T10:00:00Z");

        let expected_result = 2;

        let _outcome = store.persist(document).await;
        let result = server.requests().len();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_replace_both_objects_when_the_stored_document_does_not_match_its_metadata() {
        let stored = sample_document_holding(b"[1]", "2026-09-21T10:00:00Z");
        let server = FakeGcsServer::start(vec![
            answer(200, &metadata_json_of(&stored)),
            answer(200, "[0]"),
            created_answer(),
            created_answer(),
        ])
        .await;
        let store = store_of(&server);
        let document = sample_document_holding(b"[1]", "2026-09-22T10:00:00Z");

        let expected_result = 4;

        let _outcome = store.persist(document).await;
        let result = server.requests().len();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_the_upload_error_when_gcs_rejects_the_document_upload() {
        let server = FakeGcsServer::start(vec![
            answer(404, ""),
            created_answer(),
            answer(403, "denied"),
        ])
        .await;
        let store = store_of(&server);
        let document = sample_document();

        let expected_result = Err(WriteError::Backend(BackendError::unauthorized_access(
            "GCS answered status 403 to the upload of object 'raw/sec/companyfacts/CIK0000320193.json' in bucket 'fake-bucket', with the body denied",
        )));

        let result = store.persist(document).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_operation_when_persisting_a_key_with_the_metadata_suffix() {
        let server = FakeGcsServer::start(vec![]).await;
        let store = store_of(&server);
        let document = SampleDocument::from_parts(
            key("sec/a.json.meta.json"),
            b"{}".to_vec(),
            sample_metadata(),
        );

        let expected_result = Err(WriteError::Backend(BackendError::failed_operation(
            "Key ends in '.meta.json', the suffix of a metadata file, Object: 'raw/sec/a.json.meta.json'",
        )));

        let result = store.persist(document).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_send_no_request_when_persisting_a_key_with_the_metadata_suffix() {
        let server = FakeGcsServer::start(vec![answer(404, "")]).await;
        let store = store_of(&server);
        let document = SampleDocument::from_parts(
            key("sec/a.json.meta.json"),
            b"{}".to_vec(),
            sample_metadata(),
        );

        let expected_result = 0;

        let _outcome = store.persist(document).await;
        let result = server.requests().len();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_send_no_request_when_the_bytes_do_not_match_the_metadata() {
        let server = FakeGcsServer::start(vec![answer(404, "")]).await;
        let store = store_of(&server);
        let document =
            SampleDocument::from_parts(key("sec/a.json"), b"[]".to_vec(), sample_metadata());

        let expected_result = 0;

        let _outcome = store.persist(document).await;
        let result = server.requests().len();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_upload_both_objects_when_the_stored_metadata_download_fails() {
        let server = FakeGcsServer::start(vec![
            answer(500, "busy"),
            created_answer(),
            created_answer(),
        ])
        .await;
        let store = store_of(&server);
        let document = sample_document();

        let expected_result = vec![
            "GET /storage/v1/b/fake-bucket/o/raw%2Fsec%2Fcompanyfacts%2FCIK0000320193.json.meta.json?alt=media HTTP/1.1".to_owned(),
            METADATA_LINE.to_owned(),
            DOCUMENT_LINE.to_owned(),
        ];

        let _outcome = store.persist(document).await;
        let result = request_lines(&server);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_upload_both_objects_when_the_metadata_matches_and_the_document_is_missing() {
        let stored = sample_document_holding(b"[1]", "2026-09-21T10:00:00Z");
        let server = FakeGcsServer::start(vec![
            answer(200, &metadata_json_of(&stored)),
            answer(404, ""),
            created_answer(),
            created_answer(),
        ])
        .await;
        let store = store_of(&server);
        let document = sample_document_holding(b"[1]", "2026-09-22T10:00:00Z");

        let expected_result = vec![
            "GET /storage/v1/b/fake-bucket/o/raw%2Fsec%2Fcompanyfacts%2FCIK0000320193.json.meta.json?alt=media HTTP/1.1".to_owned(),
            "GET /storage/v1/b/fake-bucket/o/raw%2Fsec%2Fcompanyfacts%2FCIK0000320193.json?alt=media HTTP/1.1".to_owned(),
            METADATA_LINE.to_owned(),
            DOCUMENT_LINE.to_owned(),
        ];

        let _outcome = store.persist(document).await;
        let result = request_lines(&server);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_integrity_check_when_the_bytes_do_not_match_the_metadata() {
        let server = FakeGcsServer::start(vec![]).await;
        let store = store_of(&server);
        let document =
            SampleDocument::from_parts(key("sec/a.json"), b"[]".to_vec(), sample_metadata());

        let expected_result = Err(WriteError::failed_integrity_check(
            "Document has SHA-256 '4f53cda18c2baa0c0354bb5f9a3ecbe5ed12ab4d8e11ba873c2f11161202b945', metadata names '44136fa355b3678a1146ad16f7e8649e94fb4fc21fe77e8310c060f61caaff8a'",
        ));

        let result = store.persist(document).await;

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

    const UPDATED_AT: &str = "2026-12-03T10:00:00Z";

    /// Returns a listing answer with the objects of the names and sizes.
    fn page(objects: &[(&str, u64)], next_page_token: Option<&str>) -> Vec<u8> {
        let items = objects
            .iter()
            .map(|(name, size)| {
                format!(r#"{{"name":"{name}","size":"{size}","updated":"{UPDATED_AT}"}}"#)
            })
            .collect::<Vec<_>>()
            .join(",");
        let token = next_page_token
            .map(|token| format!(r#","nextPageToken":"{token}""#))
            .unwrap_or_default();
        answer(200, &format!(r#"{{"items":[{items}]{token}}}"#))
    }

    fn sec_prefix() -> KeyPrefix {
        KeyPrefix::from(key("sec"))
    }

    #[test]
    fn should_return_the_shortest_prefix_whose_metadata_name_sorts_after_the_name() {
        let name = "sec/a.json.bak";

        let expected_result = "sec/a";

        let result = lowest_open_key(name, 0);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_name_when_no_prefix_can_add_metadata_after_it() {
        let name = "sec/b";

        let expected_result = "sec/b";

        let result = lowest_open_key(name, 0);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_skip_the_prefixes_of_the_listing_directory_when_its_name_holds_a_dash() {
        let name = "sec/daily-index/form.20261203.idx";

        let expected_result = "sec/daily-index/form";

        let result = lowest_open_key(name, "sec/daily-index/".len());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_hold_every_key_when_a_root_name_starts_with_a_dash() {
        let name = "-a";

        let expected_result = "";

        let result = lowest_open_key(name, 0);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_hold_the_keys_under_the_listing_directory_when_a_name_below_it_starts_with_a_dash() {
        let name = "sec/daily-index/-a";

        let expected_result = "sec/daily-index/";

        let result = lowest_open_key(name, "sec/daily-index/".len());

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_yield_the_first_key_before_reading_the_next_page_when_the_directory_holds_a_dash()
     {
        let server = FakeGcsServer::start(vec![
            page(
                &[
                    ("raw/sec/daily-index/a.idx", 2),
                    ("raw/sec/daily-index/a.idx.meta.json", 9),
                    ("raw/sec/daily-index/b.idx", 2),
                ],
                Some("page-2"),
            ),
            page(&[("raw/sec/daily-index/b.idx.meta.json", 9)], None),
        ])
        .await;
        let store = store_of(&server);
        let filter = KeyPrefix::from(key("sec/daily-index"));
        let mut keys = store.list_keys(filter);

        let expected_result = 1;

        let _first = poll_fn(|context| keys.as_mut().poll_next(context)).await;
        let result = server.requests().len();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_yield_an_error_and_continue_when_a_listed_metadata_name_is_not_canonical() {
        let server = FakeGcsServer::start(vec![page(
            &[
                ("raw/sec//a.json.meta.json", 9),
                ("raw/sec/b.json", 2),
                ("raw/sec/b.json.meta.json", 9),
            ],
            None,
        )])
        .await;
        let store = store_of(&server);
        let filter = sec_prefix();

        let expected_result = vec![
            Err(ReadError::Backend(BackendError::failed_operation(
                "GCS listed the metadata of 'sec//a.json', which names no key: the text is not canonical",
            ))),
            Ok(key("sec/b.json")),
        ];

        let result = collect(store.list_keys(filter)).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_yield_the_key_error_when_a_listed_metadata_name_forms_no_key() {
        let server = FakeGcsServer::start(vec![page(&[("raw/sec/a:b.meta.json", 9)], None)]).await;
        let store = store_of(&server);
        let filter = sec_prefix();

        let expected_result = vec![Err(ReadError::Backend(BackendError::failed_operation(
            "GCS listed the metadata of 'sec/a:b', which names no key: [ContainsNonPortableComponent] Document key 'sec/a:b' contains a component with '\\' or ':'",
        )))];

        let result = collect(store.list_keys(filter)).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_list_the_keys_with_both_objects_in_key_order_when_names_sit_between_a_pair() {
        let server = FakeGcsServer::start(vec![page(
            &[
                ("raw/sec/a.json", 2),
                ("raw/sec/a.json.bak", 2),
                ("raw/sec/a.json.bak.meta.json", 9),
                ("raw/sec/a.json.meta.json", 9),
                ("raw/sec/b.json", 2),
                ("raw/sec/b.json.meta.json", 9),
            ],
            None,
        )])
        .await;
        let store = store_of(&server);
        let filter = sec_prefix();

        let expected_result = vec![
            Ok(key("sec/a.json")),
            Ok(key("sec/a.json.bak")),
            Ok(key("sec/b.json")),
        ];

        let result = collect(store.list_keys(filter)).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_skip_a_document_without_metadata_and_metadata_without_its_document() {
        let server = FakeGcsServer::start(vec![page(
            &[
                ("raw/sec/a.json", 2),
                ("raw/sec/b.json.meta.json", 9),
                ("raw/sec/c.json", 2),
                ("raw/sec/c.json.meta.json", 9),
            ],
            None,
        )])
        .await;
        let store = store_of(&server);
        let filter = sec_prefix();

        let expected_result = vec![Ok(key("sec/c.json"))];

        let result = collect(store.list_keys(filter)).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_pair_a_document_with_its_metadata_on_the_next_page() {
        let server = FakeGcsServer::start(vec![
            page(&[("raw/sec/a.json", 2)], Some("page-2")),
            page(&[("raw/sec/a.json.meta.json", 9)], None),
        ])
        .await;
        let store = store_of(&server);
        let filter = sec_prefix();

        let expected_result = vec![Ok(key("sec/a.json"))];

        let result = collect(store.list_keys(filter)).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_start_the_listing_at_the_object_of_the_cursor() {
        let server = FakeGcsServer::start(vec![page(&[], None)]).await;
        let store = store_of(&server);
        let filter = sec_prefix().starting_after(key("sec/a.json"));

        let expected_result = "GET /storage/v1/b/fake-bucket/o?prefix=raw%2Fsec%2F&fields=items%28name%2Csize%2Cupdated%29%2CnextPageToken&startOffset=raw%2Fsec%2Fa.json HTTP/1.1";

        let _keys = collect(store.list_keys(filter)).await;
        let result = server.requests()[0].request_line().to_owned();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_skip_the_key_of_the_cursor_when_listing() {
        let server = FakeGcsServer::start(vec![page(
            &[
                ("raw/sec/a.json", 2),
                ("raw/sec/a.json.meta.json", 9),
                ("raw/sec/b.json", 2),
                ("raw/sec/b.json.meta.json", 9),
            ],
            None,
        )])
        .await;
        let store = store_of(&server);
        let filter = sec_prefix().starting_after(key("sec/a.json"));

        let expected_result = vec![Ok(key("sec/b.json"))];

        let result = collect(store.list_keys(filter)).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_yield_one_error_and_end_when_gcs_answers_503_to_a_page() {
        let server = FakeGcsServer::start(vec![
            page(&[("raw/sec/a.json", 2)], Some("page-2")),
            answer(503, "busy"),
        ])
        .await;
        let store = store_of(&server);
        let filter = sec_prefix();

        let expected_result = vec![Err(ReadError::Backend(BackendError::failed_operation(
            "GCS answered status 503 to the listing of prefix 'raw/sec/' in bucket 'fake-bucket', with the body busy",
        )))];

        let result = collect(store.list_keys(filter)).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_list_the_metadata_the_document_size_and_the_update_time() {
        let document = sample_document();
        let server = FakeGcsServer::start(vec![
            page(
                &[
                    (DOCUMENT_NAME, 2),
                    (&format!("{DOCUMENT_NAME}.meta.json"), 9),
                ],
                None,
            ),
            answer(200, &metadata_json_of(&document)),
        ])
        .await;
        let store = store_of(&server);
        let filter = KeyPrefix::root();

        let expected_result = vec![Ok(ListedDocument::new(
            document.key().clone(),
            document.metadata().clone(),
            UPDATED_AT
                .parse()
                .expect("Given a hardcoded RFC 3339 time, the parse should always succeed"),
            StoredDocument::Present { size_in_bytes: 2 },
        ))];

        let result = collect(store.list(filter)).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_list_metadata_without_its_document_as_missing() {
        let document = sample_document();
        let server = FakeGcsServer::start(vec![
            page(&[(&format!("{DOCUMENT_NAME}.meta.json"), 9)], None),
            answer(200, &metadata_json_of(&document)),
        ])
        .await;
        let store = store_of(&server);
        let filter = KeyPrefix::root();

        let expected_result = vec![StoredDocument::Missing];

        let result = collect(store.list(filter))
            .await
            .into_iter()
            .map(|entry| {
                entry
                    .expect("Given valid metadata of the sample type, the entry should always list")
                    .document()
            })
            .collect::<Vec<_>>();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_skip_metadata_of_another_document_type_when_listing() {
        let server = FakeGcsServer::start(vec![
            page(
                &[
                    (DOCUMENT_NAME, 2),
                    (&format!("{DOCUMENT_NAME}.meta.json"), 9),
                ],
                None,
            ),
            answer(
                200,
                r#"{"document_type":"other","document_type_version":1}"#,
            ),
        ])
        .await;
        let store = store_of(&server);
        let filter = KeyPrefix::root();

        let expected_result: Vec<Result<ListedDocument<SampleContext>, ReadError>> = vec![];

        let result = collect(store.list(filter)).await;

        assert_eq!(result, expected_result);
    }
}

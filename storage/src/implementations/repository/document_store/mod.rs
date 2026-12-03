//! # Document Store
//!
//! Provides [`DocumentStore`], a store of documents on the filesystem or in a GCS bucket. The
//! caller picks the backend once, when it builds the store, and the rest of the code names one
//! type for both. Only the feature `gcs` compiles this module.
//!
//! ## Usage
//!
//! ```rust
//! use storage::implementations::repository::document_store::DocumentStore;
//! use storage::implementations::repository::filesystem::FilesystemRepository;
//! # use std::fmt;
//! #
//! # use serde::{Deserialize, Serialize};
//! # use storage::implementations::repository::filesystem::{
//! #     Document, DocumentKey, DocumentMetadata,
//! # };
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
//! let writer: DocumentStore<_, Summary> = FilesystemRepository::builder()
//!     .writer()
//!     .document_type::<Summary>()
//!     .root("/data/arkad")
//!     .build()
//!     .into();
//! let reader = writer.reader();
//!
//! let expected_result = "Filesystem repository at '/data/arkad' (Read)";
//!
//! let result = reader.to_string();
//!
//! assert_eq!(result, expected_result);
//! ```

use std::fmt;

use async_trait::async_trait;
use futures_core::stream::BoxStream;
use serde::{Serialize, Serializer};

use crate::error::{ReadError, WriteError};
use crate::implementations::repository::filesystem::traits::access::{
    Access, CanRead, CanWrite, Read,
};
use crate::implementations::repository::filesystem::{
    Document, DocumentKey, FilesystemRepository, KeyPrefix, ListedDocument,
};
use crate::implementations::repository::gcs_document::GcsDocumentRepository;
use crate::traits::repository::{ListRepository, ReadRepository, WriteRepository};

/// Stores documents of one [`Document`] type `D` on the filesystem or in a GCS bucket, with the
/// access the marker `A` allows.
///
/// Each variant holds the repository of its backend, and each method calls the method of that
/// repository. Both backends map a key to the same relative path.
///
/// The store implements `Debug`, `Display`, `Clone`, `PartialEq`, `Eq`, `PartialOrd`, `Ord`,
/// `Hash`, and `Serialize` for every document type `D`. A filesystem store sorts before a GCS
/// store.
// The value traits are written by hand. A derive would require `D` to implement each of them,
// although the store holds no `D`.
pub enum DocumentStore<A, D> {
    /// A store of files under a root directory.
    Filesystem(FilesystemRepository<A, D>),
    /// A store of objects in a GCS bucket, under a prefix.
    Gcs(GcsDocumentRepository<A, D>),
}

impl<A: Access, D: Document> DocumentStore<A, D> {
    /// Returns a store that reads the documents of this one, on the same backend and at the same
    /// location.
    #[must_use]
    pub fn reader(&self) -> DocumentStore<Read, D> {
        match self {
            Self::Filesystem(store) => DocumentStore::Filesystem(
                FilesystemRepository::builder()
                    .reader()
                    .document_type::<D>()
                    .root(store.root())
                    .build(),
            ),
            Self::Gcs(store) => DocumentStore::Gcs(store.reader()),
        }
    }
}

impl<A, D> From<FilesystemRepository<A, D>> for DocumentStore<A, D> {
    fn from(store: FilesystemRepository<A, D>) -> Self {
        Self::Filesystem(store)
    }
}

impl<A, D> From<GcsDocumentRepository<A, D>> for DocumentStore<A, D> {
    fn from(store: GcsDocumentRepository<A, D>) -> Self {
        Self::Gcs(store)
    }
}

impl<A: fmt::Debug, D> fmt::Debug for DocumentStore<A, D> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Filesystem(store) => f.debug_tuple("Filesystem").field(store).finish(),
            Self::Gcs(store) => f.debug_tuple("Gcs").field(store).finish(),
        }
    }
}

impl<A: Clone, D> Clone for DocumentStore<A, D> {
    fn clone(&self) -> Self {
        match self {
            Self::Filesystem(store) => Self::Filesystem(store.clone()),
            Self::Gcs(store) => Self::Gcs(store.clone()),
        }
    }
}

impl<A: PartialEq, D> PartialEq for DocumentStore<A, D> {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Filesystem(first), Self::Filesystem(second)) => first == second,
            (Self::Gcs(first), Self::Gcs(second)) => first == second,
            (Self::Filesystem(_), Self::Gcs(_)) | (Self::Gcs(_), Self::Filesystem(_)) => false,
        }
    }
}

impl<A: Eq, D> Eq for DocumentStore<A, D> {}

impl<A: PartialOrd, D> PartialOrd for DocumentStore<A, D> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        match (self, other) {
            (Self::Filesystem(first), Self::Filesystem(second)) => first.partial_cmp(second),
            (Self::Gcs(first), Self::Gcs(second)) => first.partial_cmp(second),
            (Self::Filesystem(_), Self::Gcs(_)) => Some(std::cmp::Ordering::Less),
            (Self::Gcs(_), Self::Filesystem(_)) => Some(std::cmp::Ordering::Greater),
        }
    }
}

impl<A: Ord, D> Ord for DocumentStore<A, D> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        match (self, other) {
            (Self::Filesystem(first), Self::Filesystem(second)) => first.cmp(second),
            (Self::Gcs(first), Self::Gcs(second)) => first.cmp(second),
            (Self::Filesystem(_), Self::Gcs(_)) => std::cmp::Ordering::Less,
            (Self::Gcs(_), Self::Filesystem(_)) => std::cmp::Ordering::Greater,
        }
    }
}

impl<A: std::hash::Hash, D> std::hash::Hash for DocumentStore<A, D> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::mem::discriminant(self).hash(state);
        match self {
            Self::Filesystem(store) => store.hash(state),
            Self::Gcs(store) => store.hash(state),
        }
    }
}

/// Formats as the repository of the backend does.
impl<A: Access, D> fmt::Display for DocumentStore<A, D> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Filesystem(store) => store.fmt(f),
            Self::Gcs(store) => store.fmt(f),
        }
    }
}

/// Serializes as the repository of the backend does.
impl<A: Access, D> Serialize for DocumentStore<A, D> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Filesystem(store) => store.serialize(serializer),
            Self::Gcs(store) => store.serialize(serializer),
        }
    }
}

#[async_trait]
impl<A: CanWrite, D: Document + 'static> WriteRepository for DocumentStore<A, D> {
    type Record = D;

    /// Writes the document and its metadata through the repository of the backend.
    ///
    /// # Errors
    ///
    /// Returns the error of
    /// [`FilesystemRepository::persist`](WriteRepository::persist) or
    /// [`GcsDocumentRepository::persist`](WriteRepository::persist).
    async fn persist(&self, record: D) -> Result<(), WriteError> {
        match self {
            Self::Filesystem(store) => store.persist(record).await,
            Self::Gcs(store) => store.persist(record).await,
        }
    }
}

#[async_trait]
impl<A: CanRead, D: Document> ReadRepository for DocumentStore<A, D> {
    type Record = D;
    type Key = DocumentKey;

    /// Reads the document a key names through the repository of the backend.
    ///
    /// # Errors
    ///
    /// Returns the error of [`FilesystemRepository::get`](ReadRepository::get) or
    /// [`GcsDocumentRepository::get`](ReadRepository::get).
    async fn get(&self, key: DocumentKey) -> Result<Option<D>, ReadError> {
        match self {
            Self::Filesystem(store) => store.get(key).await,
            Self::Gcs(store) => store.get(key).await,
        }
    }
}

impl<A: CanRead, D: Document> ListRepository for DocumentStore<A, D>
where
    D::Context: Send,
{
    type Key = DocumentKey;
    type Entry = ListedDocument<D::Context>;
    type Filter = KeyPrefix;

    /// Lists the keys under the prefix through the repository of the backend.
    ///
    /// # Errors
    ///
    /// Yields the error items of the repository of the backend.
    fn list_keys(&self, filter: KeyPrefix) -> BoxStream<'_, Result<DocumentKey, ReadError>> {
        match self {
            Self::Filesystem(store) => store.list_keys(filter),
            Self::Gcs(store) => store.list_keys(filter),
        }
    }

    /// Lists the documents under the prefix through the repository of the backend.
    ///
    /// # Errors
    ///
    /// Yields the error items of the repository of the backend.
    fn list(
        &self,
        filter: KeyPrefix,
    ) -> BoxStream<'_, Result<ListedDocument<D::Context>, ReadError>> {
        match self {
            Self::Filesystem(store) => store.list(filter),
            Self::Gcs(store) => store.list(filter),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use pretty_assertions::assert_eq;
    use tempfile::TempDir;

    use super::*;
    use crate::implementations::repository::filesystem::{ReadWrite, Write};
    use crate::implementations::repository::gcs::GcsClient;
    use crate::tests::fixtures::fake_access_token_source::FakeAccessTokenSource;
    use crate::tests::fixtures::fake_gcs_server::{FakeGcsServer, answer};
    use crate::tests::fixtures::sample_document::{SampleDocument, sample_document};
    use crate::traits::repository::ReadWriteRepository;

    type Store = DocumentStore<ReadWrite, SampleDocument>;

    fn filesystem_store(root: &str) -> Store {
        DocumentStore::Filesystem(
            FilesystemRepository::builder()
                .read_write()
                .document_type::<SampleDocument>()
                .root(root)
                .build(),
        )
    }

    fn gcs_store(server: &FakeGcsServer) -> Store {
        let client = GcsClient::new(
            "fake-bucket",
            server.url(),
            Arc::new(FakeAccessTokenSource::valid()),
        )
        .expect("Given the URL of a local server, the client should always build");
        GcsDocumentRepository::new(client, "raw", ReadWrite).into()
    }

    const fn implements_read_write<T: ReadWriteRepository>() {}
    #[test]
    const fn should_implement_read_write_repository_for_document_store() {
        implements_read_write::<Store>();
    }

    const fn implements_list<T: ListRepository>() {}
    #[test]
    const fn should_implement_list_repository_for_document_store() {
        implements_list::<Store>();
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_document_store() {
        implements_auto_traits::<Store>();
    }

    #[tokio::test]
    async fn should_read_the_written_document_when_the_store_is_on_the_filesystem() {
        let root = TempDir::new().expect("Given a writable temp dir, the root should be created");
        let writer = DocumentStore::<Write, SampleDocument>::Filesystem(
            FilesystemRepository::builder()
                .writer()
                .document_type::<SampleDocument>()
                .root(root.path())
                .build(),
        );
        let document = sample_document();
        let key = document.key().clone();
        writer
            .persist(document.clone())
            .await
            .expect("Given a writable root, the write should always succeed");

        let expected_result = Ok(Some(document));

        let result = writer.reader().get(key).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_send_the_read_to_the_bucket_when_the_store_is_on_gcs() {
        let server = FakeGcsServer::start(vec![answer(404, ""), answer(200, "{}")]).await;
        let store = gcs_store(&server);
        let key = sample_document().key().clone();

        let expected_result = "GET /storage/v1/b/fake-bucket/o/raw%2Fsec%2Fcompanyfacts%2FCIK0000320193.json?alt=media HTTP/1.1";

        let _record = store.reader().get(key).await;
        let result = server.requests()[0].request_line().to_owned();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_not_be_equal_when_the_stores_are_on_different_backends() {
        let server = FakeGcsServer::start(vec![]).await;
        let filesystem = filesystem_store("/data/arkad");
        let gcs = gcs_store(&server);

        let expected_result = false;

        let result = filesystem == gcs;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_sort_a_filesystem_store_before_a_gcs_store() {
        let server = FakeGcsServer::start(vec![]).await;
        let mut stores = vec![gcs_store(&server), filesystem_store("/data/arkad")];

        let expected_result = vec![filesystem_store("/data/arkad"), gcs_store(&server)];

        stores.sort();
        let result = stores;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_format_as_the_repository_of_the_backend() {
        let server = FakeGcsServer::start(vec![]).await;
        let store = gcs_store(&server);

        let expected_result = "GCS repository at 'gs://fake-bucket/raw' (ReadWrite)";

        let result = store.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_serialize_as_the_repository_of_the_backend() {
        let store = filesystem_store("/data/arkad");

        let expected_result = r#"{"root":"/data/arkad","access":"ReadWrite"}"#;

        let result = serde_json::to_string(&store)
            .expect("Given a store, serialization should always succeed");

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_serialize_as_the_gcs_repository_when_the_store_is_on_gcs() {
        let server = FakeGcsServer::start(vec![]).await;
        let store = gcs_store(&server);

        let expected_result = r#"{"bucket":"fake-bucket","prefix":"raw","access":"ReadWrite"}"#;

        let result = serde_json::to_string(&store)
            .expect("Given a store, serialization should always succeed");

        assert_eq!(result, expected_result);
    }
}

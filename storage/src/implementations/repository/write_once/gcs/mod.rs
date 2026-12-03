//! # Write-Once GCS Repository
//!
//! Provides [`WriteOnceGcsRepository`], which stores each blob once as an object of a GCS bucket.
//! Only the feature `gcs` compiles this module.
//!
//! ## Usage
//!
//! ```rust,no_run
//! use std::sync::Arc;
//!
//! use storage::implementations::repository::filesystem::DocumentKey;
//! use storage::implementations::repository::gcs::constants::{
//!     GCS_STORAGE_URL, METADATA_SERVER_URL,
//! };
//! use storage::implementations::repository::gcs::{GcsClient, MetadataToken, Url};
//! use storage::implementations::repository::write_once::{Blob, WriteOnceGcsRepository};
//! use storage::WriteRepository;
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
//! let store = WriteOnceGcsRepository::new(client);
//! let key = DocumentKey::new("notes/part-0.parquet")
//!     .expect("Given a valid hardcoded relative path, the key should always build");
//!
//! store
//!     .persist(Blob::new(key, b"PAR1".as_slice()))
//!     .await
//!     .expect("Given a run on Cloud Run with write access, the first write should always succeed");
//! # }
//! ```

use std::collections::VecDeque;
use std::pin::Pin;
use std::task::{Context, Poll, ready};

use async_trait::async_trait;
use futures_core::stream::{BoxStream, Stream};

use super::{Blob, ListedBlob};
use crate::error::{BackendError, ReadError, WriteError};
use crate::implementations::repository::filesystem::implementations::key_walk::key_text;
use crate::implementations::repository::filesystem::{DocumentKey, KeyPrefix};
use crate::implementations::repository::gcs::{GcsClient, ListedObject, ObjectPage, UploadOutcome};
use crate::traits::repository::{ListRepository, ReadRepository, WriteRepository};

/// Stores blobs as objects of one GCS bucket, and writes each blob once.
///
/// The name of the object of a blob is the text of its [`DocumentKey`], with `/` between the
/// components. `persist` uploads with `ifGenerationMatch=0`, so GCS creates the object only if
/// the bucket holds no object of the name. The upload sends the CRC32C of the bytes, so GCS
/// rejects bytes that changed on the way. `get` reads a whole object, and [`ListRepository`]
/// lists the blobs under a [`KeyPrefix`], one page of GCS at a time.
#[derive(Debug)]
pub struct WriteOnceGcsRepository {
    client: GcsClient,
}

impl WriteOnceGcsRepository {
    /// Creates a [`WriteOnceGcsRepository`] that stores its blobs in the bucket of the client.
    #[must_use]
    pub const fn new(client: GcsClient) -> Self {
        Self { client }
    }
}

#[async_trait]
impl WriteRepository for WriteOnceGcsRepository {
    type Record = Blob;

    /// Uploads the blob if the bucket holds no object at its key.
    ///
    /// # Errors
    ///
    /// Returns:
    /// - [`WriteError::ConflictingWrite`] if an object exists at the key. The write changes
    ///   nothing.
    /// - [`WriteError::Backend`] with the error of [`GcsClient::upload`], for example if GCS
    ///   rejects the CRC32C of the bytes.
    async fn persist(&self, record: Blob) -> Result<(), WriteError> {
        let name = key_text(record.key.as_path());
        match self.client.upload(&name, record.bytes, 0).await {
            Ok(UploadOutcome::Created { .. }) => Ok(()),
            Ok(UploadOutcome::PreconditionFailed) => Err(WriteError::conflicting_write(format!(
                "Blob '{name}' exists"
            ))),
            Err(error) => Err(WriteError::Backend(error)),
        }
    }
}

#[async_trait]
impl ReadRepository for WriteOnceGcsRepository {
    type Record = Blob;
    type Key = DocumentKey;

    /// Reads the whole object at the key. Returns `Ok(None)` if no object exists there.
    ///
    /// # Errors
    ///
    /// Returns [`ReadError::Backend`] with the error of [`GcsClient::download`].
    async fn get(&self, key: DocumentKey) -> Result<Option<Blob>, ReadError> {
        let name = key_text(key.as_path());
        match self.client.download(&name).await {
            Ok(bytes) => Ok(bytes.map(|bytes| Blob::new(key, bytes))),
            Err(error) => Err(ReadError::Backend(error)),
        }
    }
}

impl ListRepository for WriteOnceGcsRepository {
    type Key = DocumentKey;
    type Entry = ListedBlob;
    type Filter = KeyPrefix;

    /// Lists the key of each object under the prefix, sorted by the bytes of the key text.
    ///
    /// If the filter carries a cursor, the listing asks GCS to start at the cursor, and skips the
    /// key equal to the cursor.
    ///
    /// # Errors
    ///
    /// Yields a [`ReadError::Backend`] item:
    /// - with the error of [`GcsClient::list_page`]. The stream ends after it.
    /// - for an object whose name forms no [`DocumentKey`], such as `a:b`, or is not the
    ///   canonical text of its key, such as `a//b` or `a/`. The stream continues after it.
    fn list_keys(&self, filter: KeyPrefix) -> BoxStream<'_, Result<DocumentKey, ReadError>> {
        Box::pin(ListedObjects::new(&self.client, &filter, |blob| blob.key))
    }

    /// Lists each object under the prefix with its size, in the order of
    /// [`list_keys`](ListRepository::list_keys). Reads no bytes of an object.
    ///
    /// # Errors
    ///
    /// Yields the [`ReadError::Backend`] items of [`list_keys`](ListRepository::list_keys).
    fn list(&self, filter: KeyPrefix) -> BoxStream<'_, Result<ListedBlob, ReadError>> {
        Box::pin(ListedObjects::new(&self.client, &filter, |blob| blob))
    }
}

/// A future that reads one page of a listing.
type PageRead<'a> = Pin<Box<dyn Future<Output = Result<ObjectPage, BackendError>> + Send + 'a>>;

/// The objects of a listing, one at a time, as keys or as entries with their size.
struct ListedObjects<'a, T> {
    client: &'a GcsClient,
    prefix: String,
    cursor: Option<String>,
    next_page_token: Option<String>,
    objects: VecDeque<ListedObject>,
    page_read: Option<PageRead<'a>>,
    is_last_page: bool,
    to_item: fn(ListedBlob) -> T,
}

impl<'a, T> ListedObjects<'a, T> {
    /// Starts a listing of the objects under the prefix. A prefix with a directory lists the
    /// names that start with the directory and a `/`.
    fn new(client: &'a GcsClient, filter: &KeyPrefix, to_item: fn(ListedBlob) -> T) -> Self {
        let directory = key_text(filter.as_path());
        let prefix = if directory.is_empty() {
            directory
        } else {
            format!("{directory}/")
        };
        Self {
            client,
            prefix,
            cursor: filter.start_after().map(|key| key_text(key.as_path())),
            next_page_token: None,
            objects: VecDeque::new(),
            page_read: None,
            is_last_page: false,
            to_item,
        }
    }

    /// Returns the read of the next page, with the cursor as its start offset.
    fn read_next_page(&self) -> PageRead<'a> {
        let client = self.client;
        let prefix = self.prefix.clone();
        let cursor = self.cursor.clone();
        let page_token = self.next_page_token.clone();
        Box::pin(async move {
            client
                .list_page(&prefix, cursor.as_deref(), page_token.as_deref())
                .await
        })
    }

    /// Returns the item of a listed object, or `None` for the object at the cursor.
    fn item(&self, object: &ListedObject) -> Option<Result<T, ReadError>> {
        if self.cursor.as_deref() == Some(object.name.as_str()) {
            return None;
        }
        let invalid_name = |reason: String| {
            Err(ReadError::Backend(BackendError::failed_operation(format!(
                "GCS listed object '{}', which names no key: {reason}",
                object.name
            ))))
        };
        match DocumentKey::new(&object.name) {
            Ok(key) if key_text(key.as_path()) == object.name => {
                Some(Ok((self.to_item)(ListedBlob {
                    key,
                    size_in_bytes: object.size_in_bytes,
                })))
            }
            Ok(_) => Some(invalid_name(
                "the name is not the canonical text of a key".to_owned(),
            )),
            Err(error) => Some(invalid_name(error.to_string())),
        }
    }
}

impl<T> Stream for ListedObjects<'_, T> {
    type Item = Result<T, ReadError>;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let this = self.get_mut();
        loop {
            if let Some(object) = this.objects.pop_front() {
                match this.item(&object) {
                    Some(item) => return Poll::Ready(Some(item)),
                    None => continue,
                }
            }
            if this.is_last_page {
                return Poll::Ready(None);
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
                    this.objects = page.objects.into();
                    this.is_last_page = page.next_page_token.is_none();
                    this.next_page_token = page.next_page_token;
                }
                Err(error) => {
                    this.is_last_page = true;
                    return Poll::Ready(Some(Err(ReadError::Backend(error))));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use pretty_assertions::assert_eq;

    use super::*;
    use crate::tests::fixtures::fake_access_token_source::FakeAccessTokenSource;
    use crate::tests::fixtures::fake_gcs_server::{FakeGcsServer, answer};
    use crate::tests::fixtures::fake_list_repository::collect;
    use crate::traits::repository::{ReadListRepository, ReadWriteRepository};

    fn key(path: &str) -> DocumentKey {
        DocumentKey::new(path)
            .expect("Given a valid hardcoded relative path, the key should always build")
    }

    fn blob(path: &str, bytes: &'static [u8]) -> Blob {
        Blob::new(key(path), bytes)
    }

    fn store_of(server: &FakeGcsServer) -> WriteOnceGcsRepository {
        let client = GcsClient::new(
            "fake-bucket",
            server.url(),
            Arc::new(FakeAccessTokenSource::valid()),
        )
        .expect("Given the URL of a local server, the client should always build");
        WriteOnceGcsRepository::new(client)
    }

    fn created_answer() -> Vec<u8> {
        answer(200, r#"{"generation":"1700"}"#)
    }

    fn notes_prefix() -> KeyPrefix {
        KeyPrefix::from(key("notes"))
    }

    const fn implements_read_write_and_list<T: ReadWriteRepository + ReadListRepository>() {}
    #[test]
    const fn should_implement_read_write_and_read_list_repository_for_write_once_gcs_repository() {
        implements_read_write_and_list::<WriteOnceGcsRepository>();
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_write_once_gcs_repository() {
        implements_auto_traits::<WriteOnceGcsRepository>();
    }

    #[tokio::test]
    async fn should_upload_with_if_generation_match_zero_when_persisting() {
        let server = FakeGcsServer::start(vec![created_answer()]).await;
        let store = store_of(&server);
        let record = blob("notes/part-0.parquet", b"123456789");

        let expected_result = "POST /upload/storage/v1/b/fake-bucket/o?uploadType=media&name=notes%2Fpart-0.parquet&ifGenerationMatch=0 HTTP/1.1";

        let _outcome = store.persist(record).await;
        let result = server.requests()[0].request_line().to_owned();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_send_the_crc32c_of_the_bytes_when_persisting() {
        let server = FakeGcsServer::start(vec![created_answer()]).await;
        let store = store_of(&server);
        let record = blob("notes/part-0.parquet", b"123456789");

        let expected_result = Some("crc32c=4waSgw==".to_owned());

        let _outcome = store.persist(record).await;
        let result = server.requests()[0].header("x-goog-hash");

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_ok_when_gcs_created_the_object() {
        let server = FakeGcsServer::start(vec![created_answer()]).await;
        let store = store_of(&server);
        let record = blob("notes/part-0.parquet", b"PAR1");

        let expected_result = Ok(());

        let result = store.persist(record).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_conflicting_write_when_gcs_answers_412() {
        let server = FakeGcsServer::start(vec![answer(412, "{}")]).await;
        let store = store_of(&server);
        let record = blob("notes/part-0.parquet", b"PAR1");

        let expected_result = Err(WriteError::conflicting_write(
            "Blob 'notes/part-0.parquet' exists",
        ));

        let result = store.persist(record).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_the_backend_error_when_gcs_rejects_the_upload() {
        let server = FakeGcsServer::start(vec![answer(400, "checksum mismatch")]).await;
        let store = store_of(&server);
        let record = blob("notes/part-0.parquet", b"PAR1");

        let expected_result = Err(WriteError::Backend(BackendError::failed_operation(
            "GCS answered status 400 to the upload of object 'notes/part-0.parquet' in bucket 'fake-bucket', with the body checksum mismatch",
        )));

        let result = store.persist(record).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_the_whole_blob_when_the_object_exists() {
        let server = FakeGcsServer::start(vec![answer(200, "PAR1")]).await;
        let store = store_of(&server);
        let key = key("notes/part-0.parquet");

        let expected_result = Ok(Some(blob("notes/part-0.parquet", b"PAR1")));

        let result = store.get(key).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_none_when_no_object_exists_at_the_key() {
        let server = FakeGcsServer::start(vec![answer(404, "Not Found")]).await;
        let store = store_of(&server);
        let key = key("notes/part-0.parquet");

        let expected_result = Ok(None);

        let result = store.get(key).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_the_backend_error_when_gcs_answers_503_to_a_read() {
        let server = FakeGcsServer::start(vec![answer(503, "busy")]).await;
        let store = store_of(&server);
        let key = key("notes/part-0.parquet");

        let expected_result = Err(ReadError::Backend(BackendError::failed_operation(
            "GCS answered status 503 to the download of object 'notes/part-0.parquet' in bucket 'fake-bucket', with the body busy",
        )));

        let result = store.get(key).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_send_the_directory_and_the_cursor_as_start_offset_when_listing() {
        let server = FakeGcsServer::start(vec![answer(200, "{}")]).await;
        let store = store_of(&server);
        let prefix = notes_prefix().starting_after(key("notes/a.parquet"));

        let expected_result = "GET /storage/v1/b/fake-bucket/o?prefix=notes%2F&fields=items%28name%2Csize%2Cupdated%29%2CnextPageToken&startOffset=notes%2Fa.parquet HTTP/1.1";

        let _items = collect(store.list_keys(prefix)).await;
        let result = server.requests()[0].request_line().to_owned();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_send_an_empty_prefix_when_listing_the_root() {
        let server = FakeGcsServer::start(vec![answer(200, "{}")]).await;
        let store = store_of(&server);
        let prefix = KeyPrefix::root();

        let expected_result = "GET /storage/v1/b/fake-bucket/o?prefix=&fields=items%28name%2Csize%2Cupdated%29%2CnextPageToken HTTP/1.1";

        let _items = collect(store.list_keys(prefix)).await;
        let result = server.requests()[0].request_line().to_owned();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_list_the_keys_of_every_page_in_the_order_of_gcs() {
        let first = r#"{"items":[{"name":"notes/a-b.parquet","size":"1","updated":"2026-12-03T10:00:00Z"},{"name":"notes/a/x.parquet","size":"1","updated":"2026-12-03T10:00:00Z"}],"nextPageToken":"page-2"}"#;
        let second =
            r#"{"items":[{"name":"notes/b.parquet","size":"1","updated":"2026-12-03T10:00:00Z"}]}"#;
        let server = FakeGcsServer::start(vec![answer(200, first), answer(200, second)]).await;
        let store = store_of(&server);
        let prefix = notes_prefix();

        let expected_result = vec![
            Ok(key("notes/a-b.parquet")),
            Ok(key("notes/a/x.parquet")),
            Ok(key("notes/b.parquet")),
        ];

        let result = collect(store.list_keys(prefix)).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_send_the_page_token_and_the_cursor_when_reading_the_next_page() {
        let first = r#"{"items":[],"nextPageToken":"page-2"}"#;
        let server = FakeGcsServer::start(vec![answer(200, first), answer(200, "{}")]).await;
        let store = store_of(&server);
        let prefix = notes_prefix().starting_after(key("notes/a.parquet"));

        let expected_result = "GET /storage/v1/b/fake-bucket/o?prefix=notes%2F&fields=items%28name%2Csize%2Cupdated%29%2CnextPageToken&startOffset=notes%2Fa.parquet&pageToken=page-2 HTTP/1.1";

        let _items = collect(store.list_keys(prefix)).await;
        let result = server.requests()[1].request_line().to_owned();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_skip_the_key_equal_to_the_cursor_when_listing() {
        let body = r#"{"items":[{"name":"notes/a.parquet","size":"1","updated":"2026-12-03T10:00:00Z"},{"name":"notes/b.parquet","size":"1","updated":"2026-12-03T10:00:00Z"}]}"#;
        let server = FakeGcsServer::start(vec![answer(200, body)]).await;
        let store = store_of(&server);
        let prefix = notes_prefix().starting_after(key("notes/a.parquet"));

        let expected_result = vec![Ok(key("notes/b.parquet"))];

        let result = collect(store.list_keys(prefix)).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_list_the_size_for_each_object_under_a_prefix() {
        let body = r#"{"items":[{"name":"notes/a.parquet","size":"4","updated":"2026-12-03T10:00:00Z"},{"name":"notes/b.parquet","size":"2","updated":"2026-12-03T10:00:00Z"}]}"#;
        let server = FakeGcsServer::start(vec![answer(200, body)]).await;
        let store = store_of(&server);
        let prefix = notes_prefix();

        let expected_result = vec![
            Ok(ListedBlob {
                key: key("notes/a.parquet"),
                size_in_bytes: 4,
            }),
            Ok(ListedBlob {
                key: key("notes/b.parquet"),
                size_in_bytes: 2,
            }),
        ];

        let result = collect(store.list(prefix)).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_yield_an_error_and_continue_when_a_listed_name_is_not_canonical() {
        let body = r#"{"items":[{"name":"notes/a//b","size":"0","updated":"2026-12-03T10:00:00Z"},{"name":"notes/b.parquet","size":"1","updated":"2026-12-03T10:00:00Z"}]}"#;
        let server = FakeGcsServer::start(vec![answer(200, body)]).await;
        let store = store_of(&server);
        let prefix = notes_prefix();

        let expected_result = vec![
            Err(ReadError::Backend(BackendError::failed_operation(
                "GCS listed object 'notes/a//b', which names no key: the name is not the canonical text of a key",
            ))),
            Ok(key("notes/b.parquet")),
        ];

        let result = collect(store.list_keys(prefix)).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_yield_the_key_error_when_a_listed_name_forms_no_key() {
        let body =
            r#"{"items":[{"name":"notes/a:b","size":"0","updated":"2026-12-03T10:00:00Z"}]}"#;
        let server = FakeGcsServer::start(vec![answer(200, body)]).await;
        let store = store_of(&server);
        let prefix = notes_prefix();

        let expected_result = vec![Err(ReadError::Backend(BackendError::failed_operation(
            "GCS listed object 'notes/a:b', which names no key: [ContainsNonPortableComponent] Document key 'notes/a:b' contains a component with '\\' or ':'",
        )))];

        let result = collect(store.list_keys(prefix)).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_skip_the_cursor_and_read_the_next_page_when_a_page_holds_only_the_cursor() {
        let first = r#"{"items":[{"name":"notes/a.parquet","size":"1","updated":"2026-12-03T10:00:00Z"}],"nextPageToken":"page-2"}"#;
        let second =
            r#"{"items":[{"name":"notes/b.parquet","size":"1","updated":"2026-12-03T10:00:00Z"}]}"#;
        let server = FakeGcsServer::start(vec![answer(200, first), answer(200, second)]).await;
        let store = store_of(&server);
        let prefix = notes_prefix().starting_after(key("notes/a.parquet"));

        let expected_result = vec![Ok(key("notes/b.parquet"))];

        let result = collect(store.list_keys(prefix)).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_yield_one_error_and_end_when_gcs_answers_503_to_a_page() {
        let first = r#"{"items":[{"name":"notes/a.parquet","size":"1","updated":"2026-12-03T10:00:00Z"}],"nextPageToken":"page-2"}"#;
        let server = FakeGcsServer::start(vec![answer(200, first), answer(503, "busy")]).await;
        let store = store_of(&server);
        let prefix = notes_prefix();

        let expected_result = vec![
            Ok(key("notes/a.parquet")),
            Err(ReadError::Backend(BackendError::failed_operation(
                "GCS answered status 503 to the listing of prefix 'notes/' in bucket 'fake-bucket', with the body busy",
            ))),
        ];

        let result = collect(store.list_keys(prefix)).await;

        assert_eq!(result, expected_result);
    }
}

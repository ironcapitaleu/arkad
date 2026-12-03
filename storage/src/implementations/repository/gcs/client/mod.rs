//! # GCS Client
//!
//! Provides [`GcsClient`], which uploads, replaces, downloads, lists, and deletes the objects of one
//! bucket, and reads their generations and whether the bucket exists, through the GCS JSON API.
//!
//! ## Usage
//!
//! ```rust,no_run
//! use std::sync::Arc;
//!
//! use bytes::Bytes;
//! use storage::implementations::repository::gcs::constants::{
//!     GCS_STORAGE_URL, METADATA_SERVER_URL,
//! };
//! use storage::implementations::repository::gcs::{GcsClient, MetadataToken, UploadOutcome, Url};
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
//! let bytes = Bytes::from_static(b"PAR1");
//!
//! let outcome = client
//!     .upload("notes/part-0.parquet", bytes, 0)
//!     .await
//!     .expect("Given a run on Cloud Run with write access, the upload should always complete");
//!
//! assert!(matches!(outcome, UploadOutcome::Created { .. }));
//! # }
//! ```

use std::fmt;
use std::sync::Arc;

use bytes::Bytes;
use jiff::Timestamp;
use reqwest::{Client, RequestBuilder, StatusCode, Url};
use serde::Deserialize;

use super::constants::{CONNECT_TIMEOUT, HASH_HEADER, MAX_ERROR_BODY_CHARACTERS, READ_TIMEOUT};
use super::error_text;
use super::traits::AccessTokenSource;
use crate::error::BackendError;
use crate::shared::Crc32c;

/// What an upload with a generation precondition did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UploadOutcome {
    /// GCS stored the object.
    Created {
        /// The generation GCS gave the stored object.
        generation: u64,
    },
    /// The generation of the object did not match the precondition, so GCS stored nothing.
    PreconditionFailed,
}

/// What a delete with a generation precondition did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteOutcome {
    /// GCS deleted the object.
    Deleted,
    /// The bucket holds no object of the name, so GCS deleted nothing.
    Missing,
    /// The generation of the object did not match the precondition, so GCS deleted nothing.
    PreconditionFailed,
}

/// One object that a listing found: its name, its size, and the time GCS last stored it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedObject {
    /// The name of the object in the bucket.
    pub name: String,
    /// The number of bytes the object holds.
    pub size_in_bytes: u64,
    /// The `updated` time of the object: when GCS stored its current generation.
    pub updated_at: Timestamp,
}

/// One page of a listing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectPage {
    /// The objects of the page, sorted by the bytes of their names.
    pub objects: Vec<ListedObject>,
    /// The token of the next page, or `None` if this page is the last.
    pub next_page_token: Option<String>,
}

/// Uploads, replaces, downloads, lists, and deletes the objects of one bucket, and reads their
/// generations and whether the bucket exists, through the GCS JSON API.
///
/// Each request carries the access token that its [`AccessTokenSource`] gives. The code that
/// builds the client chooses the source. TLS goes through `rustls`. The client retries no request.
/// A clone shares the HTTP connections and the token source of the original.
#[derive(Clone)]
pub struct GcsClient {
    http: Client,
    storage_url: Url,
    bucket: String,
    token_source: Arc<dyn AccessTokenSource>,
}

impl GcsClient {
    /// Creates a [`GcsClient`] for the bucket, which sends its requests to the GCS JSON API at the
    /// storage URL, with the tokens of the source.
    ///
    /// # Errors
    ///
    /// Returns [`BackendError::FailedOperation`] if the storage URL cannot take a path, or if the
    /// HTTP client cannot start its TLS backend.
    pub fn new(
        bucket: impl Into<String>,
        storage_url: Url,
        token_source: Arc<dyn AccessTokenSource>,
    ) -> Result<Self, BackendError> {
        if storage_url.cannot_be_a_base() {
            return Err(BackendError::failed_operation(format!(
                "Storage URL '{storage_url}' cannot take a path"
            )));
        }
        let http = Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .read_timeout(READ_TIMEOUT)
            .build()
            .map_err(|error| {
                BackendError::failed_operation(format!(
                    "Failed to build the HTTP client: {}",
                    error_text(&error)
                ))
            })?;
        Ok(Self {
            http,
            storage_url,
            bucket: bucket.into(),
            token_source,
        })
    }

    /// Returns the name of the bucket.
    #[must_use]
    pub fn bucket(&self) -> &str {
        &self.bucket
    }

    /// Uploads the bytes as the object, only if the generation of the object matches.
    ///
    /// A generation of `0` matches only an absent object, so the upload creates the object or
    /// changes nothing. The request carries the CRC32C of the bytes, so GCS rejects bytes that
    /// changed on the way.
    ///
    /// # Errors
    ///
    /// Returns:
    /// - [`BackendError::UnreachableStorage`] if a request fails before an answer arrives.
    /// - The error of the token source, if it gives no token.
    /// - [`BackendError::UnauthorizedAccess`] if GCS answers 401 or 403.
    /// - [`BackendError::FailedOperation`] if GCS answers another status than 200 or 412, or an
    ///   answer of 200 names no generation.
    pub async fn upload(
        &self,
        name: &str,
        bytes: Bytes,
        if_generation_match: u64,
    ) -> Result<UploadOutcome, BackendError> {
        let action = format!("the upload of object '{name}'");
        let request = self
            .upload_request(name, bytes)
            .query(&[("ifGenerationMatch", if_generation_match.to_string())]);
        let (status, body) = self.send(request, &action).await?;
        match status {
            StatusCode::OK => {
                let object: ObjectGeneration = self.parse(&body, &action)?;
                let generation = self.number(&object.generation, &action)?;
                Ok(UploadOutcome::Created { generation })
            }
            StatusCode::PRECONDITION_FAILED => Ok(UploadOutcome::PreconditionFailed),
            _ => Err(self.status_error(status, &body, &action)),
        }
    }

    /// Uploads the bytes as the object, and replaces the object if it exists.
    ///
    /// Returns the generation GCS gave the stored object. The request carries the CRC32C of the
    /// bytes, so GCS rejects bytes that changed on the way.
    ///
    /// # Errors
    ///
    /// Returns:
    /// - [`BackendError::UnreachableStorage`] if a request fails before an answer arrives.
    /// - The error of the token source, if it gives no token.
    /// - [`BackendError::UnauthorizedAccess`] if GCS answers 401 or 403.
    /// - [`BackendError::FailedOperation`] if GCS answers another status than 200, or an answer of
    ///   200 names no generation.
    pub async fn replace(&self, name: &str, bytes: Bytes) -> Result<u64, BackendError> {
        let action = format!("the upload of object '{name}'");
        let request = self.upload_request(name, bytes);
        let (status, body) = self.send(request, &action).await?;
        if status != StatusCode::OK {
            return Err(self.status_error(status, &body, &action));
        }
        let object: ObjectGeneration = self.parse(&body, &action)?;
        self.number(&object.generation, &action)
    }

    /// Downloads the whole object, or returns `None` if the bucket holds no object of the name.
    ///
    /// # Errors
    ///
    /// Returns:
    /// - [`BackendError::UnreachableStorage`] if a request fails before the whole answer arrives.
    /// - The error of the token source, if it gives no token.
    /// - [`BackendError::UnauthorizedAccess`] if GCS answers 401 or 403.
    /// - [`BackendError::FailedOperation`] if GCS answers another status than 200 or 404.
    pub async fn download(&self, name: &str) -> Result<Option<Bytes>, BackendError> {
        let action = format!("the download of object '{name}'");
        self.download_media(name, &[("alt", "media")], &action)
            .await
    }

    /// Downloads the whole object of the generation, or returns `None` if the bucket holds no
    /// object of the name and the generation.
    ///
    /// # Errors
    ///
    /// Returns the errors of [`download`](Self::download).
    pub async fn download_generation(
        &self,
        name: &str,
        generation: u64,
    ) -> Result<Option<Bytes>, BackendError> {
        let action = format!("the download of generation {generation} of object '{name}'");
        let generation = generation.to_string();
        let query = [("alt", "media"), ("generation", generation.as_str())];
        self.download_media(name, &query, &action).await
    }

    /// Reads the generation of the live object, or returns `None` if the bucket holds no object
    /// of the name.
    ///
    /// The generation comes from the `generation` field of the object resource. The docs of the
    /// JSON API name no response header with the generation for a download.
    ///
    /// # Errors
    ///
    /// Returns:
    /// - [`BackendError::UnreachableStorage`] if a request fails before the whole answer arrives.
    /// - The error of the token source, if it gives no token.
    /// - [`BackendError::UnauthorizedAccess`] if GCS answers 401 or 403.
    /// - [`BackendError::FailedOperation`] if GCS answers another status than 200 or 404, or an
    ///   answer of 200 names no generation.
    pub async fn generation(&self, name: &str) -> Result<Option<u64>, BackendError> {
        let action = format!("the metadata read of object '{name}'");
        let url = self.url(&["storage", "v1", "b", &self.bucket, "o", name]);
        let request = self.http.get(url).query(&[("fields", "generation")]);
        let (status, body) = self.send(request, &action).await?;
        match status {
            StatusCode::OK => {
                let object: ObjectGeneration = self.parse(&body, &action)?;
                self.number(&object.generation, &action).map(Some)
            }
            StatusCode::NOT_FOUND => Ok(None),
            _ => Err(self.status_error(status, &body, &action)),
        }
    }

    /// Deletes the object, only if the generation of the object matches.
    ///
    /// # Errors
    ///
    /// Returns:
    /// - [`BackendError::UnreachableStorage`] if a request fails before the whole answer arrives.
    /// - The error of the token source, if it gives no token.
    /// - [`BackendError::UnauthorizedAccess`] if GCS answers 401 or 403.
    /// - [`BackendError::FailedOperation`] if GCS answers another status than 204, 404, or 412.
    pub async fn delete(
        &self,
        name: &str,
        if_generation_match: u64,
    ) -> Result<DeleteOutcome, BackendError> {
        let action = format!("the delete of object '{name}'");
        let url = self.url(&["storage", "v1", "b", &self.bucket, "o", name]);
        let request = self
            .http
            .delete(url)
            .query(&[("ifGenerationMatch", if_generation_match.to_string())]);
        let (status, body) = self.send(request, &action).await?;
        match status {
            StatusCode::NO_CONTENT => Ok(DeleteOutcome::Deleted),
            StatusCode::NOT_FOUND => Ok(DeleteOutcome::Missing),
            StatusCode::PRECONDITION_FAILED => Ok(DeleteOutcome::PreconditionFailed),
            _ => Err(self.status_error(status, &body, &action)),
        }
    }

    /// Returns whether the bucket exists.
    ///
    /// GCS answers 404 for a missing bucket as for a missing object, so a caller that finds no
    /// object asks this to tell the two apart. The check lists at most one object, so it needs
    /// the permission `storage.objects.list` and no bucket permission.
    ///
    /// # Errors
    ///
    /// Returns:
    /// - [`BackendError::UnreachableStorage`] if a request fails before the whole answer arrives.
    /// - The error of the token source, if it gives no token.
    /// - [`BackendError::UnauthorizedAccess`] if GCS answers 401 or 403.
    /// - [`BackendError::FailedOperation`] if GCS answers another status than 200 or 404.
    pub async fn bucket_exists(&self) -> Result<bool, BackendError> {
        let action = "the bucket check".to_owned();
        let url = self.url(&["storage", "v1", "b", &self.bucket, "o"]);
        let request = self
            .http
            .get(url)
            .query(&[("maxResults", "1"), ("fields", "kind")]);
        let (status, body) = self.send(request, &action).await?;
        match status {
            StatusCode::OK => Ok(true),
            StatusCode::NOT_FOUND => Ok(false),
            _ => Err(self.status_error(status, &body, &action)),
        }
    }

    /// Lists one page of the objects whose names start with the prefix, sorted by the bytes of
    /// their names.
    ///
    /// If `start_offset` is set, the page starts at the first name equal to or after it. Pass the
    /// `next_page_token` of the previous page as `page_token` to read the next page.
    ///
    /// # Errors
    ///
    /// Returns:
    /// - [`BackendError::UnreachableStorage`] if a request fails before the whole answer arrives.
    /// - The error of the token source, if it gives no token.
    /// - [`BackendError::UnauthorizedAccess`] if GCS answers 401 or 403.
    /// - [`BackendError::FailedOperation`] if GCS answers another status than 200, or with a body
    ///   that is no listing.
    pub async fn list_page(
        &self,
        prefix: &str,
        start_offset: Option<&str>,
        page_token: Option<&str>,
    ) -> Result<ObjectPage, BackendError> {
        let action = format!("the listing of prefix '{prefix}'");
        let url = self.url(&["storage", "v1", "b", &self.bucket, "o"]);
        let mut query = vec![
            ("prefix", prefix),
            ("fields", "items(name,size,updated),nextPageToken"),
        ];
        query.extend(start_offset.map(|offset| ("startOffset", offset)));
        query.extend(page_token.map(|token| ("pageToken", token)));
        let request = self.http.get(url).query(&query);
        let (status, body) = self.send(request, &action).await?;
        if status != StatusCode::OK {
            return Err(self.status_error(status, &body, &action));
        }
        let page: ListAnswer = self.parse(&body, &action)?;
        let objects = page
            .items
            .into_iter()
            .map(|item| {
                Ok(ListedObject {
                    size_in_bytes: self.number(&item.size, &action)?,
                    updated_at: self.timestamp(&item.updated, &action)?,
                    name: item.name,
                })
            })
            .collect::<Result<_, BackendError>>()?;
        Ok(ObjectPage {
            objects,
            next_page_token: page.next_page_token,
        })
    }

    /// Builds a media upload of the bytes as the object, with the CRC32C of the bytes.
    fn upload_request(&self, name: &str, bytes: Bytes) -> RequestBuilder {
        let url = self.url(&["upload", "storage", "v1", "b", &self.bucket, "o"]);
        self.http
            .post(url)
            .query(&[("uploadType", "media"), ("name", name)])
            .header(HASH_HEADER, format!("crc32c={}", Crc32c::of(&bytes)))
            .body(bytes)
    }

    /// Sends a download request of the object with the query.
    async fn download_media(
        &self,
        name: &str,
        query: &[(&str, &str)],
        action: &str,
    ) -> Result<Option<Bytes>, BackendError> {
        let url = self.url(&["storage", "v1", "b", &self.bucket, "o", name]);
        let request = self.http.get(url).query(query);
        let (status, body) = self.send(request, action).await?;
        match status {
            StatusCode::OK => Ok(Some(body)),
            StatusCode::NOT_FOUND => Ok(None),
            _ => Err(self.status_error(status, &body, action)),
        }
    }

    /// Returns the storage URL with the path segments. Each segment is percent-encoded, so a `/`
    /// in an object name stays in its segment.
    fn url(&self, segments: &[&str]) -> Url {
        let mut url = self.storage_url.clone();
        url.path_segments_mut()
            .expect("Given a storage URL that `new` checked can take a path, it should always take segments")
            .pop_if_empty()
            .extend(segments);
        url
    }

    /// Adds the access token to the request, sends it, and returns the status and the whole body.
    async fn send(
        &self,
        request: RequestBuilder,
        action: &str,
    ) -> Result<(StatusCode, Bytes), BackendError> {
        let token = self.token_source.access_token().await?;
        let unreachable = |error: reqwest::Error| {
            BackendError::unreachable_storage(format!(
                "Failed to complete {action} in bucket '{}': {}",
                self.bucket,
                error_text(&error)
            ))
        };
        let response = request
            .bearer_auth(token)
            .send()
            .await
            .map_err(unreachable)?;
        let status = response.status();
        let body = response.bytes().await.map_err(unreachable)?;
        Ok((status, body))
    }

    /// Returns the error for an answer whose status the caller does not expect.
    fn status_error(&self, status: StatusCode, body: &[u8], action: &str) -> BackendError {
        let body: String = String::from_utf8_lossy(body)
            .chars()
            .take(MAX_ERROR_BODY_CHARACTERS)
            .collect();
        let reason = format!(
            "GCS answered status {} to {action} in bucket '{}', with the body {body}",
            status.as_u16(),
            self.bucket
        );
        match status {
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
                BackendError::unauthorized_access(reason)
            }
            _ => BackendError::failed_operation(reason),
        }
    }

    /// Parses a JSON answer of GCS.
    fn parse<'a, T: Deserialize<'a>>(
        &self,
        body: &'a [u8],
        action: &str,
    ) -> Result<T, BackendError> {
        serde_json::from_slice(body).map_err(|error| {
            BackendError::failed_operation(format!(
                "GCS answered {action} in bucket '{}' with invalid JSON: {error}",
                self.bucket
            ))
        })
    }

    /// Parses a number that GCS sends as a JSON string, such as a generation or a size.
    fn number(&self, text: &str, action: &str) -> Result<u64, BackendError> {
        text.parse().map_err(|_| {
            BackendError::failed_operation(format!(
                "GCS answered {action} in bucket '{}' with '{text}', which is not a number",
                self.bucket
            ))
        })
    }

    /// Parses a time that GCS sends as an RFC 3339 string, such as the `updated` time of an object.
    fn timestamp(&self, text: &str, action: &str) -> Result<Timestamp, BackendError> {
        text.parse().map_err(|_| {
            BackendError::failed_operation(format!(
                "GCS answered {action} in bucket '{}' with '{text}', which is not an RFC 3339 time",
                self.bucket
            ))
        })
    }
}

impl fmt::Debug for GcsClient {
    /// Prints the storage URL and the bucket. The token source has no `Debug`, so it is left out.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GcsClient")
            .field("storage_url", &self.storage_url.as_str())
            .field("bucket", &self.bucket)
            .finish_non_exhaustive()
    }
}

/// The generation that an upload answer or a metadata answer names.
#[derive(Deserialize)]
struct ObjectGeneration {
    generation: String,
}

/// The JSON body of a listing answer.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListAnswer {
    #[serde(default)]
    items: Vec<ListedItem>,
    next_page_token: Option<String>,
}

/// One object of a listing answer.
#[derive(Deserialize)]
struct ListedItem {
    name: String,
    size: String,
    updated: String,
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::tests::fixtures::fake_access_token_source::FakeAccessTokenSource;
    use crate::tests::fixtures::fake_gcs_server::{FakeGcsServer, answer};

    const NAME: &str = "notes/part-0.parquet";

    /// Starts a server that answers one request with `storage_answer`.
    async fn server_with(storage_answer: Vec<u8>) -> FakeGcsServer {
        FakeGcsServer::start(vec![storage_answer]).await
    }

    fn client_with(server: &FakeGcsServer, token_source: FakeAccessTokenSource) -> GcsClient {
        GcsClient::new("fake-bucket", server.url(), Arc::new(token_source))
            .expect("Given the URL of a local server, the client should always build")
    }

    fn client_of(server: &FakeGcsServer) -> GcsClient {
        client_with(server, FakeAccessTokenSource::valid())
    }

    fn created_answer() -> Vec<u8> {
        answer(
            200,
            r#"{"name":"notes/part-0.parquet","generation":"1700"}"#,
        )
    }

    fn crc32c_check_input() -> Bytes {
        Bytes::from_static(b"123456789")
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_gcs_client() {
        implements_auto_traits::<GcsClient>();
    }

    #[tokio::test]
    async fn should_send_if_generation_match_and_the_encoded_name_when_uploading() {
        let server = server_with(created_answer()).await;
        let client = client_of(&server);
        let bytes = crc32c_check_input();

        let expected_result = "POST /upload/storage/v1/b/fake-bucket/o?uploadType=media&name=notes%2Fpart-0.parquet&ifGenerationMatch=0 HTTP/1.1";

        let _outcome = client.upload(NAME, bytes, 0).await;
        let result = server.requests()[0].request_line().to_owned();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_send_the_crc32c_of_the_bytes_when_uploading() {
        let server = server_with(created_answer()).await;
        let client = client_of(&server);
        let bytes = crc32c_check_input();

        let expected_result = Some("crc32c=4waSgw==".to_owned());

        let _outcome = client.upload(NAME, bytes, 0).await;
        let result = server.requests()[0].header("x-goog-hash");

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_send_the_bytes_as_the_body_when_uploading() {
        let server = server_with(created_answer()).await;
        let client = client_of(&server);
        let bytes = crc32c_check_input();

        let expected_result = b"123456789".to_vec();

        let _outcome = client.upload(NAME, bytes, 0).await;
        let result = server.requests()[0].body.clone();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_send_the_token_of_the_token_source_when_uploading() {
        let server = server_with(created_answer()).await;
        let client = client_of(&server);
        let bytes = crc32c_check_input();

        let expected_result = Some("Bearer fake-token".to_owned());

        let _outcome = client.upload(NAME, bytes, 0).await;
        let result = server.requests()[0].header("authorization");

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_the_generation_when_gcs_created_the_object() {
        let server = server_with(created_answer()).await;
        let client = client_of(&server);
        let bytes = crc32c_check_input();

        let expected_result = Ok(UploadOutcome::Created { generation: 1700 });

        let result = client.upload(NAME, bytes, 0).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_precondition_failed_when_gcs_answers_412() {
        let server = server_with(answer(412, "{}")).await;
        let client = client_of(&server);
        let bytes = crc32c_check_input();

        let expected_result = Ok(UploadOutcome::PreconditionFailed);

        let result = client.upload(NAME, bytes, 0).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_unauthorized_access_when_gcs_answers_403() {
        let server = server_with(answer(403, "denied")).await;
        let client = client_of(&server);
        let bytes = crc32c_check_input();

        let expected_result = Err(BackendError::unauthorized_access(
            "GCS answered status 403 to the upload of object 'notes/part-0.parquet' in bucket 'fake-bucket', with the body denied",
        ));

        let result = client.upload(NAME, bytes, 0).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_operation_when_gcs_answers_400_to_a_damaged_upload() {
        let server = server_with(answer(400, "checksum mismatch")).await;
        let client = client_of(&server);
        let bytes = crc32c_check_input();

        let expected_result = Err(BackendError::failed_operation(
            "GCS answered status 400 to the upload of object 'notes/part-0.parquet' in bucket 'fake-bucket', with the body checksum mismatch",
        ));

        let result = client.upload(NAME, bytes, 0).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_operation_when_the_generation_is_not_a_number() {
        let server = server_with(answer(200, r#"{"generation":"x"}"#)).await;
        let client = client_of(&server);
        let bytes = crc32c_check_input();

        let expected_result = Err(BackendError::failed_operation(
            "GCS answered the upload of object 'notes/part-0.parquet' in bucket 'fake-bucket' with 'x', which is not a number",
        ));

        let result = client.upload(NAME, bytes, 0).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_the_error_of_the_token_source_when_it_gives_no_token() {
        let server = server_with(created_answer()).await;
        let token_error = BackendError::unauthorized_access("No token");
        let client = client_with(&server, FakeAccessTokenSource::failing(token_error));
        let bytes = crc32c_check_input();

        let expected_result = Err(BackendError::unauthorized_access("No token"));

        let result = client.upload(NAME, bytes, 0).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_unreachable_storage_when_the_server_closed_before_the_upload() {
        let server = FakeGcsServer::start(vec![]).await;
        let client = client_of(&server);
        let bytes = crc32c_check_input();

        let result = client.upload(NAME, bytes, 0).await;

        // The reason holds the error text of the OS, which differs between systems, so the test
        // checks the variant alone.
        assert!(matches!(
            result,
            Err(BackendError::UnreachableStorage { .. })
        ));
    }

    #[tokio::test]
    async fn should_send_no_generation_precondition_when_replacing() {
        let server = server_with(created_answer()).await;
        let client = client_of(&server);
        let bytes = crc32c_check_input();

        let expected_result = "POST /upload/storage/v1/b/fake-bucket/o?uploadType=media&name=notes%2Fpart-0.parquet HTTP/1.1";

        let _generation = client.replace(NAME, bytes).await;
        let result = server.requests()[0].request_line().to_owned();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_send_the_crc32c_of_the_bytes_when_replacing() {
        let server = server_with(created_answer()).await;
        let client = client_of(&server);
        let bytes = crc32c_check_input();

        let expected_result = Some("crc32c=4waSgw==".to_owned());

        let _generation = client.replace(NAME, bytes).await;
        let result = server.requests()[0].header("x-goog-hash");

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_the_generation_when_gcs_stored_the_replacement() {
        let server = server_with(created_answer()).await;
        let client = client_of(&server);
        let bytes = crc32c_check_input();

        let expected_result = Ok(1700);

        let result = client.replace(NAME, bytes).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_operation_when_gcs_answers_500_to_a_replacement() {
        let server = server_with(answer(500, "busy")).await;
        let client = client_of(&server);
        let bytes = crc32c_check_input();

        let expected_result = Err(BackendError::failed_operation(
            "GCS answered status 500 to the upload of object 'notes/part-0.parquet' in bucket 'fake-bucket', with the body busy",
        ));

        let result = client.replace(NAME, bytes).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_the_bytes_when_downloading_an_object() {
        let server = server_with(answer(200, "PAR1")).await;
        let client = client_of(&server);

        let expected_result = Ok(Some(Bytes::from_static(b"PAR1")));

        let result = client.download(NAME).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_ask_for_the_media_of_the_encoded_name_when_downloading() {
        let server = server_with(answer(200, "PAR1")).await;
        let client = client_of(&server);

        let expected_result =
            "GET /storage/v1/b/fake-bucket/o/notes%2Fpart-0.parquet?alt=media HTTP/1.1";

        let _bytes = client.download(NAME).await;
        let result = server.requests()[0].request_line().to_owned();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_none_when_gcs_answers_404_to_a_download() {
        let server = server_with(answer(404, "Not Found")).await;
        let client = client_of(&server);

        let expected_result = Ok(None);

        let result = client.download(NAME).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_unauthorized_access_when_gcs_answers_401_to_a_download() {
        let server = server_with(answer(401, "expired")).await;
        let client = client_of(&server);

        let expected_result = Err(BackendError::unauthorized_access(
            "GCS answered status 401 to the download of object 'notes/part-0.parquet' in bucket 'fake-bucket', with the body expired",
        ));

        let result = client.download(NAME).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_operation_when_gcs_answers_503_to_a_download() {
        let server = server_with(answer(503, "busy")).await;
        let client = client_of(&server);

        let expected_result = Err(BackendError::failed_operation(
            "GCS answered status 503 to the download of object 'notes/part-0.parquet' in bucket 'fake-bucket', with the body busy",
        ));

        let result = client.download(NAME).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_ask_for_the_media_of_the_generation_when_downloading_a_generation() {
        let server = server_with(answer(200, "PAR1")).await;
        let client = client_of(&server);

        let expected_result = "GET /storage/v1/b/fake-bucket/o/notes%2Fpart-0.parquet?alt=media&generation=1700 HTTP/1.1";

        let _bytes = client.download_generation(NAME, 1700).await;
        let result = server.requests()[0].request_line().to_owned();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_ask_for_the_generation_field_when_reading_the_generation() {
        let server = server_with(created_answer()).await;
        let client = client_of(&server);

        let expected_result =
            "GET /storage/v1/b/fake-bucket/o/notes%2Fpart-0.parquet?fields=generation HTTP/1.1";

        let _generation = client.generation(NAME).await;
        let result = server.requests()[0].request_line().to_owned();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_the_generation_when_the_object_exists() {
        let server = server_with(created_answer()).await;
        let client = client_of(&server);

        let expected_result = Ok(Some(1700));

        let result = client.generation(NAME).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_none_when_gcs_answers_404_to_a_metadata_read() {
        let server = server_with(answer(404, "Not Found")).await;
        let client = client_of(&server);

        let expected_result = Ok(None);

        let result = client.generation(NAME).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_list_at_most_one_object_when_checking_the_bucket() {
        let server = server_with(answer(200, r#"{"kind":"storage#objects"}"#)).await;
        let client = client_of(&server);

        let expected_result = "GET /storage/v1/b/fake-bucket/o?maxResults=1&fields=kind HTTP/1.1";

        let _exists = client.bucket_exists().await;
        let result = server.requests()[0].request_line().to_owned();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_true_when_gcs_answers_200_to_a_bucket_check() {
        let server = server_with(answer(200, r#"{"kind":"storage#objects"}"#)).await;
        let client = client_of(&server);

        let expected_result = Ok(true);

        let result = client.bucket_exists().await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_false_when_gcs_answers_404_to_a_bucket_check() {
        let server = server_with(answer(404, "Not Found")).await;
        let client = client_of(&server);

        let expected_result = Ok(false);

        let result = client.bucket_exists().await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_send_the_prefix_the_offset_and_the_page_token_when_listing() {
        let server = server_with(answer(200, "{}")).await;
        let client = client_of(&server);
        let prefix = "notes/";

        let expected_result = "GET /storage/v1/b/fake-bucket/o?prefix=notes%2F&fields=items%28name%2Csize%2Cupdated%29%2CnextPageToken&startOffset=notes%2Fa&pageToken=page-2 HTTP/1.1";

        let _page = client
            .list_page(prefix, Some("notes/a"), Some("page-2"))
            .await;
        let result = server.requests()[0].request_line().to_owned();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_the_objects_and_the_next_page_token_when_listing() {
        let body = r#"{"items":[{"name":"notes/a","size":"4","updated":"2026-12-03T10:00:00Z"},{"name":"notes/b","size":"2","updated":"2026-12-03T10:00:00Z"}],"nextPageToken":"page-2"}"#;
        let server = server_with(answer(200, body)).await;
        let client = client_of(&server);
        let prefix = "notes/";

        let expected_result = Ok(ObjectPage {
            objects: vec![
                ListedObject {
                    name: "notes/a".to_owned(),
                    size_in_bytes: 4,
                    updated_at: "2026-12-03T10:00:00Z"
                        .parse()
                        .expect("Given a hardcoded RFC 3339 time, the parse should always succeed"),
                },
                ListedObject {
                    name: "notes/b".to_owned(),
                    size_in_bytes: 2,
                    updated_at: "2026-12-03T10:00:00Z"
                        .parse()
                        .expect("Given a hardcoded RFC 3339 time, the parse should always succeed"),
                },
            ],
            next_page_token: Some("page-2".to_owned()),
        });

        let result = client.list_page(prefix, None, None).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_operation_when_a_listed_time_is_not_rfc_3339() {
        let body = r#"{"items":[{"name":"notes/a","size":"1","updated":"yesterday"}]}"#;
        let server = server_with(answer(200, body)).await;
        let client = client_of(&server);
        let prefix = "notes/";

        let expected_result = Err(BackendError::failed_operation(
            "GCS answered the listing of prefix 'notes/' in bucket 'fake-bucket' with 'yesterday', which is not an RFC 3339 time",
        ));

        let result = client.list_page(prefix, None, None).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_an_empty_last_page_when_the_answer_has_no_items() {
        let server = server_with(answer(200, "{}")).await;
        let client = client_of(&server);
        let prefix = "notes/";

        let expected_result = Ok(ObjectPage {
            objects: vec![],
            next_page_token: None,
        });

        let result = client.list_page(prefix, None, None).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_operation_when_gcs_answers_503_to_a_listing() {
        let server = server_with(answer(503, "busy")).await;
        let client = client_of(&server);
        let prefix = "notes/";

        let expected_result = Err(BackendError::failed_operation(
            "GCS answered status 503 to the listing of prefix 'notes/' in bucket 'fake-bucket', with the body busy",
        ));

        let result = client.list_page(prefix, None, None).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_operation_when_a_listed_size_is_not_a_number() {
        let body = r#"{"items":[{"name":"notes/a","size":"x","updated":"2026-12-03T10:00:00Z"}]}"#;
        let server = server_with(answer(200, body)).await;
        let client = client_of(&server);
        let prefix = "notes/";

        let expected_result = Err(BackendError::failed_operation(
            "GCS answered the listing of prefix 'notes/' in bucket 'fake-bucket' with 'x', which is not a number",
        ));

        let result = client.list_page(prefix, None, None).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_operation_when_a_listing_holds_invalid_json() {
        let server = server_with(answer(200, "[")).await;
        let client = client_of(&server);
        let prefix = "notes/";

        let expected_result = Err(BackendError::failed_operation(
            "GCS answered the listing of prefix 'notes/' in bucket 'fake-bucket' with invalid JSON: EOF while parsing a list at line 1 column 1",
        ));

        let result = client.list_page(prefix, None, None).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_send_if_generation_match_and_the_encoded_name_when_deleting() {
        let server = server_with(answer(204, "")).await;
        let client = client_of(&server);

        let expected_result = "DELETE /storage/v1/b/fake-bucket/o/notes%2Fpart-0.parquet?ifGenerationMatch=1700 HTTP/1.1";

        let _outcome = client.delete(NAME, 1700).await;
        let result = server.requests()[0].request_line().to_owned();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_deleted_when_gcs_answers_204_to_a_delete() {
        let server = server_with(answer(204, "")).await;
        let client = client_of(&server);

        let expected_result = Ok(DeleteOutcome::Deleted);

        let result = client.delete(NAME, 1700).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_missing_when_gcs_answers_404_to_a_delete() {
        let server = server_with(answer(404, "Not Found")).await;
        let client = client_of(&server);

        let expected_result = Ok(DeleteOutcome::Missing);

        let result = client.delete(NAME, 1700).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_precondition_failed_when_gcs_answers_412_to_a_delete() {
        let server = server_with(answer(412, "{}")).await;
        let client = client_of(&server);

        let expected_result = Ok(DeleteOutcome::PreconditionFailed);

        let result = client.delete(NAME, 1700).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_operation_when_gcs_answers_503_to_a_delete() {
        let server = server_with(answer(503, "busy")).await;
        let client = client_of(&server);

        let expected_result = Err(BackendError::failed_operation(
            "GCS answered status 503 to the delete of object 'notes/part-0.parquet' in bucket 'fake-bucket', with the body busy",
        ));

        let result = client.delete(NAME, 1700).await;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_failed_operation_when_the_storage_url_cannot_take_a_path() {
        let storage_url = Url::parse("mailto:storage@example.com")
            .expect("Given a hardcoded mailto URL, the parse should always succeed");
        let token_source = Arc::new(FakeAccessTokenSource::valid());

        let expected_result = BackendError::failed_operation(
            "Storage URL 'mailto:storage@example.com' cannot take a path",
        );

        let result = GcsClient::new("fake-bucket", storage_url, token_source)
            .expect_err("A storage URL without a path should always fail");

        assert_eq!(result, expected_result);
    }
}

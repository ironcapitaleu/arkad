//! # GCS Release Store
//!
//! Provides the [`GcsReleaseStore`], which writes the objects of a release to a GCS bucket and reads
//! them.
//!
//! The store sends one `PUT` of the XML API of GCS per object. A `PUT` sets the bytes, the media
//! type, and the `Cache-Control` of the object in one request.

use std::fmt;
use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;
use reqwest::header::{CACHE_CONTROL, CONTENT_TYPE};
use reqwest::{Client, RequestBuilder, Response, StatusCode, Url};
use storage::implementations::repository::gcs::AccessTokenSource;
use storage::implementations::repository::gcs::constants::{
    CONNECT_TIMEOUT, MAX_ERROR_BODY_CHARACTERS, READ_TIMEOUT,
};

use crate::release_store::{ReleaseObject, ReleaseReader, ReleaseStore, ReleaseStoreError};

/// Writes the objects of a release to one GCS bucket, and reads them.
///
/// Each request carries a token of the [`AccessTokenSource`]. The account of the token needs
/// read and write access to the bucket, such as `roles/storage.objectAdmin`.
#[derive(Clone)]
pub struct GcsReleaseStore {
    http: Client,
    storage_url: Url,
    bucket: String,
    token_source: Arc<dyn AccessTokenSource>,
}

impl GcsReleaseStore {
    /// Creates a [`GcsReleaseStore`] for the bucket, which sends its requests to the XML API of
    /// GCS at the storage URL, with the tokens of the source.
    ///
    /// # Errors
    ///
    /// Returns [`ReleaseStoreError::FailedClientCreation`] if the storage URL cannot take a path,
    /// or if the HTTP client cannot start its TLS backend.
    pub fn new(
        bucket: impl Into<String>,
        storage_url: Url,
        token_source: Arc<dyn AccessTokenSource>,
    ) -> Result<Self, ReleaseStoreError> {
        let bucket = bucket.into();
        let failed = |reason: String| ReleaseStoreError::FailedClientCreation {
            bucket: bucket.clone(),
            reason,
        };
        if storage_url.cannot_be_a_base() {
            return Err(failed(format!(
                "The storage URL '{storage_url}' cannot take a path"
            )));
        }
        let http = Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .read_timeout(READ_TIMEOUT)
            .build()
            .map_err(|error| failed(format!("Failed to build the HTTP client: {error}")))?;
        Ok(Self {
            http,
            storage_url,
            bucket,
            token_source,
        })
    }

    /// Returns the URL of the object of the name in the bucket. Each part of the name between two
    /// `/` is percent-encoded on its own.
    ///
    /// # Panics
    ///
    /// Does not panic: [`GcsReleaseStore::new`] accepts only a storage URL that can take a path.
    #[must_use]
    pub fn object_url(&self, name: &str) -> Url {
        let mut url = self.storage_url.clone();
        url.path_segments_mut()
            .expect("Given a storage URL that `new` checked can take a path, it should always take segments")
            .pop_if_empty()
            .push(&self.bucket)
            .extend(name.split('/'));
        url
    }

    /// Returns the name of the object with its bucket, as the errors give it.
    fn full_name(&self, name: &str) -> String {
        format!("{}/{name}", self.bucket)
    }

    /// Returns a token for a request on the object of the full name.
    async fn access_token(&self, full_name: &str) -> Result<String, ReleaseStoreError> {
        self.token_source.access_token().await.map_err(|source| {
            ReleaseStoreError::FailedAccessToken {
                object: full_name.to_owned(),
                source,
            }
        })
    }

    /// Builds the `PUT` of the object: the token, the media type, the `Cache-Control` if the
    /// object has one, and the bytes.
    fn put_request(&self, object: ReleaseObject, token: &str) -> RequestBuilder {
        let request = self
            .http
            .put(self.object_url(&object.name))
            .bearer_auth(token)
            .header(CONTENT_TYPE, object.content_type);
        let request = match object.cache_control {
            Some(cache_control) => request.header(CACHE_CONTROL, cache_control),
            None => request,
        };
        request.body(object.bytes)
    }
}

#[async_trait]
impl ReleaseStore for GcsReleaseStore {
    async fn put(&self, object: ReleaseObject) -> Result<(), ReleaseStoreError> {
        let name = self.full_name(&object.name);
        let token = self.access_token(&name).await?;
        let failed = |reason: String| ReleaseStoreError::FailedObjectWrite {
            object: name.clone(),
            reason,
        };
        let response = self
            .put_request(object, &token)
            .send()
            .await
            .map_err(|error| failed(format!("The request failed: {error}")))?;
        if response.status() == StatusCode::OK {
            return Ok(());
        }
        Err(failed(refusal(response).await))
    }
}

#[async_trait]
impl ReleaseReader for GcsReleaseStore {
    async fn get(&self, name: &str) -> Result<Option<Bytes>, ReleaseStoreError> {
        let full_name = self.full_name(name);
        let token = self.access_token(&full_name).await?;
        let response = self
            .http
            .get(self.object_url(name))
            .bearer_auth(token)
            .send()
            .await
            .map_err(|error| ReleaseStoreError::FailedObjectRead {
                object: full_name.clone(),
                reason: format!("The request failed: {error}"),
            })?;
        read_body(response, &full_name).await
    }
}

/// Returns the body of the answer to a read, or `None` if the store has no such object.
async fn read_body(
    response: Response,
    full_name: &str,
) -> Result<Option<Bytes>, ReleaseStoreError> {
    let failed = |reason: String| ReleaseStoreError::FailedObjectRead {
        object: full_name.to_owned(),
        reason,
    };
    match response.status() {
        StatusCode::OK => response
            .bytes()
            .await
            .map(Some)
            .map_err(|error| failed(format!("The request failed: {error}"))),
        StatusCode::NOT_FOUND => Ok(None),
        _ => Err(failed(refusal(response).await)),
    }
}

/// Describes an answer that refuses the request: its status and the start of its body.
async fn refusal(response: Response) -> String {
    let status = response.status().as_u16();
    let body = response.text().await.unwrap_or_default();
    let body: String = body.chars().take(MAX_ERROR_BODY_CHARACTERS).collect();
    format!("GCS answered status {status} with the body {body}")
}

impl fmt::Debug for GcsReleaseStore {
    /// Prints the storage URL and the bucket. The token source has no `Debug`, so it is left out.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GcsReleaseStore")
            .field("storage_url", &self.storage_url.as_str())
            .field("bucket", &self.bucket)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use reqwest::header::HeaderName;
    use storage::implementations::repository::gcs::GcloudToken;
    use storage::implementations::repository::gcs::constants::GCS_STORAGE_URL;

    use super::*;

    fn store() -> GcsReleaseStore {
        let storage_url = Url::parse(GCS_STORAGE_URL)
            .expect("Given the hardcoded GCS storage URL, the parse should always succeed");
        GcsReleaseStore::new(
            "arkad-dev-516509-files",
            storage_url,
            Arc::new(GcloudToken::new()),
        )
        .expect("Given a valid storage URL, the creation of the store should always succeed")
    }

    fn release_object(cache_control: Option<&'static str>) -> ReleaseObject {
        ReleaseObject {
            name: "latest.json".to_owned(),
            bytes: Bytes::from_static(b"{}"),
            content_type: "application/json",
            cache_control,
        }
    }

    fn header_of_put(object: ReleaseObject, header: HeaderName) -> Option<String> {
        let request = store()
            .put_request(object, "token")
            .build()
            .expect("Given a valid object URL and valid headers, the build of the request should always succeed");
        request
            .headers()
            .get(header)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned)
    }

    fn answer(status: StatusCode, body: &'static str) -> Response {
        let mut answer = http::Response::new(body);
        *answer.status_mut() = status;
        Response::from(answer)
    }

    #[tokio::test]
    async fn should_return_the_body_when_the_store_answers_a_read_with_status_200() {
        let response = answer(StatusCode::OK, "{}");

        let expected_result = Ok(Some(Bytes::from_static(b"{}")));

        let result = read_body(response, "bucket/latest.json").await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_none_when_the_store_answers_a_read_with_status_404() {
        let response = answer(StatusCode::NOT_FOUND, "NoSuchKey");

        let expected_result = Ok(None);

        let result = read_body(response, "bucket/latest.json").await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_fail_when_the_store_answers_a_read_with_status_403() {
        let response = answer(StatusCode::FORBIDDEN, "AccessDenied");

        let expected_result = Err(ReleaseStoreError::FailedObjectRead {
            object: "bucket/latest.json".to_owned(),
            reason: "GCS answered status 403 with the body AccessDenied".to_owned(),
        });

        let result = read_body(response, "bucket/latest.json").await;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_send_the_cache_control_of_the_object_when_the_object_has_one() {
        let object = release_object(Some("no-store"));

        let expected_result = Some("no-store".to_owned());

        let result = header_of_put(object, CACHE_CONTROL);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_send_no_cache_control_when_the_object_has_none() {
        let object = release_object(None);

        let expected_result = None;

        let result = header_of_put(object, CACHE_CONTROL);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_send_the_media_type_of_the_object_when_building_the_put() {
        let object = release_object(None);

        let expected_result = Some("application/json".to_owned());

        let result = header_of_put(object, CONTENT_TYPE);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_each_slash_of_the_name_when_building_the_object_url() {
        let store = store();
        let name = "releases/2026-12-04-run_1/manifest.json";

        let expected_result = "https://storage.googleapis.com/arkad-dev-516509-files/releases/2026-12-04-run_1/manifest.json";

        let result = store.object_url(name);

        assert_eq!(result.as_str(), expected_result);
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_gcs_release_store() {
        implements_auto_traits::<GcsReleaseStore>();
    }
}

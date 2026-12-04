//! # GCS Release Store
//!
//! Provides the [`GcsReleaseStore`], which writes each object of a release to a GCS bucket.
//!
//! The store sends one `PUT` of the XML API of GCS per object. A `PUT` sets the bytes, the media
//! type, and the `Cache-Control` of the object in one request.

use std::fmt;
use std::sync::Arc;

use async_trait::async_trait;
use reqwest::header::{CACHE_CONTROL, CONTENT_TYPE};
use reqwest::{Client, StatusCode, Url};
use storage::implementations::repository::gcs::AccessTokenSource;
use storage::implementations::repository::gcs::constants::{
    CONNECT_TIMEOUT, MAX_ERROR_BODY_CHARACTERS, READ_TIMEOUT,
};

use crate::release_store::{ReleaseObject, ReleaseStore, ReleaseStoreError};

/// Writes the objects of a release to one GCS bucket.
///
/// Each request carries a token of the [`AccessTokenSource`]. The account of the token needs
/// write access to the bucket, such as `roles/storage.objectAdmin`.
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
}

#[async_trait]
impl ReleaseStore for GcsReleaseStore {
    async fn put(&self, object: ReleaseObject) -> Result<(), ReleaseStoreError> {
        let name = format!("{}/{}", self.bucket, object.name);
        let token = self.token_source.access_token().await.map_err(|source| {
            ReleaseStoreError::FailedAccessToken {
                object: name.clone(),
                source,
            }
        })?;
        let failed = |reason: String| ReleaseStoreError::FailedObjectWrite {
            object: name.clone(),
            reason,
        };
        let mut request = self
            .http
            .put(self.object_url(&object.name))
            .bearer_auth(token)
            .header(CONTENT_TYPE, object.content_type);
        if let Some(cache_control) = object.cache_control {
            request = request.header(CACHE_CONTROL, cache_control);
        }
        let response = request
            .body(object.bytes)
            .send()
            .await
            .map_err(|error| failed(format!("The request failed: {error}")))?;
        let status = response.status();
        if status == StatusCode::OK {
            return Ok(());
        }
        let body = response.text().await.unwrap_or_default();
        let body: String = body.chars().take(MAX_ERROR_BODY_CHARACTERS).collect();
        Err(failed(format!(
            "GCS answered status {} with the body {body}",
            status.as_u16()
        )))
    }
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
    use storage::implementations::repository::gcs::GcloudToken;
    use storage::implementations::repository::gcs::constants::GCS_STORAGE_URL;

    use super::*;

    #[test]
    fn should_keep_each_slash_of_the_name_when_building_the_object_url() {
        let storage_url = Url::parse(GCS_STORAGE_URL)
            .expect("Given the hardcoded GCS storage URL, the parse should always succeed");
        let store = GcsReleaseStore::new(
            "arkad-dev-516509-files",
            storage_url,
            Arc::new(GcloudToken::new()),
        )
        .expect("Given a valid storage URL, the creation of the store should always succeed");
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

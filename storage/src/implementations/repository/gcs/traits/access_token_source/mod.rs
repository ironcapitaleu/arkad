//! # Access Token Source
//!
//! Provides [`AccessTokenSource`], the trait through which [`GcsClient`](crate::implementations::repository::gcs::GcsClient) gets the
//! access token for each request.

use async_trait::async_trait;

use crate::error::BackendError;

/// Gives the OAuth 2.0 access token that a request to the GCS JSON API carries.
///
/// The code that builds a [`GcsClient`](crate::implementations::repository::gcs::GcsClient) chooses the source. On Cloud Run it is a
/// [`MetadataToken`](crate::implementations::repository::gcs::MetadataToken). Elsewhere it is a
/// [`GcloudToken`](crate::implementations::repository::gcs::GcloudToken). A source keeps a token as long as it is valid, so the
/// client can ask before each request.
#[async_trait]
pub trait AccessTokenSource: Send + Sync {
    /// Returns a valid access token.
    ///
    /// # Errors
    ///
    /// Returns a [`BackendError`] if the source cannot give a token.
    async fn access_token(&self) -> Result<String, BackendError>;
}

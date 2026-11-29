//! # Access Token Source
//!
//! Provides [`AccessTokenSource`], the trait through which [`GcsClient`](super::GcsClient) gets the
//! access token for each request.

use async_trait::async_trait;

use crate::error::BackendError;

/// Gives the OAuth 2.0 access token that a request to the GCS JSON API carries.
///
/// The code that builds a [`GcsClient`](super::GcsClient) chooses the source. On Cloud Run it is a
/// [`MetadataToken`](super::MetadataToken). A source keeps a token as long as it is valid, so the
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

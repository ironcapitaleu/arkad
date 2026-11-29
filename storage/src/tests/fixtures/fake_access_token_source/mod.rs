//! # Fake Access Token Source
//!
//! Provides [`FakeAccessTokenSource`], an
//! [`AccessTokenSource`](crate::implementations::repository::gcs::AccessTokenSource) that gives a
//! fixed answer, for the tests of the GCS client.

use async_trait::async_trait;

use crate::error::BackendError;
use crate::implementations::repository::gcs::AccessTokenSource;

/// The token that [`FakeAccessTokenSource::valid`] gives.
pub const FAKE_ACCESS_TOKEN: &str = "fake-token";

/// An access token source that gives the same answer on each call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FakeAccessTokenSource {
    answer: Result<String, BackendError>,
}

impl FakeAccessTokenSource {
    /// Returns a source that gives [`FAKE_ACCESS_TOKEN`].
    #[must_use]
    pub fn valid() -> Self {
        Self {
            answer: Ok(FAKE_ACCESS_TOKEN.to_owned()),
        }
    }

    /// Returns a source that fails with the error.
    #[must_use]
    pub const fn failing(error: BackendError) -> Self {
        Self { answer: Err(error) }
    }
}

#[async_trait]
impl AccessTokenSource for FakeAccessTokenSource {
    async fn access_token(&self) -> Result<String, BackendError> {
        self.answer.clone()
    }
}

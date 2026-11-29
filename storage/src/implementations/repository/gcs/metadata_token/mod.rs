//! # Metadata Token
//!
//! Provides [`MetadataToken`], the access token of the default service account, which the
//! metadata server of Cloud Run gives.
//!
//! ## Usage
//!
//! ```rust,no_run
//! use storage::implementations::repository::gcs::constants::METADATA_SERVER_URL;
//! use storage::implementations::repository::gcs::{AccessTokenSource, MetadataToken, Url};
//!
//! # #[tokio::main(flavor = "current_thread")]
//! # async fn main() {
//! let metadata_url = Url::parse(METADATA_SERVER_URL)
//!     .expect("Given the hardcoded metadata server URL, the parse should always succeed");
//! let token = MetadataToken::new(&metadata_url)
//!     .expect("Given the metadata server URL, the token URL should always form");
//! let _access_token = token
//!     .access_token()
//!     .await
//!     .expect("Given a run on Cloud Run, the metadata server should always give a token");
//! # }
//! ```

use std::fmt;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use reqwest::{Client, Url};
use serde::Deserialize;

use super::access_token_source::AccessTokenSource;
use super::constants::{
    CONNECT_TIMEOUT, METADATA_FLAVOR_HEADER, METADATA_FLAVOR_VALUE, METADATA_TOKEN_PATH,
    READ_TIMEOUT, TOKEN_REFRESH_MARGIN,
};
use super::error_text;
use crate::error::BackendError;

/// Fetches the access token from the metadata server, and keeps it until shortly before it
/// expires.
///
/// A caller asks for the token before each request. The first call fetches it. A later call
/// returns the kept token, until fewer than 5 minutes of its lifetime remain. Then the next call
/// fetches a new token. Two calls at the same time can both fetch. The later fetch replaces the
/// kept token.
///
/// The token requests use no proxy, so a proxy variable of the environment never sees the token.
pub struct MetadataToken {
    http: Client,
    url: Url,
    kept: Mutex<Option<KeptToken>>,
}

/// A token and the time after which a caller fetches a new one.
struct KeptToken {
    value: String,
    refresh_at: Instant,
}

/// The JSON body of a token answer of the metadata server.
#[derive(Deserialize)]
struct TokenAnswer {
    access_token: String,
    expires_in: u64,
}

impl MetadataToken {
    /// Creates a [`MetadataToken`] that asks the metadata server at the base URL.
    ///
    /// # Errors
    ///
    /// Returns [`BackendError::FailedOperation`] if the base URL and the token path form no URL,
    /// or if the HTTP client cannot start.
    pub fn new(metadata_url: &Url) -> Result<Self, BackendError> {
        let url = metadata_url.join(METADATA_TOKEN_PATH).map_err(|error| {
            BackendError::failed_operation(format!(
                "Failed to form the token URL of metadata server '{metadata_url}': {error}"
            ))
        })?;
        let http = Client::builder()
            .no_proxy()
            .connect_timeout(CONNECT_TIMEOUT)
            .read_timeout(READ_TIMEOUT)
            .build()
            .map_err(|error| {
                BackendError::failed_operation(format!(
                    "Failed to build the HTTP client of the metadata server: {}",
                    error_text(&error)
                ))
            })?;
        Ok(Self {
            http,
            url,
            kept: Mutex::new(None),
        })
    }

    /// Returns the kept token if it exists and `now` is before its refresh time.
    fn kept_value(&self, now: Instant) -> Option<String> {
        self.lock()
            .as_ref()
            .filter(|kept| now < kept.refresh_at)
            .map(|kept| kept.value.clone())
    }

    /// Asks the metadata server for a new token.
    async fn fetch(&self) -> Result<TokenAnswer, BackendError> {
        let response = self
            .http
            .get(self.url.clone())
            .header(METADATA_FLAVOR_HEADER, METADATA_FLAVOR_VALUE)
            .send()
            .await
            .map_err(|error| {
                BackendError::unreachable_storage(format!(
                    "Failed to reach the metadata server for an access token: {}",
                    error_text(&error)
                ))
            })?;
        let status = response.status();
        let body = response.bytes().await.map_err(|error| {
            BackendError::unreachable_storage(format!(
                "Failed to read the token answer of the metadata server: {}",
                error_text(&error)
            ))
        })?;
        if !status.is_success() {
            return Err(BackendError::unauthorized_access(format!(
                "Metadata server answered status {} to the token request",
                status.as_u16()
            )));
        }
        serde_json::from_slice(&body).map_err(|error| {
            BackendError::unauthorized_access(format!(
                "Metadata server answered with no valid token: {error}"
            ))
        })
    }

    /// Locks the kept token. A panic of another holder leaves the token whole, so the lock
    /// ignores the poison.
    fn lock(&self) -> std::sync::MutexGuard<'_, Option<KeptToken>> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[async_trait]
impl AccessTokenSource for MetadataToken {
    /// Returns the kept token, or fetches a new one if none is kept or the kept one is about to
    /// expire.
    ///
    /// # Errors
    ///
    /// Returns:
    /// - [`BackendError::UnreachableStorage`] if the request to the metadata server fails.
    /// - [`BackendError::UnauthorizedAccess`] if the metadata server answers with a status other
    ///   than 200, or with a body that holds no token.
    async fn access_token(&self) -> Result<String, BackendError> {
        if let Some(value) = self.kept_value(Instant::now()) {
            return Ok(value);
        }
        let fetched_at = Instant::now();
        let answer = self.fetch().await?;
        let lifetime = Duration::from_secs(answer.expires_in);
        *self.lock() = Some(KeptToken {
            value: answer.access_token.clone(),
            refresh_at: fetched_at + lifetime.saturating_sub(TOKEN_REFRESH_MARGIN),
        });
        Ok(answer.access_token)
    }
}

impl fmt::Debug for MetadataToken {
    /// Prints the URL and whether a token is kept, never the token.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MetadataToken")
            .field("url", &self.url.as_str())
            .field("kept", &self.lock().is_some())
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::tests::fixtures::fake_gcs_server::{FakeGcsServer, answer};

    const TOKEN_ANSWER: &str =
        r#"{"access_token":"fake-token","expires_in":3599,"token_type":"Bearer"}"#;

    fn token_of(server: &FakeGcsServer) -> MetadataToken {
        MetadataToken::new(&server.url())
            .expect("Given the URL of a local server, the token URL should always form")
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_metadata_token() {
        implements_auto_traits::<MetadataToken>();
    }

    #[tokio::test]
    async fn should_return_the_token_of_the_metadata_server_when_none_is_kept() {
        let server = FakeGcsServer::start(vec![answer(200, TOKEN_ANSWER)]).await;
        let token = token_of(&server);

        let expected_result = Ok("fake-token".to_owned());

        let result = token.access_token().await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_send_the_metadata_flavor_header_when_fetching_the_token() {
        let server = FakeGcsServer::start(vec![answer(200, TOKEN_ANSWER)]).await;
        let token = token_of(&server);

        let expected_result = Some("Google".to_owned());

        let _token = token.access_token().await;
        let result = server.requests()[0].header("metadata-flavor");

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_ask_the_token_path_when_fetching_the_token() {
        let server = FakeGcsServer::start(vec![answer(200, TOKEN_ANSWER)]).await;
        let token = token_of(&server);

        let expected_result =
            "GET /computeMetadata/v1/instance/service-accounts/default/token HTTP/1.1";

        let _token = token.access_token().await;
        let result = server.requests()[0].request_line().to_owned();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_fetch_once_when_the_kept_token_has_not_expired() {
        let server = FakeGcsServer::start(vec![answer(200, TOKEN_ANSWER)]).await;
        let token = token_of(&server);

        let expected_result = 1;

        let _first = token.access_token().await;
        let _second = token.access_token().await;
        let result = server.requests().len();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_fetch_again_when_the_token_expires_within_the_refresh_margin() {
        let short_answer = r#"{"access_token":"fake-token","expires_in":60}"#;
        let server =
            FakeGcsServer::start(vec![answer(200, short_answer), answer(200, short_answer)]).await;
        let token = token_of(&server);

        let expected_result = 2;

        let _first = token.access_token().await;
        let _second = token.access_token().await;
        let result = server.requests().len();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_the_new_token_when_the_kept_token_expires_within_the_refresh_margin() {
        let server = FakeGcsServer::start(vec![
            answer(200, r#"{"access_token":"old-token","expires_in":60}"#),
            answer(200, r#"{"access_token":"new-token","expires_in":3599}"#),
        ])
        .await;
        let token = token_of(&server);

        let expected_result = Ok("new-token".to_owned());

        let _first = token.access_token().await;
        let result = token.access_token().await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_unauthorized_access_when_the_metadata_server_answers_404() {
        let server = FakeGcsServer::start(vec![answer(404, "Not Found")]).await;
        let token = token_of(&server);

        let expected_result = Err(BackendError::unauthorized_access(
            "Metadata server answered status 404 to the token request",
        ));

        let result = token.access_token().await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_unauthorized_access_when_the_answer_holds_no_token() {
        let server = FakeGcsServer::start(vec![answer(200, "{}")]).await;
        let token = token_of(&server);

        let expected_result = Err(BackendError::unauthorized_access(
            "Metadata server answered with no valid token: missing field `access_token` at line 1 column 2",
        ));

        let result = token.access_token().await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_print_no_token_when_formatting_for_debug() {
        let server = FakeGcsServer::start(vec![answer(200, TOKEN_ANSWER)]).await;
        let token = token_of(&server);

        let expected_result = format!(
            "MetadataToken {{ url: \"{}computeMetadata/v1/instance/service-accounts/default/token\", kept: true, .. }}",
            server.url()
        );

        let _token = token.access_token().await;
        let result = format!("{token:?}");

        assert_eq!(result, expected_result);
    }
}

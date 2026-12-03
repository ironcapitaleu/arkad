//! # GCS Access
//!
//! Provides the access token source and the storage URL that a run gives each GCS client, and the
//! rules that pick them from the environment.

use async_trait::async_trait;
use storage::BackendError;
use storage::implementations::repository::gcs::constants::{GCS_STORAGE_URL, METADATA_SERVER_URL};
use storage::implementations::repository::gcs::{
    AccessTokenSource, GcloudToken, MetadataToken, Url,
};

use crate::setting::{SettingError, invalid};

/// The environment variable that points a run at a GCS emulator, by its base URL.
pub const GCS_STORAGE_URL_ENV_VAR: &str = "ARKAD_GCS_STORAGE_URL";

/// The placeholder token that a run against an emulator sends. An emulator checks no token.
pub const EMULATOR_TOKEN: &str = "emulator";

/// The access token source of a run.
///
/// A run against an emulator sends [`EMULATOR_TOKEN`], so it needs no `gcloud` and sends no real
/// token to a host outside Google. On Cloud Run, the token comes from the metadata server.
/// Elsewhere, a laptop or a CI job, it comes from the active `gcloud` login, because no metadata
/// server answers there.
#[derive(Debug)]
pub enum RunToken {
    /// The placeholder token of a run against an emulator.
    Emulator,
    /// The token of the service account of the Cloud Run job.
    Metadata(MetadataToken),
    /// The token of the local `gcloud` login.
    Gcloud(GcloudToken),
}

impl RunToken {
    /// Creates the source of a run. A set `ARKAD_GCS_STORAGE_URL` (`storage_url_value`) picks
    /// [`RunToken::Emulator`], whatever `on_cloud_run` says. Creating fetches no token.
    ///
    /// # Errors
    ///
    /// Returns the error of [`MetadataToken::new`].
    pub fn new(
        on_cloud_run: bool,
        storage_url_value: Option<&String>,
    ) -> Result<Self, BackendError> {
        if storage_url_value.is_some() {
            return Ok(Self::Emulator);
        }
        if !on_cloud_run {
            return Ok(Self::Gcloud(GcloudToken::new()));
        }
        let metadata_url = Url::parse(METADATA_SERVER_URL)
            .expect("Given the hardcoded metadata server URL, the parse should always succeed");
        Ok(Self::Metadata(MetadataToken::new(&metadata_url)?))
    }
}

#[async_trait]
impl AccessTokenSource for RunToken {
    /// Returns the token of the source of the run.
    ///
    /// # Errors
    ///
    /// Returns the error of [`AccessTokenSource::access_token`] of the source.
    async fn access_token(&self) -> Result<String, BackendError> {
        match self {
            Self::Emulator => Ok(EMULATOR_TOKEN.to_owned()),
            Self::Metadata(token) => token.access_token().await,
            Self::Gcloud(token) => token.access_token().await,
        }
    }
}

/// Returns the base URL of the GCS JSON API that `value` of `ARKAD_GCS_STORAGE_URL` names, or
/// [`GCS_STORAGE_URL`] if the variable is unset.
///
/// # Errors
///
/// Returns [`SettingError::InvalidSetting`] if the value is empty, is no URL, or is a URL that takes
/// no path, such as `mailto:x`.
pub fn storage_url(value: Option<&String>) -> Result<Url, SettingError> {
    let Some(value) = value else {
        return Ok(Url::parse(GCS_STORAGE_URL)
            .expect("Given the hardcoded GCS base URL, the parse should always succeed"));
    };
    Url::parse(value)
        .ok()
        .filter(|url| !url.cannot_be_a_base())
        .ok_or_else(|| invalid(GCS_STORAGE_URL_ENV_VAR, value))
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_run_token() {
        implements_auto_traits::<RunToken>();
    }

    #[test]
    fn should_take_the_metadata_token_when_the_run_is_on_cloud_run() {
        let on_cloud_run = true;
        let storage_url_value = None;

        let expected_result = Ok(true);

        let result = RunToken::new(on_cloud_run, storage_url_value)
            .map(|token| matches!(token, RunToken::Metadata(_)));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_gcloud_token_when_the_run_is_not_on_cloud_run() {
        let on_cloud_run = false;
        let storage_url_value = None;

        let expected_result = Ok(true);

        let result = RunToken::new(on_cloud_run, storage_url_value)
            .map(|token| matches!(token, RunToken::Gcloud(_)));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_emulator_token_when_the_storage_url_is_set_outside_cloud_run() {
        let on_cloud_run = false;
        let storage_url_value = "http://localhost:4443".to_owned();

        let expected_result = Ok(true);

        let result = RunToken::new(on_cloud_run, Some(&storage_url_value))
            .map(|token| matches!(token, RunToken::Emulator));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_take_the_emulator_token_when_the_storage_url_is_set_on_cloud_run() {
        let on_cloud_run = true;
        let storage_url_value = "http://localhost:4443".to_owned();

        let expected_result = Ok(true);

        let result = RunToken::new(on_cloud_run, Some(&storage_url_value))
            .map(|token| matches!(token, RunToken::Emulator));

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_the_placeholder_token_when_the_run_uses_an_emulator() {
        let token = RunToken::Emulator;

        let expected_result = Ok("emulator".to_owned());

        let result = token.access_token().await;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_gcs_storage_url_when_the_variable_is_unset() {
        let value = None;

        let expected_result = Ok(Url::parse("https://storage.googleapis.com")
            .expect("Given a hardcoded URL, the parse should always succeed"));

        let result = storage_url(value);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_given_url_when_the_variable_names_an_emulator() {
        let value = "http://localhost:4443".to_owned();

        let expected_result = Ok(Url::parse("http://localhost:4443")
            .expect("Given a hardcoded URL, the parse should always succeed"));

        let result = storage_url(Some(&value));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_invalid_setting_when_the_variable_is_empty() {
        let value = String::new();

        let expected_result = Err(invalid(GCS_STORAGE_URL_ENV_VAR, ""));

        let result = storage_url(Some(&value));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_invalid_setting_when_the_variable_is_no_url() {
        let value = "storage.googleapis.com".to_owned();

        let expected_result = Err(invalid(GCS_STORAGE_URL_ENV_VAR, "storage.googleapis.com"));

        let result = storage_url(Some(&value));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_invalid_setting_when_the_url_takes_no_path() {
        let value = "mailto:x".to_owned();

        let expected_result = Err(invalid(GCS_STORAGE_URL_ENV_VAR, "mailto:x"));

        let result = storage_url(Some(&value));

        assert_eq!(result, expected_result);
    }
}

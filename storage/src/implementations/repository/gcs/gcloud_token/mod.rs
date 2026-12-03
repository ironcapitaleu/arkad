//! # Gcloud Token
//!
//! Provides [`GcloudToken`], the access token of the local `gcloud` login, for a run outside
//! Cloud Run.
//!
//! ## Usage
//!
//! ```rust,no_run
//! use storage::implementations::repository::gcs::{AccessTokenSource, GcloudToken};
//!
//! # #[tokio::main(flavor = "current_thread")]
//! # async fn main() {
//! let token = GcloudToken::new();
//! let _access_token = token
//!     .access_token()
//!     .await
//!     .expect("Given a logged-in gcloud, the config helper should always print a token");
//! # }
//! ```

use std::ffi::OsString;
use std::fmt;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use tokio::process::Command;

use super::constants::{
    GCLOUD_PROGRAM, GCLOUD_TIMEOUT, GCLOUD_TOKEN_ARGUMENTS, GCLOUD_TOKEN_KEEP,
    MAX_ERROR_BODY_CHARACTERS,
};
use super::traits::AccessTokenSource;
use crate::error::BackendError;

/// Runs `gcloud config config-helper` for the access token of the active login, and keeps the
/// token for 5 minutes.
///
/// The helper prints a token that stays valid for at least 10 minutes, and refreshes it if
/// needed. So a kept token is valid for at least 5 more minutes on each use. The first call and
/// each call after the 5 minutes run `gcloud`. Two calls at the same time can both run it. The
/// later run replaces the kept token. A run that prints no token within 60 seconds is killed.
pub struct GcloudToken {
    program: OsString,
    arguments: Vec<OsString>,
    timeout: Duration,
    kept: Mutex<Option<KeptToken>>,
}

/// A token and the time after which a caller asks `gcloud` again.
struct KeptToken {
    value: String,
    refresh_at: Instant,
}

impl GcloudToken {
    /// Creates a [`GcloudToken`] that runs the `gcloud` on the `PATH`. Creating runs nothing.
    #[must_use]
    pub fn new() -> Self {
        Self::command(GCLOUD_PROGRAM, GCLOUD_TOKEN_ARGUMENTS)
    }

    /// Creates a [`GcloudToken`] that runs `program` with `arguments`.
    fn command<I>(program: impl Into<OsString>, arguments: I) -> Self
    where
        I: IntoIterator,
        I::Item: Into<OsString>,
    {
        Self {
            program: program.into(),
            arguments: arguments.into_iter().map(Into::into).collect(),
            timeout: GCLOUD_TIMEOUT,
            kept: Mutex::new(None),
        }
    }

    /// Returns the kept token if it exists and `now` is before its refresh time.
    fn kept_value(&self, now: Instant) -> Option<String> {
        self.lock()
            .as_ref()
            .filter(|kept| now < kept.refresh_at)
            .map(|kept| kept.value.clone())
    }

    /// Runs the program and returns the token it prints.
    async fn fetch(&self) -> Result<String, BackendError> {
        let program = self.program.to_string_lossy();
        let run = Command::new(&self.program)
            .args(&self.arguments)
            .kill_on_drop(true)
            .output();
        let output = tokio::time::timeout(self.timeout, run)
            .await
            .map_err(|_| {
                BackendError::failed_operation(format!(
                    "'{program}' printed no access token within the time limit of {} s",
                    self.timeout.as_secs()
                ))
            })?
            .map_err(|error| {
                BackendError::failed_operation(format!(
                    "Failed to run '{program}' for an access token: {error}"
                ))
            })?;
        if !output.status.success() {
            let message: String = String::from_utf8_lossy(&output.stderr)
                .trim()
                .chars()
                .take(MAX_ERROR_BODY_CHARACTERS)
                .collect();
            return Err(BackendError::unauthorized_access(format!(
                "'{program}' failed to print an access token, {}, stderr: '{message}'",
                output.status
            )));
        }
        let token = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        if token.is_empty() {
            return Err(BackendError::unauthorized_access(format!(
                "'{program}' printed no access token"
            )));
        }
        Ok(token)
    }

    /// Locks the kept token. A panic of another holder leaves the token whole, so the lock
    /// ignores the poison.
    fn lock(&self) -> std::sync::MutexGuard<'_, Option<KeptToken>> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Default for GcloudToken {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl AccessTokenSource for GcloudToken {
    /// Returns the kept token, or runs `gcloud` if none is kept or the kept one is 5 minutes old.
    ///
    /// # Errors
    ///
    /// Returns:
    /// - [`BackendError::FailedOperation`] if the program cannot start, for example because no
    ///   `gcloud` is on the `PATH`, or prints no token within 60 seconds.
    /// - [`BackendError::UnauthorizedAccess`] if the program fails, for example because no login
    ///   is active, or prints no token.
    async fn access_token(&self) -> Result<String, BackendError> {
        if let Some(value) = self.kept_value(Instant::now()) {
            return Ok(value);
        }
        let fetched_at = Instant::now();
        let token = self.fetch().await?;
        *self.lock() = Some(KeptToken {
            value: token.clone(),
            refresh_at: fetched_at + GCLOUD_TOKEN_KEEP,
        });
        Ok(token)
    }
}

impl fmt::Debug for GcloudToken {
    /// Prints the command and whether a token is kept, never the token.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GcloudToken")
            .field("program", &self.program)
            .field("arguments", &self.arguments)
            .field("timeout", &self.timeout)
            .field("kept", &self.lock().is_some())
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::tests::fixtures::fake_access_token_source::FAKE_ACCESS_TOKEN;

    /// Returns a source that runs the shell `script`, which stands in for `gcloud`.
    fn script(script: &str) -> GcloudToken {
        GcloudToken::command("sh", ["-c", script])
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_gcloud_token() {
        implements_auto_traits::<GcloudToken>();
    }

    #[tokio::test]
    async fn should_return_the_printed_token_when_none_is_kept() {
        let token = script(&format!("echo {FAKE_ACCESS_TOKEN}"));

        let expected_result = Ok(FAKE_ACCESS_TOKEN.to_owned());

        let result = token.access_token().await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_pass_the_arguments_of_the_config_helper_when_running_gcloud() {
        let token = GcloudToken::command("echo", GCLOUD_TOKEN_ARGUMENTS);

        let expected_result = Ok(
            "config config-helper --min-expiry=10m --format=value(credential.access_token)"
                .to_owned(),
        );

        let result = token.access_token().await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_run_once_when_the_kept_token_is_younger_than_the_keep_time() {
        let directory = tempfile::TempDir::new()
            .expect("Given a writable temporary directory, creating it should succeed");
        let calls = directory.path().join("calls");
        let token = GcloudToken::command(
            "sh",
            [
                "-c".into(),
                format!("echo run >> \"$1\"; echo {FAKE_ACCESS_TOKEN}"),
                "sh".into(),
                calls.display().to_string(),
            ],
        );

        let expected_result = "run\n";

        let _first = token.access_token().await;
        let _second = token.access_token().await;
        let result = std::fs::read_to_string(&calls)
            .expect("Given a script that appends a line on each run, the file should exist");

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_unauthorized_access_when_gcloud_fails() {
        let token =
            script("echo 'You do not currently have an active account selected.' >&2; exit 1");

        let expected_result = Err(BackendError::unauthorized_access(
            "'sh' failed to print an access token, exit status: 1, stderr: 'You do not currently have an active account selected.'",
        ));

        let result = token.access_token().await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_unauthorized_access_when_gcloud_prints_no_token() {
        let token = script("echo");

        let expected_result = Err(BackendError::unauthorized_access(
            "'sh' printed no access token",
        ));

        let result = token.access_token().await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_operation_when_the_program_is_missing() {
        let token = GcloudToken::command("arkad-no-such-program", GCLOUD_TOKEN_ARGUMENTS);

        let expected_result = Err(BackendError::failed_operation(
            "Failed to run 'arkad-no-such-program' for an access token: No such file or directory (os error 2)",
        ));

        let result = token.access_token().await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_print_no_token_when_formatting_for_debug() {
        let token = script(&format!("echo {FAKE_ACCESS_TOKEN}"));

        let expected_result = format!(
            "GcloudToken {{ program: \"sh\", arguments: [\"-c\", \"echo {FAKE_ACCESS_TOKEN}\"], timeout: 60s, kept: true, .. }}"
        );

        let _token = token.access_token().await;
        let result = format!("{token:?}");

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_keep_no_token_when_the_keep_time_has_passed() {
        let token = script(&format!("echo {FAKE_ACCESS_TOKEN}"));
        let _token = token.access_token().await;
        let refresh_at = token
            .lock()
            .as_ref()
            .expect("Given a run that printed a token, the source should keep it")
            .refresh_at;

        let expected_result = None;

        let result = token.kept_value(refresh_at);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_operation_when_gcloud_prints_no_token_within_the_timeout() {
        let mut token = script("sleep 5");
        token.timeout = Duration::from_secs(1);

        let expected_result = Err(BackendError::failed_operation(
            "'sh' printed no access token within the time limit of 1 s",
        ));

        let result = token.access_token().await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_keep_500_characters_of_stderr_when_gcloud_fails_with_a_long_message() {
        let token = script("printf 'x%.0s' $(seq 600) >&2; exit 1");

        let expected_result = Err(BackendError::unauthorized_access(format!(
            "'sh' failed to print an access token, exit status: 1, stderr: '{}'",
            "x".repeat(500)
        )));

        let result = token.access_token().await;

        assert_eq!(result, expected_result);
    }
}

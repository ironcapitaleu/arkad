//! # Error
//!
//! Provides the [`ApiError`] that a client sees and its [`Problem`] body.
//!
//! A handler answers with an [`ApiError`]. The
//! [`render_problem`](crate::middleware::problem::render_problem) middleware writes the body,
//! because the body carries the ID of the request, and only the request holds it.
//!
//! ## Modules
//!
//! - [`problem`]: The RFC 9457 [`Problem`] body of an error response.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use jiff::Timestamp;
use thiserror::Error;

use crate::shared::fiscal_period::UnsupportedFiscalPeriod;
use crate::shared::pascal_case::InvalidPascalCase;
use crate::shared::period::UnsupportedPeriod;
use crate::shared::window::Window;
use crate::traits::token_verifier::TokenError;

pub mod problem;

pub use problem::{ParameterError, Problem};

/// Separates the failures that a client sees, with one variant per error code of `/v1`.
#[non_exhaustive]
#[derive(Debug, Error, Clone, Copy, PartialEq, Eq)]
pub enum ApiError {
    /// No route matches the path of the request.
    #[error("[NotFound] No route matches the path")]
    NotFound,

    /// The server failed to answer the request. The body carries no internal detail.
    #[error("[InternalError] The server failed to answer the request")]
    InternalError,

    /// The route exists in the contract, but the server has no data to answer it yet.
    #[error("[NotImplemented] The server does not answer the route yet")]
    NotImplemented,

    /// The request has no `Authorization: Bearer` header.
    #[error("[MissingCredentials] The request has no bearer credential")]
    MissingCredentials,

    /// The credential of the request fails its check.
    #[error("[InvalidCredentials] The credential of the request fails its check")]
    InvalidCredentials,
    /// The API key of the request is revoked.
    #[error("[RevokedApiKey] The API key of the request is revoked")]
    RevokedApiKey,
    /// The plan of the account does not include the request.
    #[error("[PlanRequired] The plan of the account does not include the request")]
    PlanRequired,
    /// The route accepts a login token only, and the request sent an API key.
    #[error("[LoginRequired] The route accepts a login token only")]
    LoginRequired,
    /// The route accepts an API key only, and the request sent another credential.
    #[error("[ApiKeyRequired] The route accepts an API key only")]
    ApiKeyRequired,
    /// A parameter of the request is missing, malformed, or out of range.
    #[error("[InvalidParameter] Parameter '{parameter}' is invalid, Reason: '{reason}'")]
    InvalidParameter {
        /// The name of the parameter, `body` for a body that is not the expected JSON, or
        /// `Content-Type` for a request without a JSON content type.
        parameter: &'static str,
        /// Why the value fails, for people.
        reason: &'static str,
    },
    /// The account already holds the most active API keys it can hold.
    #[error("[ApiKeyLimitReached] The account holds the most active API keys")]
    ApiKeyLimitReached,
    /// An active API key of the account already has the name.
    #[error("[ApiKeyNameTaken] An active API key of the account has the name")]
    ApiKeyNameTaken,
    /// The account has no API key with the ID. A key of another account gets the same error.
    #[error("[ApiKeyNotFound] The account has no API key with the ID")]
    ApiKeyNotFound,
    /// The account used the daily limit of its channel.
    #[error("[QuotaExceeded] The account used its daily limit until '{resets_at}'")]
    QuotaExceeded {
        /// The next 00:00 UTC, when the daily limit resets.
        resets_at: Timestamp,
    },
    /// The account passed the per-minute limit of its channel.
    #[error("[RateLimited] The account passed its per-minute limit until '{resets_at}'")]
    RateLimited {
        /// The start of the next clock minute, when the per-minute limit resets.
        resets_at: Timestamp,
    },
}

impl ApiError {
    /// Returns the HTTP status of the response.
    #[must_use]
    pub const fn status(self) -> StatusCode {
        match self {
            Self::NotFound | Self::ApiKeyNotFound => StatusCode::NOT_FOUND,
            Self::InternalError => StatusCode::INTERNAL_SERVER_ERROR,
            Self::NotImplemented => StatusCode::NOT_IMPLEMENTED,
            Self::MissingCredentials
            | Self::InvalidCredentials
            | Self::RevokedApiKey
            | Self::ApiKeyRequired => StatusCode::UNAUTHORIZED,
            Self::LoginRequired | Self::PlanRequired => StatusCode::FORBIDDEN,
            Self::InvalidParameter { .. } => StatusCode::BAD_REQUEST,
            Self::ApiKeyLimitReached | Self::ApiKeyNameTaken => StatusCode::CONFLICT,
            Self::QuotaExceeded { .. } | Self::RateLimited { .. } => StatusCode::TOO_MANY_REQUESTS,
        }
    }

    /// Returns the stable code that a client program checks, for example `not_found`.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::NotFound => "not_found",
            Self::InternalError => "internal_error",
            Self::NotImplemented => "not_implemented",
            Self::MissingCredentials => "missing_credentials",
            Self::InvalidCredentials => "invalid_credentials",
            Self::RevokedApiKey => "revoked_api_key",
            Self::PlanRequired => "plan_required",
            Self::LoginRequired => "login_required",
            Self::ApiKeyRequired => "api_key_required",
            Self::InvalidParameter { .. } => "invalid_parameter",
            Self::ApiKeyLimitReached => "api_key_limit_reached",
            Self::ApiKeyNameTaken => "api_key_name_taken",
            Self::ApiKeyNotFound => "api_key_not_found",
            Self::QuotaExceeded { .. } => "quota_exceeded",
            Self::RateLimited { .. } => "rate_limited",
        }
    }

    /// Returns the short summary for people, for example `Not found`.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::NotFound => "Not found",
            Self::InternalError => "Internal error",
            Self::NotImplemented => "Not implemented",
            Self::MissingCredentials => "Missing credentials",
            Self::InvalidCredentials => "Invalid credentials",
            Self::RevokedApiKey => "Revoked API key",
            Self::PlanRequired => "Plan required",
            Self::LoginRequired => "Login required",
            Self::ApiKeyRequired => "API key required",
            Self::InvalidParameter { .. } => "Invalid parameter",
            Self::ApiKeyLimitReached => "API key limit reached",
            Self::ApiKeyNameTaken => "API key name taken",
            Self::ApiKeyNotFound => "API key not found",
            Self::QuotaExceeded { .. } => "Daily quota exceeded",
            Self::RateLimited { .. } => "Rate limit exceeded",
        }
    }

    /// Returns the `WWW-Authenticate` challenge of a `401`, as RFC 6750 defines it for bearer
    /// tokens, or `None` for every other status.
    #[must_use]
    pub const fn challenge(self) -> Option<&'static str> {
        match self {
            Self::MissingCredentials => Some("Bearer"),
            Self::InvalidCredentials | Self::RevokedApiKey | Self::ApiKeyRequired => {
                Some(r#"Bearer error="invalid_token""#)
            }
            Self::NotFound
            | Self::InternalError
            | Self::NotImplemented
            | Self::LoginRequired
            | Self::PlanRequired
            | Self::InvalidParameter { .. }
            | Self::ApiKeyLimitReached
            | Self::ApiKeyNameTaken
            | Self::ApiKeyNotFound
            | Self::QuotaExceeded { .. }
            | Self::RateLimited { .. } => None,
        }
    }

    /// Returns the explanation of the failure for people.
    #[must_use]
    pub const fn detail(self) -> &'static str {
        match self {
            Self::NotFound => "The path does not exist.",
            Self::InternalError => "The server failed to answer the request.",
            Self::NotImplemented => "The server does not answer this route yet.",
            Self::MissingCredentials => "The request has no `Authorization: Bearer` header.",
            Self::InvalidCredentials => {
                "The API key is unknown, or the login token fails its check. A token fails if it is malformed, expired, not signed by Supabase, or of a kind that this route does not accept."
            }
            Self::RevokedApiKey => "The API key is revoked. Create a new key to call the API.",
            Self::PlanRequired => "The plan of the account does not include this request.",
            Self::LoginRequired => "This route accepts a login token only, not an API key.",
            Self::ApiKeyRequired => "This route accepts an API key only, not a login token.",
            Self::InvalidParameter { .. } => "1 parameter is invalid.",
            Self::ApiKeyLimitReached => {
                "The account already holds 10 active API keys. Revoke one to create another."
            }
            Self::ApiKeyNameTaken => {
                "An active API key of the account already has this name. Choose another name, or revoke that key."
            }
            Self::ApiKeyNotFound => "The account has no API key with this ID.",
            Self::QuotaExceeded { .. } => {
                "The account used its daily limit of calls. The limit resets at 00:00 UTC."
            }
            Self::RateLimited { .. } => {
                "The account passed its limit of calls per minute. Retry after the number of seconds in the Retry-After header."
            }
        }
    }

    /// Returns the window whose limit rejected the call, and the time it resets, or `None` for
    /// every error but a `429`.
    #[must_use]
    pub const fn limit_reset(self) -> Option<(Window, Timestamp)> {
        match self {
            Self::QuotaExceeded { resets_at } => Some((Window::Day, resets_at)),
            Self::RateLimited { resets_at } => Some((Window::Minute, resets_at)),
            _ => None,
        }
    }

    /// Returns the bad parameter of an [`ApiError::InvalidParameter`], or `None` for every other
    /// error.
    #[must_use]
    pub const fn parameter_error(self) -> Option<(&'static str, &'static str)> {
        match self {
            Self::InvalidParameter { parameter, reason } => Some((parameter, reason)),
            _ => None,
        }
    }
}

impl IntoResponse for ApiError {
    /// Answers with the status of the error and an empty body.
    ///
    /// The response carries the error in its extensions.
    /// [`render_problem`](crate::middleware::problem::render_problem) replaces the response with
    /// the [`Problem`] body.
    fn into_response(self) -> Response {
        let mut response = self.status().into_response();
        response.extensions_mut().insert(self);
        response
    }
}

impl From<UnsupportedFiscalPeriod> for ApiError {
    /// Converts an [`UnsupportedFiscalPeriod`] into [`ApiError::InternalError`], because the
    /// period comes from the server and not from the client.
    fn from(_: UnsupportedFiscalPeriod) -> Self {
        Self::InternalError
    }
}

impl From<UnsupportedPeriod> for ApiError {
    /// Converts an [`UnsupportedPeriod`] into [`ApiError::InternalError`], because the period
    /// comes from the server and not from the client.
    fn from(_: UnsupportedPeriod) -> Self {
        Self::InternalError
    }
}

impl From<InvalidPascalCase> for ApiError {
    /// Converts an [`InvalidPascalCase`] into [`ApiError::InternalError`], because the name comes
    /// from the server and not from the client.
    fn from(_: InvalidPascalCase) -> Self {
        Self::InternalError
    }
}

impl From<TokenError> for ApiError {
    /// Converts a [`TokenError`] into [`ApiError::InternalError`] if the verifier cannot fetch its
    /// signing keys, and into [`ApiError::InvalidCredentials`] otherwise.
    fn from(error: TokenError) -> Self {
        match error {
            TokenError::FailedKeyFetch { .. } => Self::InternalError,
            TokenError::InvalidTokenFormat { .. }
            | TokenError::InvalidSignature
            | TokenError::UnknownSigningKey { .. }
            | TokenError::ExpiredToken { .. }
            | TokenError::InvalidClaim { .. }
            | TokenError::InvalidSubject { .. } => Self::InvalidCredentials,
        }
    }
}

/// Answers a request that no route matches with [`ApiError::NotFound`].
// axum requires an async handler. This one has nothing to await.
#[allow(clippy::unused_async)]
pub async fn not_found() -> ApiError {
    ApiError::NotFound
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::traits::api_key_repository::MAX_ACTIVE_API_KEYS_PER_ACCOUNT;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}

    #[test]
    const fn should_implement_auto_traits_for_api_error() {
        implements_auto_traits::<ApiError>();
    }

    #[test]
    fn should_name_the_key_limit_in_the_detail_for_api_key_limit_reached() {
        let error = ApiError::ApiKeyLimitReached;

        let expected_result = format!(
            "The account already holds {MAX_ACTIVE_API_KEYS_PER_ACCOUNT} active API keys. Revoke one to create another."
        );

        let result = error.detail();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_answer_429_when_quota_exceeded_becomes_a_response() {
        let error = ApiError::QuotaExceeded {
            resets_at: Timestamp::UNIX_EPOCH,
        };

        let expected_result = StatusCode::TOO_MANY_REQUESTS;

        let result = error.into_response().status();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_answer_429_when_rate_limited_becomes_a_response() {
        let error = ApiError::RateLimited {
            resets_at: Timestamp::UNIX_EPOCH,
        };

        let expected_result = StatusCode::TOO_MANY_REQUESTS;

        let result = error.into_response().status();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_contract_code_for_quota_exceeded() {
        let error = ApiError::QuotaExceeded {
            resets_at: Timestamp::UNIX_EPOCH,
        };

        let expected_result = "quota_exceeded";

        let result = error.code();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_contract_code_for_rate_limited() {
        let error = ApiError::RateLimited {
            resets_at: Timestamp::UNIX_EPOCH,
        };

        let expected_result = "rate_limited";

        let result = error.code();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_day_window_and_its_reset_for_quota_exceeded() {
        let resets_at = Timestamp::from_second(86_400)
            .expect("Given a small number of seconds, the timestamp should always be in range");
        let error = ApiError::QuotaExceeded { resets_at };

        let expected_result = Some((Window::Day, resets_at));

        let result = error.limit_reset();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_minute_window_and_its_reset_for_rate_limited() {
        let resets_at = Timestamp::from_second(60)
            .expect("Given a small number of seconds, the timestamp should always be in range");
        let error = ApiError::RateLimited { resets_at };

        let expected_result = Some((Window::Minute, resets_at));

        let result = error.limit_reset();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_limit_reset_for_not_found() {
        let error = ApiError::NotFound;

        let expected_result = None;

        let result = error.limit_reset();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_answer_404_when_not_found_becomes_a_response() {
        let error = ApiError::NotFound;

        let expected_result = StatusCode::NOT_FOUND;

        let result = error.into_response().status();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_carry_the_error_in_the_extensions_when_not_found_becomes_a_response() {
        let error = ApiError::NotFound;

        let expected_result = Some(&ApiError::NotFound);

        let response = error.into_response();
        let result = response.extensions().get::<ApiError>();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_format_display_as_expected_for_not_found() {
        let error = ApiError::NotFound;

        let expected_result = "[NotFound] No route matches the path";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_become_internal_error_when_converting_invalid_pascal_case() {
        let error = InvalidPascalCase::new("netIncome");

        let expected_result = ApiError::InternalError;

        let result = ApiError::from(error);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_answer_501_when_not_implemented_becomes_a_response() {
        let error = ApiError::NotImplemented;

        let expected_result = StatusCode::NOT_IMPLEMENTED;

        let result = error.into_response().status();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_format_display_as_expected_for_not_implemented() {
        let error = ApiError::NotImplemented;

        let expected_result = "[NotImplemented] The server does not answer the route yet";

        let result = error.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_become_internal_error_when_converting_unsupported_fiscal_period() {
        let error = UnsupportedFiscalPeriod::new("H1");

        let expected_result = ApiError::InternalError;

        let result = ApiError::from(error);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_answer_401_when_missing_credentials_becomes_a_response() {
        let error = ApiError::MissingCredentials;

        let expected_result = StatusCode::UNAUTHORIZED;

        let result = error.into_response().status();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_answer_401_when_invalid_credentials_becomes_a_response() {
        let error = ApiError::InvalidCredentials;

        let expected_result = StatusCode::UNAUTHORIZED;

        let result = error.into_response().status();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_contract_code_for_missing_credentials() {
        let error = ApiError::MissingCredentials;

        let expected_result = "missing_credentials";

        let result = error.code();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_contract_code_for_invalid_credentials() {
        let error = ApiError::InvalidCredentials;

        let expected_result = "invalid_credentials";

        let result = error.code();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_bearer_challenge_for_missing_credentials() {
        let error = ApiError::MissingCredentials;

        let expected_result = Some("Bearer");

        let result = error.challenge();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_invalid_token_challenge_for_invalid_credentials() {
        let error = ApiError::InvalidCredentials;

        let expected_result = Some(r#"Bearer error="invalid_token""#);

        let result = error.challenge();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_challenge_for_not_found() {
        let error = ApiError::NotFound;

        let expected_result = None;

        let result = error.challenge();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_challenge_for_internal_error() {
        let error = ApiError::InternalError;

        let expected_result = None;

        let result = error.challenge();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_challenge_for_not_implemented() {
        let error = ApiError::NotImplemented;

        let expected_result = None;

        let result = error.challenge();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_become_invalid_credentials_when_converting_invalid_signature() {
        let error = TokenError::InvalidSignature;

        let expected_result = ApiError::InvalidCredentials;

        let result = ApiError::from(error);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_become_invalid_credentials_when_converting_expired_token() {
        let error = TokenError::ExpiredToken {
            expired_at: jiff::Timestamp::UNIX_EPOCH,
        };

        let expected_result = ApiError::InvalidCredentials;

        let result = ApiError::from(error);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_become_internal_error_when_converting_failed_key_fetch() {
        let error = TokenError::FailedKeyFetch {
            reason: "the JWKS endpoint answered 503".to_owned(),
        };

        let expected_result = ApiError::InternalError;

        let result = ApiError::from(error);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_become_internal_error_when_converting_unsupported_period() {
        let error = UnsupportedPeriod::new("2024-09-28");

        let expected_result = ApiError::InternalError;

        let result = ApiError::from(error);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_answer_401_when_revoked_api_key_becomes_a_response() {
        let error = ApiError::RevokedApiKey;

        let expected_result = StatusCode::UNAUTHORIZED;

        let result = error.into_response().status();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_contract_code_for_revoked_api_key() {
        let error = ApiError::RevokedApiKey;

        let expected_result = "revoked_api_key";

        let result = error.code();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_invalid_token_challenge_for_revoked_api_key() {
        let error = ApiError::RevokedApiKey;

        let expected_result = Some(r#"Bearer error="invalid_token""#);

        let result = error.challenge();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_answer_403_when_plan_required_becomes_a_response() {
        let error = ApiError::PlanRequired;

        let expected_result = StatusCode::FORBIDDEN;

        let result = error.into_response().status();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_contract_code_for_plan_required() {
        let error = ApiError::PlanRequired;

        let expected_result = "plan_required";

        let result = error.code();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_challenge_for_plan_required() {
        let error = ApiError::PlanRequired;

        let expected_result = None;

        let result = error.challenge();

        assert_eq!(result, expected_result);
    }
}

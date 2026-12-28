//! # Authentication
//!
//! Provides the access middleware that checks the credential and the plan of a request before a
//! handler runs, and the extractor that gives the handler the result.
//!
//! ## Modules
//!
//! - [`access_check`]: The [`check_access`] middleware, which builds the
//!   [`AuthenticatedAccount`].
//! - [`authenticated_account`]: The [`AuthenticatedAccount`] extractor.
//! - [`login_only`]: The [`require_login_token`] middleware of the routes that accept a login token
//!   only.
//! - [`mcp_credential`]: The [`require_mcp_credential`] middleware of `/mcp`.

use axum::http::HeaderMap;
use axum::http::header::AUTHORIZATION;

pub mod access_check;
pub mod authenticated_account;
pub mod login_only;
pub mod mcp_credential;

pub use access_check::{AcceptedToken, ApiKeyLookup, check_access};
pub use authenticated_account::AuthenticatedAccount;
pub use login_only::require_login_token;
pub use mcp_credential::require_mcp_credential;

/// The scheme of the `Authorization` header that carries a credential.
const BEARER_SCHEME: &str = "Bearer";

/// The start of every API key. A bearer credential with it is an API key, not a login token.
const API_KEY_PREFIX: &str = "ak_";

/// Returns the credential of the `Authorization: Bearer <credential>` header, if the request has
/// one.
///
/// The scheme matches in any case, as RFC 9110 requires. A header value that is not visible ASCII
/// holds no credential.
fn bearer_token(headers: &HeaderMap) -> Option<&str> {
    let value = headers.get(AUTHORIZATION)?.to_str().ok()?;
    let (scheme, token) = value.split_once(' ')?;
    let token = token.trim();
    (scheme.eq_ignore_ascii_case(BEARER_SCHEME) && !token.is_empty()).then_some(token)
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;
    use pretty_assertions::assert_eq;

    use super::*;

    fn headers(authorization: &'static str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(AUTHORIZATION, HeaderValue::from_static(authorization));
        headers
    }

    #[test]
    fn should_return_the_token_when_the_scheme_is_lowercase() {
        let headers = headers("bearer good-token");

        let expected_result = Some("good-token");

        let result = bearer_token(&headers);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_scheme_is_basic() {
        let headers = headers("Basic dXNlcjpwYXNz");

        let expected_result = None;

        let result = bearer_token(&headers);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_none_when_the_bearer_header_has_no_token() {
        let headers = headers("Bearer ");

        let expected_result = None;

        let result = bearer_token(&headers);

        assert_eq!(result, expected_result);
    }
}

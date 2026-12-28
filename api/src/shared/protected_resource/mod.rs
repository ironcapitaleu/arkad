//! # Protected Resource
//!
//! Provides [`ProtectedResource`], the address of a route that accepts OAuth tokens, and the server
//! that issues them.

use serde_json::{Value, json};

/// The start of the path of every metadata document, as RFC 9728 defines it. The path of the
/// resource follows it.
const METADATA_PATH_PREFIX: &str = "/.well-known/oauth-protected-resource";

/// A route that accepts OAuth tokens, as RFC 9728 describes a protected resource.
///
/// A client without a token reads the challenge of a `401`, then the metadata at the address that
/// the challenge names. The metadata names the server where the client gets a token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtectedResource {
    base_url: String,
    path: String,
    issuer: String,
}

impl ProtectedResource {
    /// Creates the resource at `path` of `base_url`, whose tokens the server `issuer` issues.
    ///
    /// `base_url` is the public address of the API and ends without a slash. `path` starts with a
    /// slash. A client compares the joined address with the one that a person entered.
    #[must_use]
    pub fn new(base_url: &str, path: &str, issuer: &str) -> Self {
        Self {
            base_url: base_url.to_owned(),
            path: path.to_owned(),
            issuer: issuer.to_owned(),
        }
    }

    /// Returns the path of the metadata document, which holds the path of the resource at its end.
    #[must_use]
    pub fn metadata_path(&self) -> String {
        format!("{METADATA_PATH_PREFIX}{}", self.path)
    }

    /// Returns the metadata document of the resource, as RFC 9728 defines it.
    #[must_use]
    pub fn metadata(&self) -> Value {
        json!({
            "resource": format!("{}{}", self.base_url, self.path),
            "authorization_servers": [self.issuer],
            "bearer_methods_supported": ["header"],
        })
    }

    /// Returns the `WWW-Authenticate` value `challenge`, such as `Bearer`, with the address of the
    /// metadata document added.
    #[must_use]
    pub fn challenge(&self, challenge: &str) -> String {
        // A space separates the scheme from its first parameter, and a comma separates parameters.
        let separator = if challenge.contains(' ') { "," } else { "" };
        format!(
            r#"{challenge}{separator} resource_metadata="{}{}""#,
            self.base_url,
            self.metadata_path()
        )
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_protected_resource() {
        implements_auto_traits::<ProtectedResource>();
    }

    fn resource() -> ProtectedResource {
        ProtectedResource::new(
            "https://api.example.com",
            "/mcp",
            "https://auth.example.com/auth/v1",
        )
    }

    #[test]
    fn should_add_the_metadata_address_when_the_challenge_has_no_parameter() {
        let challenge = "Bearer";

        let expected_result = r#"Bearer resource_metadata="https://api.example.com/.well-known/oauth-protected-resource/mcp""#;

        let result = resource().challenge(challenge);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_the_metadata_address_after_a_comma_when_the_challenge_has_a_parameter() {
        let challenge = r#"Bearer error="invalid_token""#;

        let expected_result = r#"Bearer error="invalid_token", resource_metadata="https://api.example.com/.well-known/oauth-protected-resource/mcp""#;

        let result = resource().challenge(challenge);

        assert_eq!(result, expected_result);
    }
}

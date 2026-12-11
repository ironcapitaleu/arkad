//! # JWT Claims
//!
//! Provides [`JwtClaims`], the claims of the login tokens of one token issuer and their checks.

use jiff::Timestamp;
use serde::de::DeserializeOwned;

use crate::traits::token_verifier::{TokenError, VerifiedToken};

/// The claims of the login tokens of one token issuer, such as Supabase Auth.
///
/// [`JwtVerifier`](super::JwtVerifier) checks the signature of a token, then deserializes its
/// payload into the implementor and calls [`JwtClaims::check`]. So an implementor holds only what
/// differs between issuers: the claims a token carries and the rules they must meet.
///
/// # Required Traits
///
/// - [`DeserializeOwned`]: the verifier deserializes the payload of a token into the implementor.
///   A claim that the payload can lack is an `Option`, so its check names the missing claim.
/// - `'static`: the refresh task of [`JwtVerifier::spawn_refresh`](super::JwtVerifier::spawn_refresh)
///   holds the verifier, so the implementor holds no borrowed data.
pub trait JwtClaims: DeserializeOwned + 'static {
    /// Checks the claims of a token whose signature passed, and returns its facts.
    ///
    /// `issuer` is the issuer of the verifier, which the `iss` claim must name. `now` is the time
    /// of the check.
    ///
    /// # Errors
    ///
    /// Returns a [`TokenError`] if a claim is missing or fails a check, such as an expired `exp`.
    fn check(self, issuer: &str, now: Timestamp) -> Result<VerifiedToken, TokenError>;
}

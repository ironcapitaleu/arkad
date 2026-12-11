//! # JWT Verifier
//!
//! Provides [`JwtVerifier`], the [`TokenVerifier`] that checks the login tokens of one token issuer
//! against its public keys.
//!
//! The key fetch, the key refresh, and the signature check are the same for every issuer that signs
//! its tokens with a key of a JWKS endpoint. A [`JwtClaims`] type holds what differs: the claims of
//! a token and their checks.
//!
//! ## Modules
//!
//! - [`jwks_source`]: The [`JwksSource`] that the verifier gets the public keys from.
//! - [`jwt_claims`]: The [`JwtClaims`] of the tokens of one issuer.

use std::collections::HashMap;
use std::marker::PhantomData;
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::Duration;

use async_trait::async_trait;
use jiff::Timestamp;
use jsonwebtoken::errors::{Error as JwtError, ErrorKind};
use jsonwebtoken::jwk::{
    AlgorithmParameters, EllipticCurve, Jwk, JwkSet, KeyAlgorithm, PublicKeyUse,
};
use jsonwebtoken::{Algorithm, DecodingKey, Validation};
use serde_json::json;
use tokio::task::JoinHandle;
use tokio::time::{Instant, MissedTickBehavior};

use crate::logging::ApiEvent;
use crate::traits::token_verifier::{TokenError, TokenVerifier, VerifiedToken};

pub mod jwks_source;
pub mod jwt_claims;

pub use jwks_source::{HttpJwksSource, JwksSource};
pub use jwt_claims::JwtClaims;

/// How often the task of [`JwtVerifier::spawn_refresh`] refreshes the keys. It matches the edge
/// cache of the JWKS endpoint at Supabase.
pub const REFRESH_INTERVAL: Duration = Duration::from_mins(10);

/// The shortest time between two refreshes that a token with an unknown key ID starts.
pub const MIN_ON_DEMAND_REFRESH_INTERVAL: Duration = Duration::from_secs(30);

/// The longest time one fetch of the keys can take before it fails.
pub const FETCH_TIMEOUT: Duration = Duration::from_secs(5);

/// A [`TokenVerifier`] that checks a login token of one issuer with the public keys of the issuer.
///
/// It accepts tokens that an `ES256` or an `RS256` key signs, and rejects every other algorithm,
/// such as `HS256` and `none`. It checks the signature before it reads any claim. Then it
/// deserializes the payload into `C` and returns the result of [`JwtClaims::check`].
///
/// It gets the keys at creation and keeps them in memory. Three events refresh them:
///
/// - The task of [`Self::spawn_refresh`], every [`REFRESH_INTERVAL`].
/// - A token with an unknown key ID, at most once per [`MIN_ON_DEMAND_REFRESH_INTERVAL`]. The
///   verifier then checks the token again.
/// - A call of [`Self::refresh`].
///
/// If a refresh fails, the verifier keeps the keys it has. Every fetch has a time limit, so the
/// verifier and its [`TokenVerifier::verify`] need a Tokio runtime with the time driver enabled.
#[derive(Debug)]
pub struct JwtVerifier<C> {
    issuer: String,
    source: Box<dyn JwksSource>,
    keys: RwLock<HashMap<String, SigningKey>>,
    last_on_demand_refresh: Mutex<Option<Instant>>,
    claims: PhantomData<fn() -> C>,
}

/// A public key of the issuer and the one algorithm it checks.
#[derive(Debug)]
struct SigningKey {
    algorithm: Algorithm,
    decoding_key: DecodingKey,
}

impl<C: JwtClaims> JwtVerifier<C> {
    /// Creates the verifier with the keys of `source`, for the tokens of `issuer`.
    ///
    /// `issuer` is the value that [`JwtClaims::check`] compares the `iss` claim with.
    ///
    /// # Errors
    ///
    /// Returns [`TokenError::FailedKeyFetch`] if `source` fails or takes longer than
    /// [`FETCH_TIMEOUT`], or a signing key does not decode.
    ///
    /// # Panics
    ///
    /// Panics if called outside a Tokio runtime that has the time driver enabled.
    pub async fn with_source(
        source: Box<dyn JwksSource>,
        issuer: &str,
    ) -> Result<Self, TokenError> {
        let keys = fetch_signing_keys(source.as_ref()).await?;
        Ok(Self {
            issuer: issuer.to_owned(),
            source,
            keys: RwLock::new(keys),
            last_on_demand_refresh: Mutex::new(None),
            claims: PhantomData,
        })
    }

    /// Fetches the keys again and replaces the keys the verifier has.
    ///
    /// # Errors
    ///
    /// Returns [`TokenError::FailedKeyFetch`] if the source fails or takes longer than
    /// [`FETCH_TIMEOUT`], or a signing key does not decode. The verifier then keeps the keys it
    /// has.
    ///
    /// # Panics
    ///
    /// Panics if called outside a Tokio runtime that has the time driver enabled.
    pub async fn refresh(&self) -> Result<(), TokenError> {
        let keys = fetch_signing_keys(self.source.as_ref()).await?;
        *self.keys.write().unwrap_or_else(PoisonError::into_inner) = keys;
        Ok(())
    }

    /// Spawns the task that refreshes the keys every [`REFRESH_INTERVAL`].
    ///
    /// The task logs a failed refresh as a `warn` event and tries again at the next interval. It
    /// ends when the last [`Arc`] of the verifier drops.
    ///
    /// # Panics
    ///
    /// Panics if called outside a Tokio runtime.
    pub fn spawn_refresh(verifier: &Arc<Self>) -> JoinHandle<()> {
        let verifier = Arc::downgrade(verifier);
        tokio::spawn(async move {
            let mut interval =
                tokio::time::interval_at(Instant::now() + REFRESH_INTERVAL, REFRESH_INTERVAL);
            interval.set_missed_tick_behavior(MissedTickBehavior::Delay);
            loop {
                interval.tick().await;
                let Some(verifier) = verifier.upgrade() else {
                    break;
                };
                verifier.refresh_or_warn().await;
            }
        })
    }

    async fn refresh_or_warn(&self) {
        if let Err(error) = self.refresh().await {
            tracing::warn!(
                event = %ApiEvent::SigningKeyRefreshFailed,
                message = %format!(
                    "[FailedKeyRefresh] Failed to refresh the signing keys, Caused by: {error}"
                ),
                context = %json!({ "issuer": self.issuer }),
            );
        }
    }

    /// Returns whether a token with an unknown key ID can start a refresh now, and records the
    /// start if so.
    fn claim_on_demand_refresh(&self) -> bool {
        let mut last = self
            .last_on_demand_refresh
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let now = Instant::now();
        if last.is_some_and(|at| now.duration_since(at) < MIN_ON_DEMAND_REFRESH_INTERVAL) {
            return false;
        }
        *last = Some(now);
        true
    }

    fn check(&self, token: &str) -> Result<VerifiedToken, TokenError> {
        let header =
            jsonwebtoken::decode_header(token).map_err(|error| invalid_token_format(&error))?;
        if !matches!(header.alg, Algorithm::ES256 | Algorithm::RS256) {
            return Err(TokenError::InvalidTokenFormat {
                reason: "the algorithm is not ES256 or RS256".to_owned(),
            });
        }
        let kid = header.kid.ok_or_else(|| TokenError::InvalidTokenFormat {
            reason: "the header names no key".to_owned(),
        })?;
        let keys = self.keys.read().unwrap_or_else(PoisonError::into_inner);
        let decoded = keys.get(&kid).map(|key| {
            jsonwebtoken::decode::<C>(token, &key.decoding_key, &signature_only(key.algorithm))
        });
        drop(keys);
        let claims = decoded
            .ok_or(TokenError::UnknownSigningKey { kid })?
            .map_err(|error| invalid_signature_or_format(&error))?
            .claims;
        claims.check(&self.issuer, Timestamp::now())
    }
}

#[async_trait]
impl<C: JwtClaims> TokenVerifier for JwtVerifier<C> {
    async fn verify(&self, token: &str) -> Result<VerifiedToken, TokenError> {
        match self.check(token) {
            Err(TokenError::UnknownSigningKey { .. }) if self.claim_on_demand_refresh() => {
                self.refresh_or_warn().await;
                self.check(token)
            }
            result => result,
        }
    }
}

/// Fetches the key set of `source`, within [`FETCH_TIMEOUT`], and keeps its signing keys.
async fn fetch_signing_keys(
    source: &dyn JwksSource,
) -> Result<HashMap<String, SigningKey>, TokenError> {
    let jwk_set = tokio::time::timeout(FETCH_TIMEOUT, source.fetch())
        .await
        .map_err(|_| TokenError::FailedKeyFetch {
            reason: format!(
                "the fetch took longer than {} seconds",
                FETCH_TIMEOUT.as_secs()
            ),
        })??;
    signing_keys(&jwk_set)
}

/// Keeps every key of `jwk_set` that has a key ID and that signs `ES256` or `RS256`.
///
/// It skips every other key, such as a shared `HS256` secret or a key for encryption. If two kept
/// keys share a key ID, the first one wins.
fn signing_keys(jwk_set: &JwkSet) -> Result<HashMap<String, SigningKey>, TokenError> {
    let mut keys = HashMap::new();
    for jwk in &jwk_set.keys {
        let (Some(kid), Some(algorithm)) = (&jwk.common.key_id, signing_algorithm(jwk)) else {
            continue;
        };
        if keys.contains_key(kid) {
            continue;
        }
        let decoding_key = DecodingKey::from_jwk(jwk).map_err(|_| TokenError::FailedKeyFetch {
            reason: format!("the key '{kid}' does not decode"),
        })?;
        keys.insert(
            kid.clone(),
            SigningKey {
                algorithm,
                decoding_key,
            },
        );
    }
    Ok(keys)
}

/// Returns the algorithm that `jwk` signs, if it is a signing key for `ES256` or `RS256`.
fn signing_algorithm(jwk: &Jwk) -> Option<Algorithm> {
    if matches!(jwk.common.public_key_use, Some(ref key_use) if *key_use != PublicKeyUse::Signature)
    {
        return None;
    }
    match (jwk.common.key_algorithm, &jwk.algorithm) {
        (Some(KeyAlgorithm::ES256) | None, AlgorithmParameters::EllipticCurve(parameters)) => {
            (parameters.curve == EllipticCurve::P256).then_some(Algorithm::ES256)
        }
        (Some(KeyAlgorithm::RS256) | None, AlgorithmParameters::RSA(_)) => Some(Algorithm::RS256),
        _ => None,
    }
}

/// Builds a [`Validation`] that checks only the signature with `algorithm`.
///
/// [`JwtClaims::check`] checks the claims, so each failed claim names itself.
fn signature_only(algorithm: Algorithm) -> Validation {
    let mut validation = Validation::new(algorithm);
    validation.validate_exp = false;
    validation.validate_aud = false;
    validation.required_spec_claims.clear();
    validation
}

/// Maps a decode error: a signature that fails, or a key of the wrong family, is
/// [`TokenError::InvalidSignature`]. Every other error is [`TokenError::InvalidTokenFormat`].
fn invalid_signature_or_format(error: &JwtError) -> TokenError {
    match error.kind() {
        ErrorKind::InvalidSignature
        | ErrorKind::InvalidAlgorithm
        | ErrorKind::InvalidEcdsaKey
        | ErrorKind::InvalidRsaKey(_) => TokenError::InvalidSignature,
        _ => invalid_token_format(error),
    }
}

fn invalid_token_format(error: &JwtError) -> TokenError {
    let reason = match error.kind() {
        ErrorKind::InvalidToken => "the token does not have three parts".to_owned(),
        ErrorKind::Base64(_) => "a part is not base64url".to_owned(),
        ErrorKind::Json(_) => "a part is not the expected JSON".to_owned(),
        ErrorKind::Utf8(_) => "a part is not UTF-8".to_owned(),
        _ => "the token does not decode".to_owned(),
    };
    TokenError::InvalidTokenFormat { reason }
}

#[cfg(test)]
mod tests {
    use jsonwebtoken::jwk::JwkSet;
    use pretty_assertions::assert_eq;
    use serde::Deserialize;
    use serde_json::{Value, json};
    use uuid::Uuid;

    use super::*;
    use crate::shared::account_id::AccountId;
    use crate::tests::fixtures::fake_jwks_source::FakeJwksSource;
    use crate::tests::fixtures::test_signing_key::TestSigningKey;

    const ISSUER: &str = "https://issuer.test";

    /// The claims of a test issuer: the token passes if `iss` names the issuer.
    #[derive(Debug, Deserialize)]
    struct TestClaims {
        iss: String,
    }

    impl JwtClaims for TestClaims {
        fn check(self, issuer: &str, _now: Timestamp) -> Result<VerifiedToken, TokenError> {
            if self.iss != issuer {
                return Err(TokenError::InvalidClaim {
                    claim: "iss".to_owned(),
                    reason: "the issuer differs".to_owned(),
                });
            }
            Ok(verified_token())
        }
    }

    fn verified_token() -> VerifiedToken {
        VerifiedToken {
            account_id: AccountId::from_uuid(Uuid::from_u128(1)),
            session_id: "session-1".to_owned(),
            expires_at: Timestamp::UNIX_EPOCH,
        }
    }

    async fn verifier(key: &TestSigningKey) -> JwtVerifier<TestClaims> {
        let source = FakeJwksSource::answering(vec![Ok(JwkSet {
            keys: vec![key.jwk()],
        })]);
        JwtVerifier::with_source(Box::new(source), ISSUER)
            .await
            .expect("Given a source with a decodable test key, creating the verifier should always succeed")
    }

    fn claims_of(issuer: &str) -> Value {
        json!({ "iss": issuer })
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_jwt_verifier() {
        implements_auto_traits::<JwtVerifier<TestClaims>>();
    }

    #[tokio::test]
    async fn should_return_the_verified_token_of_the_claims_when_a_known_key_signed_the_token() {
        let key = TestSigningKey::es256("key-1");
        let verifier = verifier(&key).await;
        let token = key.sign(&claims_of(ISSUER));

        let expected_result = Ok(verified_token());

        let result = verifier.verify(&token).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_the_error_of_the_claims_when_the_claims_fail_their_check() {
        let key = TestSigningKey::es256("key-1");
        let verifier = verifier(&key).await;
        let token = key.sign(&claims_of("https://other-issuer.test"));

        let expected_result = Err(TokenError::InvalidClaim {
            claim: "iss".to_owned(),
            reason: "the issuer differs".to_owned(),
        });

        let result = verifier.verify(&token).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_invalid_signature_when_another_key_signed_a_payload_that_the_claims_reject()
     {
        let known_key = TestSigningKey::es256("key-1");
        let forging_key = TestSigningKey::es256("key-1");
        let verifier = verifier(&known_key).await;
        let token = forging_key.sign(&json!({}));

        let expected_result = Err(TokenError::InvalidSignature);

        let result = verifier.verify(&token).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_invalid_token_format_when_the_payload_does_not_deserialize_into_the_claims()
     {
        let key = TestSigningKey::es256("key-1");
        let verifier = verifier(&key).await;
        let token = key.sign(&json!({ "iss": 5 }));

        let expected_result = Err(TokenError::InvalidTokenFormat {
            reason: "a part is not the expected JSON".to_owned(),
        });

        let result = verifier.verify(&token).await;

        assert_eq!(result, expected_result);
    }
}

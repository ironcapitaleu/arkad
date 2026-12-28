//! # Supabase Token Verifier
//!
//! Provides [`SupabaseTokenVerifier`], the [`JwtVerifier`] that checks Supabase login tokens
//! against the public keys of a Supabase project.
//!
//! ## Modules
//!
//! - [`supabase_claims`]: The [`SupabaseClaims`] of a login token and their checks.

use crate::implementations::jwt_verifier::{HttpJwksSource, JwtVerifier};
use crate::traits::token_verifier::TokenError;

pub mod supabase_claims;

pub use supabase_claims::SupabaseClaims;

/// The path of the public keys below the URL of a Supabase project.
const JWKS_PATH: &str = "/auth/v1/.well-known/jwks.json";

/// The path of Supabase Auth below the URL of a Supabase project, which is the token issuer.
const AUTH_PATH: &str = "/auth/v1";

/// A [`JwtVerifier`] that checks a Supabase login token with the public keys of the project.
///
/// The claims it checks are those of [`SupabaseClaims`].
pub type SupabaseTokenVerifier = JwtVerifier<SupabaseClaims>;

impl SupabaseTokenVerifier {
    /// Fetches the public keys of the Supabase project at `supabase_url` and creates the verifier.
    ///
    /// `supabase_url` is the base URL of the project, such as `http://127.0.0.1:54321` for the
    /// local stack. The keys come from `<supabase_url>/auth/v1/.well-known/jwks.json`, and the
    /// issuer is `<supabase_url>/auth/v1`.
    ///
    /// # Errors
    ///
    /// Returns [`TokenError::FailedKeyFetch`] if the request fails or takes longer than
    /// [`FETCH_TIMEOUT`](crate::implementations::jwt_verifier::FETCH_TIMEOUT), the server answers
    /// with an error status, or a signing key in the body does not decode.
    ///
    /// # Panics
    ///
    /// Panics if called outside a Tokio runtime that has the time driver enabled.
    pub async fn fetch(client: &reqwest::Client, supabase_url: &str) -> Result<Self, TokenError> {
        let base_url = supabase_url.trim_end_matches('/');
        let source = HttpJwksSource::new(client.clone(), format!("{base_url}{JWKS_PATH}"));
        Self::with_source(Box::new(source), &Self::issuer(base_url)).await
    }

    /// Returns the issuer of the tokens of the Supabase project at `supabase_url`, which is
    /// `<supabase_url>/auth/v1`. It is also the address of the OAuth server of the project.
    #[must_use]
    pub fn issuer(supabase_url: &str) -> String {
        format!("{}{AUTH_PATH}", supabase_url.trim_end_matches('/'))
    }
}

#[cfg(test)]
mod tests {
    use jiff::Timestamp;
    use jiff::civil::date;
    use jiff::tz::TimeZone;
    use jsonwebtoken::jwk::JwkSet;
    use pretty_assertions::assert_eq;
    use serde_json::{Value, json};
    use uuid::Uuid;

    use super::*;
    use crate::shared::account_id::{AccountId, InvalidAccountId};
    use crate::tests::fixtures::fake_jwks_source::FakeJwksSource;
    use crate::tests::fixtures::test_signing_key::TestSigningKey;
    use crate::traits::token_verifier::{TokenVerifier, VerifiedToken};

    const SUPABASE_URL: &str = "http://127.0.0.1:54321";
    const SUB: &str = "0193b2c1-7d4e-7a2b-9c3d-4e5f6a7b8c9d";
    /// 2100-01-01 00:00:00 UTC, far enough ahead that the token never expires in a test.
    const EXP: i64 = 4_102_444_800;

    fn claims() -> Value {
        json!({
            "iss": "http://127.0.0.1:54321/auth/v1",
            "aud": "authenticated",
            "exp": EXP,
            "role": "authenticated",
            "is_anonymous": false,
            "sub": SUB,
            "session_id": "session-1",
        })
    }

    fn verified_token() -> VerifiedToken {
        VerifiedToken {
            account_id: AccountId::from_uuid(Uuid::from_u128(
                0x0193_b2c1_7d4e_7a2b_9c3d_4e5f_6a7b_8c9d,
            )),
            session_id: "session-1".to_owned(),
            expires_at: TimeZone::UTC
                .to_timestamp(date(2100, 1, 1).at(0, 0, 0, 0))
                .expect("Given a valid hardcoded UTC time, building it should always succeed"),
            oauth_client_id: None,
        }
    }

    async fn verifier(key: &TestSigningKey) -> SupabaseTokenVerifier {
        let source = FakeJwksSource::answering(vec![Ok(JwkSet {
            keys: vec![key.jwk()],
        })]);
        SupabaseTokenVerifier::with_source(Box::new(source), &format!("{SUPABASE_URL}{AUTH_PATH}"))
            .await
            .expect("Given a source with decodable test keys, creating the verifier should always succeed")
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_supabase_token_verifier() {
        implements_auto_traits::<SupabaseTokenVerifier>();
    }

    #[tokio::test]
    async fn should_return_the_verified_token_when_an_es256_key_signed_the_token() {
        let key = TestSigningKey::es256("key-1");
        let verifier = verifier(&key).await;
        let token = key.sign(&claims());

        let expected_result = Ok(verified_token());

        let result = verifier.verify(&token).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_invalid_subject_when_a_known_key_signed_a_subject_that_is_not_a_uuid() {
        let key = TestSigningKey::es256("key-1");
        let verifier = verifier(&key).await;
        let mut token_claims = claims();
        token_claims["sub"] = json!("not-a-uuid");
        let token = key.sign(&token_claims);

        let expected_result = Err(TokenError::InvalidSubject {
            source: InvalidAccountId::new("not-a-uuid"),
        });

        let result = verifier.verify(&token).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_expired_token_when_the_token_expired() {
        let key = TestSigningKey::es256("key-1");
        let verifier = verifier(&key).await;
        let mut token_claims = claims();
        token_claims["exp"] = json!(1_700_000_000);
        let token = key.sign(&token_claims);

        let expected_result = Err(TokenError::ExpiredToken {
            expired_at: Timestamp::from_second(1_700_000_000)
                .expect("Given a hardcoded time in range, building it should always succeed"),
        });

        let result = verifier.verify(&token).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_invalid_claim_when_the_audience_is_wrong() {
        let key = TestSigningKey::es256("key-1");
        let verifier = verifier(&key).await;
        let mut token_claims = claims();
        token_claims["aud"] = json!("anon");
        let token = key.sign(&token_claims);

        let expected_result = Err(TokenError::InvalidClaim {
            claim: "aud".to_owned(),
            reason: "the audience lacks 'authenticated'".to_owned(),
        });

        let result = verifier.verify(&token).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_the_verified_token_when_the_fetched_key_signed_the_token() {
        let key = TestSigningKey::es256("key-1");
        let jwk_set = JwkSet {
            keys: vec![key.jwk()],
        };
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("Given a free port on the loopback interface, binding should always succeed");
        let port = listener
            .local_addr()
            .expect("Given a bound listener, reading its address should always succeed")
            .port();
        let app = axum::Router::new().route(
            "/auth/v1/.well-known/jwks.json",
            axum::routing::get(move || async move { axum::Json(jwk_set) }),
        );
        tokio::spawn(async move { axum::serve(listener, app).await });
        let verifier = SupabaseTokenVerifier::fetch(
            &reqwest::Client::new(),
            &format!("http://127.0.0.1:{port}/"),
        )
        .await
        .expect("Given a server that serves a key set, fetching it should always succeed");
        let mut token_claims = claims();
        token_claims["iss"] = json!(format!("http://127.0.0.1:{port}/auth/v1"));
        let token = key.sign(&token_claims);

        let expected_result = Ok(verified_token());

        let result = verifier.verify(&token).await;

        assert_eq!(result, expected_result);
    }
}

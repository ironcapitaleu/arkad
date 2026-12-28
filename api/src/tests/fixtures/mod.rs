//! # Common Test Fixtures
//!
//! Reusable test doubles for building `api` tests.
//!
//! ## Modules
//!
//! - [`fake_account_plan_repository`]: A fake
//!   [`AccountPlanRepository`](crate::traits::account_plan_repository::AccountPlanRepository) that
//!   holds the plan of each subscribed account.
//! - [`fake_api_key_repository`]: A fake
//!   [`ApiKeyRepository`](crate::traits::api_key_repository::ApiKeyRepository) that keeps its keys
//!   in memory.
//! - [`fake_app_state`]: An [`AppState`](crate::routes::AppState) with a fake verifier that
//!   rejects every token.
//! - [`fake_company_data_source`]: A fake
//!   [`CompanyDataSource`](crate::traits::company_data_source::CompanyDataSource) that holds its
//!   files in memory, and a small company file.
//! - [`fake_jwks_source`]: A fake
//!   [`JwksSource`](crate::implementations::jwt_verifier::JwksSource) that serves the
//!   key sets a test sets up.
//! - [`fake_quota_store`]: A fake [`QuotaStore`](crate::traits::quota_store::QuotaStore) that
//!   counts in memory, and the clock that sets its time.
//! - [`fake_source_usage_store`]: A fake
//!   [`SourceUsageStore`](crate::traits::source_usage_store::SourceUsageStore) that counts in memory.
//! - [`fake_token_verifier`]: A fake [`TokenVerifier`](crate::traits::token_verifier::TokenVerifier)
//!   that accepts the tokens a test sets up.
//! - [`sample_plan_limits`]: A valid value of `PLAN_LIMITS` with made-up numbers, and its
//!   [`PlanLimits`](crate::config::PlanLimits).
//! - `test_signing_key`: A key pair that a test generates to sign login tokens. Only the unit tests
//!   compile it, because it needs the dev-dependencies `aws-lc-rs` and `base64`.

pub mod fake_account_plan_repository;
pub mod fake_api_key_repository;
pub mod fake_app_state;
pub mod fake_company_data_source;
pub mod fake_jwks_source;
pub mod fake_quota_store;
pub mod fake_source_usage_store;
pub mod fake_token_verifier;
pub mod sample_plan_limits;
#[cfg(test)]
pub mod test_signing_key;

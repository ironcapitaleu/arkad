//! # Implementations
//!
//! Provides the adapters of the ports in [`traits`](crate::traits).
//!
//! ## Modules
//!
//! - [`cached_repository`]: The [`CachedRepository`] that caches the reads of a store.
//! - [`http_company_data_source`]: The [`HttpCompanyDataSource`] that reads the company data files
//!   over HTTP.
//! - [`jwt_verifier`]: The [`JwtVerifier`] that checks the login tokens of one token issuer.
//! - [`pg_account_plan_repository`]: The [`PgAccountPlanRepository`] that reads the plan of an
//!   account.
//! - [`pg_api_key_repository`]: The [`PgApiKeyRepository`] that stores the API keys in Postgres.
//! - [`pg_quota_store`]: The [`PgQuotaStore`] that counts the calls in Postgres.
//! - [`pg_source_usage_store`]: The [`PgSourceUsageStore`] that counts the calls per source in
//!   Postgres.
//! - [`supabase_token_verifier`]: The [`SupabaseTokenVerifier`] that checks Supabase login tokens.

pub mod cached_repository;
pub mod http_company_data_source;
pub mod jwt_verifier;
pub mod pg_account_plan_repository;
pub mod pg_api_key_repository;
pub mod pg_quota_store;
pub mod pg_source_usage_store;
pub mod supabase_token_verifier;

use std::fmt::Display;

use storage::BackendError;

pub use cached_repository::CachedRepository;
pub use http_company_data_source::HttpCompanyDataSource;
pub use jwt_verifier::JwtVerifier;
pub use pg_account_plan_repository::PgAccountPlanRepository;
pub use pg_api_key_repository::PgApiKeyRepository;
pub use pg_quota_store::PgQuotaStore;
pub use pg_source_usage_store::PgSourceUsageStore;
pub use supabase_token_verifier::SupabaseTokenVerifier;

/// Returns the backend error of a stored value that its record type rejects, for the Postgres
/// adapters.
pub(crate) fn invalid_column(error: impl Display) -> BackendError {
    BackendError::failed_operation(error.to_string())
}

//! # Traits
//!
//! Provides the traits of the API.
//!
//! ## Modules
//!
//! - [`account_plan_repository`]: The port that reads the plan of an account,
//!   [`AccountPlanRepository`](account_plan_repository::AccountPlanRepository).
//! - [`api_key_repository`]: The [`ApiKeyRepository`](api_key_repository::ApiKeyRepository) port
//!   that creates, finds, lists, and revokes API keys.
//! - [`company_data_source`]: The port that reads the list of companies and the figures of one
//!   company, [`CompanyDataSource`](company_data_source::CompanyDataSource).
//! - [`from_domain`]: The [`FromDomain`](from_domain::FromDomain) trait of a contract type that
//!   converts from a domain type.
//! - [`quota_store`]: The [`QuotaStore`](quota_store::QuotaStore) port that counts calls against
//!   the daily and the per-minute limit.
//! - [`source_usage_store`]: The [`SourceUsageStore`](source_usage_store::SourceUsageStore) port that
//!   counts the API calls of an account per source.
//! - [`token_verifier`]: The [`TokenVerifier`](token_verifier::TokenVerifier) port that checks a
//!   login token.
//! - [`usage_history`]: The [`UsageHistory`](usage_history::UsageHistory) port that lists the
//!   counted calls of an account per day.

pub mod account_plan_repository;
pub mod api_key_repository;
pub mod company_data_source;
pub mod from_domain;
pub mod quota_store;
pub mod source_usage_store;
pub mod token_verifier;
pub mod usage_history;

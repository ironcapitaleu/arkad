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
//! - [`from_domain`]: The [`FromDomain`](from_domain::FromDomain) trait of a contract type that
//!   converts from a domain type.
//! - [`token_verifier`]: The [`TokenVerifier`](token_verifier::TokenVerifier) port that checks a
//!   login token.
//! - [`quota_store`]: The [`QuotaStore`](quota_store::QuotaStore) port that counts calls against
//!   the daily and the per-minute limit.

pub mod account_plan_repository;
pub mod api_key_repository;
pub mod from_domain;
pub mod quota_store;
pub mod token_verifier;

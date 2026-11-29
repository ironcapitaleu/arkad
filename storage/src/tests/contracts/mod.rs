//! # Contracts
//!
//! The checks that every implementor of a persistence trait passes, one module per trait.
//!
//! ## Modules
//!
//! - [`account_plan_repository`]: The checks of the
//!   [`AccountPlanRepository`](crate::AccountPlanRepository) contract.
//! - [`api_key_repository`]: The checks of the [`ApiKeyRepository`](crate::ApiKeyRepository)
//!   contract.
//! - [`quota_store`]: The checks of the [`QuotaStore`](crate::QuotaStore) contract.

pub mod account_plan_repository;
pub mod api_key_repository;
pub mod quota_store;

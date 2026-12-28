//! # Contracts
//!
//! The checks that every implementor of a persistence port passes, one module per port.
//!
//! ## Modules
//!
//! - [`account_plan_repository`]: The checks of the
//!   [`AccountPlanRepository`](crate::traits::account_plan_repository::AccountPlanRepository)
//!   contract.
//! - [`api_key_repository`]: The checks of the
//!   [`ApiKeyRepository`](crate::traits::api_key_repository::ApiKeyRepository) contract.
//! - [`quota_store`]: The checks of the [`QuotaStore`](crate::traits::quota_store::QuotaStore)
//!   contract.
//! - [`source_usage_store`]: The checks of the
//!   [`SourceUsageStore`](crate::traits::source_usage_store::SourceUsageStore) contract.
//! - [`usage_history`]: The checks of the
//!   [`UsageHistory`](crate::traits::usage_history::UsageHistory) contract.

pub mod account_plan_repository;
pub mod api_key_repository;
pub mod quota_store;
pub mod source_usage_store;
pub mod usage_history;

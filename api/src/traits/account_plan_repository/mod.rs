//! # Account Plan Repository
//!
//! Provides [`AccountPlanRepository`], the port that reads the current plan of an account.
//!
//! ## Usage
//!
//! The access middleware reads the plan of the account that makes a call:
//!
//! ```rust
//! use api::shared::account_id::AccountId;
//! use api::shared::account_plan::AccountPlan;
//! use api::traits::account_plan_repository::AccountPlanRepository;
//! use storage::ReadError;
//!
//! async fn plan_of<R: AccountPlanRepository>(
//!     repository: &R,
//!     account_id: AccountId,
//! ) -> Result<Option<AccountPlan>, ReadError> {
//!     repository.get(account_id).await
//! }
//! ```

use storage::ReadRepository;

use crate::shared::account_id::AccountId;
use crate::shared::account_plan::AccountPlan;

/// Reads the current plan of an account.
///
/// An implementor must keep this contract: [`get`](ReadRepository::get) returns
/// `Some(AccountPlan::Free)` for an account without a subscription, never `None`. So every
/// account has a plan.
///
/// The trait adds no method. It names the stores that keep this contract, so a store of other
/// plans does not fit by accident.
///
/// # Required Traits
///
/// - [`ReadRepository`]: gives the store its [`get`](ReadRepository::get) method, keyed by the
///   [`AccountId`].
pub trait AccountPlanRepository: ReadRepository<Key = AccountId, Record = AccountPlan> {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::contracts::account_plan_repository as contract;
    use crate::tests::fixtures::fake_account_plan_repository::FakeAccountPlanRepository;

    const fn implements_account_plan_repository<T: AccountPlanRepository>() {}
    #[test]
    const fn should_implement_account_plan_repository_for_fake_account_plan_repository() {
        implements_account_plan_repository::<FakeAccountPlanRepository>();
    }

    #[tokio::test]
    async fn should_return_the_plan_of_the_subscription_when_the_account_has_one() {
        let (account_id, plan) = contract::subscribed_account();
        let repository = FakeAccountPlanRepository::initialized([(account_id, plan)]);

        contract::should_return_the_plan_of_the_subscription_when_the_account_has_one(repository)
            .await;
    }

    #[tokio::test]
    async fn should_return_free_when_the_account_has_no_subscription() {
        let (account_id, plan) = contract::subscribed_account();
        let repository = FakeAccountPlanRepository::initialized([(account_id, plan)]);

        contract::should_return_free_when_the_account_has_no_subscription(repository).await;
    }
}

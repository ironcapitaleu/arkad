//! # Postgres Account Plan Repository
//!
//! Provides [`PgAccountPlanRepository`], the [`AccountPlanRepository`] of the Postgres backend.

use async_trait::async_trait;
use storage::{ReadError, ReadRepository};

use crate::shared::account_id::AccountId;
use crate::shared::account_plan::AccountPlan;
use crate::traits::account_plan_repository::AccountPlanRepository;

/// The [`AccountPlanRepository`] of the Postgres backend. It returns [`AccountPlan::Free`] for
/// every account, because the database holds no subscription yet.
///
/// `AppState::with_account_plans` wraps it in a [`CachedRepository`] of 60 seconds, so it needs
/// no cache of its own.
///
/// [`CachedRepository`]: crate::implementations::CachedRepository
// The epic "MVP Payments and Account Area" replaces the body of `get` with a read of the
// subscription that the Paddle webhooks write. An account without a subscription stays on Free.
#[derive(Debug, Clone, Copy, Default)]
pub struct PgAccountPlanRepository;

#[async_trait]
impl ReadRepository for PgAccountPlanRepository {
    type Record = AccountPlan;
    type Key = AccountId;

    async fn get(&self, _key: AccountId) -> Result<Option<AccountPlan>, ReadError> {
        Ok(Some(AccountPlan::Free))
    }
}

impl AccountPlanRepository for PgAccountPlanRepository {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::contracts::account_plan_repository as contract;

    const fn implements_account_plan_repository<T: AccountPlanRepository>() {}
    #[test]
    const fn should_implement_account_plan_repository_for_pg_account_plan_repository() {
        implements_account_plan_repository::<PgAccountPlanRepository>();
    }

    #[tokio::test]
    async fn should_return_free_when_the_account_has_no_subscription() {
        contract::should_return_free_when_the_account_has_no_subscription(PgAccountPlanRepository)
            .await;
    }
}

//! # Fake Account Plan Repository
//!
//! Provides [`FakeAccountPlanRepository`], an in-memory [`AccountPlanRepository`] for tests.

use std::collections::HashMap;

use async_trait::async_trait;

use crate::error::ReadError;
use crate::shared::{AccountId, AccountPlan};
use crate::traits::repository::ReadRepository;
use crate::traits::repository::account_plan_repository::AccountPlanRepository;

/// An in-memory [`AccountPlanRepository`] that holds the plan of each subscribed account.
///
/// It follows the contract of the trait and passes the checks in
/// [`tests::contracts::account_plan_repository`](crate::tests::contracts::account_plan_repository):
/// an account it does not hold is on [`AccountPlan::Free`].
#[derive(Debug, Default)]
pub struct FakeAccountPlanRepository {
    plans: HashMap<AccountId, AccountPlan>,
}

impl FakeAccountPlanRepository {
    /// Creates a repository that holds the given plan of each account.
    #[must_use]
    pub fn initialized(plans: impl IntoIterator<Item = (AccountId, AccountPlan)>) -> Self {
        Self {
            plans: plans.into_iter().collect(),
        }
    }
}

#[async_trait]
impl ReadRepository for FakeAccountPlanRepository {
    type Record = AccountPlan;
    type Key = AccountId;

    async fn get(&self, key: AccountId) -> Result<Option<AccountPlan>, ReadError> {
        Ok(Some(
            self.plans.get(&key).copied().unwrap_or(AccountPlan::Free),
        ))
    }
}

impl AccountPlanRepository for FakeAccountPlanRepository {}

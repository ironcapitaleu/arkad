//! # Fake Account Plan Repository
//!
//! Provides [`FakeAccountPlanRepository`], an in-memory [`AccountPlanRepository`] for tests.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use storage::ReadError;
use storage::ReadRepository;

use crate::shared::account_id::AccountId;
use crate::shared::account_plan::AccountPlan;
use crate::traits::account_plan_repository::AccountPlanRepository;

/// An in-memory [`AccountPlanRepository`] that holds the plan of each subscribed account.
///
/// It follows the contract of the trait and passes the checks in
/// `tests::contracts::account_plan_repository`: an account it does not hold is on
/// [`AccountPlan::Free`]. [`FakeAccountPlanRepository::failing`] creates one whose reads fail.
/// [`FakeAccountPlanRepository::reads`] counts the reads.
#[derive(Debug, Default)]
pub struct FakeAccountPlanRepository {
    plans: HashMap<AccountId, AccountPlan>,
    read_error: Option<ReadError>,
    reads: AtomicUsize,
}

impl FakeAccountPlanRepository {
    /// Creates a repository that holds the given plan of each account.
    #[must_use]
    pub fn initialized(plans: impl IntoIterator<Item = (AccountId, AccountPlan)>) -> Self {
        Self {
            plans: plans.into_iter().collect(),
            read_error: None,
            reads: AtomicUsize::new(0),
        }
    }

    /// Creates a repository whose [`get`](ReadRepository::get) returns `error`.
    #[must_use]
    pub fn failing(error: ReadError) -> Self {
        Self {
            plans: HashMap::new(),
            read_error: Some(error),
            reads: AtomicUsize::new(0),
        }
    }

    /// Returns how many times [`get`](ReadRepository::get) ran.
    #[must_use]
    pub fn reads(&self) -> usize {
        self.reads.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl ReadRepository for FakeAccountPlanRepository {
    type Record = AccountPlan;
    type Key = AccountId;

    async fn get(&self, key: AccountId) -> Result<Option<AccountPlan>, ReadError> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        if let Some(error) = &self.read_error {
            return Err(error.clone());
        }
        Ok(Some(
            self.plans.get(&key).copied().unwrap_or(AccountPlan::Free),
        ))
    }
}

impl AccountPlanRepository for FakeAccountPlanRepository {}

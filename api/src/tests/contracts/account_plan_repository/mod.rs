//! # Account Plan Repository Contract
//!
//! Provides one check per rule of the [`AccountPlanRepository`] contract. Each check takes a
//! repository that holds the subscription of [`subscribed_account`] and no other, and holds its
//! own assertion.

use pretty_assertions::assert_eq;
use uuid::Uuid;

use crate::shared::account_id::AccountId;
use crate::shared::account_plan::AccountPlan;
use crate::traits::account_plan_repository::AccountPlanRepository;

/// Returns the account and the plan of the one subscription that each check expects the
/// repository to hold.
pub(crate) fn subscribed_account() -> (AccountId, AccountPlan) {
    (
        AccountId::from_uuid(Uuid::from_u128(1)),
        AccountPlan::ApiDeveloper,
    )
}

/// `get` returns the plan of the subscription of an account.
pub(crate) async fn should_return_the_plan_of_the_subscription_when_the_account_has_one<
    R: AccountPlanRepository,
>(
    repository: R,
) {
    let (account_id, _plan) = subscribed_account();

    let expected_result = Ok(Some(AccountPlan::ApiDeveloper));

    let result = repository.get(account_id).await;

    assert_eq!(result, expected_result);
}

/// `get` returns `Some(AccountPlan::Free)` for an account without a subscription, not `None`.
pub(crate) async fn should_return_free_when_the_account_has_no_subscription<
    R: AccountPlanRepository,
>(
    repository: R,
) {
    let account_without_subscription = AccountId::from_uuid(Uuid::from_u128(2));

    let expected_result = Ok(Some(AccountPlan::Free));

    let result = repository.get(account_without_subscription).await;

    assert_eq!(result, expected_result);
}

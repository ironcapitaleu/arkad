//! # Source Usage Store Contract
//!
//! Provides one check per rule of the [`SourceUsageStore`] contract. Each check takes an empty
//! store.

use std::collections::HashSet;
use std::sync::Arc;

use jiff::civil::{Date, date};
use pretty_assertions::assert_eq;
use tokio::sync::Barrier;
use tokio::task::JoinSet;
use uuid::Uuid;

use crate::shared::account_id::AccountId;
use crate::shared::api_key_id::ApiKeyId;
use crate::shared::call_source::CallSource;
use crate::shared::counted_call::CountedCall;
use crate::shared::source_usage::SourceUsage;
use crate::shared::window::Window;
use crate::traits::source_usage_store::SourceUsageStore;

/// The first day of the lists.
const FIRST_DAY: Date = date(2026, 11, 2);

/// Returns the account with the UUID `number`.
fn account(number: u128) -> AccountId {
    AccountId::from_uuid(Uuid::from_u128(number))
}

/// Returns the source of the API key with the UUID `number`.
fn api_key(number: u128) -> CallSource {
    CallSource::ApiKey(ApiKeyId::from_uuid(Uuid::from_u128(number)))
}

/// An allowed call of account 1 from the connected apps on [`FIRST_DAY`], with the weight 1.
fn allowed_call() -> CountedCall {
    CountedCall {
        account_id: account(1),
        source: CallSource::ConnectedApp,
        day: FIRST_DAY,
        weight: 1,
        rejected_by: None,
    }
}

/// The counts of one allowed call from `source` on [`FIRST_DAY`].
const fn one_call(source: CallSource) -> SourceUsage {
    SourceUsage {
        source,
        day: FIRST_DAY,
        calls: 1,
        day_rejected: 0,
        minute_rejected: 0,
    }
}

async fn count<S: SourceUsageStore>(store: &S, calls: &[CountedCall]) {
    for call in calls {
        store
            .count(*call)
            .await
            .expect("Given a store that can write, the count should always succeed");
    }
}

async fn list<S: SourceUsageStore>(store: &S) -> Vec<SourceUsage> {
    store
        .list_since(account(1), FIRST_DAY)
        .await
        .expect("Given a store that can read, the list should always load")
}

/// An allowed call adds its weight, and a rejected call adds 1 to its window.
pub(crate) async fn should_count_allowed_and_rejected_calls_apart_when_a_source_has_both<
    S: SourceUsageStore,
>(
    store: S,
) {
    let calls = [
        CountedCall {
            weight: 2,
            ..allowed_call()
        },
        allowed_call(),
        CountedCall {
            weight: 2,
            rejected_by: Some(Window::Day),
            ..allowed_call()
        },
        CountedCall {
            rejected_by: Some(Window::Minute),
            ..allowed_call()
        },
        CountedCall {
            rejected_by: Some(Window::Minute),
            ..allowed_call()
        },
    ];

    let expected_result = vec![SourceUsage {
        source: CallSource::ConnectedApp,
        day: FIRST_DAY,
        calls: 3,
        day_rejected: 1,
        minute_rejected: 2,
    }];

    count(&store, &calls).await;
    let result = list(&store).await;

    assert_eq!(result, expected_result);
}

/// Two API keys and the connected apps are three sources.
pub(crate) async fn should_count_each_source_apart_when_an_account_has_more_than_one<
    S: SourceUsageStore,
>(
    store: S,
) {
    let calls = [api_key(1), api_key(2), CallSource::ConnectedApp].map(|source| CountedCall {
        source,
        ..allowed_call()
    });

    let expected_result = HashSet::from([
        one_call(api_key(1)),
        one_call(api_key(2)),
        one_call(CallSource::ConnectedApp),
    ]);

    count(&store, &calls).await;
    let result: HashSet<SourceUsage> = list(&store).await.into_iter().collect();

    assert_eq!(result, expected_result);
}

/// No count is lost when calls run at the same time.
///
/// The check starts 20 calls of one source, each as its own task. A barrier holds every task until
/// all 20 have started, so on a multi-thread runtime the calls overlap.
pub(crate) async fn should_count_every_call_when_calls_run_at_the_same_time<
    S: SourceUsageStore + 'static,
>(
    store: S,
) {
    let store = Arc::new(store);
    let start = Arc::new(Barrier::new(20));
    let mut calls = JoinSet::new();
    for _ in 0..20 {
        let store = Arc::clone(&store);
        let start = Arc::clone(&start);
        calls.spawn(async move {
            start.wait().await;
            count(store.as_ref(), &[allowed_call()]).await;
        });
    }

    let expected_result = vec![SourceUsage {
        calls: 20,
        ..one_call(CallSource::ConnectedApp)
    }];

    calls.join_all().await;
    let result = list(store.as_ref()).await;

    assert_eq!(result, expected_result);
}

/// The day before the first day and the calls of another account are not in the list, and the
/// oldest day comes first.
pub(crate) async fn should_list_only_the_account_from_the_first_day_on_when_others_have_calls<
    S: SourceUsageStore,
>(
    store: S,
) {
    let calls = [
        CountedCall {
            day: date(2026, 11, 3),
            ..allowed_call()
        },
        allowed_call(),
        CountedCall {
            day: date(2026, 11, 1),
            ..allowed_call()
        },
        CountedCall {
            account_id: account(2),
            ..allowed_call()
        },
    ];

    let expected_result = vec![
        one_call(CallSource::ConnectedApp),
        SourceUsage {
            day: date(2026, 11, 3),
            ..one_call(CallSource::ConnectedApp)
        },
    ];

    count(&store, &calls).await;
    let result = list(&store).await;

    assert_eq!(result, expected_result);
}

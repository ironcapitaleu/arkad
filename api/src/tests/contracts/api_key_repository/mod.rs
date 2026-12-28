//! # API Key Repository Contract
//!
//! Provides one check per rule of the [`ApiKeyRepository`] contract. Each check takes an empty
//! repository and holds its own assertion, so every implementor runs the same checks: a
//! `#[tokio::test]` of the implementor calls the check with a new repository.

use jiff::{RoundMode, Timestamp, TimestampRound, Unit};
use pretty_assertions::assert_eq;
use storage::Sha256Digest;
use storage::WriteError;
use uuid::Uuid;

use crate::shared::account_id::AccountId;
use crate::shared::api_key_id::ApiKeyId;
use crate::shared::api_key_name::ApiKeyName;
use crate::shared::api_key_record::ApiKeyRecord;
use crate::shared::key_environment::KeyEnvironment;
use crate::traits::api_key_repository::{ApiKeyRepository, MAX_ACTIVE_API_KEYS_PER_ACCOUNT};

/// Returns the account with the UUID `number`.
fn account(number: u128) -> AccountId {
    AccountId::from_uuid(Uuid::from_u128(number))
}

/// Returns the digest of the made-up key `number`.
fn digest(number: u128) -> Sha256Digest {
    Sha256Digest::of(format!("ak_test_key_{number}"))
}

/// Returns an active key of the account, with the ID and the digest of `number`, created at
/// `created_at_second` seconds after the Unix epoch.
fn active_key(number: u128, account_id: AccountId, created_at_second: i64) -> ApiKeyRecord {
    ApiKeyRecord {
        key_id: ApiKeyId::from_uuid(Uuid::from_u128(number)),
        account_id,
        name: ApiKeyName::new(format!("Key {number}"))
            .expect("Given a short generated name, the creation should always succeed"),
        digest: digest(number),
        display_prefix: "ak_test_abcd".to_owned(),
        environment: KeyEnvironment::Test,
        created_at: Timestamp::from_second(created_at_second)
            .expect("Given a small number of seconds, the timestamp should always be in range"),
        last_used_at: None,
        revoked_at: None,
    }
}

/// Names the variant of the error of a write, or returns `None` for a success.
///
/// The reason of the error stays out, because each implementor words it. `WriteError` is
/// `#[non_exhaustive]`, so a variant that `storage` adds later reads as `"another variant"`.
fn error_variant(result: &Result<(), WriteError>) -> Option<&'static str> {
    match result {
        Ok(()) => None,
        Err(WriteError::ConflictingWrite { .. }) => Some("ConflictingWrite"),
        Err(WriteError::FailedIntegrityCheck { .. }) => Some("FailedIntegrityCheck"),
        Err(WriteError::DuplicateName { .. }) => Some("DuplicateName"),
        Err(WriteError::Backend(_)) => Some("Backend"),
        Err(_) => Some("another variant"),
    }
}

/// Returns the active key `number` of the account, with the name of key 1 in another case and with
/// spaces at both ends.
fn key_with_the_name_of_key_1(number: u128, account_id: AccountId) -> ApiKeyRecord {
    ApiKeyRecord {
        name: ApiKeyName::new(" KEY 1 ")
            .expect("Given a short hardcoded name, the creation should always succeed"),
        ..active_key(number, account_id, 200)
    }
}

/// Stores the active keys 1 to [`MAX_ACTIVE_API_KEYS_PER_ACCOUNT`] of account 1.
async fn persist_ten_active_keys<R: ApiKeyRepository>(repository: &R) {
    let limit = u128::try_from(MAX_ACTIVE_API_KEYS_PER_ACCOUNT)
        .expect("Given a limit of 10, the conversion to u128 should always succeed");
    for number in 1..=limit {
        let key = active_key(number, account(1), 100);
        repository
            .persist(key)
            .await
            .expect("Given fewer than 10 active keys of the account, the persist should succeed");
    }
}

/// `get` returns the record a `persist` stored.
pub(crate) async fn should_return_the_stored_record_when_getting_a_known_digest<
    R: ApiKeyRepository,
>(
    repository: R,
) {
    let key = active_key(1, account(1), 100);
    repository
        .persist(key.clone())
        .await
        .expect("Given an empty repository, the persist should always succeed");
    let known_digest = digest(1);

    let expected_result = Some(key);

    let result = repository
        .get(known_digest)
        .await
        .expect("Given a repository that holds the key, the read should always succeed");

    assert_eq!(result, expected_result);
}

/// `get` returns `Ok(None)` for a digest that no key has.
pub(crate) async fn should_return_none_when_getting_an_unknown_digest<R: ApiKeyRepository>(
    repository: R,
) {
    let unknown_digest = digest(99);

    let expected_result = Ok(None);

    let result = repository.get(unknown_digest).await;

    assert_eq!(result, expected_result);
}

/// `persist` rejects the 11th active key of one account.
pub(crate) async fn should_fail_the_integrity_check_when_persisting_an_eleventh_active_key<
    R: ApiKeyRepository,
>(
    repository: R,
) {
    persist_ten_active_keys(&repository).await;
    let eleventh_key = active_key(11, account(1), 100);

    let expected_result = Some("FailedIntegrityCheck");

    let result = error_variant(&repository.persist(eleventh_key).await);

    assert_eq!(result, expected_result);
}

/// A `persist` rejected at the limit stores nothing.
pub(crate) async fn should_store_nothing_when_persisting_an_eleventh_active_key<
    R: ApiKeyRepository,
>(
    repository: R,
) {
    persist_ten_active_keys(&repository).await;
    let eleventh_key = active_key(11, account(1), 100);
    let _rejected = repository.persist(eleventh_key).await;
    let rejected_digest = digest(11);

    let expected_result = None;

    let result = repository
        .get(rejected_digest)
        .await
        .expect("Given a repository that holds keys, the read should always succeed");

    assert_eq!(result, expected_result);
}

/// A revoked key does not count toward [`MAX_ACTIVE_API_KEYS_PER_ACCOUNT`].
pub(crate) async fn should_persist_a_key_when_a_revoked_key_frees_a_place_of_the_ten<
    R: ApiKeyRepository,
>(
    repository: R,
) {
    persist_ten_active_keys(&repository).await;
    let revoked_key_id = ApiKeyId::from_uuid(Uuid::from_u128(1));
    repository
        .revoke(&account(1), &revoked_key_id)
        .await
        .expect("Given a key of the account, the revoke should always succeed");
    let eleventh_key = active_key(11, account(1), 100);

    let expected_result = Ok(());

    let result = repository.persist(eleventh_key).await;

    assert_eq!(result, expected_result);
}

/// The limit counts the active keys of one account only.
pub(crate) async fn should_persist_a_key_when_another_account_holds_ten_active_keys<
    R: ApiKeyRepository,
>(
    repository: R,
) {
    persist_ten_active_keys(&repository).await;
    let key_of_other_account = active_key(11, account(2), 100);

    let expected_result = Ok(());

    let result = repository.persist(key_of_other_account).await;

    assert_eq!(result, expected_result);
}

/// A revoked record does not count toward [`MAX_ACTIVE_API_KEYS_PER_ACCOUNT`], so `persist` stores
/// it at the limit.
pub(crate) async fn should_persist_a_revoked_key_when_the_account_holds_ten_active_keys<
    R: ApiKeyRepository,
>(
    repository: R,
) {
    persist_ten_active_keys(&repository).await;
    let revoked_key = ApiKeyRecord {
        revoked_at: Some(
            Timestamp::from_second(250)
                .expect("Given a small number of seconds, the timestamp should always be in range"),
        ),
        ..active_key(11, account(1), 200)
    };

    let expected_result = Ok(());

    let result = repository.persist(revoked_key).await;

    assert_eq!(result, expected_result);
}

/// `persist` rejects the name of an active key of the account, in any case and with spaces at the
/// ends.
pub(crate) async fn should_return_a_duplicate_name_when_an_active_key_has_the_name_in_another_case<
    R: ApiKeyRepository,
>(
    repository: R,
) {
    repository
        .persist(active_key(1, account(1), 100))
        .await
        .expect("Given an empty repository, the persist should always succeed");
    let same_name = key_with_the_name_of_key_1(2, account(1));

    let expected_result = Some("DuplicateName");

    let result = error_variant(&repository.persist(same_name).await);

    assert_eq!(result, expected_result);
}

/// A revoked key does not block its name.
pub(crate) async fn should_persist_a_key_when_only_a_revoked_key_has_the_name<
    R: ApiKeyRepository,
>(
    repository: R,
) {
    let key = active_key(1, account(1), 100);
    let key_id = key.key_id;
    repository
        .persist(key)
        .await
        .expect("Given an empty repository, the persist should always succeed");
    repository
        .revoke(&account(1), &key_id)
        .await
        .expect("Given a key of the account, the revoke should always succeed");
    let same_name = key_with_the_name_of_key_1(2, account(1));

    let expected_result = Ok(());

    let result = repository.persist(same_name).await;

    assert_eq!(result, expected_result);
}

/// The key of another account does not block a name.
pub(crate) async fn should_persist_a_key_when_only_a_key_of_another_account_has_the_name<
    R: ApiKeyRepository,
>(
    repository: R,
) {
    repository
        .persist(active_key(1, account(1), 100))
        .await
        .expect("Given an empty repository, the persist should always succeed");
    let same_name = key_with_the_name_of_key_1(2, account(2));

    let expected_result = Ok(());

    let result = repository.persist(same_name).await;

    assert_eq!(result, expected_result);
}

/// A revoked record does not take a name, so `persist` stores it next to an active key.
pub(crate) async fn should_persist_a_revoked_key_when_an_active_key_has_the_name<
    R: ApiKeyRepository,
>(
    repository: R,
) {
    repository
        .persist(active_key(1, account(1), 100))
        .await
        .expect("Given an empty repository, the persist should always succeed");
    let revoked_key = ApiKeyRecord {
        revoked_at: Some(
            Timestamp::from_second(250)
                .expect("Given a small number of seconds, the timestamp should always be in range"),
        ),
        ..key_with_the_name_of_key_1(2, account(1))
    };

    let expected_result = Ok(());

    let result = repository.persist(revoked_key).await;

    assert_eq!(result, expected_result);
}

/// A `persist` rejected for its name stores nothing.
pub(crate) async fn should_store_nothing_when_persisting_a_taken_name<R: ApiKeyRepository>(
    repository: R,
) {
    repository
        .persist(active_key(1, account(1), 100))
        .await
        .expect("Given an empty repository, the persist should always succeed");
    let same_name = key_with_the_name_of_key_1(2, account(1));
    let _rejected = repository.persist(same_name).await;
    let rejected_digest = digest(2);

    let expected_result = None;

    let result = repository
        .get(rejected_digest)
        .await
        .expect("Given a repository that holds a key, the read should always succeed");

    assert_eq!(result, expected_result);
}

/// The limit wins over the name: a taken name at the limit gets `FailedIntegrityCheck`.
pub(crate) async fn should_fail_the_integrity_check_when_persisting_a_taken_name_at_the_limit<
    R: ApiKeyRepository,
>(
    repository: R,
) {
    persist_ten_active_keys(&repository).await;
    let same_name = key_with_the_name_of_key_1(11, account(1));

    let expected_result = Some("FailedIntegrityCheck");

    let result = error_variant(&repository.persist(same_name).await);

    assert_eq!(result, expected_result);
}

/// A conflict wins over the limit: a known digest at the limit gets `ConflictingWrite`.
pub(crate) async fn should_return_a_conflicting_write_when_persisting_a_known_digest_at_the_limit<
    R: ApiKeyRepository,
>(
    repository: R,
) {
    persist_ten_active_keys(&repository).await;
    let same_digest = ApiKeyRecord {
        digest: digest(1),
        ..active_key(11, account(1), 200)
    };

    let expected_result = Some("ConflictingWrite");

    let result = error_variant(&repository.persist(same_digest).await);

    assert_eq!(result, expected_result);
}

/// A conflict wins over the limit: a known key ID at the limit gets `ConflictingWrite`.
pub(crate) async fn should_return_a_conflicting_write_when_persisting_a_known_key_id_at_the_limit<
    R: ApiKeyRepository,
>(
    repository: R,
) {
    persist_ten_active_keys(&repository).await;
    let same_key_id = ApiKeyRecord {
        key_id: ApiKeyId::from_uuid(Uuid::from_u128(1)),
        ..active_key(11, account(1), 200)
    };

    let expected_result = Some("ConflictingWrite");

    let result = error_variant(&repository.persist(same_key_id).await);

    assert_eq!(result, expected_result);
}

/// `persist` rejects a key whose digest a stored key has.
pub(crate) async fn should_return_a_conflicting_write_when_persisting_a_known_digest<
    R: ApiKeyRepository,
>(
    repository: R,
) {
    repository
        .persist(active_key(1, account(1), 100))
        .await
        .expect("Given an empty repository, the persist should always succeed");
    let same_digest = ApiKeyRecord {
        digest: digest(1),
        ..active_key(2, account(2), 200)
    };

    let expected_result = Some("ConflictingWrite");

    let result = error_variant(&repository.persist(same_digest).await);

    assert_eq!(result, expected_result);
}

/// A rejected `persist` keeps the stored key of the digest as it was.
pub(crate) async fn should_keep_the_stored_record_when_persisting_a_known_digest<
    R: ApiKeyRepository,
>(
    repository: R,
) {
    let stored_key = active_key(1, account(1), 100);
    repository
        .persist(stored_key.clone())
        .await
        .expect("Given an empty repository, the persist should always succeed");
    let same_digest = ApiKeyRecord {
        digest: digest(1),
        ..active_key(2, account(2), 200)
    };
    let _rejected = repository.persist(same_digest).await;

    let expected_result = Some(stored_key);

    let result = repository
        .get(digest(1))
        .await
        .expect("Given a repository that holds the key, the read should always succeed");

    assert_eq!(result, expected_result);
}

/// `persist` rejects a key whose ID a stored key has.
pub(crate) async fn should_return_a_conflicting_write_when_persisting_a_known_key_id<
    R: ApiKeyRepository,
>(
    repository: R,
) {
    repository
        .persist(active_key(1, account(1), 100))
        .await
        .expect("Given an empty repository, the persist should always succeed");
    let same_key_id = ApiKeyRecord {
        key_id: ApiKeyId::from_uuid(Uuid::from_u128(1)),
        ..active_key(2, account(1), 200)
    };

    let expected_result = Some("ConflictingWrite");

    let result = error_variant(&repository.persist(same_key_id).await);

    assert_eq!(result, expected_result);
}

/// `list_by_account` returns the active and the revoked keys of one account only, newest first.
pub(crate) async fn should_list_active_and_revoked_keys_newest_first_when_listing_an_account<
    R: ApiKeyRepository,
>(
    repository: R,
) {
    let revoked_at = Timestamp::from_second(250)
        .expect("Given a small number of seconds, the timestamp should always be in range");
    let oldest = active_key(1, account(1), 100);
    let newest = active_key(2, account(1), 300);
    let revoked = ApiKeyRecord {
        revoked_at: Some(revoked_at),
        ..active_key(3, account(1), 200)
    };
    let other_account = active_key(4, account(2), 400);
    for key in [
        oldest.clone(),
        newest.clone(),
        revoked.clone(),
        other_account,
    ] {
        repository
            .persist(key)
            .await
            .expect("Given fewer than 10 active keys per account, the persist should succeed");
    }
    let listed_account = account(1);

    let expected_result = vec![newest, revoked, oldest];

    let result = repository
        .list_by_account(&listed_account)
        .await
        .expect("Given a repository that holds keys, the list should always succeed");

    assert_eq!(result, expected_result);
}

/// `list_by_account` returns an empty list for an account with no keys.
pub(crate) async fn should_return_an_empty_list_when_the_account_has_no_keys<
    R: ApiKeyRepository,
>(
    repository: R,
) {
    repository
        .persist(active_key(1, account(1), 100))
        .await
        .expect("Given an empty repository, the persist should always succeed");
    let account_without_keys = account(2);

    let expected_result = Ok(vec![]);

    let result = repository.list_by_account(&account_without_keys).await;

    assert_eq!(result, expected_result);
}

/// `revoke` sets `revoked_at` to a time between the start and the end of the call.
pub(crate) async fn should_set_revoked_at_to_the_time_of_the_call_when_revoking_an_active_key<
    R: ApiKeyRepository,
>(
    repository: R,
) {
    repository
        .persist(active_key(1, account(1), 100))
        .await
        .expect("Given an empty repository, the persist should always succeed");
    let key_id = ApiKeyId::from_uuid(Uuid::from_u128(1));
    // A store can keep microseconds only, as Postgres does, so the window starts at the
    // microsecond of the call.
    let before = Timestamp::now()
        .round(
            TimestampRound::new()
                .smallest(Unit::Microsecond)
                .mode(RoundMode::Trunc),
        )
        .expect("Given the current time, rounding to a microsecond should always succeed");

    repository
        .revoke(&account(1), &key_id)
        .await
        .expect("Given a key of the account, the revoke should always succeed");
    let after = Timestamp::now();
    let result = repository
        .get(digest(1))
        .await
        .expect("Given a repository that holds the key, the read should always succeed")
        .and_then(|record| record.revoked_at);

    assert!(
        result.is_some_and(|revoked_at| before <= revoked_at && revoked_at <= after),
        "Expected a revoked_at from {before} to {after}, got {result:?}"
    );
}

/// A second `revoke` keeps the first `revoked_at`.
pub(crate) async fn should_keep_the_first_revoked_at_when_revoking_a_revoked_key<
    R: ApiKeyRepository,
>(
    repository: R,
) {
    let first_revoked_at = Timestamp::from_second(250)
        .expect("Given a small number of seconds, the timestamp should always be in range");
    let revoked_key = ApiKeyRecord {
        revoked_at: Some(first_revoked_at),
        ..active_key(1, account(1), 100)
    };
    repository
        .persist(revoked_key.clone())
        .await
        .expect("Given an empty repository, the persist should always succeed");
    let key_id = ApiKeyId::from_uuid(Uuid::from_u128(1));

    let expected_result = Some(revoked_key);

    repository
        .revoke(&account(1), &key_id)
        .await
        .expect("Given a revoked key of the account, the revoke should always succeed");
    let result = repository
        .get(digest(1))
        .await
        .expect("Given a repository that holds the key, the read should always succeed");

    assert_eq!(result, expected_result);
}

/// `revoke` rejects the key of another account.
pub(crate) async fn should_fail_the_integrity_check_when_revoking_the_key_of_another_account<
    R: ApiKeyRepository,
>(
    repository: R,
) {
    repository
        .persist(active_key(1, account(1), 100))
        .await
        .expect("Given an empty repository, the persist should always succeed");
    let other_account = account(2);
    let key_id = ApiKeyId::from_uuid(Uuid::from_u128(1));

    let expected_result = Some("FailedIntegrityCheck");

    let result = error_variant(&repository.revoke(&other_account, &key_id).await);

    assert_eq!(result, expected_result);
}

/// A rejected `revoke` of another account keeps the key active.
pub(crate) async fn should_keep_the_key_active_when_another_account_revokes_it<
    R: ApiKeyRepository,
>(
    repository: R,
) {
    let key = active_key(1, account(1), 100);
    repository
        .persist(key.clone())
        .await
        .expect("Given an empty repository, the persist should always succeed");
    let key_id = ApiKeyId::from_uuid(Uuid::from_u128(1));
    let _rejected = repository.revoke(&account(2), &key_id).await;

    let expected_result = Some(key);

    let result = repository
        .get(digest(1))
        .await
        .expect("Given a repository that holds the key, the read should always succeed");

    assert_eq!(result, expected_result);
}

/// `revoke` rejects an ID that no key has.
pub(crate) async fn should_fail_the_integrity_check_when_revoking_an_unknown_key_id<
    R: ApiKeyRepository,
>(
    repository: R,
) {
    repository
        .persist(active_key(1, account(1), 100))
        .await
        .expect("Given an empty repository, the persist should always succeed");
    let unknown_key_id = ApiKeyId::from_uuid(Uuid::from_u128(99));

    let expected_result = Some("FailedIntegrityCheck");

    let result = error_variant(&repository.revoke(&account(1), &unknown_key_id).await);

    assert_eq!(result, expected_result);
}

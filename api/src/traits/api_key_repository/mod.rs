//! # API Key Repository
//!
//! Provides [`ApiKeyRepository`], the port through which the API creates, finds, lists, and
//! revokes the API keys of the accounts.
//!
//! ## Modules
//!
//! - [`constants`]: [`MAX_ACTIVE_API_KEYS_PER_ACCOUNT`], the limit of active keys per account.
//!
//! ## Usage
//!
//! The access middleware finds a key by the digest of the key that a call sends:
//!
//! ```rust
//! use api::shared::api_key_record::ApiKeyRecord;
//! use api::traits::api_key_repository::ApiKeyRepository;
//! use storage::{ReadError, Sha256Digest};
//!
//! async fn active_key<R: ApiKeyRepository>(
//!     repository: &R,
//!     digest: Sha256Digest,
//! ) -> Result<Option<ApiKeyRecord>, ReadError> {
//!     let record = repository.get(digest).await?;
//!     Ok(record.filter(ApiKeyRecord::is_active))
//! }
//! ```

use async_trait::async_trait;
use storage::ReadRepository;
use storage::Sha256Digest;
use storage::WriteRepository;
use storage::{ReadError, WriteError};

use crate::shared::account_id::AccountId;
use crate::shared::api_key_id::ApiKeyId;
use crate::shared::api_key_record::ApiKeyRecord;

pub mod constants;

pub use constants::MAX_ACTIVE_API_KEYS_PER_ACCOUNT;

/// Stores the API keys of the accounts, and finds a key by the SHA-256 digest of the key.
///
/// An implementor must keep this contract:
///
/// - [`get`](ReadRepository::get) returns the record with the digest, active or revoked, or
///   `Ok(None)` for an unknown digest.
/// - [`persist`](WriteRepository::persist) stores a new key. It returns
///   [`WriteError::ConflictingWrite`] if a stored key has the same digest or the same key ID.
///   Otherwise, it returns [`WriteError::FailedIntegrityCheck`] if the record is active and the
///   account already has [`MAX_ACTIVE_API_KEYS_PER_ACCOUNT`] active keys. Otherwise, it returns
///   [`WriteError::DuplicateName`] if the record is active and an active key of the account has an
///   [equivalent name](crate::shared::api_key_name::ApiKeyName::is_equivalent_to). Both rules hold
///   when calls for one account run at the same time. On an error, the store changes nothing.
/// - [`list_by_account`](ApiKeyRepository::list_by_account) and
///   [`revoke`](ApiKeyRepository::revoke) work as their docs say.
///
/// # Required Traits
///
/// - [`ReadRepository`]: gives the store its [`get`](ReadRepository::get) method, keyed by the
///   [`Sha256Digest`] of the key.
/// - [`WriteRepository`]: gives the store its [`persist`](WriteRepository::persist) method, which
///   creates a key.
#[async_trait]
pub trait ApiKeyRepository:
    ReadRepository<Key = Sha256Digest, Record = ApiKeyRecord> + WriteRepository<Record = ApiKeyRecord>
{
    /// Lists the keys of one account, active and revoked, newest `created_at` first.
    ///
    /// Returns an empty list for an account with no keys.
    ///
    /// # Errors
    ///
    /// Returns a [`ReadError`] if the read fails.
    async fn list_by_account(&self, account_id: &AccountId)
    -> Result<Vec<ApiKeyRecord>, ReadError>;

    /// Revokes one key of one account, at the time of the call.
    ///
    /// A revoked key stays revoked, and its record stays in the store. Revoking a revoked key
    /// returns `Ok(())` and keeps its first `revoked_at`.
    ///
    /// # Errors
    ///
    /// Returns:
    /// - [`WriteError::FailedIntegrityCheck`] if the account has no key with the ID. The error is
    ///   the same for an unknown ID and for the key of another account, so a caller cannot learn
    ///   which IDs exist.
    /// - [`WriteError::Backend`] if the write fails.
    async fn revoke(&self, account_id: &AccountId, key_id: &ApiKeyId) -> Result<(), WriteError>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::contracts::api_key_repository as contract;
    use crate::tests::fixtures::fake_api_key_repository::FakeApiKeyRepository;

    const fn implements_api_key_repository<T: ApiKeyRepository>() {}
    #[test]
    const fn should_implement_api_key_repository_for_fake_api_key_repository() {
        implements_api_key_repository::<FakeApiKeyRepository>();
    }

    #[tokio::test]
    async fn should_return_the_stored_record_when_getting_a_known_digest() {
        contract::should_return_the_stored_record_when_getting_a_known_digest(
            FakeApiKeyRepository::default(),
        )
        .await;
    }

    #[tokio::test]
    async fn should_return_none_when_getting_an_unknown_digest() {
        contract::should_return_none_when_getting_an_unknown_digest(
            FakeApiKeyRepository::default(),
        )
        .await;
    }

    #[tokio::test]
    async fn should_fail_the_integrity_check_when_persisting_an_eleventh_active_key() {
        contract::should_fail_the_integrity_check_when_persisting_an_eleventh_active_key(
            FakeApiKeyRepository::default(),
        )
        .await;
    }

    #[tokio::test]
    async fn should_persist_a_key_when_a_revoked_key_frees_a_place_of_the_ten() {
        contract::should_persist_a_key_when_a_revoked_key_frees_a_place_of_the_ten(
            FakeApiKeyRepository::default(),
        )
        .await;
    }

    #[tokio::test]
    async fn should_persist_a_key_when_another_account_holds_ten_active_keys() {
        contract::should_persist_a_key_when_another_account_holds_ten_active_keys(
            FakeApiKeyRepository::default(),
        )
        .await;
    }

    #[tokio::test]
    async fn should_persist_a_revoked_key_when_the_account_holds_ten_active_keys() {
        contract::should_persist_a_revoked_key_when_the_account_holds_ten_active_keys(
            FakeApiKeyRepository::default(),
        )
        .await;
    }

    #[tokio::test]
    async fn should_return_a_duplicate_name_when_an_active_key_has_the_name_in_another_case() {
        contract::should_return_a_duplicate_name_when_an_active_key_has_the_name_in_another_case(
            FakeApiKeyRepository::default(),
        )
        .await;
    }

    #[tokio::test]
    async fn should_persist_a_key_when_only_a_revoked_key_has_the_name() {
        contract::should_persist_a_key_when_only_a_revoked_key_has_the_name(
            FakeApiKeyRepository::default(),
        )
        .await;
    }

    #[tokio::test]
    async fn should_persist_a_key_when_only_a_key_of_another_account_has_the_name() {
        contract::should_persist_a_key_when_only_a_key_of_another_account_has_the_name(
            FakeApiKeyRepository::default(),
        )
        .await;
    }

    #[tokio::test]
    async fn should_persist_a_revoked_key_when_an_active_key_has_the_name() {
        contract::should_persist_a_revoked_key_when_an_active_key_has_the_name(
            FakeApiKeyRepository::default(),
        )
        .await;
    }

    #[tokio::test]
    async fn should_store_nothing_when_persisting_a_taken_name() {
        contract::should_store_nothing_when_persisting_a_taken_name(FakeApiKeyRepository::default()).await;
    }

    #[tokio::test]
    async fn should_fail_the_integrity_check_when_persisting_a_taken_name_at_the_limit() {
        contract::should_fail_the_integrity_check_when_persisting_a_taken_name_at_the_limit(
            FakeApiKeyRepository::default(),
        )
        .await;
    }

    #[tokio::test]
    async fn should_return_a_conflicting_write_when_persisting_a_known_digest_at_the_limit() {
        contract::should_return_a_conflicting_write_when_persisting_a_known_digest_at_the_limit(
            FakeApiKeyRepository::default(),
        )
        .await;
    }

    #[tokio::test]
    async fn should_store_nothing_when_persisting_an_eleventh_active_key() {
        contract::should_store_nothing_when_persisting_an_eleventh_active_key(
            FakeApiKeyRepository::default(),
        )
        .await;
    }

    #[tokio::test]
    async fn should_return_a_conflicting_write_when_persisting_a_known_key_id_at_the_limit() {
        contract::should_return_a_conflicting_write_when_persisting_a_known_key_id_at_the_limit(
            FakeApiKeyRepository::default(),
        )
        .await;
    }

    #[tokio::test]
    async fn should_return_a_conflicting_write_when_persisting_a_known_digest() {
        contract::should_return_a_conflicting_write_when_persisting_a_known_digest(
            FakeApiKeyRepository::default(),
        )
        .await;
    }

    #[tokio::test]
    async fn should_keep_the_stored_record_when_persisting_a_known_digest() {
        contract::should_keep_the_stored_record_when_persisting_a_known_digest(
            FakeApiKeyRepository::default(),
        )
        .await;
    }

    #[tokio::test]
    async fn should_return_a_conflicting_write_when_persisting_a_known_key_id() {
        contract::should_return_a_conflicting_write_when_persisting_a_known_key_id(
            FakeApiKeyRepository::default(),
        )
        .await;
    }

    #[tokio::test]
    async fn should_list_active_and_revoked_keys_newest_first_when_listing_an_account() {
        contract::should_list_active_and_revoked_keys_newest_first_when_listing_an_account(
            FakeApiKeyRepository::default(),
        )
        .await;
    }

    #[tokio::test]
    async fn should_return_an_empty_list_when_the_account_has_no_keys() {
        contract::should_return_an_empty_list_when_the_account_has_no_keys(
            FakeApiKeyRepository::default(),
        )
        .await;
    }

    #[tokio::test]
    async fn should_set_revoked_at_to_the_time_of_the_call_when_revoking_an_active_key() {
        contract::should_set_revoked_at_to_the_time_of_the_call_when_revoking_an_active_key(
            FakeApiKeyRepository::default(),
        )
        .await;
    }

    #[tokio::test]
    async fn should_keep_the_first_revoked_at_when_revoking_a_revoked_key() {
        contract::should_keep_the_first_revoked_at_when_revoking_a_revoked_key(
            FakeApiKeyRepository::default(),
        )
        .await;
    }

    #[tokio::test]
    async fn should_fail_the_integrity_check_when_revoking_the_key_of_another_account() {
        contract::should_fail_the_integrity_check_when_revoking_the_key_of_another_account(
            FakeApiKeyRepository::default(),
        )
        .await;
    }

    #[tokio::test]
    async fn should_keep_the_key_active_when_another_account_revokes_it() {
        contract::should_keep_the_key_active_when_another_account_revokes_it(
            FakeApiKeyRepository::default(),
        )
        .await;
    }

    #[tokio::test]
    async fn should_fail_the_integrity_check_when_revoking_an_unknown_key_id() {
        contract::should_fail_the_integrity_check_when_revoking_an_unknown_key_id(
            FakeApiKeyRepository::default(),
        )
        .await;
    }
}

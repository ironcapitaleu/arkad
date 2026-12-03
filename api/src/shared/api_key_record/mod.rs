//! # API Key Record
//!
//! Provides [`ApiKeyRecord`], the stored form of one API key of an account.

use jiff::Timestamp;
use storage::Sha256Digest;

use crate::shared::account_id::AccountId;
use crate::shared::api_key_id::ApiKeyId;
use crate::shared::api_key_name::ApiKeyName;
use crate::shared::key_environment::KeyEnvironment;

/// The stored form of one API key: who owns it, how to find it, and whether it still works.
///
/// The record holds the SHA-256 digest of the key, never the key itself. An
/// [`ApiKeyRepository`](crate::traits::api_key_repository::ApiKeyRepository) finds a record by
/// that digest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiKeyRecord {
    /// The ID that names the key in the list and revoke calls.
    pub key_id: ApiKeyId,
    /// The account that owns the key.
    pub account_id: AccountId,
    /// The label the account gave the key.
    pub name: ApiKeyName,
    /// The SHA-256 digest of the full key.
    pub digest: Sha256Digest,
    /// The prefix and the first 4 characters of the secret, such as `ak_live_3f9c`, for the
    /// account area.
    pub display_prefix: String,
    /// The environment the key works in.
    pub environment: KeyEnvironment,
    /// The time the account created the key.
    pub created_at: Timestamp,
    /// The time of the last call with the key, or `None` if no call used it.
    pub last_used_at: Option<Timestamp>,
    /// The time the account revoked the key, or `None` while the key is active.
    pub revoked_at: Option<Timestamp>,
}

impl ApiKeyRecord {
    /// Returns `true` while the key is not revoked.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use api::shared::account_id::AccountId;
    /// use api::shared::api_key_id::ApiKeyId;
    /// use api::shared::api_key_name::ApiKeyName;
    /// use api::shared::api_key_record::ApiKeyRecord;
    /// use api::shared::key_environment::KeyEnvironment;
    /// use jiff::Timestamp;
    /// use storage::Sha256Digest;
    /// use uuid::Uuid;
    ///
    /// let record = ApiKeyRecord {
    ///     key_id: ApiKeyId::from_uuid(Uuid::from_u128(1)),
    ///     account_id: AccountId::from_uuid(Uuid::from_u128(2)),
    ///     name: ApiKeyName::new("CI pipeline")
    ///         .expect("Given a short hardcoded name, the creation should always succeed"),
    ///     digest: Sha256Digest::of("ak_test_example"),
    ///     display_prefix: "ak_test_exam".to_owned(),
    ///     environment: KeyEnvironment::Test,
    ///     created_at: Timestamp::UNIX_EPOCH,
    ///     last_used_at: None,
    ///     revoked_at: Some(Timestamp::UNIX_EPOCH),
    /// };
    ///
    /// let expected_result = false;
    ///
    /// let result = record.is_active();
    ///
    /// assert_eq!(result, expected_result);
    /// ```
    #[must_use]
    pub const fn is_active(&self) -> bool {
        self.revoked_at.is_none()
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use uuid::Uuid;

    use super::*;

    fn active_record() -> ApiKeyRecord {
        ApiKeyRecord {
            key_id: ApiKeyId::from_uuid(Uuid::from_u128(1)),
            account_id: AccountId::from_uuid(Uuid::from_u128(2)),
            name: ApiKeyName::new("CI pipeline")
                .expect("Given a short hardcoded name, the creation should always succeed"),
            digest: Sha256Digest::of("ak_test_example"),
            display_prefix: "ak_test_exam".to_owned(),
            environment: KeyEnvironment::Test,
            created_at: Timestamp::UNIX_EPOCH,
            last_used_at: None,
            revoked_at: None,
        }
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_api_key_record() {
        implements_auto_traits::<ApiKeyRecord>();
    }

    const fn implements_debug<T: std::fmt::Debug>() {}
    #[test]
    const fn should_implement_debug_for_api_key_record() {
        implements_debug::<ApiKeyRecord>();
    }

    const fn implements_clone<T: Clone>() {}
    #[test]
    const fn should_implement_clone_for_api_key_record() {
        implements_clone::<ApiKeyRecord>();
    }

    const fn implements_eq<T: Eq>() {}
    #[test]
    const fn should_implement_eq_for_api_key_record() {
        implements_eq::<ApiKeyRecord>();
    }

    #[test]
    fn should_return_true_when_the_key_is_not_revoked() {
        let record = active_record();

        let expected_result = true;

        let result = record.is_active();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_false_when_the_key_is_revoked() {
        let record = ApiKeyRecord {
            revoked_at: Some(Timestamp::UNIX_EPOCH),
            ..active_record()
        };

        let expected_result = false;

        let result = record.is_active();

        assert_eq!(result, expected_result);
    }
}

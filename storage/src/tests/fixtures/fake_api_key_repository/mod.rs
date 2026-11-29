//! # Fake API Key Repository
//!
//! Provides [`FakeApiKeyRepository`], an in-memory [`ApiKeyRepository`] for tests.

use std::cmp::Reverse;
use std::sync::{Mutex, MutexGuard};

use async_trait::async_trait;
use jiff::Timestamp;

use crate::error::{ReadError, WriteError};
use crate::shared::{AccountId, ApiKeyId, ApiKeyRecord, Sha256Digest};
use crate::traits::repository::api_key_repository::{
    ApiKeyRepository, MAX_ACTIVE_API_KEYS_PER_ACCOUNT,
};
use crate::traits::repository::{ReadRepository, WriteRepository};

/// An in-memory [`ApiKeyRepository`] that keeps every key it stores, active and revoked.
///
/// It follows the contract of the trait and passes the checks in
/// [`tests::contracts::api_key_repository`](crate::tests::contracts::api_key_repository). A
/// `Mutex` makes each call atomic, so the limit holds for calls at the same time.
#[derive(Debug, Default)]
pub struct FakeApiKeyRepository {
    records: Mutex<Vec<ApiKeyRecord>>,
}

impl FakeApiKeyRepository {
    fn records(&self) -> MutexGuard<'_, Vec<ApiKeyRecord>> {
        self.records
            .lock()
            .expect("Given no test panics while it holds the lock, the lock should never poison")
    }
}

#[async_trait]
impl ReadRepository for FakeApiKeyRepository {
    type Record = ApiKeyRecord;
    type Key = Sha256Digest;

    async fn get(&self, key: Sha256Digest) -> Result<Option<ApiKeyRecord>, ReadError> {
        Ok(self
            .records()
            .iter()
            .find(|record| record.digest == key)
            .cloned())
    }
}

#[async_trait]
impl WriteRepository for FakeApiKeyRepository {
    type Record = ApiKeyRecord;

    async fn persist(&self, record: ApiKeyRecord) -> Result<(), WriteError> {
        let mut records = self.records();
        if records
            .iter()
            .any(|stored| stored.digest == record.digest || stored.key_id == record.key_id)
        {
            return Err(WriteError::conflicting_write(format!(
                "API key '{}' has the digest or the key ID of a stored key",
                record.key_id
            )));
        }
        let active_keys = records
            .iter()
            .filter(|stored| stored.account_id == record.account_id && stored.is_active())
            .count();
        if record.is_active() && active_keys >= MAX_ACTIVE_API_KEYS_PER_ACCOUNT {
            return Err(WriteError::failed_integrity_check(format!(
                "Account '{}' already has {MAX_ACTIVE_API_KEYS_PER_ACCOUNT} active API keys",
                record.account_id
            )));
        }
        records.push(record);
        drop(records);
        Ok(())
    }
}

#[async_trait]
impl ApiKeyRepository for FakeApiKeyRepository {
    async fn list_by_account(
        &self,
        account_id: &AccountId,
    ) -> Result<Vec<ApiKeyRecord>, ReadError> {
        let mut keys: Vec<ApiKeyRecord> = self
            .records()
            .iter()
            .filter(|record| record.account_id == *account_id)
            .cloned()
            .collect();
        keys.sort_by_key(|record| Reverse(record.created_at));
        Ok(keys)
    }

    async fn revoke(&self, account_id: &AccountId, key_id: &ApiKeyId) -> Result<(), WriteError> {
        let mut records = self.records();
        let Some(record) = records
            .iter_mut()
            .find(|record| record.key_id == *key_id && record.account_id == *account_id)
        else {
            return Err(WriteError::failed_integrity_check(format!(
                "Account '{account_id}' has no API key '{key_id}'"
            )));
        };
        record.revoked_at.get_or_insert_with(Timestamp::now);
        drop(records);
        Ok(())
    }
}

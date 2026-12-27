//! # Fake API Key Repository
//!
//! Provides [`FakeApiKeyRepository`], an in-memory [`ApiKeyRepository`] for tests.

use std::cmp::Reverse;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};

use async_trait::async_trait;
use jiff::Timestamp;
use storage::Sha256Digest;
use storage::{ReadError, WriteError};
use storage::{ReadRepository, WriteRepository};

use crate::shared::account_id::AccountId;
use crate::shared::api_key_id::ApiKeyId;
use crate::shared::api_key_record::ApiKeyRecord;
use crate::traits::api_key_repository::{ApiKeyRepository, MAX_ACTIVE_API_KEYS_PER_ACCOUNT};

/// An in-memory [`ApiKeyRepository`] that keeps every key it stores, active and revoked.
///
/// It follows the contract of the trait and passes the checks in
/// `tests::contracts::api_key_repository`. A `Mutex` makes each call atomic, so the limit and
/// the rule of the names hold for calls at the same time. [`FakeApiKeyRepository::failing`] creates one whose reads by digest
/// fail. [`FakeApiKeyRepository::reads`] counts the reads by digest.
#[derive(Debug, Default)]
pub struct FakeApiKeyRepository {
    records: Mutex<Vec<ApiKeyRecord>>,
    read_error: Option<ReadError>,
    reads: AtomicUsize,
}

impl FakeApiKeyRepository {
    /// Creates an empty repository whose [`get`](ReadRepository::get) returns `error`.
    #[must_use]
    pub fn failing(error: ReadError) -> Self {
        Self {
            records: Mutex::default(),
            read_error: Some(error),
            reads: AtomicUsize::new(0),
        }
    }

    /// Returns how many times [`get`](ReadRepository::get) ran.
    #[must_use]
    pub fn reads(&self) -> usize {
        self.reads.load(Ordering::SeqCst)
    }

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
        self.reads.fetch_add(1, Ordering::SeqCst);
        if let Some(error) = &self.read_error {
            return Err(error.clone());
        }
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
        let mut active_keys = records
            .iter()
            .filter(|stored| stored.account_id == record.account_id && stored.is_active());
        if record.is_active() && active_keys.clone().count() >= MAX_ACTIVE_API_KEYS_PER_ACCOUNT {
            return Err(WriteError::failed_integrity_check(format!(
                "Account '{}' already has {MAX_ACTIVE_API_KEYS_PER_ACCOUNT} active API keys",
                record.account_id
            )));
        }
        if record.is_active() && active_keys.any(|key| key.name.is_equivalent_to(&record.name)) {
            return Err(WriteError::duplicate_name(format!(
                "Account '{}' already has an active API key with the name",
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

//! # Recording Release Store
//!
//! Provides the [`RecordingReleaseStore`], which records each object it writes.

use std::sync::Mutex;

use async_trait::async_trait;
use bytes::Bytes;

use crate::release_store::{ReleaseObject, ReleaseReader, ReleaseStore, ReleaseStoreError};

/// A [`ReleaseStore`] that keeps each written object in memory, in the order of the writes. As a
/// [`ReleaseReader`], it returns the last written object of a name.
///
/// A store created with [`RecordingReleaseStore::failing_on`] fails the write and the read of one
/// object, and records nothing for it.
#[derive(Debug, Default)]
pub struct RecordingReleaseStore {
    objects: Mutex<Vec<ReleaseObject>>,
    failing_object: Option<String>,
}

impl RecordingReleaseStore {
    /// Creates a store whose writes all succeed.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a store that fails the write and the read of the object of the name.
    #[must_use]
    pub fn failing_on(name: &str) -> Self {
        Self {
            objects: Mutex::new(Vec::new()),
            failing_object: Some(name.to_owned()),
        }
    }

    /// Returns the written objects, in the order of the writes.
    ///
    /// # Panics
    ///
    /// Panics if a test panicked while it held the lock of the objects.
    pub fn objects(&self) -> Vec<ReleaseObject> {
        self.objects
            .lock()
            .expect("Given a lock that no test holds while it panics, the lock should never be poisoned")
            .clone()
    }

    /// Returns the names of the written objects, in the order of the writes.
    ///
    /// # Panics
    ///
    /// Panics if a test panicked while it held the lock of the objects.
    pub fn names(&self) -> Vec<String> {
        self.objects()
            .into_iter()
            .map(|object| object.name)
            .collect()
    }
}

#[async_trait]
impl ReleaseStore for RecordingReleaseStore {
    async fn put(&self, object: ReleaseObject) -> Result<(), ReleaseStoreError> {
        if self.failing_object.as_deref() == Some(object.name.as_str()) {
            return Err(ReleaseStoreError::FailedObjectWrite {
                object: object.name,
                reason: "Simulated write error".to_owned(),
            });
        }
        self.objects
            .lock()
            .expect("Given a lock that no test holds while it panics, the lock should never be poisoned")
            .push(object);
        Ok(())
    }
}

#[async_trait]
impl ReleaseReader for RecordingReleaseStore {
    async fn get(&self, name: &str) -> Result<Option<Bytes>, ReleaseStoreError> {
        if self.failing_object.as_deref() == Some(name) {
            return Err(ReleaseStoreError::FailedObjectRead {
                object: name.to_owned(),
                reason: "Simulated read error".to_owned(),
            });
        }
        let object = self
            .objects()
            .into_iter()
            .rev()
            .find(|object| object.name == name);
        Ok(object.map(|object| object.bytes))
    }
}

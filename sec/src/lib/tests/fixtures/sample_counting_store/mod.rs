//! # Sample Counting Store
//!
//! Provides the [`CountingStore`], a dataset store that counts the reads of the list files.

use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use futures_util::stream::BoxStream;
use storage::implementations::repository::filesystem::{DocumentKey, KeyPrefix};
use storage::implementations::repository::write_once::{Blob, WriteOnceFilesystemRepository};
use storage::{ListRepository, ReadError, ReadRepository, WriteError, WriteRepository};

use crate::datasets::{ArrowRow, UnitManifestRow};

/// A dataset store that counts its listings, and its reads of the files below `unit_manifests/`.
#[derive(Debug)]
pub struct CountingStore {
    inner: WriteOnceFilesystemRepository,
    listings: AtomicUsize,
    list_file_reads: AtomicUsize,
}

impl CountingStore {
    /// Returns a store over `inner` with no counted call.
    #[must_use]
    pub const fn new(inner: WriteOnceFilesystemRepository) -> Self {
        Self {
            inner,
            listings: AtomicUsize::new(0),
            list_file_reads: AtomicUsize::new(0),
        }
    }

    /// Returns the count of listings and the count of reads of list files.
    #[must_use]
    pub fn counts(&self) -> (usize, usize) {
        (
            self.listings.load(Ordering::SeqCst),
            self.list_file_reads.load(Ordering::SeqCst),
        )
    }
}

#[async_trait]
impl WriteRepository for CountingStore {
    type Record = Blob;

    async fn persist(&self, record: Blob) -> Result<(), WriteError> {
        self.inner.persist(record).await
    }
}

#[async_trait]
impl ReadRepository for CountingStore {
    type Record = Blob;
    type Key = DocumentKey;

    async fn get(&self, key: DocumentKey) -> Result<Option<Blob>, ReadError> {
        if key.as_path().starts_with(UnitManifestRow::DATASET) {
            self.list_file_reads.fetch_add(1, Ordering::SeqCst);
        }
        self.inner.get(key).await
    }
}

impl ListRepository for CountingStore {
    type Key = DocumentKey;
    type Entry = <WriteOnceFilesystemRepository as ListRepository>::Entry;
    type Filter = KeyPrefix;

    fn list_keys(&self, filter: KeyPrefix) -> BoxStream<'_, Result<DocumentKey, ReadError>> {
        self.listings.fetch_add(1, Ordering::SeqCst);
        self.inner.list_keys(filter)
    }

    fn list(&self, filter: KeyPrefix) -> BoxStream<'_, Result<Self::Entry, ReadError>> {
        self.listings.fetch_add(1, Ordering::SeqCst);
        self.inner.list(filter)
    }
}

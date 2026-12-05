//! # Cached Repository
//!
//! Provides [`CachedRepository`], a `moka` cache in front of a [`ReadRepository`], so a repeated
//! read of one key does not reach the store.
//!
//! ## Modules
//!
//! - [`constants`]: [`CACHE_TIME_TO_LIVE`] and [`CACHE_CAPACITY`], the limits of each cache.

use std::hash::Hash;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use moka::future::Cache;
use storage::{ReadError, ReadRepository};

use crate::traits::account_plan_repository::AccountPlanRepository;

pub mod constants;

pub use constants::{CACHE_CAPACITY, CACHE_TIME_TO_LIVE};

/// A [`ReadRepository`] that keeps the result of each read of its store in memory.
///
/// - A record stays for [`CACHE_TIME_TO_LIVE`] at most, and the cache holds [`CACHE_CAPACITY`]
///   records at most.
/// - An absent record is cached as absent. A caller that repeats an unknown key reaches the store
///   once per time to live.
/// - A failed read is not cached. The next read of the key reaches the store again.
/// - Reads of one key at the same time share one read of the store.
///
/// A record can be up to [`CACHE_TIME_TO_LIVE`] older than the store. The wrapper implements the
/// port of its store, such as [`AccountPlanRepository`], so its caller does not depend on `moka`.
pub struct CachedRepository<R: ReadRepository + ?Sized> {
    store: Arc<R>,
    cache: Cache<R::Key, Option<R::Record>>,
}

impl<R> CachedRepository<R>
where
    R: ReadRepository + ?Sized,
    R::Key: Hash + Eq + Clone + Sync + 'static,
    R::Record: Clone + Sync + 'static,
{
    /// Creates a cache in front of `store`, with [`CACHE_TIME_TO_LIVE`] and [`CACHE_CAPACITY`].
    #[must_use]
    pub fn new(store: Arc<R>) -> Self {
        Self::with_limits(store, CACHE_TIME_TO_LIVE, CACHE_CAPACITY)
    }

    /// Creates a cache in front of `store` that keeps a record for `time_to_live` at most, and
    /// `capacity` records at most.
    #[must_use]
    pub fn with_limits(store: Arc<R>, time_to_live: Duration, capacity: u64) -> Self {
        let cache = Cache::builder()
            .time_to_live(time_to_live)
            .max_capacity(capacity)
            .build();
        Self { store, cache }
    }
}

#[async_trait]
impl<R> ReadRepository for CachedRepository<R>
where
    R: ReadRepository + ?Sized,
    R::Key: Hash + Eq + Clone + Sync + 'static,
    R::Record: Clone + Sync + 'static,
{
    type Record = R::Record;
    type Key = R::Key;

    async fn get(&self, key: R::Key) -> Result<Option<R::Record>, ReadError> {
        self.cache
            // The `async` block is lazy, so a hit of the cache creates no future of the store.
            .try_get_with(key.clone(), async move { self.store.get(key).await })
            .await
            .map_err(Arc::unwrap_or_clone)
    }
}

impl<R: AccountPlanRepository + ?Sized> AccountPlanRepository for CachedRepository<R> {}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use pretty_assertions::assert_eq;
    use storage::BackendError;

    use super::*;
    use crate::tests::fixtures::fake_account_plan_repository::FakeAccountPlanRepository;

    /// A store of one record under the key `1`, which counts its reads. It fails every read if it
    /// holds an error, and waits for `delay` before it answers.
    #[derive(Default)]
    struct CountingStore {
        reads: AtomicUsize,
        error: Option<ReadError>,
        delay: Duration,
    }

    impl CountingStore {
        fn failing() -> Self {
            Self {
                error: Some(store_error()),
                ..Self::default()
            }
        }

        fn slow() -> Self {
            Self {
                delay: Duration::from_millis(50),
                ..Self::default()
            }
        }

        fn reads(&self) -> usize {
            self.reads.load(Ordering::SeqCst)
        }
    }

    #[async_trait]
    impl ReadRepository for CountingStore {
        type Record = String;
        type Key = u32;

        async fn get(&self, key: u32) -> Result<Option<String>, ReadError> {
            self.reads.fetch_add(1, Ordering::SeqCst);
            tokio::time::sleep(self.delay).await;
            if let Some(error) = &self.error {
                return Err(error.clone());
            }
            Ok((key == 1).then(|| "record 1".to_owned()))
        }
    }

    fn store_error() -> ReadError {
        ReadError::from(BackendError::unreachable_storage(
            "the made-up store is down",
        ))
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_cached_repository() {
        implements_auto_traits::<CachedRepository<FakeAccountPlanRepository>>();
    }

    const fn implements_account_plan_repository<T: AccountPlanRepository>() {}
    #[test]
    const fn should_implement_account_plan_repository_for_cached_account_plan_repository() {
        implements_account_plan_repository::<CachedRepository<dyn AccountPlanRepository>>();
    }

    #[tokio::test]
    async fn should_return_the_record_of_the_store_when_the_key_is_known() {
        let cache = CachedRepository::new(Arc::new(CountingStore::default()));
        let key = 1;

        let expected_result = Ok(Some("record 1".to_owned()));

        let result = cache.get(key).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_read_the_store_once_when_a_known_key_is_read_twice() {
        let store = Arc::new(CountingStore::default());
        let cache = CachedRepository::new(Arc::clone(&store));
        let key = 1;
        let _ = cache.get(key).await;

        let expected_result = 1;

        let _ = cache.get(key).await;
        let result = store.reads();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_read_the_store_once_when_an_unknown_key_is_read_twice() {
        let store = Arc::new(CountingStore::default());
        let cache = CachedRepository::new(Arc::clone(&store));
        let key = 2;
        let _ = cache.get(key).await;

        let expected_result = 1;

        let _ = cache.get(key).await;
        let result = store.reads();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_none_from_the_cache_when_an_unknown_key_is_read_twice() {
        let cache = CachedRepository::new(Arc::new(CountingStore::default()));
        let key = 2;
        let _ = cache.get(key).await;

        let expected_result = Ok(None);

        let result = cache.get(key).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_read_the_store_once_when_two_reads_of_one_key_run_at_the_same_time() {
        let store = Arc::new(CountingStore::slow());
        let cache = CachedRepository::new(Arc::clone(&store));
        let key = 1;

        let expected_result = 1;

        let _ = tokio::join!(cache.get(key), cache.get(key));
        let result = store.reads();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_the_error_of_the_store_when_the_read_fails() {
        let cache = CachedRepository::new(Arc::new(CountingStore::failing()));
        let key = 1;

        let expected_result = Err(store_error());

        let result = cache.get(key).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_read_the_store_again_when_the_first_read_failed() {
        let store = Arc::new(CountingStore::failing());
        let cache = CachedRepository::new(Arc::clone(&store));
        let key = 1;
        let _ = cache.get(key).await;

        let expected_result = 2;

        let _ = cache.get(key).await;
        let result = store.reads();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_read_the_store_again_when_the_time_to_live_has_passed() {
        let store = Arc::new(CountingStore::default());
        let time_to_live = Duration::from_millis(50);
        let cache = CachedRepository::with_limits(Arc::clone(&store), time_to_live, CACHE_CAPACITY);
        let key = 1;
        let _ = cache.get(key).await;
        // `moka` reads the clock of the system, so the paused clock of Tokio cannot skip ahead.
        tokio::time::sleep(Duration::from_millis(100)).await;

        let expected_result = 2;

        let _ = cache.get(key).await;
        let result = store.reads();

        assert_eq!(result, expected_result);
    }
}

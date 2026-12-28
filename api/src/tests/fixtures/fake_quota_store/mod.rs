//! # Fake Quota Store
//!
//! Provides [`FakeQuotaStore`], an in-memory [`QuotaStore`] and [`UsageHistory`] for tests, and the [`FakeClock`]
//! that sets its time.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use async_trait::async_trait;
use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::Offset;
use storage::ReadRepository;
use storage::{ReadError, WriteError};

use crate::shared::account_id::AccountId;
use crate::shared::channel::Channel;
use crate::shared::daily_usage::DailyUsage;
use crate::shared::quota::{QuotaDecision, QuotaRequest, QuotaState};
use crate::shared::usage_key::UsageKey;
use crate::shared::window::Window;
use crate::traits::quota_store::QuotaStore;
use crate::traits::usage_history::UsageHistory;

/// The seconds of one clock minute.
const SECONDS_PER_MINUTE: i64 = 60;

/// A clock that a test sets by hand. Its clones share one time.
///
/// It starts at the Unix epoch.
#[derive(Debug, Clone, Default)]
pub struct FakeClock {
    now: Arc<Mutex<Timestamp>>,
}

impl FakeClock {
    /// Moves the clock to `at`.
    pub fn set(&self, at: Timestamp) {
        *self.lock() = at;
    }

    /// Returns the time the clock shows.
    #[must_use]
    pub fn now(&self) -> Timestamp {
        *self.lock()
    }

    fn lock(&self) -> MutexGuard<'_, Timestamp> {
        self.now
            .lock()
            .expect("Given no test panics while it holds the lock, the lock should never poison")
    }
}

/// The counts of one account, channel, and UTC day, as one row of `access.api_usage` holds them.
#[derive(Debug, Clone, Copy)]
struct UsageRow {
    calls: u32,
    minute_start: i64,
    minute_calls: u32,
}

/// An in-memory [`QuotaStore`] that takes its time from a [`FakeClock`].
///
/// It follows the contract of the trait and passes the checks in `tests::contracts::quota_store`.
/// A `Mutex` makes each count atomic, so the limits hold for calls at the same time.
/// [`FakeQuotaStore::failing`] creates one whose counts fail. [`FakeQuotaStore::consumes`] counts
/// the calls of [`consume`](QuotaStore::consume).
#[derive(Debug)]
pub struct FakeQuotaStore {
    clock: FakeClock,
    rows: Mutex<HashMap<UsageKey, UsageRow>>,
    write_error: Option<WriteError>,
    consumes: AtomicUsize,
}

impl FakeQuotaStore {
    /// Creates an empty store that reads the time from `clock`.
    #[must_use]
    pub fn new(clock: FakeClock) -> Self {
        Self {
            clock,
            rows: Mutex::new(HashMap::new()),
            write_error: None,
            consumes: AtomicUsize::new(0),
        }
    }

    /// Creates an empty store whose [`consume`](QuotaStore::consume) returns `error`.
    #[must_use]
    pub fn failing(error: WriteError) -> Self {
        Self {
            write_error: Some(error),
            ..Self::new(FakeClock::default())
        }
    }

    /// Returns how many times [`consume`](QuotaStore::consume) ran.
    #[must_use]
    pub fn consumes(&self) -> usize {
        self.consumes.load(Ordering::SeqCst)
    }

    fn rows(&self) -> MutexGuard<'_, HashMap<UsageKey, UsageRow>> {
        self.rows
            .lock()
            .expect("Given no test panics while it holds the lock, the lock should never poison")
    }
}

/// Returns the UTC day of a time.
fn utc_day(at: Timestamp) -> Date {
    Offset::UTC.to_datetime(at).date()
}

/// Returns the start of the clock minute of a time, in seconds after the Unix epoch.
fn minute_start(at: Timestamp) -> i64 {
    at.as_second().div_euclid(SECONDS_PER_MINUTE) * SECONDS_PER_MINUTE
}

#[async_trait]
impl ReadRepository for FakeQuotaStore {
    type Record = DailyUsage;
    type Key = UsageKey;

    async fn get(&self, key: UsageKey) -> Result<Option<DailyUsage>, ReadError> {
        Ok(self.rows().get(&key).map(|row| DailyUsage {
            key,
            calls: row.calls,
        }))
    }
}

#[async_trait]
impl UsageHistory for FakeQuotaStore {
    async fn list_since(
        &self,
        account_id: AccountId,
        channel: Channel,
        first_day: Date,
    ) -> Result<Vec<DailyUsage>, ReadError> {
        let mut usage: Vec<_> = self
            .rows()
            .iter()
            .filter(|(key, _)| key.account_id() == account_id && key.channel() == channel)
            .filter(|(key, _)| key.day() >= first_day)
            .map(|(&key, row)| DailyUsage {
                key,
                calls: row.calls,
            })
            .collect();
        usage.sort_by_key(|usage| usage.key);
        Ok(usage)
    }
}

#[async_trait]
impl QuotaStore for FakeQuotaStore {
    async fn consume(&self, request: QuotaRequest) -> Result<QuotaDecision, WriteError> {
        self.consumes.fetch_add(1, Ordering::SeqCst);
        if let Some(error) = &self.write_error {
            return Err(error.clone());
        }
        let counted_at = self.clock.now();
        let key = UsageKey::new(request.account_id, request.channel, utc_day(counted_at));
        let minute = minute_start(counted_at);
        let mut rows = self.rows();
        let (day_calls, minute_calls) = rows.get(&key).map_or((0, 0), |row| {
            let minute_calls = if row.minute_start == minute {
                row.minute_calls
            } else {
                0
            };
            (row.calls, minute_calls)
        });
        let weight = request.weight.get();
        let rejected_window = if u64::from(day_calls) + u64::from(weight)
            > u64::from(request.daily_limit)
        {
            Some(Window::Day)
        } else if u64::from(minute_calls) + u64::from(weight) > u64::from(request.minute_limit) {
            Some(Window::Minute)
        } else {
            None
        };
        if let Some(window) = rejected_window {
            return Ok(QuotaDecision::Rejected {
                window,
                state: QuotaState {
                    day_calls,
                    minute_calls,
                    counted_at,
                },
            });
        }
        // Both sums stay at or below a `u32` limit, so neither addition overflows.
        let row = UsageRow {
            calls: day_calls + weight,
            minute_start: minute,
            minute_calls: minute_calls + weight,
        };
        rows.insert(key, row);
        drop(rows);
        Ok(QuotaDecision::Allowed(QuotaState {
            day_calls: row.calls,
            minute_calls: row.minute_calls,
            counted_at,
        }))
    }
}

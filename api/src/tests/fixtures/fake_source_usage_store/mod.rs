//! # Fake Source Usage Store
//!
//! Provides [`FakeSourceUsageStore`], an in-memory [`SourceUsageStore`] for tests.

use std::sync::{Mutex, MutexGuard};

use async_trait::async_trait;
use jiff::civil::Date;
use storage::{ReadError, WriteError};

use crate::shared::account_id::AccountId;
use crate::shared::counted_call::CountedCall;
use crate::shared::source_usage::SourceUsage;
use crate::shared::window::Window;
use crate::traits::source_usage_store::SourceUsageStore;

/// An in-memory [`SourceUsageStore`].
///
/// It passes the checks in `tests::contracts::source_usage_store`.
/// [`FakeSourceUsageStore::failing`] creates one whose counts fail, and
/// [`FakeSourceUsageStore::stuck`] one whose counts never end.
#[derive(Debug, Default)]
pub struct FakeSourceUsageStore {
    rows: Mutex<Vec<(AccountId, SourceUsage)>>,
    write_error: Option<WriteError>,
    is_stuck: bool,
}

impl FakeSourceUsageStore {
    /// Creates an empty store whose [`count`](SourceUsageStore::count) returns `error`.
    #[must_use]
    pub fn failing(error: WriteError) -> Self {
        Self {
            write_error: Some(error),
            ..Self::default()
        }
    }

    /// Creates an empty store whose [`count`](SourceUsageStore::count) never returns.
    #[must_use]
    pub fn stuck() -> Self {
        Self {
            is_stuck: true,
            ..Self::default()
        }
    }

    fn rows(&self) -> MutexGuard<'_, Vec<(AccountId, SourceUsage)>> {
        self.rows
            .lock()
            .expect("Given no test panics while it holds the lock, the lock should never poison")
    }
}

#[async_trait]
impl SourceUsageStore for FakeSourceUsageStore {
    async fn count(&self, call: CountedCall) -> Result<(), WriteError> {
        if self.is_stuck {
            std::future::pending::<()>().await;
        }
        if let Some(error) = &self.write_error {
            return Err(error.clone());
        }
        let mut rows = self.rows();
        let index = rows
            .iter()
            .position(|(account_id, usage)| {
                (*account_id, usage.source, usage.day) == (call.account_id, call.source, call.day)
            })
            .unwrap_or_else(|| {
                let empty = SourceUsage {
                    source: call.source,
                    day: call.day,
                    calls: 0,
                    day_rejected: 0,
                    minute_rejected: 0,
                };
                rows.push((call.account_id, empty));
                rows.len() - 1
            });
        let usage = &mut rows[index].1;
        match call.rejected_by {
            None => usage.calls += call.weight,
            Some(Window::Day) => usage.day_rejected += 1,
            Some(Window::Minute) => usage.minute_rejected += 1,
        }
        drop(rows);
        Ok(())
    }

    async fn list_since(
        &self,
        account_id: AccountId,
        first_day: Date,
    ) -> Result<Vec<SourceUsage>, ReadError> {
        let mut usages: Vec<SourceUsage> = self
            .rows()
            .iter()
            .filter(|(account, usage)| *account == account_id && usage.day >= first_day)
            .map(|(_account, usage)| *usage)
            .collect();
        usages.sort_by_key(|usage| usage.day);
        Ok(usages)
    }
}

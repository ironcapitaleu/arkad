//! # Task Events
//!
//! Provides what one worker task logs: [`TimedWork`], which times the unit and reports a slow
//! unit, and the contexts of the unit event and of `task_summary`.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use sec::jobs::transform::{
    PlannedUnit, TaskError, TaskOutcome, UnitFailure, UnitOutcome, UnitWork,
};
use serde_json::{Value, json};

/// The time of the unit of a task, as [`TimedWork`] measured it.
#[derive(Debug, Clone, PartialEq)]
pub struct UnitTime {
    /// The key of the unit.
    pub unit_key: String,
    /// The seconds from the start of the write to its end.
    pub seconds: f64,
}

/// A [`UnitWork`] that runs `work`, calls `on_slow` once with the unit key if the unit runs past
/// `slow_after`, and records the [`UnitTime`].
pub struct TimedWork<'w, W> {
    /// The work that writes the unit.
    pub work: &'w W,
    /// The time after which the unit counts as slow.
    pub slow_after: Duration,
    /// Receives the key of a slow unit, while the unit still runs.
    pub on_slow: &'w (dyn Fn(&str) + Sync),
    /// The time of the unit, once its write ended.
    pub time: Mutex<Option<UnitTime>>,
}

#[async_trait]
impl<W: UnitWork> UnitWork for TimedWork<'_, W> {
    type Error = W::Error;

    async fn write_unit(&self, unit: &PlannedUnit) -> Result<UnitOutcome, W::Error> {
        let started = Instant::now();
        let mut write = self.work.write_unit(unit);
        let result = tokio::select! {
            result = &mut write => result,
            () = tokio::time::sleep(self.slow_after) => {
                (self.on_slow)(&unit.unit_key);
                write.await
            }
        };
        *self
            .time
            .lock()
            .expect("Given no panic while the lock is held, the lock should never poison") =
            Some(UnitTime {
                unit_key: unit.unit_key.clone(),
                seconds: started.elapsed().as_secs_f64(),
            });
        result
    }
}

/// Returns the context of the unit event of a task: `unit_written` with the rows per dataset,
/// `unit_skipped` with the reason, or `unit_failed` with the failure kind.
///
/// A failed task names the unit only if its work started.
pub fn unit_context<E: UnitFailure>(
    result: &Result<TaskOutcome, TaskError<E>>,
    time: Option<&UnitTime>,
) -> Value {
    match result {
        Ok(TaskOutcome::Finished {
            unit_key,
            outcome: UnitOutcome::Written { rows_written },
        }) => json!({ "unit_key": unit_key, "rows_written": rows_written }),
        Ok(TaskOutcome::Finished {
            unit_key,
            outcome: UnitOutcome::Skipped,
        }) => json!({ "unit_key": unit_key, "reason": "inputs_unchanged" }),
        Ok(TaskOutcome::AlreadyRecorded { unit_key }) => {
            json!({ "unit_key": unit_key, "reason": "already_recorded" })
        }
        Err(error) => json!({
            "unit_key": time.map(|time| &time.unit_key),
            "kind": error.failure_kind().as_str(),
        }),
    }
}

/// Adds the keys of "Run Summary" to `context`, which holds the task: the unit counts, the
/// failed unit with its kind, `rejected_filings`, the rows per dataset, and the time of the unit.
///
/// A task owns one unit, so `units_planned` is 1, and one of the other counts is 1.
pub fn summary_context<E: UnitFailure>(
    mut context: Value,
    result: &Result<TaskOutcome, TaskError<E>>,
    rejected_filings: u64,
    time: Option<&UnitTime>,
) -> Value {
    let (written, skipped) = match result {
        Ok(TaskOutcome::Finished {
            outcome: UnitOutcome::Written { .. },
            ..
        }) => (1, 0),
        Ok(_) => (0, 1),
        Err(_) => (0, 0),
    };
    let failed_units = match result {
        Err(_) => vec![unit_context(result, time)],
        Ok(_) => Vec::new(),
    };
    let rows_written = match result {
        Ok(TaskOutcome::Finished {
            outcome: UnitOutcome::Written { rows_written },
            ..
        }) => rows_written.clone(),
        _ => BTreeMap::new(),
    };
    context["units_planned"] = json!(1);
    context["units_written"] = json!(written);
    context["units_skipped"] = json!(skipped);
    context["units_failed"] = json!(failed_units.len());
    context["failed_units"] = json!(failed_units);
    context["rejected_filings"] = json!(rejected_filings);
    context["rows_written"] = json!(rows_written);
    context["slowest_unit"] = json!(time.map(|time| &time.unit_key));
    context["slowest_unit_seconds"] = json!(time.map(|time| time.seconds));
    context
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use sec::datasets::UnitWriteError;
    use sec::jobs::plan::PlanId;
    use sec::jobs::transform::{FilingDayPipelineError, FilingDayUnitError, LostLeaseReason};
    use sec::shared::filing_day_reader::FilingDayReaderError;
    use storage::{BackendError, JobKind, ReadError};

    use super::*;

    /// A work that waits `wait`, then skips its unit.
    struct WaitingWork {
        wait: Duration,
    }

    #[async_trait]
    impl UnitWork for WaitingWork {
        type Error = FilingDayUnitError;

        async fn write_unit(&self, _unit: &PlannedUnit) -> Result<UnitOutcome, FilingDayUnitError> {
            tokio::time::sleep(self.wait).await;
            Ok(UnitOutcome::Skipped)
        }
    }

    type TaskResult = Result<TaskOutcome, TaskError<FilingDayUnitError>>;

    fn unit() -> PlannedUnit {
        PlannedUnit {
            unit_key: "2026-10-29".to_owned(),
            size_in_bytes: 0,
        }
    }

    fn time() -> UnitTime {
        UnitTime {
            unit_key: "2026-10-29".to_owned(),
            seconds: 12.5,
        }
    }

    /// Runs `work` through a [`TimedWork`] that is slow after `slow_after`, and returns the keys
    /// of the slow units.
    async fn slow_units(work: &WaitingWork, slow_after: Duration) -> Vec<String> {
        let slow = Mutex::new(Vec::new());
        let record = |unit_key: &str| {
            slow.lock()
                .expect("Given no panic while the lock is held, the lock should never poison")
                .push(unit_key.to_owned());
        };
        let timed = TimedWork {
            work,
            slow_after,
            on_slow: &record,
            time: Mutex::new(None),
        };
        timed
            .write_unit(&unit())
            .await
            .expect("Given a work that skips, the write should always succeed");
        slow.into_inner()
            .expect("Given no panic while the lock is held, the lock should never poison")
    }

    /// The summary of `result` for a task with `rejected_filings` and the time of [`time`].
    fn summary(result: &TaskResult, rejected_filings: u64) -> Value {
        summary_context(json!({}), result, rejected_filings, Some(&time()))
    }

    fn failed_unit_work(source: FilingDayUnitError) -> TaskError<FilingDayUnitError> {
        TaskError::FailedUnitWork {
            unit_key: "2026-10-29".to_owned(),
            source,
        }
    }

    #[tokio::test]
    async fn should_report_the_unit_as_slow_when_it_runs_past_the_slow_time() {
        let work = WaitingWork {
            wait: Duration::from_millis(50),
        };

        let expected_result = vec!["2026-10-29".to_owned()];

        let result = slow_units(&work, Duration::from_millis(1)).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_report_no_slow_unit_when_the_unit_ends_before_the_slow_time() {
        let work = WaitingWork {
            wait: Duration::ZERO,
        };

        let expected_result: Vec<String> = Vec::new();

        let result = slow_units(&work, Duration::from_secs(60)).await;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_the_written_unit_and_its_rejected_filings_when_a_filing_is_rejected() {
        let result: TaskResult = Ok(TaskOutcome::Finished {
            unit_key: "2026-10-29".to_owned(),
            outcome: UnitOutcome::Written {
                rows_written: BTreeMap::from([("as_is_facts".to_owned(), 613)]),
            },
        });

        let expected_result = json!({
            "units_planned": 1,
            "units_written": 1,
            "units_skipped": 0,
            "units_failed": 0,
            "failed_units": [],
            "rejected_filings": 1,
            "rows_written": { "as_is_facts": 613 },
            "slowest_unit": "2026-10-29",
            "slowest_unit_seconds": 12.5,
        });

        let result = summary(&result, 1);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_failed_unit_as_bad_unit_when_too_many_filings_are_rejected() {
        let result = Err(failed_unit_work(FilingDayUnitError::FailedUnitWrite(
            UnitWriteError::TooManyRejectedFilings {
                rejected: 2,
                selected: 2,
            },
        )));

        let expected_result = json!([{ "unit_key": "2026-10-29", "kind": "bad_unit" }]);

        let result = summary(&result, 2)["failed_units"].clone();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_failed_unit_as_transient_when_a_store_read_times_out() {
        let result = Err(failed_unit_work(FilingDayUnitError::FailedPipeline(
            FilingDayPipelineError::FailedDayRead(FilingDayReaderError::FailedDocumentRead {
                key: "sec/daily-index/index.20261029.json".to_owned(),
                source: ReadError::Backend(BackendError::unreachable_storage("timeout")),
            }),
        )));

        let expected_result = json!([{ "unit_key": "2026-10-29", "kind": "transient" }]);

        let result = summary(&result, 0)["failed_units"].clone();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_no_unit_and_the_kind_lease_when_the_lease_is_lost() {
        let result: TaskResult = Err(TaskError::LostLease {
            kind: JobKind::new("transform-daily")
                .expect("Given a hardcoded valid job kind, the creation should always succeed"),
            plan_id: PlanId::new("2026-11-29T111500.250Z")
                .expect("Given a hardcoded valid plan ID, parsing should always succeed"),
            reason: LostLeaseReason::MissingLease,
        });

        let expected_result = json!({ "unit_key": null, "kind": "lease" });

        let result = unit_context(&result, None);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_reason_already_recorded_when_an_earlier_attempt_recorded_the_unit() {
        let result: TaskResult = Ok(TaskOutcome::AlreadyRecorded {
            unit_key: "2026-10-29".to_owned(),
        });

        let expected_result = json!({ "unit_key": "2026-10-29", "reason": "already_recorded" });

        let result = unit_context(&result, None);

        assert_eq!(result, expected_result);
    }
}

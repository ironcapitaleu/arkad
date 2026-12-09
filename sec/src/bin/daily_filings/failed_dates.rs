//! # Failed Dates
//!
//! Reads the list of failed dates before the run, extends the dates of the run back to the oldest
//! listed date, and writes the list after the run.
//!
//! A listed date older than [`MAX_LOOKBACK_DAYS`] before `as_of` leaves the list with an `error`
//! log, so a failure that repeats every day cannot make each run longer.

use std::fmt::{self, Display, Formatter};

use jiff::Timestamp;
use jiff::ToSpan;
use jiff::civil::Date;
use sec::shared::build_info::producer;
use sec::shared::failed_dates::{
    FailedDates, FailedDatesDocument, InvalidFailedDates, MAX_LOOKBACK_DAYS, PRODUCER_NAME, key,
};
use sec::shared::run_fields::RunFields;
use storage::implementations::repository::filesystem::IngestionMode;
use storage::{ReadError, ReadRepository, WriteError, WriteRepository};
use thiserror::Error;
use uuid::Uuid;

use crate::run_stores::RawStore;

/// The events of the list of failed dates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailedDatesEvent {
    /// The run extends its dates back to the oldest listed date.
    Extended,
    /// A listed date is older than the lookback and leaves the list.
    Dropped,
    /// The list after the run is stored.
    Written,
}

impl Display for FailedDatesEvent {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Extended => write!(f, "failed_dates_extended"),
            Self::Dropped => write!(f, "failed_dates_dropped"),
            Self::Written => write!(f, "failed_dates_written"),
        }
    }
}

/// Failed to read or write the list of failed dates.
#[derive(Debug, Error)]
pub enum FailedDatesError {
    /// The store failed to read the list.
    #[error("[FailedDatesRead] Failed to read the list of failed dates, Caused by: {source}")]
    FailedDatesRead {
        /// The error of the store.
        #[source]
        source: ReadError,
    },
    /// The stored list is not a list of dates.
    #[error(transparent)]
    InvalidFailedDates(#[from] InvalidFailedDates),
    /// The store failed to write the list.
    #[error("[FailedDatesWrite] Failed to write the list of failed dates, Caused by: {source}")]
    FailedDatesWrite {
        /// The error of the store.
        #[source]
        source: WriteError,
    },
}

/// Reads the list of failed dates. A missing list reads as empty.
///
/// # Errors
///
/// Returns [`FailedDatesError`] if the store fails to read the list, or if the list is not a JSON
/// array of dates.
pub async fn read_failed_dates(raw_store: &RawStore) -> Result<FailedDates, FailedDatesError> {
    let reader = raw_store.document_writer::<FailedDatesDocument>().reader();
    match reader.get(key()).await {
        Ok(Some(document)) => Ok(document.dates()?),
        Ok(None) => Ok(FailedDates::default()),
        Err(source) => Err(FailedDatesError::FailedDatesRead { source }),
    }
}

/// Returns the listed dates on or after the lookback before `as_of`, and logs each older date at
/// `error` level.
pub fn within_lookback(listed: &FailedDates, as_of: Date, execution_id: Uuid) -> FailedDates {
    let (kept, dropped) = listed.split_at_lookback(as_of);
    for date in dropped.dates() {
        tracing::error!(
            event = %FailedDatesEvent::Dropped,
            message = %format!(
                "Dropped the failed date {date} from the list, because it is more than {MAX_LOOKBACK_DAYS} days before {as_of}. Run 'daily_filings' with ARKAD_FROM={date} ARKAD_TO={date} to fetch its filings"
            ),
            context = %serde_json::json!({
                "execution_id": execution_id.to_string(),
                "date": date.to_string(),
            }),
        );
    }
    kept
}

/// The dates of one run, and the first date of its window from `ARKAD_FROM`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunDates {
    /// The first date of the window, before the extension, or `None` for a run without dates.
    pub window_start: Option<Date>,
    /// Every date of the run, oldest first, the extended dates included.
    pub dates: Vec<Date>,
}

impl RunDates {
    /// Returns `true` if a date of `failed_in_run` is on or after the window start. A failure on
    /// an extended date does not fail the run.
    pub fn fails(&self, failed_in_run: &FailedDates) -> bool {
        self.window_start
            .is_some_and(|start| failed_in_run.dates().any(|date| date >= start))
    }
}

/// Returns `dates` extended back to the oldest date of `listed`, one date per day, with the first
/// date of `dates` as the window start, and logs the extension.
pub fn extended_dates(dates: Vec<Date>, listed: &FailedDates, execution_id: Uuid) -> RunDates {
    let window_start = dates.first().copied();
    let Some(first) = window_start else {
        return RunDates {
            window_start,
            dates,
        };
    };
    let start = listed.start_date(first);
    if start == first {
        return RunDates {
            window_start,
            dates,
        };
    }
    tracing::info!(
        event = %FailedDatesEvent::Extended,
        message = %format!("Starts at {start} instead of {first}, the oldest date with a failure in an earlier run"),
        context = %serde_json::json!({
            "execution_id": execution_id.to_string(),
            "failed_dates": listed.to_string(),
        }),
    );
    let dates = start
        .series(1.day())
        .take_while(|date| *date < first)
        .chain(dates)
        .collect();
    RunDates {
        window_start,
        dates,
    }
}

/// Writes `dates` as the list of failed dates, and logs the list.
///
/// # Errors
///
/// Returns [`FailedDatesError::FailedDatesWrite`] if the store fails to write the list.
pub async fn write_failed_dates(
    raw_store: &RawStore,
    dates: &FailedDates,
    execution_id: Uuid,
    now: Timestamp,
) -> Result<(), FailedDatesError> {
    let run = RunFields {
        produced_at: now,
        execution_id,
        producer: producer(PRODUCER_NAME),
        ingestion_mode: IngestionMode::Incremental,
    };
    raw_store
        .document_writer::<FailedDatesDocument>()
        .persist(FailedDatesDocument::new(dates, run))
        .await
        .map_err(|source| FailedDatesError::FailedDatesWrite { source })?;
    tracing::info!(
        event = %FailedDatesEvent::Written,
        message = %format!("Stored the list of failed dates: [{dates}]"),
        context = %serde_json::json!({ "execution_id": execution_id.to_string() }),
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use pretty_assertions::assert_eq;
    use storage::implementations::repository::filesystem::{Document, DocumentMetadata, MediaType};
    use tempfile::TempDir;

    use super::*;

    fn temporary_store() -> (TempDir, RawStore) {
        let root = TempDir::new().expect(
            "Given a writable system temp directory, creating a directory in it should always succeed",
        );
        let store = RawStore::Filesystem(root.path().to_path_buf());
        (root, store)
    }

    #[test]
    fn should_start_at_the_listed_date_when_it_is_before_the_first_run_date() {
        let dates = vec![
            date(2026, 12, 5),
            date(2026, 12, 6),
            date(2026, 12, 7),
            date(2026, 12, 8),
        ];
        let listed = FailedDates::new([date(2026, 11, 8)]);

        let expected_result = (date(2026, 11, 8), 31);

        let result = extended_dates(dates, &listed, Uuid::nil()).dates;
        let result = (result[0], result.len());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_dates_of_the_run_when_the_list_is_empty() {
        let dates = vec![date(2026, 12, 5), date(2026, 12, 6)];
        let listed = FailedDates::default();

        let expected_result = vec![date(2026, 12, 5), date(2026, 12, 6)];

        let result = extended_dates(dates, &listed, Uuid::nil()).dates;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_dates_of_the_run_when_every_listed_date_is_inside_them() {
        let dates = vec![date(2026, 12, 5), date(2026, 12, 6)];
        let listed = FailedDates::new([date(2026, 12, 6)]);

        let expected_result = vec![date(2026, 12, 5), date(2026, 12, 6)];

        let result = extended_dates(dates, &listed, Uuid::nil()).dates;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_drop_a_listed_date_older_than_the_lookback() {
        let listed = FailedDates::new([date(2026, 9, 1), date(2026, 11, 8)]);
        let as_of = date(2026, 12, 8);

        let expected_result = FailedDates::new([date(2026, 11, 8)]);

        let result = within_lookback(&listed, as_of, Uuid::nil());

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_read_an_empty_list_when_the_store_holds_no_list() {
        let (_root, store) = temporary_store();

        let expected_result = FailedDates::default();

        let result = read_failed_dates(&store)
            .await
            .expect("Given an empty store, reading the list should always succeed");

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_read_back_the_list_when_a_run_wrote_it() {
        let (_root, store) = temporary_store();
        let dates = FailedDates::new([date(2026, 10, 29), date(2026, 11, 13)]);
        write_failed_dates(&store, &dates, Uuid::nil(), Timestamp::UNIX_EPOCH)
            .await
            .expect("Given a writable temp directory, writing the list should always succeed");

        let expected_result = FailedDates::new([date(2026, 10, 29), date(2026, 11, 13)]);

        let result = read_failed_dates(&store)
            .await
            .expect("Given a list that the run wrote, reading it should always succeed");

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_invalid_failed_dates_when_the_stored_list_is_not_an_array() {
        let (_root, store) = temporary_store();
        let bytes = b"{}";
        let metadata = DocumentMetadata::builder()
            .document_type::<FailedDatesDocument>()
            .media_type(
                MediaType::new("application/json")
                    .expect("Given a hardcoded valid media type, creation should always succeed"),
            )
            .content(bytes)
            .produced_at(Timestamp::UNIX_EPOCH)
            .run(Uuid::nil(), producer(PRODUCER_NAME))
            .ingestion_mode(IngestionMode::Incremental)
            .context(())
            .build();
        store
            .document_writer::<FailedDatesDocument>()
            .persist(FailedDatesDocument::from_parts(
                key(),
                bytes.as_slice(),
                metadata,
            ))
            .await
            .expect("Given a writable temp directory, writing the document should always succeed");

        let expected_result = "InvalidFailedDates";

        let result = match read_failed_dates(&store).await {
            Err(FailedDatesError::InvalidFailedDates(_)) => "InvalidFailedDates",
            Err(_) => "another error",
            Ok(_) => "a list",
        };

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_first_date_of_the_window_when_the_dates_extend() {
        let dates = vec![date(2026, 12, 5), date(2026, 12, 6)];
        let listed = FailedDates::new([date(2026, 11, 8)]);

        let expected_result = Some(date(2026, 12, 5));

        let result = extended_dates(dates, &listed, Uuid::nil()).window_start;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_fail_the_run_when_only_an_extended_date_failed() {
        let dates = vec![date(2026, 12, 5), date(2026, 12, 6)];
        let listed = FailedDates::new([date(2026, 11, 12)]);
        let run_dates = extended_dates(dates, &listed, Uuid::nil());
        let failed_in_run = FailedDates::new([date(2026, 11, 12)]);

        let expected_result = false;

        let result = run_dates.fails(&failed_in_run);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_the_run_when_a_date_of_the_window_failed() {
        let dates = vec![date(2026, 12, 5), date(2026, 12, 6)];
        let listed = FailedDates::new([date(2026, 11, 12)]);
        let run_dates = extended_dates(dates, &listed, Uuid::nil());
        let failed_in_run = FailedDates::new([date(2026, 11, 12), date(2026, 12, 5)]);

        let expected_result = true;

        let result = run_dates.fails(&failed_in_run);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_not_fail_the_run_when_the_run_has_no_dates() {
        let run_dates = extended_dates(Vec::new(), &FailedDates::default(), Uuid::nil());
        let failed_in_run = FailedDates::new([date(2026, 12, 5)]);

        let expected_result = false;

        let result = run_dates.fails(&failed_in_run);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_dropped_event_for_a_date_older_than_the_lookback() {
        let event = FailedDatesEvent::Dropped;

        let expected_result = "failed_dates_dropped";

        let result = event.to_string();

        assert_eq!(result, expected_result);
    }
}

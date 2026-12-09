//! # Failed Dates
//!
//! Provides [`FailedDates`], the dates on which a run of the new-filing path left a filing or a
//! detection failed, and [`FailedDatesDocument`], the form in which the raw store keeps them.
//!
//! The daily run reads only its last few days. A run that leaves a failure on an older date adds
//! the date to the list, and the next daily run starts at the oldest listed date.

use std::collections::BTreeSet;
use std::fmt;

use bytes::Bytes;
use jiff::ToSpan;
use jiff::civil::Date;
use storage::implementations::repository::filesystem::{
    Document, DocumentKey, DocumentMetadata, MediaType,
};
use thiserror::Error;

use crate::shared::run_fields::RunFields;

pub mod constants;

pub use constants::{FAILED_DATES_KEY, MAX_LOOKBACK_DAYS, PRODUCER_NAME};

/// The dates with a failed filing or a failed detection, oldest first, each once.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FailedDates(BTreeSet<Date>);

impl FailedDates {
    /// Creates the list of `dates`.
    #[must_use]
    pub fn new(dates: impl IntoIterator<Item = Date>) -> Self {
        Self(dates.into_iter().collect())
    }

    /// Returns the oldest date, or `None` for an empty list.
    #[must_use]
    pub fn oldest(&self) -> Option<Date> {
        self.0.first().copied()
    }

    /// Returns the dates, oldest first.
    pub fn dates(&self) -> impl Iterator<Item = Date> + '_ {
        self.0.iter().copied()
    }

    /// Returns the list after a run over `run_dates` that left failures on `failed_in_run`.
    ///
    /// A listed date that the run covered leaves the list unless the run failed on it again. A
    /// listed date outside `run_dates` stays.
    #[must_use]
    pub fn after_run(&self, run_dates: &[Date], failed_in_run: &Self) -> Self {
        let untouched = self.dates().filter(|date| !run_dates.contains(date));
        Self(untouched.chain(failed_in_run.dates()).collect())
    }

    /// Splits the list into the dates on or after the day [`MAX_LOOKBACK_DAYS`] before `as_of`,
    /// and the older dates.
    ///
    /// A run reads only the kept dates. A failure that repeats every day keeps its date in the
    /// list, so without the limit, each daily run starts at the same date and runs longer.
    #[must_use]
    pub fn split_at_lookback(&self, as_of: Date) -> (Self, Self) {
        let limit = as_of.saturating_sub(MAX_LOOKBACK_DAYS.days());
        let (kept, dropped) = self.dates().partition(|date| *date >= limit);
        (Self(kept), Self(dropped))
    }

    /// Returns the first date of a run that starts at `from` and must reach every listed date.
    #[must_use]
    pub fn start_date(&self, from: Date) -> Date {
        self.oldest().map_or(from, |oldest| oldest.min(from))
    }
}

impl fmt::Display for FailedDates {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let dates: Vec<String> = self.dates().map(|date| date.to_string()).collect();
        write!(f, "{}", dates.join(", "))
    }
}

/// Failed to read the dates of a stored [`FailedDatesDocument`].
#[derive(Debug, Clone, Error, PartialEq, Eq)]
#[error(
    "[InvalidFailedDates] The stored list of failed dates is not a JSON array of dates, Reason: '{reason}'"
)]
pub struct InvalidFailedDates {
    /// The parse error, as text.
    pub reason: String,
}

/// The name of the document type of [`FailedDatesDocument`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FailedDatesType;

impl fmt::Display for FailedDatesType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "failed_dates")
    }
}

/// The stored form of [`FailedDates`]: a JSON array of dates in ISO form at
/// [`FAILED_DATES_KEY`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FailedDatesDocument {
    key: DocumentKey,
    bytes: Bytes,
    metadata: DocumentMetadata<()>,
}

impl FailedDatesDocument {
    /// Creates the document of `dates`, written by the run of `run`.
    ///
    /// # Panics
    ///
    /// Never panics: a list of strings always serializes, and the media type is a valid constant.
    #[must_use]
    pub fn new(dates: &FailedDates, run: RunFields) -> Self {
        let dates: Vec<String> = dates.dates().map(|date| date.to_string()).collect();
        let bytes = serde_json::to_vec(&dates)
            .expect("Given a list of strings, JSON serialization should always succeed");
        let metadata = DocumentMetadata::builder()
            .document_type::<Self>()
            .media_type(
                MediaType::new("application/json")
                    .expect("Given a hardcoded valid media type, creation should always succeed"),
            )
            .content(&bytes)
            .produced_at(run.produced_at)
            .run(run.execution_id, run.producer)
            .ingestion_mode(run.ingestion_mode)
            .context(())
            .build();
        Self::from_parts(key(), bytes, metadata)
    }

    /// Returns the stored dates.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidFailedDates`] if the bytes are not a JSON array of dates in ISO form.
    pub fn dates(&self) -> Result<FailedDates, InvalidFailedDates> {
        serde_json::from_slice::<Vec<Date>>(&self.bytes)
            .map(FailedDates::new)
            .map_err(|error| InvalidFailedDates {
                reason: error.to_string(),
            })
    }
}

impl Document for FailedDatesDocument {
    type DocumentType = FailedDatesType;
    const DOCUMENT_TYPE: FailedDatesType = FailedDatesType;
    const DOCUMENT_TYPE_VERSION: u32 = 1;
    type Context = ();

    fn key(&self) -> &DocumentKey {
        &self.key
    }

    fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    fn metadata(&self) -> &DocumentMetadata<()> {
        &self.metadata
    }

    fn from_parts(
        key: DocumentKey,
        bytes: impl Into<Bytes>,
        metadata: DocumentMetadata<()>,
    ) -> Self {
        Self {
            key,
            bytes: bytes.into(),
            metadata,
        }
    }
}

/// Returns the key of the stored list, [`FAILED_DATES_KEY`].
///
/// # Panics
///
/// Never panics: [`FAILED_DATES_KEY`] is a valid relative path.
#[must_use]
pub fn key() -> DocumentKey {
    DocumentKey::new(FAILED_DATES_KEY)
        .expect("Given the hardcoded relative key path, the key should always build")
}

#[cfg(test)]
mod tests {
    use jiff::Timestamp;
    use jiff::civil::date;
    use pretty_assertions::assert_eq;
    use storage::implementations::repository::filesystem::IngestionMode;
    use uuid::Uuid;

    use super::*;
    use crate::shared::build_info::producer;

    fn run() -> RunFields {
        RunFields {
            produced_at: Timestamp::UNIX_EPOCH,
            execution_id: Uuid::nil(),
            producer: producer(PRODUCER_NAME),
            ingestion_mode: IngestionMode::Incremental,
        }
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_failed_dates() {
        implements_auto_traits::<FailedDates>();
    }

    #[test]
    const fn should_implement_auto_traits_for_failed_dates_document() {
        implements_auto_traits::<FailedDatesDocument>();
    }

    #[test]
    fn should_return_the_oldest_date_when_the_list_is_unsorted() {
        let dates = FailedDates::new([date(2026, 11, 13), date(2026, 10, 29)]);

        let expected_result = Some(date(2026, 10, 29));

        let result = dates.oldest();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_start_at_the_oldest_date_when_it_comes_before_from() {
        let dates = FailedDates::new([date(2026, 11, 5)]);
        let from = date(2026, 12, 5);

        let expected_result = date(2026, 11, 5);

        let result = dates.start_date(from);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_start_at_from_when_the_list_is_empty() {
        let dates = FailedDates::default();
        let from = date(2026, 12, 5);

        let expected_result = date(2026, 12, 5);

        let result = dates.start_date(from);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_drop_a_covered_date_when_the_run_stored_its_filings() {
        let dates = FailedDates::new([date(2026, 10, 29), date(2026, 11, 12)]);
        let run_dates = [date(2026, 10, 29), date(2026, 10, 30)];
        let failed_in_run = FailedDates::default();

        let expected_result = FailedDates::new([date(2026, 11, 12)]);

        let result = dates.after_run(&run_dates, &failed_in_run);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_a_covered_date_when_the_run_failed_on_it_again() {
        let dates = FailedDates::new([date(2026, 10, 29)]);
        let run_dates = [date(2026, 10, 29)];
        let failed_in_run = FailedDates::new([date(2026, 10, 29)]);

        let expected_result = FailedDates::new([date(2026, 10, 29)]);

        let result = dates.after_run(&run_dates, &failed_in_run);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_add_a_new_failed_date_when_the_run_failed_on_it() {
        let dates = FailedDates::default();
        let run_dates = [date(2026, 12, 4), date(2026, 12, 5)];
        let failed_in_run = FailedDates::new([date(2026, 12, 5)]);

        let expected_result = FailedDates::new([date(2026, 12, 5)]);

        let result = dates.after_run(&run_dates, &failed_in_run);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_split_off_the_dates_older_than_the_lookback() {
        let as_of = date(2026, 12, 8);
        let dates = FailedDates::new([date(2026, 10, 1), date(2026, 10, 9), date(2026, 12, 1)]);

        let expected_result = (
            FailedDates::new([date(2026, 10, 9), date(2026, 12, 1)]),
            FailedDates::new([date(2026, 10, 1)]),
        );

        let result = dates.split_at_lookback(as_of);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_read_back_the_dates_when_the_document_was_written() {
        let dates = FailedDates::new([date(2026, 11, 13), date(2026, 10, 29)]);
        let document = FailedDatesDocument::new(&dates, run());

        let expected_result = Ok(FailedDates::new([date(2026, 10, 29), date(2026, 11, 13)]));

        let result = document.dates();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_store_a_json_array_of_dates_oldest_first() {
        let dates = FailedDates::new([date(2026, 11, 13), date(2026, 10, 29)]);
        let document = FailedDatesDocument::new(&dates, run());

        let expected_result = br#"["2026-10-29","2026-11-13"]"#.as_slice();

        let result = document.bytes();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_invalid_failed_dates_when_the_bytes_are_not_dates() {
        let metadata = FailedDatesDocument::new(&FailedDates::default(), run())
            .metadata()
            .clone();
        let document = FailedDatesDocument::from_parts(key(), b"{}".as_slice(), metadata);

        let expected_result = Err(InvalidFailedDates {
            reason: "invalid type: map, expected a sequence at line 1 column 0".to_owned(),
        });

        let result = document.dates();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_failed_dates_document_type() {
        let expected_result = "failed_dates";

        let result = FailedDatesDocument::DOCUMENT_TYPE.to_string();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_list_the_dates_with_a_comma_when_displayed() {
        let dates = FailedDates::new([date(2026, 11, 13), date(2026, 10, 29)]);

        let expected_result = "2026-10-29, 2026-11-13";

        let result = dates.to_string();

        assert_eq!(result, expected_result);
    }
}

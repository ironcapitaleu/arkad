//! # Raw Store Listing
//!
//! Provides [`RawStoreListing`], the [`RawDocumentSource`] that lists the raw store, the
//! [`RawStoreReaders`] it lists through, and the [`Listing`] that sets what it hands out.
//!
//! The listing keeps no state, so it hands out the same references until the store changes, and
//! an acknowledgement does nothing.
//!
//! ## Modules
//!
//! - [`constants`]: The length of the window of days, [`FILING_WINDOW_DAYS`].

use std::collections::{BTreeSet, HashSet};
use std::path::PathBuf;

use async_trait::async_trait;
use futures_util::StreamExt;
use jiff::ToSpan;
use jiff::civil::Date;
use storage::implementations::repository::document_store::DocumentStore;
use storage::implementations::repository::filesystem::{
    Document, DocumentKey, FilesystemRepository, KeyPrefix, Read, StoredDocument,
};
use storage::{ListRepository, ReadRepository};

use constants::FILING_WINDOW_DAYS;

use crate::implementations::states::extract::store_daily_index::DAILY_INDEX_KEY_PREFIX;
use crate::implementations::states::extract::store_notes_archive::NOTES_KEY_PREFIX;
use crate::jobs::transform::{
    FiledDateRange, RawDocumentRef, RawDocumentSource, RawDocumentSourceError, Taken,
};
use crate::shared::filing_documents_ref::{FilingDocumentsRef, instance_key, labels_key};
use crate::shared::filing_ref::FilingRef;
use crate::shared::notes_archive_ref::NotesArchiveRef;
use crate::shared::notes_period::NotesPeriod;
use crate::shared::raw_document::RawDocument;
use crate::shared::raw_source::{RawDailyIndex, RawNotesArchive, RawXbrlInstance};
use crate::shared::stored_daily_index::DailyIndexFormat;

pub mod constants;

/// What a [`RawStoreListing`] hands out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Listing {
    /// Each stored Notes file.
    NotesFiles,
    /// Each filing of the [`FILING_WINDOW_DAYS`] days of daily indexes that end on `last_day`, whose
    /// instance the store holds.
    FilingWindow {
        /// The last day of the window, for example yesterday in New York.
        last_day: Date,
    },
    /// Each filing of the days of the range, whose instance the store holds.
    FilingRange(FiledDateRange),
    /// Each filing of every stored daily index, whose instance the store holds.
    AllFilings,
}

/// The readers of the raw store that a [`RawStoreListing`] lists through.
///
/// All three readers must read one location, on the filesystem or in GCS. If they do not, the
/// listing finds no stored instance for a filing and skips the filing without an error.
#[derive(Debug, Clone)]
pub struct RawStoreReaders {
    /// The reader of the Notes files.
    pub notes: DocumentStore<Read, RawDocument<RawNotesArchive>>,
    /// The reader of the daily indexes.
    pub daily_indexes: DocumentStore<Read, RawDocument<RawDailyIndex>>,
    /// The reader of the XBRL instances.
    pub filings: DocumentStore<Read, RawDocument<RawXbrlInstance>>,
}

impl RawStoreReaders {
    /// Creates the readers of the raw store under the directory `root`. Touches no disk.
    #[must_use]
    pub fn filesystem(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        Self {
            notes: reader(root.clone()),
            daily_indexes: reader(root.clone()),
            filings: reader(root),
        }
    }
}

/// The [`RawDocumentSource`] that lists the stored Notes files, or reads the stored daily indexes
/// and lists the stored files of each filing.
#[derive(Debug, Clone)]
pub struct RawStoreListing {
    notes: DocumentStore<Read, RawDocument<RawNotesArchive>>,
    daily_indexes: DocumentStore<Read, RawDocument<RawDailyIndex>>,
    filings: DocumentStore<Read, RawDocument<RawXbrlInstance>>,
    listing: Listing,
}

impl RawStoreListing {
    /// Creates a [`RawStoreListing`] that lists the raw store through `readers`. Sends no request.
    #[must_use]
    pub fn new(readers: RawStoreReaders, listing: Listing) -> Self {
        let RawStoreReaders {
            notes,
            daily_indexes,
            filings,
        } = readers;
        Self {
            notes,
            daily_indexes,
            filings,
            listing,
        }
    }

    /// Returns a reference to each stored Notes file, in key order.
    async fn notes_files(&self) -> Result<Vec<RawDocumentRef>, RawDocumentSourceError> {
        let mut entries = self.notes.list(prefix(NOTES_KEY_PREFIX));
        let mut references = Vec::new();
        while let Some(entry) = entries.next().await {
            let entry = entry.map_err(|source| listing_error(NOTES_KEY_PREFIX, source))?;
            if entry.document() == StoredDocument::Missing {
                continue;
            }
            let key = entry.key().clone();
            let period = NotesPeriod::from_file_name(&file_name(&key)).map_err(|source| {
                RawDocumentSourceError::InvalidNotesKey {
                    key: key_text(&key),
                    source,
                }
            })?;
            let metadata = entry.metadata();
            references.push(RawDocumentRef::Notes(NotesArchiveRef::new(
                period,
                key,
                metadata.size_in_bytes(),
                metadata.sha256().clone(),
            )));
        }
        Ok(references)
    }

    /// Returns each day with a stored daily index in a format of [`DailyIndexFormat`], oldest
    /// first and once. Skips a file with any other name, as the extract job stores only daily
    /// indexes there.
    async fn stored_days(&self) -> Result<Vec<Date>, RawDocumentSourceError> {
        let mut keys = self.daily_indexes.list_keys(prefix(DAILY_INDEX_KEY_PREFIX));
        let mut days = BTreeSet::new();
        while let Some(key) = keys.next().await {
            let key = key.map_err(|source| listing_error(DAILY_INDEX_KEY_PREFIX, source))?;
            let name = file_name(&key);
            days.extend(
                DailyIndexFormat::READ_ORDER
                    .iter()
                    .find_map(|format| format.date_of(&name)),
            );
        }
        Ok(days.into_iter().collect())
    }

    /// Returns a reference to each filing of the stored daily indexes of `days`, whose instance
    /// the store holds. A day without a stored daily index gives no filing.
    async fn filings_of(
        &self,
        days: &[Date],
    ) -> Result<Vec<RawDocumentRef>, RawDocumentSourceError> {
        let mut references = Vec::new();
        for day in days {
            for filing in self.indexed_filings(*day).await? {
                references.extend(self.stored_filing(*day, filing).await?);
            }
        }
        Ok(references)
    }

    /// Returns the filings that the stored daily index of `day` selects, or none if the store
    /// holds no daily index of that day. Reads the first format of
    /// [`DailyIndexFormat::READ_ORDER`] that the store holds.
    async fn indexed_filings(&self, day: Date) -> Result<Vec<FilingRef>, RawDocumentSourceError> {
        for format in DailyIndexFormat::READ_ORDER {
            let key = format.key(day);
            let index = self
                .daily_indexes
                .get(key.clone())
                .await
                .map_err(|source| RawDocumentSourceError::FailedDailyIndexRead {
                    key: key_text(&key),
                    source,
                })?;
            let Some(index) = index else {
                continue;
            };
            return format
                .parse_selected_filings(index.bytes())
                .map_err(|source| RawDocumentSourceError::InvalidDailyIndex {
                    key: key_text(&key),
                    source,
                });
        }
        Ok(Vec::new())
    }

    /// Returns the reference of `filing`, which the daily index of `index_day` lists, if the store
    /// holds its instance, or `None`.
    async fn stored_filing(
        &self,
        index_day: Date,
        filing: FilingRef,
    ) -> Result<Option<RawDocumentRef>, RawDocumentSourceError> {
        let instance = instance_key(&filing);
        let folder = instance
            .as_path()
            .parent()
            .map(|folder| folder.display().to_string())
            .unwrap_or_default();
        let mut keys = self.filings.list_keys(prefix(&folder));
        let mut stored = HashSet::new();
        while let Some(key) = keys.next().await {
            stored.insert(key.map_err(|source| listing_error(&folder, source))?);
        }
        let has_label_file = stored.contains(&labels_key(&filing));
        Ok(stored.contains(&instance).then(|| RawDocumentRef::Filing {
            index_day,
            documents: FilingDocumentsRef::new(filing, has_label_file),
        }))
    }
}

#[async_trait]
impl RawDocumentSource for RawStoreListing {
    type Receipt = ();

    /// Hands out the references that the [`Listing`] of the source sets: Notes files in key order,
    /// or filings by the day of their daily index, oldest first, and in the row order of each daily
    /// index.
    ///
    /// # Errors
    ///
    /// Returns [`RawDocumentSourceError::FailedListing`] or
    /// [`RawDocumentSourceError::FailedDailyIndexRead`] if the store fails, or
    /// [`RawDocumentSourceError::InvalidNotesKey`] or
    /// [`RawDocumentSourceError::InvalidDailyIndex`] if a stored document names or holds no valid
    /// data.
    async fn take(&self) -> Result<Taken<()>, RawDocumentSourceError> {
        let references = match self.listing {
            Listing::NotesFiles => self.notes_files().await?,
            Listing::FilingWindow { last_day } => self.filings_of(&window(last_day)).await?,
            Listing::FilingRange(range) => self.filings_of(&range.days()).await?,
            Listing::AllFilings => self.filings_of(&self.stored_days().await?).await?,
        };
        Ok(Taken {
            references,
            receipt: (),
        })
    }

    /// Does nothing: the listing keeps no state.
    async fn acknowledge(&self, (): ()) -> Result<(), RawDocumentSourceError> {
        Ok(())
    }
}

/// Returns the [`FILING_WINDOW_DAYS`] days that end on `last_day`, oldest first.
fn window(last_day: Date) -> Vec<Date> {
    let mut days: Vec<Date> = last_day
        .series((-1).days())
        .take(FILING_WINDOW_DAYS)
        .collect();
    days.reverse();
    days
}

/// Builds a reader of the documents `D` of the raw store under the directory `root`.
fn reader<D: Document>(root: PathBuf) -> DocumentStore<Read, D> {
    FilesystemRepository::builder()
        .reader()
        .document_type::<D>()
        .root(root)
        .build()
        .into()
}

/// Returns the listing prefix of a folder of the raw store.
fn prefix(folder: &str) -> KeyPrefix {
    KeyPrefix::from(
        DocumentKey::new(folder)
            .expect("Given a relative folder of the raw store, the key should always build"),
    )
}

/// Returns the file name of a key, or an empty text if the key has none.
fn file_name(key: &DocumentKey) -> String {
    key.as_path()
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Returns the key as a path text.
fn key_text(key: &DocumentKey) -> String {
    key.as_path().display().to_string()
}

/// Returns the [`RawDocumentSourceError::FailedListing`] of a folder.
fn listing_error(folder: &str, source: storage::ReadError) -> RawDocumentSourceError {
    RawDocumentSourceError::FailedListing {
        folder: folder.to_owned(),
        source,
    }
}

#[cfg(test)]
mod tests {
    use std::fmt::Write;
    use std::path::Path;

    use jiff::civil::date;
    use pretty_assertions::assert_eq;
    use tempfile::TempDir;

    use super::*;
    use crate::implementations::states::extract::store_notes_archive::notes_key;
    use crate::shared::accession_number::AccessionNumber;
    use crate::shared::cik::Cik;
    use crate::shared::form::{Form, ParsedForm};
    use crate::shared::raw_source::RawXbrlLabels;
    use crate::tests::fixtures::sample_raw_store::store_raw_file;

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_raw_store_listing() {
        implements_auto_traits::<RawStoreListing>();
    }

    /// Returns the 10-K of the CIK 3545 with the accession number `0000003545-26-0000NN`.
    fn filing(number: u8, filed_date: Date) -> FilingRef {
        FilingRef::new(
            Cik::new("3545").expect("Given a hardcoded valid CIK, parsing should always succeed"),
            AccessionNumber::new(format!("0000003545-26-0000{number:02}")).expect(
                "Given an accession number of the right shape, parsing should always succeed",
            ),
            ParsedForm::new(Form::TenK, false),
            filed_date,
        )
    }

    /// Stores the JSON daily index of `day` with one entry per filing, each with the filed date
    /// of its filing.
    async fn store_daily_index(root: &Path, day: Date, filings: &[&FilingRef]) {
        let entries: Vec<serde_json::Value> = filings
            .iter()
            .map(|filing| {
                serde_json::json!({
                    "cik": "3545",
                    "companyName": "ALICO INC",
                    "formType": "10-K",
                    "dateFiled": filing.filed_date().strftime("%Y%m%d").to_string(),
                    "fileName": format!("edgar/data/3545/{}.txt", filing.accession_number()),
                })
            })
            .collect();
        let index = serde_json::Value::from(entries).to_string();
        let key = DailyIndexFormat::Json.key(day);
        store_raw_file::<RawDailyIndex>(root, key, index.as_bytes()).await;
    }

    /// Stores the fixed-width text daily index `form.YYYYMMDD.idx` of `day` with one row per
    /// filing, each with the filed date of its filing.
    async fn store_form_text_daily_index(root: &Path, day: Date, filings: &[&FilingRef]) {
        // The form fills the first 17 columns. The parser splits the rest by whitespace.
        let mut text = String::from("Form Type   Company Name\n---\n");
        for filing in filings {
            writeln!(
                text,
                "10-K             ALICO INC    3545    {}    edgar/data/3545/{}.txt",
                filing.filed_date().strftime("%Y%m%d"),
                filing.accession_number()
            )
            .expect("Given a write into a String, the write should always succeed");
        }
        let key = DailyIndexFormat::FormText.key(day);
        store_raw_file::<RawDailyIndex>(root, key, text.as_bytes()).await;
    }

    /// Stores the daily index and the instance of one filing for each day.
    async fn store_days(root: &Path, days: &[Date]) {
        for (number, day) in (1..).zip(days) {
            let filing = filing(number, *day);
            store_daily_index(root, *day, &[&filing]).await;
            store_raw_file::<RawXbrlInstance>(root, instance_key(&filing), b"<xbrl/>").await;
        }
    }

    /// Takes the references of `listing` and returns their unit keys.
    async fn unit_keys(root: &Path, listing: Listing) -> Vec<String> {
        RawStoreListing::new(RawStoreReaders::filesystem(root), listing)
            .take()
            .await
            .expect("Given a readable store of valid documents, the take should always succeed")
            .references
            .iter()
            .map(RawDocumentRef::unit_key)
            .collect()
    }

    fn five_days() -> [Date; 5] {
        [
            date(2026, 11, 23),
            date(2026, 11, 24),
            date(2026, 11, 25),
            date(2026, 11, 26),
            date(2026, 11, 27),
        ]
    }

    #[tokio::test]
    async fn should_hand_out_the_filings_of_the_last_four_days_when_the_listing_is_the_window() {
        let root = TempDir::new()
            .expect("Given a writable system temp directory, creating a directory should succeed");
        store_days(root.path(), &five_days()).await;
        let listing = Listing::FilingWindow {
            last_day: date(2026, 11, 27),
        };

        let expected_result = vec!["2026-11-24", "2026-11-25", "2026-11-26", "2026-11-27"];

        let result = unit_keys(root.path(), listing).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_hand_out_exactly_the_filings_of_the_filed_dates_of_the_range() {
        let root = TempDir::new()
            .expect("Given a writable system temp directory, creating a directory should succeed");
        store_days(root.path(), &five_days()).await;
        let listing = Listing::FilingRange(FiledDateRange {
            first_day: date(2026, 11, 24),
            last_day: date(2026, 11, 26),
        });

        let expected_result = vec!["2026-11-24", "2026-11-25", "2026-11-26"];

        let result = unit_keys(root.path(), listing).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_hand_out_the_filings_of_every_stored_day_when_the_listing_is_all_filings() {
        let root = TempDir::new()
            .expect("Given a writable system temp directory, creating a directory should succeed");
        store_days(root.path(), &five_days()).await;
        let listing = Listing::AllFilings;

        let expected_result = vec![
            "2026-11-23",
            "2026-11-24",
            "2026-11-25",
            "2026-11-26",
            "2026-11-27",
        ];

        let result = unit_keys(root.path(), listing).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_hand_out_each_day_once_and_oldest_first_when_the_days_are_stored_in_both_formats()
     {
        let root = TempDir::new()
            .expect("Given a writable system temp directory, creating a directory should succeed");
        let (text_day, both_day, json_day) =
            (date(2026, 12, 3), date(2026, 12, 4), date(2026, 12, 7));
        let (text_filing, both_filing, json_filing) = (
            filing(1, text_day),
            filing(2, both_day),
            filing(3, json_day),
        );
        store_form_text_daily_index(root.path(), text_day, &[&text_filing]).await;
        store_form_text_daily_index(root.path(), both_day, &[&both_filing]).await;
        store_daily_index(root.path(), both_day, &[&both_filing]).await;
        store_daily_index(root.path(), json_day, &[&json_filing]).await;
        for filing in [&text_filing, &both_filing, &json_filing] {
            store_raw_file::<RawXbrlInstance>(root.path(), instance_key(filing), b"<xbrl/>").await;
        }
        let listing = Listing::AllFilings;

        let expected_result = vec!["2026-12-03", "2026-12-04", "2026-12-07"];

        let result = unit_keys(root.path(), listing).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_read_the_json_daily_index_when_the_day_is_stored_in_both_formats() {
        let root = TempDir::new()
            .expect("Given a writable system temp directory, creating a directory should succeed");
        let day = date(2026, 12, 4);
        let (text_filing, json_filing) = (filing(1, day), filing(2, day));
        store_form_text_daily_index(root.path(), day, &[&text_filing]).await;
        store_daily_index(root.path(), day, &[&json_filing]).await;
        for filing in [&text_filing, &json_filing] {
            store_raw_file::<RawXbrlInstance>(root.path(), instance_key(filing), b"<xbrl/>").await;
        }
        let listing = RawStoreListing::new(
            RawStoreReaders::filesystem(root.path()),
            Listing::FilingWindow { last_day: day },
        );

        let expected_result = vec![RawDocumentRef::Filing {
            index_day: day,
            documents: FilingDocumentsRef::new(filing(2, day), false),
        }];

        let result = listing
            .take()
            .await
            .expect("Given a readable store of valid documents, the take should always succeed")
            .references;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_leave_out_a_filing_when_the_store_holds_no_instance_of_it() {
        let root = TempDir::new()
            .expect("Given a writable system temp directory, creating a directory should succeed");
        let day = date(2026, 11, 27);
        let (stored, missing) = (filing(1, day), filing(2, day));
        store_daily_index(root.path(), day, &[&stored, &missing]).await;
        store_raw_file::<RawXbrlInstance>(root.path(), instance_key(&stored), b"<xbrl/>").await;
        store_raw_file::<RawXbrlLabels>(root.path(), labels_key(&stored), b"<link/>").await;
        let listing = RawStoreListing::new(
            RawStoreReaders::filesystem(root.path()),
            Listing::FilingWindow { last_day: day },
        );

        let expected_result = vec![RawDocumentRef::Filing {
            index_day: day,
            documents: FilingDocumentsRef::new(filing(1, day), true),
        }];

        let result = listing
            .take()
            .await
            .expect("Given a readable store of valid documents, the take should always succeed")
            .references;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_name_the_index_day_when_the_daily_index_lists_an_earlier_filed_date() {
        let root = TempDir::new()
            .expect("Given a writable system temp directory, creating a directory should succeed");
        let late = filing(1, date(2025, 8, 26));
        store_daily_index(root.path(), date(2026, 11, 27), &[&late]).await;
        store_raw_file::<RawXbrlInstance>(root.path(), instance_key(&late), b"<xbrl/>").await;
        let listing = Listing::FilingWindow {
            last_day: date(2026, 11, 27),
        };

        let expected_result = vec!["2026-11-27"];

        let result = unit_keys(root.path(), listing).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_clear_the_label_flag_when_the_store_holds_no_label_file() {
        let root = TempDir::new()
            .expect("Given a writable system temp directory, creating a directory should succeed");
        let day = date(2026, 11, 27);
        let stored = filing(1, day);
        store_daily_index(root.path(), day, &[&stored]).await;
        store_raw_file::<RawXbrlInstance>(root.path(), instance_key(&stored), b"<xbrl/>").await;
        let listing = RawStoreListing::new(
            RawStoreReaders::filesystem(root.path()),
            Listing::FilingWindow { last_day: day },
        );

        let expected_result = vec![RawDocumentRef::Filing {
            index_day: day,
            documents: FilingDocumentsRef::new(filing(1, day), false),
        }];

        let result = listing
            .take()
            .await
            .expect("Given a readable store of valid documents, the take should always succeed")
            .references;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_hand_out_each_stored_notes_file_when_the_listing_is_the_notes_files() {
        let root = TempDir::new()
            .expect("Given a writable system temp directory, creating a directory should succeed");
        for period in ["2024q1", "2025_10"] {
            let period = NotesPeriod::new(period)
                .expect("Given a hardcoded published period, parsing should always succeed");
            store_raw_file::<RawNotesArchive>(root.path(), notes_key(period), b"PK").await;
        }
        let listing = Listing::NotesFiles;

        let expected_result = vec!["2024q1", "2025_10"];

        let result = unit_keys(root.path(), listing).await;

        assert_eq!(result, expected_result);
    }
}

//! # Filing Day Unit Work
//!
//! Provides [`FilingDayUnitWork`], the [`UnitWork`] of a transform task whose unit is one filed
//! date.
//!
//! The work first reads the list files of the dataset store once, for its own units and the Notes
//! units. Then it reads the latest SIC of each company from the Notes filings.
//! Next, it reads the stored documents of the day twice. The first pass learns the inputs of the
//! unit, because rule 1 of a write needs them before the writer starts. If the day skips by rule 2,
//! the work parses nothing. Otherwise the second pass runs the threads of the day and writes the
//! six units of the key, and then the list file of the task.
//!
//! ## Modules
//!
//! - [`error`]: The [`FilingDayUnitError`] of a unit that the work neither wrote nor skipped.

use std::num::NonZeroUsize;
use std::sync::Arc;

use async_trait::async_trait;
use jiff::Timestamp;
use jiff::civil::Date;
use storage::implementations::repository::filesystem::{
    DocumentKey, IngestionMode, InputDocument, KeyPrefix,
};
use storage::implementations::repository::write_once::Blob;
use storage::{ListRepository, ReadRepository, WriteRepository};

use crate::datasets::implementations::{UnitInput, UnitKind};
use crate::datasets::{
    ArrowRow, FilingRow, SourceKind, TaskAttempt, TaskLocation, TransformUnitStart,
    TransformUnitWriter, UnitManifestRow, UnitSpec, read_unit_snapshot, write_task_manifest,
};
use crate::jobs::transform::{
    FilingDayStores, PlannedUnit, RejectionHook, UnitOutcome, UnitWork, read_filing_day_inputs,
    write_filing_day,
};
use crate::shared::filing_context::FilingContext;
use crate::shared::notes_industries::read_notes_industries;
use crate::shared::raw_document::RawDocument;
use crate::shared::raw_source::{
    RawDailyIndex, RawSubmissions, RawXbrlCalculations, RawXbrlInstance, RawXbrlLabels,
};

pub mod error;

pub use error::FilingDayUnitError;

/// The [`UnitWork`] of a filing day unit: it reads the stored documents of the day of the
/// daily index that the unit key names, and writes the units of the key to the dataset store.
#[derive(Debug, Clone)]
pub struct FilingDayUnitWork<'s, D, I, L, K, S, W> {
    /// The raw stores of the daily indexes, the instances, the label files, the calculation
    /// files, and the `submissions` files. Each pass gives its reader thread a copy.
    pub stores: FilingDayStores<D, I, L, K, S>,
    /// The store of the datasets.
    pub datasets: &'s W,
    /// The context of the filing machine. Its `transform_version` and `execution_id` also name the
    /// units and the list file of the task.
    pub context: FilingContext,
    /// The ingestion mode of the job, for the `unit_manifests` row of each unit.
    pub ingestion_mode: IngestionMode,
    /// The index of the task that the list file names.
    pub task_index: u32,
    /// The attempt of the task.
    pub attempt: TaskAttempt,
    /// The number of filing workers.
    pub workers: NonZeroUsize,
    /// Receives each filing that the filing machine rejects.
    pub on_rejected: RejectionHook<'s>,
}

#[async_trait]
impl<D, I, L, K, S, W> UnitWork for FilingDayUnitWork<'_, D, I, L, K, S, W>
where
    D: ReadRepository<Record = RawDocument<RawDailyIndex>, Key = DocumentKey> + Clone + 'static,
    I: ReadRepository<Record = RawDocument<RawXbrlInstance>, Key = DocumentKey> + Clone + 'static,
    L: ReadRepository<Record = RawDocument<RawXbrlLabels>, Key = DocumentKey> + Clone + 'static,
    K: ReadRepository<Record = RawDocument<RawXbrlCalculations>, Key = DocumentKey>
        + Clone
        + 'static,
    S: ReadRepository<Record = RawDocument<RawSubmissions>, Key = DocumentKey> + Clone + 'static,
    W: WriteRepository<Record = Blob>
        + ReadRepository<Key = DocumentKey, Record = Blob>
        + ListRepository<Key = DocumentKey, Filter = KeyPrefix>,
{
    type Error = FilingDayUnitError;

    /// Writes the six units of the day of `unit`, and then the list file of the task.
    ///
    /// The inputs of each unit are the documents of the day that the first read gives: each
    /// instance, label file, calculation file, and `submissions` file. Each Notes file that gives a
    /// SIC is also an input. An input is a key and a SHA-256.
    ///
    /// # Errors
    ///
    /// Returns:
    /// - [`FilingDayUnitError::InvalidUnitKey`] if the unit key names no day.
    /// - [`FilingDayUnitError::FailedIndustryRead`] if a read of the Notes filings fails.
    /// - [`FilingDayUnitError::FailedPipeline`] if a read of the day fails, or a filing does not
    ///   reach the writer.
    /// - [`FilingDayUnitError::UnexpectedInputChange`] if the second read finds other inputs than
    ///   the first. A later run writes the day again.
    /// - [`FilingDayUnitError::FailedUnitWrite`] if the work does not read the list files, does not
    ///   finish the units, or does not write its list file. The finish fails if too many filings are
    ///   rejected.
    async fn write_unit(&self, unit: &PlannedUnit) -> Result<UnitOutcome, FilingDayUnitError> {
        let date: Date = unit.unit_key.parse().map_err(|error: jiff::Error| {
            FilingDayUnitError::InvalidUnitKey {
                reason: error.to_string(),
            }
        })?;
        let snapshot = read_unit_snapshot(self.datasets, |row| {
            is_unit_of_day(row, &unit.unit_key) || is_notes_unit_of_filings(row)
        })
        .await
        .map_err(|error| FilingDayUnitError::FailedUnitWrite(error.into()))?;
        // Both passes take the same value, so a Notes unit that a run writes between them changes
        // no input.
        let notes_industries = read_notes_industries(self.datasets, &snapshot, date)
            .await
            .map(Arc::new)
            .map_err(FilingDayUnitError::FailedIndustryRead)?;
        let inputs = read_filing_day_inputs(date, self.stores.clone(), notes_industries.clone())
            .await
            .map_err(FilingDayUnitError::FailedPipeline)?;
        let spec = UnitSpec {
            source: Some(SourceKind::Instance),
            unit_kind: UnitKind::FilingDay,
            unit_key: unit.unit_key.clone(),
            inputs: inputs.iter().map(unit_input).collect(),
            transform_version: self.context.transform_version,
            split: None,
            computed_at: None,
            run_tasks: None,
            execution_id: self.context.execution_id,
            attempt: self.attempt,
            ingestion_mode: self.ingestion_mode,
        };
        let mut writer = match TransformUnitWriter::start_from(self.datasets, spec, &snapshot) {
            TransformUnitStart::Skipped => return Ok(UnitOutcome::Skipped),
            TransformUnitStart::Write(writer) => writer,
        };
        let (source_rows, end) = write_filing_day(
            date,
            self.stores.clone(),
            notes_industries,
            self.context,
            self.workers,
            &mut writer,
            |rejected| self.on_rejected.report(&unit.unit_key, rejected),
        )
        .await
        .map_err(FilingDayUnitError::FailedPipeline)?;
        check_inputs(&inputs, &end.inputs)?;
        let units = writer
            .finish(source_rows)
            .await
            .map_err(FilingDayUnitError::FailedUnitWrite)?;
        let task = TaskLocation {
            execution_id: self.context.execution_id,
            task_index: self.task_index,
            attempt: self.attempt,
        };
        let outcome = UnitOutcome::written(&units);
        write_task_manifest(self.datasets, &task, units, Timestamp::now())
            .await
            .map_err(FilingDayUnitError::FailedUnitWrite)?;
        Ok(outcome)
    }
}

/// Returns whether the row is a unit of the day `unit_key` in one of the six datasets.
fn is_unit_of_day(row: &UnitManifestRow, unit_key: &str) -> bool {
    row.source == Some(SourceKind::Instance)
        && row.unit_kind == UnitKind::FilingDay
        && row.unit_key == unit_key
}

/// Returns whether the row is a Notes unit of `filings`, which gives the SIC of a company.
fn is_notes_unit_of_filings(row: &UnitManifestRow) -> bool {
    row.source == Some(SourceKind::Notes) && row.dataset == FilingRow::DATASET
}

/// Returns the unit input of a raw document: its key and SHA-256. An [`InputDocument`] names no
/// request and no time of storage.
fn unit_input(input: &InputDocument) -> UnitInput {
    UnitInput {
        key: input.key().as_path().display().to_string(),
        sha256: input.sha256().clone(),
        requested_url: None,
        produced_at: None,
    }
}

/// Checks that the second read of the day found the inputs of the first.
///
/// # Errors
///
/// Returns [`FilingDayUnitError::UnexpectedInputChange`] if the inputs differ.
fn check_inputs(
    before: &[InputDocument],
    after: &[InputDocument],
) -> Result<(), FilingDayUnitError> {
    if before == after {
        return Ok(());
    }
    let changed = before
        .iter()
        .zip(after)
        .find(|(first, second)| first != second)
        // Both lists are in key order, so the smaller of the two is the document that joined,
        // left, or changed.
        .map(|(first, second)| first.min(second))
        .or_else(|| before.get(after.len()))
        .or_else(|| after.get(before.len()));
    Err(FilingDayUnitError::UnexpectedInputChange {
        inputs_before: before.len(),
        inputs_after: after.len(),
        key: changed.map_or_else(String::new, |input| {
            input.key().as_path().display().to_string()
        }),
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use pretty_assertions::assert_eq;
    use storage::ReadError;
    use storage::implementations::repository::filesystem::{FilesystemRepository, Read};
    use storage::implementations::repository::write_once::WriteOnceFilesystemRepository;
    use storage::shared::Sha256Digest;
    use tempfile::TempDir;
    use uuid::Uuid;
    use xbrl::tests::fixtures::data::instance::INSTANCE_DOCUMENT;

    use super::*;
    use crate::datasets::{
        AsIsFactRow, RowFilter, SicSource, UnitReadError, UnitWriteError, current_units, read_rows,
    };
    use crate::implementations::filing_machine::RejectedFiling;
    use crate::jobs::transform::FilingDayPipelineError;
    use crate::shared::filing_day_reader::FilingDayReaderError;
    use crate::shared::filing_documents_ref::instance_key;
    use crate::tests::fixtures::sample_counting_store::CountingStore;
    use crate::tests::fixtures::sample_filing_context::us_gaap_context;
    use crate::tests::fixtures::sample_filing_day::{
        DAY, DayStores, SUBMISSIONS, day_stores, filing, store_day,
    };
    use crate::tests::fixtures::sample_notes_filings::{
        FETCHED_AT, SampleNotesFiling, write_notes_filings,
    };

    const WORKERS: NonZeroUsize =
        NonZeroUsize::new(2).expect("Given the literal two, the value should never be zero");

    /// A hook that ignores each rejected filing.
    const fn ignore_rejected(_unit_key: &str, _rejected: &RejectedFiling) {}

    struct Roots {
        raw: TempDir,
        datasets: WriteOnceFilesystemRepository,
        _dataset_root: TempDir,
    }

    fn temp_dir() -> TempDir {
        TempDir::new()
            .expect("Given a writable system temp directory, creating a directory should succeed")
    }

    /// Returns roots whose raw store holds the sample day with one filing.
    async fn roots() -> Roots {
        let raw = temp_dir();
        let dataset_root = temp_dir();
        store_day(raw.path(), 1, INSTANCE_DOCUMENT.as_bytes()).await;
        Roots {
            datasets: WriteOnceFilesystemRepository::new(dataset_root.path()),
            raw,
            _dataset_root: dataset_root,
        }
    }

    /// Returns roots whose raw store holds nothing.
    fn empty_roots() -> Roots {
        let dataset_root = temp_dir();
        Roots {
            datasets: WriteOnceFilesystemRepository::new(dataset_root.path()),
            raw: temp_dir(),
            _dataset_root: dataset_root,
        }
    }

    fn work(roots: &Roots) -> impl UnitWork<Error = FilingDayUnitError> + '_ {
        work_of_execution(roots, us_gaap_context().execution_id)
    }

    /// The work of the run `execution_id`. Each run writes its own list file.
    fn work_of_execution(
        roots: &Roots,
        execution_id: Uuid,
    ) -> impl UnitWork<Error = FilingDayUnitError> + '_ {
        FilingDayUnitWork {
            stores: day_stores(roots.raw.path()),
            datasets: &roots.datasets,
            context: FilingContext {
                execution_id,
                ..us_gaap_context()
            },
            ingestion_mode: IngestionMode::Incremental,
            task_index: 0,
            attempt: TaskAttempt {
                number: 0,
                is_bucket_split: false,
            },
            workers: WORKERS,
            on_rejected: RejectionHook(&ignore_rejected),
        }
    }

    #[tokio::test]
    async fn should_read_the_list_files_once_when_the_work_writes_the_units() {
        let roots = roots().await;
        write_notes_filings(
            &roots.datasets,
            "2026q3",
            Some(FETCHED_AT),
            &[EARLIER_FILING],
        )
        .await;
        let store = CountingStore::new(roots.datasets.clone());
        let work = FilingDayUnitWork {
            stores: day_stores(roots.raw.path()),
            datasets: &store,
            context: us_gaap_context(),
            ingestion_mode: IngestionMode::Incremental,
            task_index: 0,
            attempt: TaskAttempt {
                number: 0,
                is_bucket_split: false,
            },
            workers: WORKERS,
            on_rejected: RejectionHook(&ignore_rejected),
        };

        // One listing, and one read of the one list file.
        let expected_result = (1, 1);

        work.write_unit(&unit(&DAY.to_string()))
            .await
            .expect("Given a stored day, the write should always succeed");
        let result = store.counts();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_unit_write_when_a_list_file_is_not_valid() {
        let roots = roots().await;
        let key = DocumentKey::new("unit_manifests/execution=e/task=0-0.parquet")
            .expect("Given a hardcoded valid relative path, the key should always build");
        roots
            .datasets
            .persist(Blob::new(key, "not a list file"))
            .await
            .expect("Given an empty store, the write should always succeed");

        let expected_result = true;

        // Leaves out the reason of the decoder, which can change with its version.
        let result = matches!(
            work(&roots).write_unit(&unit(&DAY.to_string())).await,
            Err(FilingDayUnitError::FailedUnitWrite(
                UnitWriteError::FailedCurrentUnitRead(UnitReadError::FailedManifestDecoding { .. })
            ))
        );

        assert_eq!(result, expected_result);
    }

    /// An instance store that serves the instances under `first` for the first `first_reads`
    /// reads, and the instances under `second` after them.
    #[derive(Clone)]
    struct ChangingInstances {
        first: FilesystemRepository<Read, RawDocument<RawXbrlInstance>>,
        second: FilesystemRepository<Read, RawDocument<RawXbrlInstance>>,
        reads: Arc<AtomicUsize>,
        first_reads: usize,
    }

    #[async_trait]
    impl ReadRepository for ChangingInstances {
        type Record = RawDocument<RawXbrlInstance>;
        type Key = DocumentKey;

        async fn get(&self, key: DocumentKey) -> Result<Option<Self::Record>, ReadError> {
            if self.reads.fetch_add(1, Ordering::SeqCst) < self.first_reads {
                self.first.get(key).await
            } else {
                self.second.get(key).await
            }
        }
    }

    fn unit(unit_key: &str) -> PlannedUnit {
        PlannedUnit {
            unit_key: unit_key.to_owned(),
            size_in_bytes: 0,
        }
    }

    #[tokio::test]
    async fn should_write_the_unit_when_the_datasets_hold_no_unit_of_the_day() {
        let roots = roots().await;
        let unit = unit(&DAY.to_string());

        let expected_result = Ok(UnitOutcome::Written {
            rows_written: BTreeMap::from([
                ("as_is_facts".to_owned(), 613),
                ("candidates".to_owned(), 151),
                ("filings".to_owned(), 1),
                ("findings".to_owned(), 0),
                ("member_labels".to_owned(), 0),
                ("filing_templates".to_owned(), 1),
            ]),
        });

        let result = work(&roots).write_unit(&unit).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_skip_the_unit_when_the_inputs_of_the_day_did_not_change() {
        let roots = roots().await;
        let unit = unit(&DAY.to_string());
        work(&roots)
            .write_unit(&unit)
            .await
            .expect("Given a stored day, the first write should always succeed");

        let expected_result = Ok(UnitOutcome::Skipped);

        let result = work(&roots).write_unit(&unit).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_write_the_day_again_when_a_late_filing_arrived() {
        let roots = roots().await;
        let unit = unit(&DAY.to_string());
        work(&roots)
            .write_unit(&unit)
            .await
            .expect("Given a stored day, the first write should always succeed");
        let late_root = temp_dir();
        store_day(late_root.path(), 2, INSTANCE_DOCUMENT.as_bytes()).await;
        let late = Roots {
            raw: late_root,
            ..roots
        };

        let expected_result = Ok(UnitOutcome::Written {
            rows_written: BTreeMap::from([
                ("as_is_facts".to_owned(), 1226),
                ("candidates".to_owned(), 302),
                ("filings".to_owned(), 2),
                ("findings".to_owned(), 0),
                ("member_labels".to_owned(), 0),
                ("filing_templates".to_owned(), 2),
            ]),
        });

        let result = work_of_execution(&late, Uuid::from_u128(1))
            .write_unit(&unit)
            .await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_name_the_instance_and_the_submissions_file_as_the_inputs_of_the_unit() {
        let roots = roots().await;
        let unit = unit(&DAY.to_string());
        work(&roots)
            .write_unit(&unit)
            .await
            .expect("Given a stored day, the write should always succeed");

        let expected_result = vec![
            UnitInput {
                key: instance_key(&filing(0)).as_path().display().to_string(),
                sha256: Sha256Digest::of(INSTANCE_DOCUMENT.as_bytes()),
                requested_url: None,
                produced_at: None,
            },
            UnitInput {
                key: "sec/submissions/CIK0001048911.json".to_owned(),
                sha256: Sha256Digest::of(SUBMISSIONS),
                requested_url: None,
                produced_at: None,
            },
        ];

        let units = current_units(
            &roots.datasets,
            AsIsFactRow::DATASET,
            Some(SourceKind::Instance),
        )
        .await
        .expect("Given a written list file, the read should always succeed");
        let result = units
            .into_values()
            .next()
            .expect("Given a written unit, the dataset should hold one current unit")
            .inputs;

        assert_eq!(result, expected_result);
    }

    /// Writes the day of `roots` with `execution_id`, from raw stores without a `submissions` file.
    async fn write_without_submissions(
        roots: &Roots,
        execution_id: Uuid,
    ) -> Result<UnitOutcome, FilingDayUnitError> {
        let empty_root = temp_dir();
        let work = FilingDayUnitWork {
            stores: FilingDayStores {
                submissions: day_stores(empty_root.path()).submissions,
                ..day_stores(roots.raw.path())
            },
            datasets: &roots.datasets,
            context: FilingContext {
                execution_id,
                ..us_gaap_context()
            },
            ingestion_mode: IngestionMode::Incremental,
            task_index: 0,
            attempt: TaskAttempt {
                number: 0,
                is_bucket_split: false,
            },
            workers: WORKERS,
            on_rejected: RejectionHook(&ignore_rejected),
        };
        work.write_unit(&unit(&DAY.to_string())).await
    }

    /// An earlier Notes filing of the company of the sample day.
    const EARLIER_FILING: SampleNotesFiling = SampleNotesFiling {
        cik: "0001048911",
        accession: "0001048911-26-000031",
        filed: jiff::civil::date(2026, 7, 20),
        accepted: None,
        sic: Some("4513"),
    };

    #[tokio::test]
    async fn should_name_the_notes_file_as_the_sic_source_when_an_earlier_filing_gives_the_sic() {
        let roots = roots().await;
        write_notes_filings(
            &roots.datasets,
            "2026q3",
            Some(FETCHED_AT),
            &[EARLIER_FILING],
        )
        .await;
        write_without_submissions(&roots, Uuid::from_u128(1))
            .await
            .expect("Given a stored day, the write should always succeed");

        let expected_result = vec![(
            Some("sic:4513".to_owned()),
            Some(SicSource {
                source_key: "sec/notes/2026q3_notes.zip".to_owned(),
                source_sha256: Sha256Digest::of("2026q3"),
                retrieved_at: FETCHED_AT,
            }),
        )];

        let units = current_units(
            &roots.datasets,
            FilingRow::DATASET,
            Some(SourceKind::Instance),
        )
        .await
        .expect("Given a written list file, the read should always succeed");
        let unit = units
            .into_values()
            .next()
            .expect("Given a written unit, the dataset should hold one current unit");
        let rows: Vec<FilingRow> = read_rows(&roots.datasets, &unit, &RowFilter::All)
            .await
            .expect("Given a written unit, the read of its rows should always succeed");
        let result: Vec<(Option<String>, Option<SicSource>)> = rows
            .into_iter()
            .map(|row| {
                let code = row.filing.company.industry.map(|code| code.to_string());
                (code, row.sic_source)
            })
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_write_the_day_again_when_a_notes_file_gives_a_missing_sic() {
        let roots = roots().await;
        write_without_submissions(&roots, Uuid::from_u128(1))
            .await
            .expect("Given a stored day, the first write should always succeed");
        write_notes_filings(
            &roots.datasets,
            "2026q3",
            Some(FETCHED_AT),
            &[EARLIER_FILING],
        )
        .await;

        let expected_result = true;

        // Checks only the variant: the row counts are the ones of the first write.
        let result = matches!(
            write_without_submissions(&roots, Uuid::from_u128(2)).await,
            Ok(UnitOutcome::Written { .. })
        );

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_skip_the_unit_when_a_new_notes_file_gives_no_sic_of_the_day() {
        let roots = roots().await;
        let unit = unit(&DAY.to_string());
        work(&roots)
            .write_unit(&unit)
            .await
            .expect("Given a stored day, the first write should always succeed");
        write_notes_filings(
            &roots.datasets,
            "2026q3",
            Some(FETCHED_AT),
            &[EARLIER_FILING],
        )
        .await;

        let expected_result = Ok(UnitOutcome::Skipped);

        let result = work(&roots).write_unit(&unit).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_write_the_unit_without_the_filing_when_the_store_holds_no_instance_of_it() {
        let roots = roots().await;
        let indexed_root = temp_dir();
        store_day(indexed_root.path(), 2, INSTANCE_DOCUMENT.as_bytes()).await;
        // The daily index names two filings. The instance store holds the instance of one.
        let work = FilingDayUnitWork {
            stores: FilingDayStores {
                daily_indexes: day_stores(indexed_root.path()).daily_indexes,
                ..day_stores(roots.raw.path())
            },
            datasets: &roots.datasets,
            context: us_gaap_context(),
            ingestion_mode: IngestionMode::Incremental,
            task_index: 0,
            attempt: TaskAttempt {
                number: 0,
                is_bucket_split: false,
            },
            workers: WORKERS,
            on_rejected: RejectionHook(&ignore_rejected),
        };
        let unit = unit(&DAY.to_string());

        let expected_result = Ok(UnitOutcome::Written {
            rows_written: BTreeMap::from([
                ("as_is_facts".to_owned(), 613),
                ("candidates".to_owned(), 151),
                ("filings".to_owned(), 1),
                ("findings".to_owned(), 0),
                ("member_labels".to_owned(), 0),
                ("filing_templates".to_owned(), 1),
            ]),
        });

        let result = work.write_unit(&unit).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_missing_daily_index_when_the_store_holds_no_daily_index_of_the_day() {
        let roots = empty_roots();
        let unit = unit(&DAY.to_string());

        let expected_result = Err(FilingDayUnitError::FailedPipeline(
            FilingDayPipelineError::FailedDayRead(FilingDayReaderError::MissingDailyIndex {
                key: "sec/daily-index/index.20261029.json".to_owned(),
            }),
        ));

        let result = work(&roots).write_unit(&unit).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_invalid_unit_key_when_the_unit_key_names_no_filed_date() {
        let roots = empty_roots();
        let unit = unit("2025q3");

        let expected_result = true;

        // Compares only the variant: the reason is the text of the date parser.
        let result = matches!(
            work(&roots).write_unit(&unit).await,
            Err(FilingDayUnitError::InvalidUnitKey { .. })
        );

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_unexpected_input_change_when_an_instance_changes_between_the_reads() {
        let roots = roots().await;
        let changed_root = temp_dir();
        let changed_instance = format!("{INSTANCE_DOCUMENT}\n");
        store_day(changed_root.path(), 1, changed_instance.as_bytes()).await;
        let DayStores {
            daily_indexes,
            instances,
            labels,
            calculations,
            submissions,
        } = day_stores(roots.raw.path());
        let work = FilingDayUnitWork {
            stores: FilingDayStores {
                daily_indexes,
                labels,
                calculations,
                instances: ChangingInstances {
                    first: instances,
                    second: day_stores(changed_root.path()).instances,
                    reads: Arc::new(AtomicUsize::new(0)),
                    first_reads: 1,
                },
                submissions,
            },
            datasets: &roots.datasets,
            context: us_gaap_context(),
            ingestion_mode: IngestionMode::Incremental,
            task_index: 0,
            attempt: TaskAttempt {
                number: 0,
                is_bucket_split: false,
            },
            workers: WORKERS,
            on_rejected: RejectionHook(&ignore_rejected),
        };
        let unit = unit(&DAY.to_string());

        let expected_result = Err(FilingDayUnitError::UnexpectedInputChange {
            inputs_before: 2,
            inputs_after: 2,
            key: instance_key(&filing(0)).as_path().display().to_string(),
        });

        let result = work.write_unit(&unit).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_name_the_ingestion_mode_of_the_job_in_the_unit_row() {
        let roots = roots().await;
        let work = FilingDayUnitWork {
            stores: day_stores(roots.raw.path()),
            datasets: &roots.datasets,
            context: us_gaap_context(),
            ingestion_mode: IngestionMode::Backfill,
            task_index: 0,
            attempt: TaskAttempt {
                number: 0,
                is_bucket_split: false,
            },
            workers: WORKERS,
            on_rejected: RejectionHook(&ignore_rejected),
        };
        work.write_unit(&unit(&DAY.to_string()))
            .await
            .expect("Given a stored day, the write should always succeed");

        let expected_result = Some(IngestionMode::Backfill);

        let units = current_units(
            &roots.datasets,
            AsIsFactRow::DATASET,
            Some(SourceKind::Instance),
        )
        .await
        .expect("Given a written list file, the read should always succeed");
        let result = units.into_values().next().map(|unit| unit.ingestion_mode);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_unexpected_input_change_when_the_second_read_finds_another_input() {
        let before = vec![InputDocument::new(
            instance_key(&filing(0)),
            Sha256Digest::of(b"first"),
        )];
        let after = vec![
            InputDocument::new(instance_key(&filing(0)), Sha256Digest::of(b"first")),
            InputDocument::new(instance_key(&filing(1)), Sha256Digest::of(b"late")),
        ];

        let expected_result = Err(FilingDayUnitError::UnexpectedInputChange {
            inputs_before: 1,
            inputs_after: 2,
            key: "sec/filings/CIK0001048911/0001628280-26-068301/instance.xml".to_owned(),
        });

        let result = check_inputs(&before, &after);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_joined_input_when_a_filing_joins_in_the_middle_of_the_inputs() {
        let submissions = InputDocument::new(
            DocumentKey::new("sec/submissions/CIK0001048911.json")
                .expect("Given a hardcoded valid relative path, the key should always build"),
            Sha256Digest::of(SUBMISSIONS),
        );
        let first = InputDocument::new(instance_key(&filing(0)), Sha256Digest::of(b"first"));
        let before = vec![first.clone(), submissions.clone()];
        let after = vec![
            first,
            InputDocument::new(instance_key(&filing(1)), Sha256Digest::of(b"late")),
            submissions,
        ];

        let expected_result = Err(FilingDayUnitError::UnexpectedInputChange {
            inputs_before: 2,
            inputs_after: 3,
            key: "sec/filings/CIK0001048911/0001628280-26-068301/instance.xml".to_owned(),
        });

        let result = check_inputs(&before, &after);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_left_input_when_a_filing_leaves_the_middle_of_the_inputs() {
        let submissions = InputDocument::new(
            DocumentKey::new("sec/submissions/CIK0001048911.json")
                .expect("Given a hardcoded valid relative path, the key should always build"),
            Sha256Digest::of(SUBMISSIONS),
        );
        let first = InputDocument::new(instance_key(&filing(0)), Sha256Digest::of(b"first"));
        let before = vec![
            first.clone(),
            InputDocument::new(instance_key(&filing(1)), Sha256Digest::of(b"left")),
            submissions.clone(),
        ];
        let after = vec![first, submissions];

        let expected_result = Err(FilingDayUnitError::UnexpectedInputChange {
            inputs_before: 3,
            inputs_after: 2,
            key: "sec/filings/CIK0001048911/0001628280-26-068301/instance.xml".to_owned(),
        });

        let result = check_inputs(&before, &after);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_accept_the_inputs_when_both_reads_find_the_same_documents() {
        let before = vec![InputDocument::new(
            instance_key(&filing(0)),
            Sha256Digest::of(b"first"),
        )];

        let expected_result = Ok(());

        let result = check_inputs(&before, &before.clone());

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_report_each_rejected_filing_with_the_unit_key_when_the_unit_fails() {
        let roots = empty_roots();
        store_day(roots.raw.path(), 2, b"<xbrl>").await;
        let reports = Mutex::new(Vec::new());
        let record = |unit_key: &str, rejected: &RejectedFiling| {
            reports
                .lock()
                .expect("Given no panic while the lock is held, the lock should never poison")
                .push((unit_key.to_owned(), rejected.filing.clone()));
        };
        let work = FilingDayUnitWork {
            stores: day_stores(roots.raw.path()),
            datasets: &roots.datasets,
            context: us_gaap_context(),
            ingestion_mode: IngestionMode::Incremental,
            task_index: 0,
            attempt: TaskAttempt {
                number: 0,
                is_bucket_split: false,
            },
            workers: WORKERS,
            on_rejected: RejectionHook(&record),
        };
        let unit = unit(&DAY.to_string());

        let expected_result = (
            Err(FilingDayUnitError::FailedUnitWrite(
                UnitWriteError::TooManyRejectedFilings {
                    rejected: 2,
                    selected: 2,
                },
            )),
            vec![
                ("2026-10-29".to_owned(), "0001628280-26-068300".to_owned()),
                ("2026-10-29".to_owned(), "0001628280-26-068301".to_owned()),
            ],
        );

        let outcome = work.write_unit(&unit).await;
        let mut calls = reports
            .into_inner()
            .expect("Given no panic while the lock is held, the lock should never poison");
        // The workers send the filings in any order.
        calls.sort();
        let result = (outcome, calls);

        assert_eq!(result, expected_result);
    }
}

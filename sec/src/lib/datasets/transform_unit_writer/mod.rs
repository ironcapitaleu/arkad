//! # Transform Unit Writer
//!
//! Provides the [`TransformUnitWriter`], which writes the units of one unit key of a transform task
//! in its four datasets: `as_is_facts`, `filings`, `candidates`, and the filing rows of `findings`.
//!
//! The writer starts one [`UnitWriter`] per dataset with the same [`UnitSpec`]. It takes the
//! [`FilingRows`] of one filing at a time, and pushes the rows of each dataset as one digest group.
//! It adds the dropped rows of each filing to `dropped_rows` of `as_is_facts`. It adds the rows that
//! the reader dropped before any parse to `dropped_rows` of `as_is_facts` and `filings`, each from
//! its own [`SourceCounts`]. Its [`WrittenUnit`]s stay invisible until
//! [`write_task_manifest()`](crate::datasets::write_task_manifest()) writes the list file of the
//! task.

use std::collections::BTreeMap;

use storage::implementations::repository::filesystem::{DocumentKey, KeyPrefix};
use storage::implementations::repository::write_once::Blob;
use storage::{ListRepository, ReadRepository, WriteRepository};

use crate::datasets::implementations::{DroppedRows, TableRows};
use crate::datasets::{
    ArrowRow, AsIsFactRow, CandidateRow, FilingRow, FindingRow, PartOrder, UnitSpec, UnitStart,
    UnitWriteError, UnitWriter, WrittenUnit,
};
use crate::shared::filing_rows::FilingRows;
use crate::shared::row_digest::DigestRow;
use crate::shared::source_counts::{DropReason, SourceCounts};

/// The result of [`TransformUnitWriter::start`]: a skip by rule 2, or a writer of the units.
#[derive(Debug)]
pub enum TransformUnitStart<'s, S> {
    /// The current unit of the key in each of the four datasets has the same `input_digest` and
    /// `transform_version`.
    Skipped,
    /// The writer of the units.
    Write(Box<TransformUnitWriter<'s, S>>),
}

/// The rows of each input table of a unit that maps row to row, counted once per unit: the
/// `source_rows` of `as_is_facts` and `filings`.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SourceRows {
    /// The `source_rows` of `as_is_facts`, for example `num.tsv` and `txt.tsv`.
    pub as_is_facts: Vec<TableRows>,
    /// The `source_rows` of `filings`, for example `sub.tsv`.
    pub filings: Vec<TableRows>,
}

/// The writer of the units of one unit key in `as_is_facts`, `filings`, `candidates`, and
/// `findings`.
///
/// A dataset whose current unit has the same `input_digest` and `transform_version` gets no
/// writer, so the writer writes no unit of it.
#[derive(Debug)]
pub struct TransformUnitWriter<'s, S> {
    as_is_facts: Option<UnitWriter<'s, AsIsFactRow, S>>,
    filings: Option<UnitWriter<'s, FilingRow, S>>,
    candidates: Option<UnitWriter<'s, CandidateRow, S>>,
    findings: Option<UnitWriter<'s, FindingRow, S>>,
    as_is_facts_dropped: BTreeMap<DropReason, u64>,
    filings_dropped: BTreeMap<DropReason, u64>,
}

impl<'s, S> TransformUnitWriter<'s, S>
where
    S: WriteRepository<Record = Blob>
        + ReadRepository<Key = DocumentKey, Record = Blob>
        + ListRepository<Key = DocumentKey, Filter = KeyPrefix>,
{
    /// Applies rules 1 and 2 of a write to the unit of `spec` in each of the four datasets, through
    /// [`UnitWriter::start`].
    ///
    /// # Returns
    ///
    /// [`TransformUnitStart::Skipped`] if every dataset skips the unit. Otherwise
    /// [`TransformUnitStart::Write`] with a writer of the units that do not skip.
    ///
    /// # Errors
    ///
    /// Returns [`UnitWriteError::FailedCurrentUnitRead`] if a writer cannot read the list files.
    pub async fn start(
        store: &'s S,
        spec: UnitSpec,
    ) -> Result<TransformUnitStart<'s, S>, UnitWriteError> {
        let writer = Self {
            as_is_facts: writer(store, spec.clone()).await?,
            filings: writer(store, spec.clone()).await?,
            candidates: writer(store, spec.clone()).await?,
            findings: writer(store, spec).await?,
            as_is_facts_dropped: BTreeMap::new(),
            filings_dropped: BTreeMap::new(),
        };
        let skipped = writer.as_is_facts.is_none()
            && writer.filings.is_none()
            && writer.candidates.is_none()
            && writer.findings.is_none();
        Ok(if skipped {
            TransformUnitStart::Skipped
        } else {
            TransformUnitStart::Write(Box::new(writer))
        })
    }

    /// Adds the rows of one filing to each dataset as one digest group, and its dropped rows to
    /// `dropped_rows` of `as_is_facts`.
    ///
    /// # Errors
    ///
    /// Returns the [`UnitWriteError`] of [`UnitWriter::push_groups`], for example
    /// [`UnitWriteError::SplitDigestGroup`] if an earlier call held the same filing. After an error,
    /// the datasets can hold different filings, so the caller must drop the writer.
    pub async fn push_filing(&mut self, rows: FilingRows) -> Result<(), UnitWriteError> {
        push(&mut self.as_is_facts, rows.as_is_facts).await?;
        push(&mut self.filings, vec![rows.filing]).await?;
        push(&mut self.candidates, rows.candidates).await?;
        push(&mut self.findings, rows.findings).await?;
        add_dropped(&mut self.as_is_facts_dropped, &rows.counts);
        Ok(())
    }

    /// Adds the rows that the reader dropped before any parse: `as_is_facts` to `dropped_rows` of
    /// `as_is_facts`, and `filings` to `dropped_rows` of `filings`.
    pub fn add_reader_drops(&mut self, as_is_facts: &SourceCounts, filings: &SourceCounts) {
        add_dropped(&mut self.as_is_facts_dropped, as_is_facts);
        add_dropped(&mut self.filings_dropped, filings);
    }

    /// Writes the last part of each unit, and returns the units, in the order `as_is_facts`,
    /// `filings`, `candidates`, `findings`, without the datasets that skip.
    ///
    /// `source_rows` gives the `source_rows` of `as_is_facts` and `filings`. The other datasets map
    /// many rows to one, so they get no `source_rows` and no `dropped_rows`.
    ///
    /// # Errors
    ///
    /// Returns the [`UnitWriteError`] of [`UnitWriter::finish`].
    pub async fn finish(self, source_rows: SourceRows) -> Result<Vec<WrittenUnit>, UnitWriteError> {
        let units = [
            finish(
                self.as_is_facts,
                source_rows.as_is_facts,
                dropped_rows(self.as_is_facts_dropped),
            )
            .await?,
            finish(
                self.filings,
                source_rows.filings,
                dropped_rows(self.filings_dropped),
            )
            .await?,
            finish(self.candidates, Vec::new(), Vec::new()).await?,
            finish(self.findings, Vec::new(), Vec::new()).await?,
        ];
        Ok(units.into_iter().flatten().collect())
    }
}

/// Starts the writer of the unit of `spec` in the dataset of `R`, or returns `None` if the dataset
/// skips the unit.
async fn writer<R, S>(
    store: &S,
    spec: UnitSpec,
) -> Result<Option<UnitWriter<'_, R, S>>, UnitWriteError>
where
    R: ArrowRow + PartOrder + DigestRow,
    S: WriteRepository<Record = Blob>
        + ReadRepository<Key = DocumentKey, Record = Blob>
        + ListRepository<Key = DocumentKey, Filter = KeyPrefix>,
{
    Ok(match UnitWriter::start(store, spec).await? {
        UnitStart::Skipped(_) => None,
        UnitStart::Write(writer) => Some(writer),
    })
}

/// Pushes the rows of one digest group to the writer, if the dataset has one.
async fn push<R, S>(
    writer: &mut Option<UnitWriter<'_, R, S>>,
    rows: Vec<R>,
) -> Result<(), UnitWriteError>
where
    R: ArrowRow + PartOrder + DigestRow,
    S: WriteRepository<Record = Blob>
        + ReadRepository<Key = DocumentKey, Record = Blob>
        + ListRepository<Key = DocumentKey, Filter = KeyPrefix>,
{
    match writer {
        Some(writer) => writer.push_groups(rows).await,
        None => Ok(()),
    }
}

/// Finishes the writer, if the dataset has one.
async fn finish<R, S>(
    writer: Option<UnitWriter<'_, R, S>>,
    source_rows: Vec<TableRows>,
    dropped_rows: Vec<DroppedRows>,
) -> Result<Option<WrittenUnit>, UnitWriteError>
where
    R: ArrowRow + PartOrder + DigestRow,
    S: WriteRepository<Record = Blob>
        + ReadRepository<Key = DocumentKey, Record = Blob>
        + ListRepository<Key = DocumentKey, Filter = KeyPrefix>,
{
    match writer {
        Some(writer) => writer.finish(source_rows, dropped_rows).await.map(Some),
        None => Ok(None),
    }
}

/// Adds the dropped rows of `counts` to `dropped`, by reason.
fn add_dropped(dropped: &mut BTreeMap<DropReason, u64>, counts: &SourceCounts) {
    for (&reason, &rows) in counts.dropped() {
        *dropped.entry(reason).or_insert(0) += rows;
    }
}

/// Returns the `dropped_rows` entries of the counts, in the order of the reasons.
fn dropped_rows(dropped: BTreeMap<DropReason, u64>) -> Vec<DroppedRows> {
    dropped
        .into_iter()
        .map(|(reason, rows)| DroppedRows {
            reason: reason.as_str().to_owned(),
            rows,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use jiff::Timestamp;
    use pretty_assertions::assert_eq;
    use storage::implementations::repository::filesystem::IngestionMode;
    use storage::implementations::repository::write_once::WriteOnceFilesystemRepository;
    use storage::shared::Sha256Digest;
    use tempfile::TempDir;
    use uuid::Uuid;
    use xbrl::tests::fixtures::data::notes::notes_fixture_rows;

    use super::*;
    use crate::datasets::implementations::{NotesSplit, UnitInput, UnitKind};
    use crate::datasets::{SourceKind, TaskAttempt, TaskLocation, write_task_manifest};
    use crate::implementations::filing_machine::{FilingOutcome, run_filing};
    use crate::shared::filing_input::{FilingInput, NotesFilingInput};
    use crate::tests::fixtures::sample_filing_context::us_gaap_context;
    use crate::tests::fixtures::sample_source_document::notes_source;

    const ATTEMPT: TaskAttempt = TaskAttempt {
        number: 0,
        is_bucket_split: false,
    };

    fn temp_store() -> (TempDir, WriteOnceFilesystemRepository) {
        let root = TempDir::new()
            .expect("Given a writable system temp directory, creating a directory should succeed");
        let store = WriteOnceFilesystemRepository::new(root.path());
        (root, store)
    }

    fn spec(execution_id: Uuid) -> UnitSpec {
        UnitSpec {
            source: Some(SourceKind::Notes),
            unit_kind: UnitKind::NotesFile,
            unit_key: "2025q3".to_owned(),
            inputs: vec![UnitInput {
                key: "sec/notes/2025q3_notes.zip".to_owned(),
                sha256: Sha256Digest::of(b"notes"),
                requested_url: None,
                produced_at: None,
            }],
            transform_version: 1,
            split: Some(NotesSplit::Stream),
            computed_at: None,
            run_tasks: None,
            execution_id,
            attempt: ATTEMPT,
            ingestion_mode: IngestionMode::Backfill,
        }
    }

    fn task(execution_id: Uuid) -> TaskLocation {
        TaskLocation {
            execution_id,
            task_index: 0,
            attempt: ATTEMPT,
        }
    }

    /// Returns the rows of the Notes fixture filing, as the filing machine builds them.
    async fn fixture_filing() -> FilingRows {
        let input = FilingInput::Notes(NotesFilingInput {
            rows: notes_fixture_rows(),
            source: notes_source(),
        });
        match run_filing(input, &us_gaap_context()).await {
            FilingOutcome::Written(rows) => *rows,
            FilingOutcome::Rejected(rejected) => {
                panic!("Given the Notes fixture filing, the machine should write it: {rejected:?}")
            }
        }
    }

    async fn start(
        store: &WriteOnceFilesystemRepository,
    ) -> TransformUnitStart<'_, WriteOnceFilesystemRepository> {
        TransformUnitWriter::start(store, spec(Uuid::nil()))
            .await
            .expect("Given a store in a temp directory, the start should always succeed")
    }

    fn started(
        start: TransformUnitStart<'_, WriteOnceFilesystemRepository>,
    ) -> TransformUnitWriter<'_, WriteOnceFilesystemRepository> {
        match start {
            TransformUnitStart::Write(writer) => *writer,
            TransformUnitStart::Skipped => {
                panic!("Given a store without a unit of the key, the writer should not skip")
            }
        }
    }

    /// Writes the fixture filing as the unit `2025q3` with no reader drops, and returns the units.
    async fn write_fixture_unit(store: &WriteOnceFilesystemRepository) -> Vec<WrittenUnit> {
        let mut writer = started(start(store).await);
        writer
            .push_filing(fixture_filing().await)
            .await
            .expect("Given one filing, the push should always succeed");
        writer
            .finish(SourceRows::default())
            .await
            .expect("Given a store in a temp directory, the finish should always succeed")
    }

    #[tokio::test]
    async fn should_write_one_unit_per_dataset_with_the_rows_of_the_filing() {
        let (_root, store) = temp_store();

        let expected_result = vec![
            ("as_is_facts".to_owned(), 613),
            ("filings".to_owned(), 1),
            ("candidates".to_owned(), 88),
            ("findings".to_owned(), 0),
        ];

        let units = write_fixture_unit(&store).await;
        let result: Vec<(String, u64)> = units
            .into_iter()
            .map(|unit| (unit.row.dataset, unit.row.row_count))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_skip_the_unit_when_the_four_current_units_have_the_same_inputs() {
        let (_root, store) = temp_store();
        let units = write_fixture_unit(&store).await;
        write_task_manifest(&store, &task(Uuid::nil()), units, Timestamp::UNIX_EPOCH)
            .await
            .expect("Given units of the task, the write of the list file should always succeed");

        let expected_result = "Skipped";

        let result = match start(&store).await {
            TransformUnitStart::Skipped => "Skipped",
            TransformUnitStart::Write(_) => "Write",
        };

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_add_the_drops_of_the_filings_and_of_the_reader_to_as_is_facts() {
        let (_root, store) = temp_store();
        let mut writer = started(start(&store).await);
        let filing = fixture_filing().await;
        let reader_drops = SourceCounts::dropped_before_parse(BTreeMap::from([
            (DropReason::FormNotSelected, 40),
            (DropReason::NoSubRow, 2),
        ]));
        writer
            .push_filing(filing)
            .await
            .expect("Given one filing, the push should always succeed");
        writer.add_reader_drops(&reader_drops, &SourceCounts::default());

        let expected_result = vec![
            DroppedRows {
                reason: "DuplicateRow".to_owned(),
                rows: 65,
            },
            DroppedRows {
                reason: "FormNotSelected".to_owned(),
                rows: 40,
            },
            DroppedRows {
                reason: "NoSubRow".to_owned(),
                rows: 2,
            },
        ];

        let units = writer
            .finish(SourceRows::default())
            .await
            .expect("Given a store in a temp directory, the finish should always succeed");
        let result = units[0].row.dropped_rows.clone();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_count_the_drops_of_a_filing_once_when_its_second_push_fails() {
        let (_root, store) = temp_store();
        let mut writer = started(start(&store).await);
        writer
            .push_filing(fixture_filing().await)
            .await
            .expect("Given one filing, the push should always succeed");
        let repeated = fixture_filing().await;
        // The test checks the counts after the error, not the error.
        let _ = writer.push_filing(repeated).await;

        let expected_result = vec![DroppedRows {
            reason: "DuplicateRow".to_owned(),
            rows: 65,
        }];

        let units = writer
            .finish(SourceRows::default())
            .await
            .expect("Given a store in a temp directory, the finish should always succeed");
        let result = units[0].row.dropped_rows.clone();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_keep_the_drops_of_the_filing_out_of_filings_when_the_filing_has_duplicate_rows()
    {
        let (_root, store) = temp_store();
        let mut writer = started(start(&store).await);
        writer
            .push_filing(fixture_filing().await)
            .await
            .expect("Given one filing, the push should always succeed");

        let expected_result: Vec<DroppedRows> = Vec::new();

        let units = writer
            .finish(SourceRows::default())
            .await
            .expect("Given a store in a temp directory, the finish should always succeed");
        let result = units[1].row.dropped_rows.clone();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_write_only_the_datasets_that_do_not_skip_when_as_is_facts_is_current() {
        let (_root, store) = temp_store();
        let UnitStart::Write(mut as_is_facts) =
            UnitWriter::<AsIsFactRow, _>::start(&store, spec(Uuid::nil()))
                .await
                .expect("Given a store in a temp directory, the start should always succeed")
        else {
            panic!("Given an empty store, the writer should not skip");
        };
        as_is_facts
            .push_groups(fixture_filing().await.as_is_facts)
            .await
            .expect("Given one filing, the push should always succeed");
        let unit = as_is_facts
            .finish(Vec::new(), Vec::new())
            .await
            .expect("Given a store in a temp directory, the finish should always succeed");
        write_task_manifest(
            &store,
            &task(Uuid::nil()),
            vec![unit],
            Timestamp::UNIX_EPOCH,
        )
        .await
        .expect("Given a unit of the task, the write of the list file should always succeed");
        let mut writer = started(start(&store).await);
        writer
            .push_filing(fixture_filing().await)
            .await
            .expect("Given one filing, the push should always succeed");

        let expected_result = vec![
            "filings".to_owned(),
            "candidates".to_owned(),
            "findings".to_owned(),
        ];

        let units = writer
            .finish(SourceRows::default())
            .await
            .expect("Given a store in a temp directory, the finish should always succeed");
        let result: Vec<String> = units.into_iter().map(|unit| unit.row.dataset).collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_add_the_reader_drops_of_filings_to_the_filings_unit() {
        let (_root, store) = temp_store();
        let mut writer = started(start(&store).await);
        let filings_drops =
            SourceCounts::dropped_before_parse(BTreeMap::from([(DropReason::FormNotSelected, 3)]));
        writer.add_reader_drops(&SourceCounts::default(), &filings_drops);

        let expected_result = vec![DroppedRows {
            reason: "FormNotSelected".to_owned(),
            rows: 3,
        }];

        let units = writer
            .finish(SourceRows::default())
            .await
            .expect("Given a store in a temp directory, the finish should always succeed");
        let result = units[1].row.dropped_rows.clone();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_give_the_source_rows_only_to_as_is_facts_and_filings() {
        let (_root, store) = temp_store();
        let writer = started(start(&store).await);
        let source_rows = SourceRows {
            as_is_facts: vec![TableRows {
                table: "num.tsv".to_owned(),
                rows: 678,
            }],
            filings: vec![TableRows {
                table: "sub.tsv".to_owned(),
                rows: 1,
            }],
        };

        let expected_result = vec![
            vec![TableRows {
                table: "num.tsv".to_owned(),
                rows: 678,
            }],
            vec![TableRows {
                table: "sub.tsv".to_owned(),
                rows: 1,
            }],
            Vec::new(),
            Vec::new(),
        ];

        let units = writer
            .finish(source_rows)
            .await
            .expect("Given a store in a temp directory, the finish should always succeed");
        let result: Vec<Vec<TableRows>> =
            units.into_iter().map(|unit| unit.row.source_rows).collect();

        assert_eq!(result, expected_result);
    }
}

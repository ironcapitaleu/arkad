//! # Transform Unit Writer
//!
//! Provides the [`TransformUnitWriter`], which writes the units of one unit key of a transform task
//! in its six datasets: `as_is_facts`, `filings`, `candidates`, the filing rows of `findings`,
//! `member_labels`, and `filing_templates`.
//!
//! The writer starts one [`UnitWriter`] per dataset with the same [`UnitSpec`]. It takes the
//! [`FilingRows`] of one filing at a time, and pushes the rows of each dataset as one digest group.
//! It adds the dropped rows of each filing to `dropped_rows` of `as_is_facts`. It adds the rows that
//! the reader dropped before any parse to `dropped_rows` of `as_is_facts` and `filings`, each from
//! its own [`SourceCounts`]. A rejected filing writes no row: its source rows count in
//! `dropped_rows` of `as_is_facts`, and its one source row of `filings` in `dropped_rows` of
//! `filings`. If too many filings are rejected, [`TransformUnitWriter::finish`] fails the unit.
//! The [`WrittenUnit`]s of the writer stay invisible until
//! [`write_task_manifest()`](crate::datasets::write_task_manifest()) writes the list file of the
//! task. [`TransformUnitWriter::restart_with_buckets`] drops what the writer holds and starts the
//! units again with the bucket split of a Notes file.
//!
//! ## Modules
//!
//! - [`constants`]: The threshold of rejected filings.

use std::collections::BTreeMap;

use storage::implementations::repository::filesystem::{DocumentKey, KeyPrefix};
use storage::implementations::repository::write_once::Blob;
use storage::{ListRepository, ReadRepository, WriteRepository};

use crate::datasets::implementations::{DroppedRows, NotesSplit, TableRows};
use crate::datasets::{
    ArrowRow, AsIsFactRow, CandidateRow, FilingRow, FilingTemplateRow, FindingRow, MemberLabelRow,
    PartOrder, TaskAttempt, UnitSnapshot, UnitSpec, UnitStart, UnitWriteError, UnitWriter,
    WrittenUnit, read_unit_snapshot,
};
use crate::shared::filing_rows::FilingRows;
use crate::shared::row_digest::DigestRow;
use crate::shared::source_counts::{DropReason, SourceCounts};

use self::constants::{REJECTED_FILINGS_FLOOR, REJECTED_FILINGS_MAX_PERCENT};

pub mod constants;

/// The result of [`TransformUnitWriter::start`] and [`TransformUnitWriter::start_from`]: a skip by
/// rule 2, or a writer of the units.
#[derive(Debug)]
pub enum TransformUnitStart<'s, S> {
    /// The current unit of the key in each of the six datasets has the same `input_digest` and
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

/// The writer of the units of one unit key in `as_is_facts`, `filings`, `candidates`, `findings`,
/// `member_labels`, and `filing_templates`.
///
/// A dataset whose current unit has the same `input_digest` and `transform_version` gets no
/// writer, so the writer writes no unit of it.
#[derive(Debug)]
pub struct TransformUnitWriter<'s, S> {
    as_is_facts: Option<UnitWriter<'s, AsIsFactRow, S>>,
    filings: Option<UnitWriter<'s, FilingRow, S>>,
    candidates: Option<UnitWriter<'s, CandidateRow, S>>,
    findings: Option<UnitWriter<'s, FindingRow, S>>,
    member_labels: Option<UnitWriter<'s, MemberLabelRow, S>>,
    filing_templates: Option<UnitWriter<'s, FilingTemplateRow, S>>,
    split: Option<NotesSplit>,
    attempt: TaskAttempt,
    as_is_facts_dropped: BTreeMap<DropReason, u64>,
    filings_dropped: BTreeMap<DropReason, u64>,
    written_filings: u64,
    rejected_filings: u64,
}

impl<'s, S> TransformUnitWriter<'s, S>
where
    S: WriteRepository<Record = Blob>
        + ReadRepository<Key = DocumentKey, Record = Blob>
        + ListRepository<Key = DocumentKey, Filter = KeyPrefix>,
{
    /// Reads the current units of the key of `spec` once for the six datasets, and starts the writer
    /// from them, as [`Self::start_from`] does.
    ///
    /// # Returns
    ///
    /// The [`TransformUnitStart`] of [`Self::start_from`].
    ///
    /// # Errors
    ///
    /// Returns [`UnitWriteError::FailedCurrentUnitRead`] if the writer cannot read the list files.
    pub async fn start(
        store: &'s S,
        spec: UnitSpec,
    ) -> Result<TransformUnitStart<'s, S>, UnitWriteError> {
        let snapshot = read_unit_snapshot(store, |row| spec.has_key_of(row)).await?;
        Ok(Self::start_from(store, spec, &snapshot))
    }

    /// Applies rules 1 and 2 of a write to the unit of `spec` in each of the six datasets, through
    /// [`UnitWriter::start_from`]. The snapshot must keep the units of the key in the six datasets.
    ///
    /// If `spec` has the split [`NotesSplit::Stream`], and the current unit of the key in a dataset
    /// that does not skip has the split [`NotesSplit::Buckets`], the writer starts with the split
    /// [`NotesSplit::Buckets`] and the attempt with `-b`.
    ///
    /// # Returns
    ///
    /// [`TransformUnitStart::Skipped`] if every dataset skips the unit. Otherwise
    /// [`TransformUnitStart::Write`] with a writer of the units that do not skip.
    #[must_use]
    pub fn start_from(
        store: &'s S,
        spec: UnitSpec,
        snapshot: &UnitSnapshot,
    ) -> TransformUnitStart<'s, S> {
        let (split, attempt) = (spec.split, spec.attempt);
        let mut writer = Self {
            as_is_facts: writer(store, spec.clone(), snapshot),
            filings: writer(store, spec.clone(), snapshot),
            candidates: writer(store, spec.clone(), snapshot),
            findings: writer(store, spec.clone(), snapshot),
            member_labels: writer(store, spec.clone(), snapshot),
            filing_templates: writer(store, spec, snapshot),
            split,
            attempt,
            as_is_facts_dropped: BTreeMap::new(),
            filings_dropped: BTreeMap::new(),
            written_filings: 0,
            rejected_filings: 0,
        };
        let skipped = writer.as_is_facts.is_none()
            && writer.filings.is_none()
            && writer.candidates.is_none()
            && writer.findings.is_none()
            && writer.member_labels.is_none()
            && writer.filing_templates.is_none();
        if skipped {
            return TransformUnitStart::Skipped;
        }
        if split == Some(NotesSplit::Stream) && writer.has_current_bucket_split() {
            writer.restart_with_buckets();
        }
        TransformUnitStart::Write(Box::new(writer))
    }

    /// Returns the split of the units: [`NotesSplit::Buckets`] after
    /// [`Self::restart_with_buckets`], otherwise the split of the spec.
    #[must_use]
    pub const fn split(&self) -> Option<NotesSplit> {
        self.split
    }

    /// Returns the task attempt of the units, with `is_bucket_split` after
    /// [`Self::restart_with_buckets`]. The list file of the task names this attempt.
    #[must_use]
    pub const fn attempt(&self) -> TaskAttempt {
        self.attempt
    }

    /// Returns the number of filings the writer took since its start or its last restart: the
    /// written filings and the rejected filings.
    #[must_use]
    pub const fn selected_filings(&self) -> u64 {
        self.written_filings + self.rejected_filings
    }

    /// Drops every row, part, and count the writer holds, and starts each unit again with the split
    /// [`NotesSplit::Buckets`], under the attempt with `-b`.
    ///
    /// The parts written before stay in the store. No list file names them, so no reader reads
    /// them.
    ///
    /// # Panics
    ///
    /// Panics if the writer already has the split [`NotesSplit::Buckets`] and has written a part,
    /// because the next part would take the path of that part.
    pub fn restart_with_buckets(&mut self) {
        restart(&mut self.as_is_facts);
        restart(&mut self.filings);
        restart(&mut self.candidates);
        restart(&mut self.findings);
        restart(&mut self.member_labels);
        restart(&mut self.filing_templates);
        self.split = Some(NotesSplit::Buckets);
        self.attempt.is_bucket_split = true;
        self.as_is_facts_dropped.clear();
        self.filings_dropped.clear();
        self.written_filings = 0;
        self.rejected_filings = 0;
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
        push(&mut self.member_labels, rows.member_labels).await?;
        push(&mut self.filing_templates, rows.filing_templates).await?;
        add_dropped(&mut self.as_is_facts_dropped, &rows.counts);
        self.written_filings += 1;
        Ok(())
    }

    /// Counts a filing that the filing machine rejected. Its `counts` go to `dropped_rows` of
    /// `as_is_facts`, and its one source row of `filings`, the `sub` row or the instance, goes to
    /// `dropped_rows` of `filings`, both as [`DropReason::RejectedFiling`].
    pub fn reject_filing(&mut self, counts: &SourceCounts) {
        add_dropped(&mut self.as_is_facts_dropped, counts);
        *self
            .filings_dropped
            .entry(DropReason::RejectedFiling)
            .or_insert(0) += 1;
        self.rejected_filings += 1;
    }

    /// Adds the rows that the reader dropped before any parse: `as_is_facts` to `dropped_rows` of
    /// `as_is_facts`, and `filings` to `dropped_rows` of `filings`.
    pub fn add_reader_drops(&mut self, as_is_facts: &SourceCounts, filings: &SourceCounts) {
        add_dropped(&mut self.as_is_facts_dropped, as_is_facts);
        add_dropped(&mut self.filings_dropped, filings);
    }

    /// Writes the last part of each unit, and returns the units, in the order `as_is_facts`,
    /// `filings`, `candidates`, `findings`, `member_labels`, `filing_templates`, without the datasets
    /// that skip.
    ///
    /// `source_rows` gives the `source_rows` of `as_is_facts` and `filings`. The other datasets do
    /// not map one source row to one row, so they get no `source_rows` and no `dropped_rows`.
    ///
    /// Before it writes, the writer checks the rejected filings. The selected filings of the unit
    /// are the filings of [`Self::push_filing`] and [`Self::reject_filing`].
    ///
    /// # Errors
    ///
    /// Returns:
    /// - [`UnitWriteError::TooManyRejectedFilings`] if more than
    ///   [`REJECTED_FILINGS_MAX_PERCENT`] percent of the selected filings are rejected and at least
    ///   [`REJECTED_FILINGS_FLOOR`] are, or if every selected filing is rejected. The writer then
    ///   writes no last part.
    /// - The [`UnitWriteError`] of [`UnitWriter::finish`].
    pub async fn finish(self, source_rows: SourceRows) -> Result<Vec<WrittenUnit>, UnitWriteError> {
        let selected = self.written_filings + self.rejected_filings;
        if has_too_many_rejected(self.rejected_filings, selected) {
            return Err(UnitWriteError::TooManyRejectedFilings {
                rejected: self.rejected_filings,
                selected,
            });
        }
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
            finish(self.member_labels, Vec::new(), Vec::new()).await?,
            finish(self.filing_templates, Vec::new(), Vec::new()).await?,
        ];
        Ok(units.into_iter().flatten().collect())
    }

    /// Returns whether the current unit of the key in a dataset that does not skip has the split
    /// [`NotesSplit::Buckets`].
    fn has_current_bucket_split(&self) -> bool {
        [
            self.as_is_facts.as_ref().map(UnitWriter::current_split),
            self.filings.as_ref().map(UnitWriter::current_split),
            self.candidates.as_ref().map(UnitWriter::current_split),
            self.findings.as_ref().map(UnitWriter::current_split),
            self.member_labels.as_ref().map(UnitWriter::current_split),
            self.filing_templates
                .as_ref()
                .map(UnitWriter::current_split),
        ]
        .into_iter()
        .flatten()
        .any(|split| split == Some(NotesSplit::Buckets))
    }
}

/// Restarts the writer with the bucket split, if the dataset has one.
fn restart<R, S>(writer: &mut Option<UnitWriter<'_, R, S>>)
where
    R: ArrowRow + PartOrder + DigestRow,
    S: WriteRepository<Record = Blob>
        + ReadRepository<Key = DocumentKey, Record = Blob>
        + ListRepository<Key = DocumentKey, Filter = KeyPrefix>,
{
    if let Some(writer) = writer {
        writer.restart_with_buckets();
    }
}

/// Returns whether `rejected` of `selected` filings fail a unit: more than
/// [`REJECTED_FILINGS_MAX_PERCENT`] percent and at least [`REJECTED_FILINGS_FLOOR`], or every
/// selected filing.
const fn has_too_many_rejected(rejected: u64, selected: u64) -> bool {
    let above_share = rejected * 100 > REJECTED_FILINGS_MAX_PERCENT * selected;
    let every_filing = rejected > 0 && rejected == selected;
    (above_share && rejected >= REJECTED_FILINGS_FLOOR) || every_filing
}

/// Starts the writer of the unit of `spec` in the dataset of `R`, or returns `None` if the dataset
/// skips the unit.
fn writer<'s, R, S>(
    store: &'s S,
    spec: UnitSpec,
    snapshot: &UnitSnapshot,
) -> Option<UnitWriter<'s, R, S>>
where
    R: ArrowRow + PartOrder + DigestRow,
    S: WriteRepository<Record = Blob>
        + ReadRepository<Key = DocumentKey, Record = Blob>
        + ListRepository<Key = DocumentKey, Filter = KeyPrefix>,
{
    match UnitWriter::start_from(store, spec, snapshot) {
        UnitStart::Skipped(_) => None,
        UnitStart::Write(writer) => Some(writer),
    }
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
            ("candidates".to_owned(), 151),
            ("findings".to_owned(), 0),
            ("member_labels".to_owned(), 0),
            ("filing_templates".to_owned(), 1),
        ];

        let units = write_fixture_unit(&store).await;
        let result: Vec<(String, u64)> = units
            .into_iter()
            .map(|unit| (unit.row.dataset, unit.row.row_count))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_skip_the_unit_when_the_six_current_units_have_the_same_inputs() {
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
            "member_labels".to_owned(),
            "filing_templates".to_owned(),
        ];

        let units = writer
            .finish(SourceRows::default())
            .await
            .expect("Given a store in a temp directory, the finish should always succeed");
        let result: Vec<String> = units.into_iter().map(|unit| unit.row.dataset).collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_write_only_filing_templates_when_a_rerun_finds_the_other_five_datasets_current()
    {
        let (_root, store) = temp_store();
        let units: Vec<WrittenUnit> = write_fixture_unit(&store)
            .await
            .into_iter()
            .filter(|unit| unit.row.dataset != FilingTemplateRow::DATASET)
            .collect();
        write_task_manifest(&store, &task(Uuid::nil()), units, Timestamp::UNIX_EPOCH)
            .await
            .expect("Given units of the task, the write of the list file should always succeed");
        let rerun = spec(Uuid::from_u128(1));
        let mut writer = started(
            TransformUnitWriter::start(&store, rerun)
                .await
                .expect("Given a store in a temp directory, the start should always succeed"),
        );
        writer
            .push_filing(fixture_filing().await)
            .await
            .expect("Given one filing, the push should always succeed");

        let expected_result = vec!["filing_templates".to_owned()];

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

    #[tokio::test]
    async fn should_write_the_filing_once_when_the_writer_restarts_between_two_pushes() {
        let (_root, store) = temp_store();
        let mut writer = started(start(&store).await);
        writer
            .push_filing(fixture_filing().await)
            .await
            .expect("Given one filing, the push should always succeed");

        let expected_result = vec![
            (Some(NotesSplit::Buckets), 613),
            (Some(NotesSplit::Buckets), 1),
            (Some(NotesSplit::Buckets), 151),
            (Some(NotesSplit::Buckets), 0),
            (Some(NotesSplit::Buckets), 0),
            (Some(NotesSplit::Buckets), 1),
        ];

        writer.restart_with_buckets();
        writer
            .push_filing(fixture_filing().await)
            .await
            .expect("Given a restart that dropped the first push, the push should succeed");
        let units = writer
            .finish(SourceRows::default())
            .await
            .expect("Given a store in a temp directory, the finish should always succeed");
        let result: Vec<(Option<NotesSplit>, u64)> = units
            .into_iter()
            .map(|unit| (unit.row.split, unit.row.row_count))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_count_no_filing_when_the_writer_restarts_after_a_rejected_filing() {
        let (_root, store) = temp_store();
        let mut writer = started(start(&store).await);
        writer.reject_filing(&SourceCounts::rejected(10));

        let expected_result = 0;

        writer.restart_with_buckets();
        let result = writer.selected_filings();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_start_with_the_bucket_split_when_the_current_unit_has_the_bucket_split() {
        let (_root, store) = temp_store();
        let buckets = UnitSpec {
            split: Some(NotesSplit::Buckets),
            ..spec(Uuid::nil())
        };
        let TransformUnitStart::Write(mut writer) = TransformUnitWriter::start(&store, buckets)
            .await
            .expect("Given a store in a temp directory, the start should always succeed")
        else {
            panic!("Given an empty store, the writer should not skip");
        };
        writer
            .push_filing(fixture_filing().await)
            .await
            .expect("Given one filing, the push should always succeed");
        let units = writer
            .finish(SourceRows::default())
            .await
            .expect("Given a store in a temp directory, the finish should always succeed");
        write_task_manifest(&store, &task(Uuid::nil()), units, Timestamp::UNIX_EPOCH)
            .await
            .expect("Given units of the task, the write of the list file should always succeed");
        let rerun = UnitSpec {
            transform_version: 2,
            ..spec(Uuid::from_u128(1))
        };

        let expected_result = (
            Some(NotesSplit::Buckets),
            TaskAttempt {
                number: 0,
                is_bucket_split: true,
            },
        );

        let writer = started(
            TransformUnitWriter::start(&store, rerun)
                .await
                .expect("Given a store in a temp directory, the start should always succeed"),
        );
        let result = (writer.split(), writer.attempt());

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_drop_the_counts_of_a_rejected_filing_when_the_writer_restarts() {
        let (_root, store) = temp_store();
        let mut writer = started(start(&store).await);
        let rejected_before_the_restart = SourceCounts::rejected(10);
        let rejected_after_the_restart = SourceCounts::rejected(0);
        writer.reject_filing(&rejected_before_the_restart);
        writer.restart_with_buckets();
        writer.reject_filing(&rejected_after_the_restart);
        writer
            .push_filing(fixture_filing().await)
            .await
            .expect("Given one filing, the push should always succeed");

        let expected_result = vec![
            vec![DroppedRows {
                reason: "DuplicateRow".to_owned(),
                rows: 65,
            }],
            vec![DroppedRows {
                reason: "RejectedFiling".to_owned(),
                rows: 1,
            }],
        ];

        let units = writer
            .finish(SourceRows::default())
            .await
            .expect("Given one rejected filing of 2, the finish should always succeed");
        let result: Vec<Vec<DroppedRows>> = units
            .into_iter()
            .take(2)
            .map(|unit| unit.row.dropped_rows)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_keep_the_attempt_of_the_spec_when_the_spec_has_the_bucket_split() {
        let (_root, store) = temp_store();
        let buckets = UnitSpec {
            split: Some(NotesSplit::Buckets),
            ..spec(Uuid::nil())
        };
        let mut writer = started(
            TransformUnitWriter::start(&store, buckets.clone())
                .await
                .expect("Given a store in a temp directory, the start should always succeed"),
        );
        writer
            .push_filing(fixture_filing().await)
            .await
            .expect("Given one filing, the push should always succeed");
        let units = writer
            .finish(SourceRows::default())
            .await
            .expect("Given a store in a temp directory, the finish should always succeed");
        write_task_manifest(&store, &task(Uuid::nil()), units, Timestamp::UNIX_EPOCH)
            .await
            .expect("Given units of the task, the write of the list file should always succeed");
        let rerun = UnitSpec {
            transform_version: 2,
            ..buckets
        };

        let expected_result = (Some(NotesSplit::Buckets), ATTEMPT);

        let writer = started(
            TransformUnitWriter::start(&store, rerun)
                .await
                .expect("Given a store in a temp directory, the start should always succeed"),
        );
        let result = (writer.split(), writer.attempt());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_unit_when_1_of_20_filings_is_rejected() {
        let (rejected, selected) = (1, 20);

        let expected_result = false;

        let result = has_too_many_rejected(rejected, selected);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_the_unit_when_6_of_100_filings_are_rejected() {
        let (rejected, selected) = (6, 100);

        let expected_result = true;

        let result = has_too_many_rejected(rejected, selected);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_unit_when_5_of_100_filings_are_rejected() {
        let (rejected, selected) = (5, 100);

        let expected_result = false;

        let result = has_too_many_rejected(rejected, selected);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_unit_when_2_of_10_filings_are_rejected() {
        let (rejected, selected) = (2, 10);

        let expected_result = false;

        let result = has_too_many_rejected(rejected, selected);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_the_unit_when_both_of_2_filings_are_rejected() {
        let (rejected, selected) = (2, 2);

        let expected_result = true;

        let result = has_too_many_rejected(rejected, selected);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_unit_when_the_unit_has_no_filing() {
        let (rejected, selected) = (0, 0);

        let expected_result = false;

        let result = has_too_many_rejected(rejected, selected);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_count_a_rejected_filing_in_the_dropped_rows_of_both_datasets() {
        let (_root, store) = temp_store();
        let mut writer = started(start(&store).await);
        writer
            .push_filing(fixture_filing().await)
            .await
            .expect("Given one filing, the push should always succeed");
        let rejected = SourceCounts::rejected(10);

        let expected_result = vec![
            vec![
                DroppedRows {
                    reason: "DuplicateRow".to_owned(),
                    rows: 65,
                },
                DroppedRows {
                    reason: "RejectedFiling".to_owned(),
                    rows: 10,
                },
            ],
            vec![DroppedRows {
                reason: "RejectedFiling".to_owned(),
                rows: 1,
            }],
        ];

        writer.reject_filing(&rejected);
        let units = writer
            .finish(SourceRows::default())
            .await
            .expect("Given one rejected filing of 2, the finish should always succeed");
        let result: Vec<Vec<DroppedRows>> = units
            .into_iter()
            .take(2)
            .map(|unit| unit.row.dropped_rows)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_too_many_rejected_filings_when_every_filing_is_rejected() {
        let (_root, store) = temp_store();
        let mut writer = started(start(&store).await);
        writer.reject_filing(&SourceCounts::rejected(10));
        writer.reject_filing(&SourceCounts::rejected(0));

        let expected_result = Err(UnitWriteError::TooManyRejectedFilings {
            rejected: 2,
            selected: 2,
        });

        let result = writer.finish(SourceRows::default()).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_write_no_part_when_too_many_filings_are_rejected() {
        let (root, store) = temp_store();
        let mut writer = started(start(&store).await);
        writer
            .push_filing(fixture_filing().await)
            .await
            .expect("Given one filing, the push should always succeed");
        for _ in 0..3 {
            writer.reject_filing(&SourceCounts::rejected(10));
        }
        // The test checks the files after the error, not the error.
        let _ = writer.finish(SourceRows::default()).await;

        let expected_result = 0;

        let result = std::fs::read_dir(root.path())
            .expect("Given a temp directory, the read of its entries should always succeed")
            .count();

        assert_eq!(result, expected_result);
    }
}

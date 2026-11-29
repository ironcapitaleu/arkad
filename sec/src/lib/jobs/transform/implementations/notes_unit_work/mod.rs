//! # Notes Unit Work
//!
//! Provides [`NotesUnitWork`], the [`UnitWork`] of a transform task whose unit is one Notes file.
//!
//! The work reads the Notes file of the period of the unit key from the raw store, writes the four
//! units of the key through the [`TransformUnitWriter`], and then writes the list file of the task.
//!
//! ## Modules
//!
//! - [`error`]: The [`NotesUnitError`] of a unit that the work neither wrote nor skipped.

use std::num::NonZeroUsize;

use async_trait::async_trait;
use jiff::Timestamp;
use storage::implementations::repository::filesystem::{Document, DocumentKey, KeyPrefix};
use storage::implementations::repository::write_once::Blob;
use storage::{ListRepository, ReadRepository, WriteRepository};

use crate::datasets::implementations::{NotesSplit, UnitInput, UnitKind};
use crate::datasets::{
    SourceKind, TaskLocation, TransformUnitStart, TransformUnitWriter, UnitSpec,
    write_task_manifest,
};
use crate::implementations::states::extract::store_notes_archive::notes_key;
use crate::jobs::transform::{PlannedUnit, UnitOutcome, UnitWork, write_notes_filings};
use crate::shared::filing_context::FilingContext;
use crate::shared::notes_archive::NotesArchive;
use crate::shared::notes_period::NotesPeriod;
use crate::shared::raw_document::RawDocument;
use crate::shared::raw_source::RawNotesArchive;
use crate::shared::source_document::SourceDocument;

pub mod error;

pub use error::NotesUnitError;

/// The [`UnitWork`] of a Notes unit: it reads the Notes file of the unit from the raw store, and
/// writes the units of its key to the dataset store.
#[derive(Debug, Clone, Copy)]
pub struct NotesUnitWork<'s, R, S> {
    /// The raw store that holds the Notes files.
    pub raw_store: &'s R,
    /// The store of the datasets.
    pub datasets: &'s S,
    /// The context of the filing machine. Its `transform_version` and `execution_id` also name the
    /// units.
    pub context: FilingContext,
    /// The task attempt that the list file names.
    pub task: TaskLocation,
    /// The number of filing workers.
    pub workers: NonZeroUsize,
}

#[async_trait]
impl<R, S> UnitWork for NotesUnitWork<'_, R, S>
where
    R: ReadRepository<Key = DocumentKey, Record = RawDocument<RawNotesArchive>>,
    S: WriteRepository<Record = Blob>
        + ReadRepository<Key = DocumentKey, Record = Blob>
        + ListRepository<Key = DocumentKey, Filter = KeyPrefix>,
{
    type Error = NotesUnitError;

    /// Writes the four units of the Notes file of `unit`, and then the list file of the task.
    ///
    /// The unit has one input, the Notes file, with its key, SHA-256, requested URL, and time of
    /// storage. Its ingestion mode is the one of the Notes file.
    ///
    /// # Errors
    ///
    /// Returns:
    /// - [`NotesUnitError::InvalidUnitKey`] if the unit key names no Notes period.
    /// - [`NotesUnitError::FailedNotesFileRead`] if the raw store fails to read the Notes file.
    /// - [`NotesUnitError::MissingNotesFile`] if the raw store holds no Notes file of the period.
    /// - [`NotesUnitError::FailedArchiveOpen`] if the Notes file fails a container check.
    /// - [`NotesUnitError::FailedPipeline`] if a filing does not reach the writer.
    /// - [`NotesUnitError::FailedUnitWrite`] if the writer does not start or finish the units, or
    ///   does not write the list file.
    async fn write_unit(&self, unit: &PlannedUnit) -> Result<UnitOutcome, NotesUnitError> {
        let period =
            NotesPeriod::new(&unit.unit_key).map_err(|source| NotesUnitError::InvalidUnitKey {
                unit_key: unit.unit_key.clone(),
                source,
            })?;
        let key = notes_key(period);
        let key_text = key.as_path().display().to_string();
        let document = self
            .raw_store
            .get(key.clone())
            .await
            .map_err(|source| NotesUnitError::FailedNotesFileRead {
                key: key_text.clone(),
                source,
            })?
            .ok_or_else(|| NotesUnitError::MissingNotesFile {
                key: key_text.clone(),
            })?;
        let metadata = document.metadata();
        let source = SourceDocument {
            kind: SourceKind::Notes,
            key,
            sha256: metadata.sha256().clone(),
            ingestion_mode: metadata.ingestion_mode(),
        };
        let spec = UnitSpec {
            source: Some(SourceKind::Notes),
            unit_kind: UnitKind::NotesFile,
            unit_key: unit.unit_key.clone(),
            inputs: vec![UnitInput {
                key: key_text,
                sha256: metadata.sha256().clone(),
                requested_url: Some(metadata.context().requested_url.to_string()),
                produced_at: Some(metadata.produced_at()),
            }],
            transform_version: self.context.transform_version,
            split: Some(NotesSplit::Stream),
            computed_at: None,
            run_tasks: None,
            execution_id: self.task.execution_id,
            attempt: self.task.attempt,
            ingestion_mode: metadata.ingestion_mode(),
        };
        let mut writer = match TransformUnitWriter::start(self.datasets, spec)
            .await
            .map_err(NotesUnitError::FailedUnitWrite)?
        {
            TransformUnitStart::Skipped => return Ok(UnitOutcome::Skipped),
            TransformUnitStart::Write(writer) => writer,
        };
        let archive = NotesArchive::open(&document.into_bytes())
            .map_err(NotesUnitError::FailedArchiveOpen)?;
        let source_rows =
            write_notes_filings(archive, source, self.context, self.workers, &mut writer)
                .await
                .map_err(NotesUnitError::FailedPipeline)?;
        let units = writer
            .finish(source_rows)
            .await
            .map_err(NotesUnitError::FailedUnitWrite)?;
        write_task_manifest(self.datasets, &self.task, units, Timestamp::now())
            .await
            .map_err(NotesUnitError::FailedUnitWrite)?;
        Ok(UnitOutcome::Written)
    }
}

#[cfg(test)]
mod tests {
    use bytes::Bytes;
    use pretty_assertions::assert_eq;
    use storage::implementations::repository::filesystem::{FilesystemRepository, Read};
    use storage::implementations::repository::write_once::WriteOnceFilesystemRepository;
    use storage::shared::Sha256Digest;
    use tempfile::TempDir;

    use super::*;
    use crate::datasets::{ArrowRow, AsIsFactRow, TaskAttempt, current_units};
    use crate::tests::fixtures::sample_filing_context::us_gaap_context;
    use crate::tests::fixtures::sample_notes_archive::{NotesZipBuilder, fixture_filing_members};
    use crate::tests::fixtures::sample_raw_store::{SAMPLE_REQUESTED_URL, store_raw_file};

    const WORKERS: NonZeroUsize =
        NonZeroUsize::new(2).expect("Given the literal two, the value should never be zero");

    struct Stores {
        _raw_root: TempDir,
        _dataset_root: TempDir,
        raw_store: FilesystemRepository<Read, RawDocument<RawNotesArchive>>,
        datasets: WriteOnceFilesystemRepository,
    }

    fn temp_dir() -> TempDir {
        TempDir::new()
            .expect("Given a writable system temp directory, creating a directory should succeed")
    }

    /// Returns stores whose raw store holds the fixture filing as the Notes file of `2025q3`.
    async fn stores() -> (Stores, Bytes) {
        let raw_root = temp_dir();
        let dataset_root = temp_dir();
        let bytes = Bytes::from(NotesZipBuilder::with_members(fixture_filing_members()).build());
        let key = notes_key(
            NotesPeriod::new("2025q3")
                .expect("Given a hardcoded valid period, parsing should always succeed"),
        );
        store_raw_file::<RawNotesArchive>(raw_root.path(), key, &bytes).await;
        let stores = Stores {
            raw_store: FilesystemRepository::builder()
                .reader()
                .document_type::<RawDocument<RawNotesArchive>>()
                .root(raw_root.path())
                .build(),
            datasets: WriteOnceFilesystemRepository::new(dataset_root.path()),
            _raw_root: raw_root,
            _dataset_root: dataset_root,
        };
        (stores, bytes)
    }

    fn work(
        stores: &Stores,
    ) -> NotesUnitWork<
        '_,
        FilesystemRepository<Read, RawDocument<RawNotesArchive>>,
        WriteOnceFilesystemRepository,
    > {
        NotesUnitWork {
            raw_store: &stores.raw_store,
            datasets: &stores.datasets,
            context: us_gaap_context(),
            task: TaskLocation {
                execution_id: us_gaap_context().execution_id,
                task_index: 0,
                attempt: TaskAttempt {
                    number: 0,
                    is_bucket_split: false,
                },
            },
            workers: WORKERS,
        }
    }

    fn unit(unit_key: &str) -> PlannedUnit {
        PlannedUnit {
            unit_key: unit_key.to_owned(),
            size_in_bytes: 0,
        }
    }

    #[tokio::test]
    async fn should_write_the_unit_when_the_datasets_hold_no_unit_of_the_key() {
        let (stores, _) = stores().await;
        let unit = unit("2025q3");

        let expected_result = Ok(UnitOutcome::Written);

        let result = work(&stores).write_unit(&unit).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_skip_the_unit_when_the_task_runs_twice() {
        let (stores, _) = stores().await;
        let unit = unit("2025q3");
        work(&stores)
            .write_unit(&unit)
            .await
            .expect("Given a stored Notes file, the first write should always succeed");

        let expected_result = Ok(UnitOutcome::Skipped);

        let result = work(&stores).write_unit(&unit).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_name_the_notes_file_as_the_input_of_the_written_unit() {
        let (stores, bytes) = stores().await;
        let unit = unit("2025q3");
        work(&stores)
            .write_unit(&unit)
            .await
            .expect("Given a stored Notes file, the write should always succeed");

        let expected_result = vec![UnitInput {
            key: "sec/notes/2025q3_notes.zip".to_owned(),
            sha256: Sha256Digest::of(&bytes),
            requested_url: Some(SAMPLE_REQUESTED_URL.to_owned()),
            produced_at: Some(Timestamp::UNIX_EPOCH),
        }];

        let units = current_units(
            &stores.datasets,
            AsIsFactRow::DATASET,
            Some(SourceKind::Notes),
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

    #[tokio::test]
    async fn should_return_missing_notes_file_when_the_raw_store_holds_no_file_of_the_period() {
        let (stores, _) = stores().await;
        let unit = unit("2025q2");

        let expected_result = Err(NotesUnitError::MissingNotesFile {
            key: "sec/notes/2025q2_notes.zip".to_owned(),
        });

        let result = work(&stores).write_unit(&unit).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_invalid_unit_key_when_the_unit_key_names_no_period() {
        let (stores, _) = stores().await;
        let unit = unit("2025-10-27");

        let expected_result = true;

        // Compares only the variant: the inner error names the parse rule of the period.
        let result = matches!(
            work(&stores).write_unit(&unit).await,
            Err(NotesUnitError::InvalidUnitKey { .. })
        );

        assert_eq!(result, expected_result);
    }
}

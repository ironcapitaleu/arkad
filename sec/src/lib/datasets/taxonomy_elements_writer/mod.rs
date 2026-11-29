//! # Taxonomy Elements Writer
//!
//! Provides [`write_taxonomy_elements()`], which writes the `taxonomy_elements` unit of one
//! taxonomy release, and [`taxonomy_element_rows()`], the rows of that unit.
//!
//! The unit has the unit kind `release` and the key of [`release_unit_key()`], for example
//! `us-gaap-2026`. It has two inputs:
//!
//! - The vendored release: the release ID as the key, and the release checksum as the SHA-256.
//! - The removed elements: `<release ID>/removed` as the key, and the SHA-256 over the byte form
//!   of their rows. The release checksum does not cover the table of the removed elements.
//!
//! So a new checksum or a new table of removed elements writes a new unit, and a rerun with the
//! same inputs skips it.

use std::str::FromStr;

use jiff::Timestamp;
use storage::implementations::repository::filesystem::{DocumentKey, IngestionMode, KeyPrefix};
use storage::implementations::repository::write_once::Blob;
use storage::shared::Sha256Digest;
use storage::{ListRepository, ReadRepository, WriteRepository};
use uuid::Uuid;
use xbrl::core::release::{TaxonomyRelease, TaxonomyReleaseId};
use xbrl::core::taxonomy::removed::RemovedElements;

use crate::datasets::implementations::{UnitInput, UnitKind};
use crate::datasets::{
    RunColumns, TaskLocation, TaxonomyElementRow, UnitSpec, UnitStart, UnitWriteError, UnitWriter,
    write_task_manifest,
};
use crate::shared::row_digest::{ByteForm, DigestRow};
use crate::shared::transform_version::TRANSFORM_VERSION;

/// The result of [`write_taxonomy_elements()`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaxonomyElementsWrite {
    /// The current unit of the release has the same checksum and `transform_version`.
    Skipped {
        /// The run that wrote the current unit.
        current_execution_id: Uuid,
    },
    /// The task wrote the unit and its list file.
    Written {
        /// The rows of the unit.
        row_count: u64,
    },
}

/// Writes the `taxonomy_elements` unit of the release of `taxonomy`, and then its list file.
///
/// The unit holds the rows of [`taxonomy_element_rows()`] in one digest group. `now` is the
/// `loaded_at` of each row, and the earliest `written_at` of the unit.
///
/// # Errors
///
/// Returns the [`UnitWriteError`] of [`UnitWriter`] or of [`write_task_manifest()`].
pub async fn write_taxonomy_elements<T, S>(
    store: &S,
    taxonomy: &T,
    task: &TaskLocation,
    ingestion_mode: IngestionMode,
    now: Timestamp,
) -> Result<TaxonomyElementsWrite, UnitWriteError>
where
    T: RemovedElements,
    S: WriteRepository<Record = Blob>
        + ReadRepository<Key = DocumentKey, Record = Blob>
        + ListRepository<Key = DocumentKey, Filter = KeyPrefix>,
{
    let release = taxonomy.release();
    let run = RunColumns {
        transform_version: TRANSFORM_VERSION,
        execution_id: task.execution_id,
        loaded_at: now,
    };
    let rows = taxonomy_element_rows(taxonomy, run);
    let spec = UnitSpec {
        source: None,
        unit_kind: UnitKind::Release,
        unit_key: release_unit_key(&release.id),
        inputs: vec![
            release_input(release),
            removed_input(&release.id, &rows[taxonomy.elements().len()..]),
        ],
        transform_version: TRANSFORM_VERSION,
        split: None,
        computed_at: None,
        run_tasks: None,
        execution_id: task.execution_id,
        attempt: task.attempt,
        ingestion_mode,
    };
    let mut writer = match UnitWriter::start(store, spec).await? {
        UnitStart::Skipped(current) => {
            return Ok(TaxonomyElementsWrite::Skipped {
                current_execution_id: current.execution_id,
            });
        }
        UnitStart::Write(writer) => writer,
    };
    writer.push_groups(rows).await?;
    let unit = writer.finish(Vec::new(), Vec::new()).await?;
    let row_count = unit.row.row_count;
    write_task_manifest(store, task, vec![unit], now).await?;
    Ok(TaxonomyElementsWrite::Written { row_count })
}

/// Returns the input of the vendored release: the release ID with the release checksum.
fn release_input(release: &TaxonomyRelease) -> UnitInput {
    UnitInput {
        key: release.id.as_str().to_owned(),
        sha256: Sha256Digest::from_str(&release.checksum.to_string()).expect(
            "Given the 64 lowercase hex digits that `Sha256` prints, the parse should always succeed",
        ),
        requested_url: None,
        produced_at: None,
    }
}

/// Returns the input of the removed elements of the release `id`: the SHA-256 over the byte form
/// of `removed_rows`, the rows that [`taxonomy_element_rows()`] puts after the elements of the
/// release.
fn removed_input(id: &TaxonomyReleaseId, removed_rows: &[TaxonomyElementRow]) -> UnitInput {
    let mut byte_form = ByteForm::new();
    for row in removed_rows {
        row.write_row(&mut byte_form);
    }
    UnitInput {
        key: format!("{}/removed", id.as_str()),
        sha256: Sha256Digest::of(byte_form.as_bytes()),
        requested_url: None,
        produced_at: None,
    }
}

/// Returns the unit key of the release `id`: the release ID with each `/` replaced by `-`.
///
/// A unit key is one folder name of the path of a part, so it holds no `/`.
///
/// # Examples
///
/// ```rust
/// use sec::datasets::release_unit_key;
/// use xbrl::core::release::TaxonomyReleaseId;
///
/// let id = TaxonomyReleaseId::new("us-gaap/2026")
///     .expect("Given a hardcoded valid release ID, the creation should always succeed");
///
/// let expected_result = "us-gaap-2026";
///
/// let result = release_unit_key(&id);
///
/// assert_eq!(result, expected_result);
/// ```
#[must_use]
pub fn release_unit_key(id: &TaxonomyReleaseId) -> String {
    id.as_str().replace('/', "-")
}

/// Returns the rows of the release of `taxonomy`: one per element of the release, then one per
/// removed element.
///
/// An element of the release has no `retired_in`. A removed element takes its `deprecated_in`.
#[must_use]
pub fn taxonomy_element_rows<T: RemovedElements>(
    taxonomy: &T,
    run: RunColumns,
) -> Vec<TaxonomyElementRow> {
    let release = taxonomy.release();
    let row = |element, retired_in| TaxonomyElementRow {
        release: release.clone(),
        element,
        retired_in,
        run,
    };
    let current = taxonomy
        .elements()
        .iter()
        .map(|element| row(element.clone(), None));
    let removed = taxonomy
        .removed_elements()
        .iter()
        .map(|removed| row(removed.reference.clone(), removed.deprecated_in.clone()));
    current.chain(removed).collect()
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use storage::implementations::repository::write_once::WriteOnceFilesystemRepository;
    use tempfile::TempDir;
    use xbrl::core::concept::ConceptName;
    use xbrl::core::taxonomy::Taxonomy;
    use xbrl::core::taxonomy::family::FamilyDeclaration;
    use xbrl::core::taxonomy::reference::{CalculationTree, ConceptAliases, ElementReference};
    use xbrl::core::taxonomy::removed::RemovedElement;
    use xbrl::us_gaap::UsGaap;

    use super::*;
    use crate::datasets::{
        ArrowRow, RowFilter, TaskAttempt, UnitManifestRow, current_units, read_rows,
    };

    /// The rows of the `us-gaap/2026` release: the elements of the release and the removed elements.
    const ROW_COUNT: u64 = 24_634;

    fn time(text: &str) -> Timestamp {
        text.parse()
            .expect("Given a valid RFC 3339 text, the time should always parse")
    }

    fn task(execution: u128) -> TaskLocation {
        TaskLocation {
            execution_id: Uuid::from_u128(execution),
            task_index: 0,
            attempt: TaskAttempt {
                number: 0,
                is_bucket_split: false,
            },
        }
    }

    fn store() -> (TempDir, WriteOnceFilesystemRepository) {
        let directory = tempfile::tempdir()
            .expect("Given a writable temporary folder, the creation should always succeed");
        let store = WriteOnceFilesystemRepository::new(directory.path());
        (directory, store)
    }

    async fn write(
        store: &WriteOnceFilesystemRepository,
        execution: u128,
    ) -> TaxonomyElementsWrite {
        write_taxonomy_elements(
            store,
            &UsGaap::new(),
            &task(execution),
            IngestionMode::Backfill,
            time("2026-11-29T12:00:00Z"),
        )
        .await
        .expect(
            "Given an empty store or a store this writer filled, the write should always succeed",
        )
    }

    /// `UsGaap` without its last removed element: the same release with another table of removed
    /// elements.
    struct WithoutLastRemoved {
        taxonomy: UsGaap,
        removed: Vec<RemovedElement>,
    }

    impl WithoutLastRemoved {
        fn new() -> Self {
            let taxonomy = UsGaap::new();
            let mut removed = taxonomy.removed_elements().to_vec();
            removed.pop();
            Self { taxonomy, removed }
        }
    }

    impl Taxonomy for WithoutLastRemoved {
        fn release(&self) -> &TaxonomyRelease {
            self.taxonomy.release()
        }

        fn families(&self) -> &[FamilyDeclaration] {
            self.taxonomy.families()
        }

        fn aliases(&self) -> &[ConceptAliases] {
            self.taxonomy.aliases()
        }

        fn calculation_tree(&self) -> &CalculationTree {
            self.taxonomy.calculation_tree()
        }

        fn element(&self, concept: &ConceptName) -> Option<&ElementReference> {
            self.taxonomy.element(concept)
        }

        fn elements(&self) -> &[ElementReference] {
            self.taxonomy.elements()
        }
    }

    impl RemovedElements for WithoutLastRemoved {
        fn removed_element(&self, concept: &ConceptName) -> Option<&RemovedElement> {
            self.removed
                .iter()
                .find(|removed| removed.reference.concept == *concept)
        }

        fn removed_elements(&self) -> &[RemovedElement] {
            &self.removed
        }
    }

    /// Returns the current unit of `us-gaap-2026`.
    async fn current_unit(store: &WriteOnceFilesystemRepository) -> UnitManifestRow {
        current_units(store, TaxonomyElementRow::DATASET, None)
            .await
            .expect("Given list files that the writer wrote, the read should always succeed")
            .remove(&(UnitKind::Release, "us-gaap-2026".to_owned()))
            .expect("Given a written unit of the release, the key should always have a unit")
    }

    /// Writes the unit of `us-gaap/2026` once, and reads its rows back.
    async fn written_rows() -> Vec<TaxonomyElementRow> {
        let (_directory, store) = store();
        write(&store, 1).await;
        let unit = current_unit(&store).await;
        read_rows(&store, &unit, &RowFilter::All)
            .await
            .expect("Given parts that the writer wrote, the read should always succeed")
    }

    /// Returns the row of the `us-gaap` element `name`.
    fn row_of<'a>(rows: &'a [TaxonomyElementRow], name: &str) -> &'a TaxonomyElementRow {
        rows.iter()
            .find(|row| row.element.concept.local_name() == name)
            .expect("Given an element of the fixture release, its row should always exist")
    }

    fn release_id(text: &str) -> TaxonomyReleaseId {
        TaxonomyReleaseId::new(text)
            .expect("Given a hardcoded valid release ID, the creation should always succeed")
    }

    #[tokio::test]
    async fn should_read_back_every_row_of_the_release_when_the_unit_is_written() {
        let (_directory, store) = store();
        write(&store, 1).await;

        let expected_result = ROW_COUNT;

        let unit = current_unit(&store).await;
        let result = read_rows::<TaxonomyElementRow, _>(&store, &unit, &RowFilter::All)
            .await
            .expect("Given parts that the writer wrote, the read should always succeed")
            .len() as u64;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_set_retired_in_on_6148_rows_for_us_gaap_2026() {
        let rows = written_rows().await;

        let expected_result = 6_148;

        let result = rows.iter().filter(|row| row.retired_in.is_some()).count();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_set_defined_in_on_6628_rows_for_us_gaap_2026() {
        let rows = written_rows().await;

        let expected_result = 6_628;

        let result = rows
            .iter()
            .filter(|row| row.element.release != row.release.id)
            .count();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_leave_defined_in_and_retired_in_empty_for_an_element_of_the_release() {
        let rows = written_rows().await;

        let expected_result = (release_id("us-gaap/2026"), None);

        let row = row_of(&rows, "Revenues");
        let result = (row.element.release.clone(), row.retired_in.clone());

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_set_defined_in_and_retired_in_for_a_removed_element() {
        let rows = written_rows().await;

        let expected_result = (release_id("us-gaap/2020"), Some(release_id("us-gaap/2018")));

        let row = row_of(&rows, "SalesRevenueNet");
        let result = (row.element.release.clone(), row.retired_in.clone());

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_skip_the_unit_when_a_rerun_writes_the_same_release() {
        let (_directory, store) = store();
        write(&store, 1).await;

        let expected_result = TaxonomyElementsWrite::Skipped {
            current_execution_id: Uuid::from_u128(1),
        };

        let result = write(&store, 2).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_write_the_unit_again_when_only_the_removed_elements_change() {
        let (_directory, store) = store();
        write(&store, 1).await;
        let taxonomy = WithoutLastRemoved::new();

        // The rows of the release, less the one removed element that the fake leaves out.
        let expected_result = TaxonomyElementsWrite::Written { row_count: 24_633 };

        let result = write_taxonomy_elements(
            &store,
            &taxonomy,
            &task(2),
            IngestionMode::Backfill,
            time("2026-11-29T13:00:00Z"),
        )
        .await
        .expect("Given a store this writer filled, the write should always succeed");

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_add_a_release_unit_without_source_to_unit_manifests() {
        let (_directory, store) = store();
        write(&store, 1).await;

        let expected_result = (
            None,
            UnitKind::Release,
            "us-gaap-2026".to_owned(),
            ROW_COUNT,
        );

        let unit = current_unit(&store).await;
        let result = (unit.source, unit.unit_kind, unit.unit_key, unit.row_count);

        assert_eq!(result, expected_result);
    }
}

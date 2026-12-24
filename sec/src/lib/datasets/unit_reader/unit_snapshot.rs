//! # Unit Snapshot
//!
//! Provides the [`UnitSnapshot`], the current units of several datasets from one read of the list
//! files, and [`read_unit_snapshot()`], which reads it.

use std::collections::BTreeMap;

use storage::implementations::repository::filesystem::{DocumentKey, KeyPrefix};
use storage::implementations::repository::write_once::Blob;
use storage::{ListRepository, ReadRepository};

use super::{CurrentUnits, for_each_manifest_row, keep_latest};
use crate::datasets::implementations::UnitKind;
use crate::datasets::{SourceKind, UnitManifestRow, UnitReadError};

/// The current units that one read of the list files kept, per dataset and source.
///
/// A task that needs units of several datasets reads one snapshot, not the list files once per
/// dataset.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UnitSnapshot(BTreeMap<(String, Option<SourceKind>), CurrentUnits>);

impl UnitSnapshot {
    /// Returns the kept current units of the dataset and the source, or `None` if there is none.
    #[must_use]
    pub fn units(&self, dataset: &str, source: Option<SourceKind>) -> Option<&CurrentUnits> {
        self.0.get(&(dataset.to_owned(), source))
    }

    /// Returns the kept current unit of the key in the dataset, or `None` if there is none.
    #[must_use]
    pub fn unit(
        &self,
        dataset: &str,
        source: Option<SourceKind>,
        unit_kind: UnitKind,
        unit_key: &str,
    ) -> Option<&UnitManifestRow> {
        self.units(dataset, source)?
            .get(&(unit_kind, unit_key.to_owned()))
    }

    /// Keeps the row if it has the latest `written_at` of its dataset, source, unit kind,
    /// and `unit_key`.
    pub(super) fn keep(&mut self, row: UnitManifestRow) {
        let units = self.0.entry((row.dataset.clone(), row.source)).or_default();
        keep_latest(units, (row.unit_kind, row.unit_key.clone()), row);
    }
}

/// Reads every list file once, and returns the current units among the rows that `keep` accepts.
///
/// Per dataset, source, unit kind, and `unit_key`, the current unit is the row with the latest
/// `written_at`, as in [`current_units()`](super::current_units()). So `keep` must decide by these
/// four fields only. Otherwise it can drop the latest row of a key and keep an older one.
///
/// # Errors
///
/// Returns the errors of [`current_units()`](super::current_units()).
///
/// # Examples
///
/// ```rust
/// use sec::datasets::{SourceKind, read_unit_snapshot};
/// use storage::implementations::repository::write_once::WriteOnceFilesystemRepository;
///
/// let directory = tempfile::tempdir()
///     .expect("Given a writable temporary folder, the creation should always succeed");
/// let store = WriteOnceFilesystemRepository::new(directory.path());
///
/// let expected_result = None;
///
/// let runtime = tokio::runtime::Runtime::new()
///     .expect("Given a fresh process, the creation of a runtime should always succeed");
/// let snapshot = runtime
///     .block_on(read_unit_snapshot(&store, |row| row.unit_key == "2024q1"))
///     .expect("Given an empty store, the read should always succeed");
/// let result = snapshot.units("filings", Some(SourceKind::Notes));
///
/// assert_eq!(result, expected_result);
/// ```
pub async fn read_unit_snapshot<S, F>(store: &S, keep: F) -> Result<UnitSnapshot, UnitReadError>
where
    S: ReadRepository<Key = DocumentKey, Record = Blob>
        + ListRepository<Key = DocumentKey, Filter = KeyPrefix>,
    F: Fn(&UnitManifestRow) -> bool + Send + Sync,
{
    let mut snapshot = UnitSnapshot::default();
    for_each_manifest_row(store, |row| {
        if keep(&row) {
            snapshot.keep(row);
        }
    })
    .await?;
    Ok(snapshot)
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use uuid::Uuid;

    use super::super::fixtures::{DATASET, notes_unit, store, write_units};
    use super::*;

    const OTHER: &str = "other_rows";

    fn unit_of(dataset: &str, unit_key: &str, execution: u128) -> UnitManifestRow {
        UnitManifestRow {
            dataset: dataset.to_owned(),
            ..notes_unit(unit_key, execution)
        }
    }

    /// Returns the execution of the current unit of `2024q1` in the dataset.
    fn execution(snapshot: &UnitSnapshot, dataset: &str) -> Option<Uuid> {
        snapshot
            .unit(
                dataset,
                Some(SourceKind::Notes),
                UnitKind::NotesFile,
                "2024q1",
            )
            .map(|unit| unit.execution_id)
    }

    #[tokio::test]
    async fn should_return_the_latest_unit_of_each_dataset_when_two_datasets_hold_the_key() {
        let (_directory, store) = store();
        let both = vec![unit_of(DATASET, "2024q1", 1), unit_of(OTHER, "2024q1", 1)];
        write_units(&store, 0, 0, both, "2026-11-28T12:00:00Z").await;
        let later = vec![unit_of(OTHER, "2024q1", 2)];
        write_units(&store, 0, 0, later, "2026-11-29T12:00:00Z").await;

        let expected_result = (Some(Uuid::from_u128(1)), Some(Uuid::from_u128(2)));

        let snapshot = read_unit_snapshot(&store, |_| true)
            .await
            .expect("Given valid list files, the read should always succeed");
        let result = (execution(&snapshot, DATASET), execution(&snapshot, OTHER));

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_leave_out_a_unit_when_the_filter_rejects_its_row() {
        let (_directory, store) = store();
        let units = vec![unit_of(DATASET, "2024q1", 1), unit_of(DATASET, "2024q2", 1)];
        write_units(&store, 0, 0, units, "2026-11-28T12:00:00Z").await;

        let expected_result = None;

        let snapshot = read_unit_snapshot(&store, |row| row.unit_key == "2024q2")
            .await
            .expect("Given valid list files, the read should always succeed");
        let result = execution(&snapshot, DATASET);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_no_units_when_the_source_of_the_units_is_another_one() {
        let (_directory, store) = store();
        let units = vec![unit_of(DATASET, "2024q1", 1)];
        write_units(&store, 0, 0, units, "2026-11-28T12:00:00Z").await;

        let expected_result = None;

        let snapshot = read_unit_snapshot(&store, |_| true)
            .await
            .expect("Given valid list files, the read should always succeed");
        let result = snapshot.units(DATASET, Some(SourceKind::Instance));

        assert_eq!(result, expected_result);
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}

    #[test]
    const fn should_implement_auto_traits_for_unit_snapshot() {
        implements_auto_traits::<UnitSnapshot>();
    }
}

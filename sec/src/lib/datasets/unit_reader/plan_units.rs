//! # Plan Units
//!
//! Provides the [`PlanUnits`], the units that the plan of a series run needs, and
//! [`read_plan_units()`], which takes them from one read of the list files.

use std::collections::BTreeMap;

use storage::implementations::repository::filesystem::{DocumentKey, KeyPrefix};
use storage::implementations::repository::write_once::Blob;
use storage::{ListRepository, ReadRepository};

use super::{CurrentUnits, SeriesRuns, UnitSnapshot, for_each_manifest_row};
use crate::datasets::{SourceKind, UnitManifestRow, UnitReadError};

/// The units that one read of the list files kept for the plan of a series run, each with no
/// `inputs`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlanUnits {
    current: UnitSnapshot,
    /// The units of [`series_units()`](super::series_units()), per dataset.
    series: BTreeMap<String, Vec<UnitManifestRow>>,
}

impl PlanUnits {
    /// Returns the kept current units of the dataset and the source, or `None` if there is none.
    #[must_use]
    pub fn current_units(
        &self,
        dataset: &str,
        source: Option<SourceKind>,
    ) -> Option<&CurrentUnits> {
        self.current.units(dataset, source)
    }

    /// Returns the units of the series runs of the dataset that a read of its current rows takes,
    /// as [`series_units()`](super::series_units()) does.
    #[must_use]
    pub fn series_units(&self, dataset: &str) -> &[UnitManifestRow] {
        self.series.get(dataset).map_or(&[], Vec::as_slice)
    }
}

/// Reads every list file once, and returns the units of the series runs of every dataset, and the
/// current units among the rows that `keep` accepts.
///
/// `keep` works as in [`read_unit_snapshot()`](super::read_unit_snapshot()), so it must decide by
/// the dataset, the source, the unit kind, and the `unit_key` only. It does not filter the units
/// of the series runs.
///
/// The read empties the `inputs` of each row. The `inputs` of a series unit name every part that
/// its task read, so the rows of many series runs take tens of MiB.
///
/// # Errors
///
/// Returns the errors of [`current_units()`](super::current_units()).
///
/// # Examples
///
/// ```rust
/// use sec::datasets::read_plan_units;
/// use storage::implementations::repository::write_once::WriteOnceFilesystemRepository;
///
/// let directory = tempfile::tempdir()
///     .expect("Given a writable temporary folder, the creation should always succeed");
/// let store = WriteOnceFilesystemRepository::new(directory.path());
///
/// let expected_result = 0;
///
/// let runtime = tokio::runtime::Runtime::new()
///     .expect("Given a fresh process, the creation of a runtime should always succeed");
/// let units = runtime
///     .block_on(read_plan_units(&store, |row| row.source.is_none()))
///     .expect("Given an empty store, the read should always succeed");
/// let result = units.series_units("standardized_facts").len();
///
/// assert_eq!(result, expected_result);
/// ```
pub async fn read_plan_units<S, F>(store: &S, keep: F) -> Result<PlanUnits, UnitReadError>
where
    S: ReadRepository<Key = DocumentKey, Record = Blob>
        + ListRepository<Key = DocumentKey, Filter = KeyPrefix>,
    F: Fn(&UnitManifestRow) -> bool + Send + Sync,
{
    let mut current = UnitSnapshot::default();
    let mut runs: BTreeMap<String, SeriesRuns> = BTreeMap::new();
    for_each_manifest_row(store, |mut row| {
        row.inputs = Vec::new();
        if row.unit_kind.is_series() {
            if keep(&row) {
                current.keep(row.clone());
            }
            runs.entry(row.dataset.clone()).or_default().keep(row);
        } else if keep(&row) {
            current.keep(row);
        }
    })
    .await?;
    let series = runs
        .into_iter()
        .map(|(dataset, runs)| (dataset, runs.into_units()))
        .collect();
    Ok(PlanUnits { current, series })
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::super::fixtures::{
        DATASET, notes_unit, series_unit, store, with_one_input, write_units,
    };
    use super::*;
    use crate::datasets::implementations::UnitKind;

    #[tokio::test]
    async fn should_return_no_inputs_when_reading_the_current_units_of_a_plan() {
        let (_directory, store) = store();
        let unit = with_one_input(notes_unit("2024q1", 1));
        write_units(&store, 0, 0, vec![unit], "2026-11-28T12:00:00Z").await;

        let expected_result = Some(vec![0]);

        let units = read_plan_units(&store, |_| true)
            .await
            .expect("Given list files that the writer wrote, the read should always succeed");
        let result = units
            .current_units(DATASET, Some(SourceKind::Notes))
            .map(|units| units.values().map(|unit| unit.inputs.len()).collect());

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_no_inputs_when_reading_the_series_units_of_a_plan() {
        let (_directory, store) = store();
        let base = series_unit(
            UnitKind::SeriesBase,
            "base-t0",
            1,
            "2026-11-28T06:00:00Z",
            1,
        );
        let units = vec![with_one_input(base)];
        write_units(&store, 0, 0, units, "2026-11-28T06:10:00Z").await;

        let expected_result = vec![0];

        let units = read_plan_units(&store, |_| false)
            .await
            .expect("Given list files that the writer wrote, the read should always succeed");
        let result: Vec<usize> = units
            .series_units(DATASET)
            .iter()
            .map(|unit| unit.inputs.len())
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_only_the_current_unit_when_its_run_does_not_count() {
        let (_directory, store) = store();
        let failed_base = series_unit(
            UnitKind::SeriesBase,
            "base-t0",
            1,
            "2026-11-28T06:00:00Z",
            2,
        );
        write_units(&store, 0, 0, vec![failed_base], "2026-11-28T06:10:00Z").await;

        let expected_result = (Some(1), 0);

        let units = read_plan_units(&store, |_| true)
            .await
            .expect("Given list files that the writer wrote, the read should always succeed");
        let result = (
            units.current_units(DATASET, None).map(CurrentUnits::len),
            units.series_units(DATASET).len(),
        );

        assert_eq!(result, expected_result);
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}

    #[test]
    const fn should_implement_auto_traits_for_plan_units() {
        implements_auto_traits::<PlanUnits>();
    }
}

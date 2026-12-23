//! # Taxonomy Elements Writer
//!
//! Provides [`write_release_units()`], which writes the `taxonomy_elements` unit and the
//! `segment_axes` unit of one taxonomy release in one task, and the rows of these units:
//! [`taxonomy_element_rows()`] and [`segment_axis_rows()`].
//!
//! Each unit has the unit kind `release` and the key of [`release_unit_key()`], for example
//! `us-gaap-2026`. Each unit has two inputs. The first is the vendored release: the release ID as
//! the key, and the release checksum as the SHA-256. The second is the SHA-256 over the byte form
//! of the rows that the release checksum does not cover:
//!
//! - `taxonomy_elements`: `<release ID>/removed`, over the rows of the removed elements.
//! - `segment_axes`: `<release ID>/segment_axes`, over every row of the unit, because the plug-in
//!   holds the segment axes in code.
//!
//! So a new checksum or new rows write a new unit, and a rerun with the same inputs skips it.

use std::str::FromStr;

use jiff::Timestamp;
use storage::implementations::repository::filesystem::{DocumentKey, IngestionMode, KeyPrefix};
use storage::implementations::repository::write_once::Blob;
use storage::shared::Sha256Digest;
use storage::{ListRepository, ReadRepository, WriteRepository};
use uuid::Uuid;
use xbrl::core::release::{TaxonomyRelease, TaxonomyReleaseId};
use xbrl::core::taxonomy::removed::RemovedElements;
use xbrl::core::taxonomy::segment::SegmentAxes;

use crate::datasets::implementations::{UnitInput, UnitKind};
use crate::datasets::{
    ArrowRow, PartOrder, ReconciliationMember, RunColumns, SegmentAxisRow, TaskLocation,
    TaxonomyElementRow, UnitSnapshot, UnitSpec, UnitStart, UnitWriteError, UnitWriter, WrittenUnit,
    read_unit_snapshot, write_task_manifest,
};
use crate::shared::row_digest::{ByteForm, DigestRow};
use crate::shared::transform_version::TRANSFORM_VERSION;

/// The result of [`write_release_units()`] for each of its units.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseWrite {
    /// The result for the unit of `taxonomy_elements`.
    pub taxonomy_elements: ReleaseUnitWrite,
    /// The result for the unit of `segment_axes`.
    pub segment_axes: ReleaseUnitWrite,
}

/// The result of [`write_release_units()`] for one unit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReleaseUnitWrite {
    /// The current unit of the release has the same inputs and `transform_version`.
    Skipped {
        /// The run that wrote the current unit.
        current_execution_id: Uuid,
    },
    /// The task wrote the unit, and listed it in its list file.
    Written {
        /// The rows of the unit.
        row_count: u64,
    },
}

/// Writes the `taxonomy_elements` unit and the `segment_axes` unit of the release of `taxonomy`,
/// and then one list file for the units it wrote.
///
/// Each unit holds its rows in one digest group, the release. `now` is the `loaded_at` of each
/// row, and the earliest `written_at` of each unit. If the current unit of a dataset has the same
/// inputs, the function skips that unit only. The function reads the list files once.
///
/// # Errors
///
/// Returns the [`UnitWriteError`] of [`UnitWriter`] or of [`write_task_manifest()`].
pub async fn write_release_units<T, S>(
    store: &S,
    taxonomy: &T,
    task: &TaskLocation,
    ingestion_mode: IngestionMode,
    now: Timestamp,
) -> Result<ReleaseWrite, UnitWriteError>
where
    T: RemovedElements + SegmentAxes,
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
    let spec = |inputs| UnitSpec {
        source: None,
        unit_kind: UnitKind::Release,
        unit_key: release_unit_key(&release.id),
        inputs,
        transform_version: TRANSFORM_VERSION,
        split: None,
        computed_at: None,
        run_tasks: None,
        execution_id: task.execution_id,
        attempt: task.attempt,
        ingestion_mode,
    };
    let key = spec(Vec::new());
    let snapshot = read_unit_snapshot(store, |row| key.has_key_of(row)).await?;
    let mut units = Vec::new();
    let element_rows = taxonomy_element_rows(taxonomy, run);
    let removed = rows_input(
        format!("{}/removed", release.id.as_str()),
        &element_rows[taxonomy.elements().len()..],
    );
    let taxonomy_elements = write_unit(
        store,
        spec(vec![release_input(release), removed]),
        &snapshot,
        element_rows,
        &mut units,
    )
    .await?;
    let axis_rows = segment_axis_rows(taxonomy, run);
    let axes = rows_input(format!("{}/segment_axes", release.id.as_str()), &axis_rows);
    let segment_axes = write_unit(
        store,
        spec(vec![release_input(release), axes]),
        &snapshot,
        axis_rows,
        &mut units,
    )
    .await?;
    write_task_manifest(store, task, units, now).await?;
    Ok(ReleaseWrite {
        taxonomy_elements,
        segment_axes,
    })
}

/// Writes the unit of `spec` with `rows` in one digest group, and adds it to `units`, unless the
/// current unit of its key in the snapshot has the same inputs.
async fn write_unit<R, S>(
    store: &S,
    spec: UnitSpec,
    snapshot: &UnitSnapshot,
    rows: Vec<R>,
    units: &mut Vec<WrittenUnit>,
) -> Result<ReleaseUnitWrite, UnitWriteError>
where
    R: ArrowRow + PartOrder + DigestRow,
    S: WriteRepository<Record = Blob>
        + ReadRepository<Key = DocumentKey, Record = Blob>
        + ListRepository<Key = DocumentKey, Filter = KeyPrefix>,
{
    let mut writer = match UnitWriter::start_from(store, spec, snapshot) {
        UnitStart::Skipped(current) => {
            return Ok(ReleaseUnitWrite::Skipped {
                current_execution_id: current.execution_id,
            });
        }
        UnitStart::Write(writer) => writer,
    };
    writer.push_groups(rows).await?;
    let unit = writer.finish(Vec::new(), Vec::new()).await?;
    let row_count = unit.row.row_count;
    units.push(unit);
    Ok(ReleaseUnitWrite::Written { row_count })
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

/// Returns the input `key` with the SHA-256 over the byte form of `rows`.
fn rows_input<R: DigestRow>(key: String, rows: &[R]) -> UnitInput {
    let mut byte_form = ByteForm::new();
    for row in rows {
        row.write_row(&mut byte_form);
    }
    UnitInput {
        key,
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

/// Returns the rows of the segment axes of `taxonomy`: one per axis, then one per member with a
/// role.
///
/// A member row takes the kind of its axis. [`SegmentAxes`] rules out a member whose axis is not a
/// segment axis of `taxonomy`. In a release build, such a member gives no row.
///
/// # Panics
///
/// Panics in a debug build if a member names an axis that is not a segment axis of `taxonomy`.
#[must_use]
pub fn segment_axis_rows<T: SegmentAxes>(taxonomy: &T, run: RunColumns) -> Vec<SegmentAxisRow> {
    let release = taxonomy.release();
    let axes = taxonomy.segment_axes();
    let axis_rows = axes.iter().map(|axis| SegmentAxisRow {
        release: release.clone(),
        axis: axis.name().to_owned(),
        axis_kind: axis.kind(),
        member: None,
        run,
    });
    let member_rows = taxonomy.member_roles().iter().filter_map(|member| {
        let member_axis = axes.iter().find(|axis| axis.name() == member.axis());
        debug_assert!(
            member_axis.is_some(),
            "Given the contract of `SegmentAxes`, each member should always name a segment axis"
        );
        let member_axis = member_axis?;
        Some(SegmentAxisRow {
            release: release.clone(),
            axis: member_axis.name().to_owned(),
            axis_kind: member_axis.kind(),
            member: Some(ReconciliationMember {
                name: member.member().to_owned(),
                role: member.role(),
            }),
            run,
        })
    });
    axis_rows.chain(member_rows).collect()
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
    use xbrl::core::taxonomy::segment::{
        MemberRole, ReconciliationRole, SegmentAxis, SegmentAxisKind,
    };
    use xbrl::us_gaap::UsGaap;

    use super::*;
    use crate::datasets::{
        ArrowRow, RowFilter, TaskAttempt, UnitManifestRow, current_units, read_rows,
    };
    use crate::tests::fixtures::sample_counting_store::CountingStore;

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

    async fn write(store: &WriteOnceFilesystemRepository, execution: u128) -> ReleaseWrite {
        write_release_units(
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

    #[tokio::test]
    async fn should_list_the_list_files_once_when_the_function_writes_both_units() {
        let (_directory, store) = store();
        let store = CountingStore::new(store);

        // One listing. The store holds no list file to read.
        let expected_result = (1, 0);

        write_release_units(
            &store,
            &UsGaap::new(),
            &task(1),
            IngestionMode::Backfill,
            time("2026-11-29T12:00:00Z"),
        )
        .await
        .expect("Given an empty store, the write should always succeed");
        let result = store.counts();

        assert_eq!(result, expected_result);
    }

    /// `UsGaap` with another table of removed elements or of member roles: the same release, and
    /// the same elements and segment axes.
    struct EditedUsGaap {
        taxonomy: UsGaap,
        removed: Vec<RemovedElement>,
        member_roles: Vec<MemberRole>,
    }

    impl EditedUsGaap {
        fn new() -> Self {
            let taxonomy = UsGaap::new();
            let removed = taxonomy.removed_elements().to_vec();
            let member_roles = taxonomy.member_roles().to_vec();
            Self {
                taxonomy,
                removed,
                member_roles,
            }
        }

        /// `UsGaap` without its last removed element.
        fn without_last_removed() -> Self {
            let mut edited = Self::new();
            edited.removed.pop();
            edited
        }

        /// `UsGaap` without its last member role.
        fn without_last_member_role() -> Self {
            let mut edited = Self::new();
            edited.member_roles.pop();
            edited
        }

        /// `UsGaap` with one more member role, on an axis that is not a segment axis.
        fn with_member_of_an_unknown_axis() -> Self {
            let mut edited = Self::new();
            edited.member_roles.push(MemberRole::new(
                "ConsolidationItem",
                "Elimination",
                ReconciliationRole::Elimination,
            ));
            edited
        }
    }

    impl Taxonomy for EditedUsGaap {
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

    impl SegmentAxes for EditedUsGaap {
        fn segment_axes(&self) -> &[SegmentAxis] {
            self.taxonomy.segment_axes()
        }

        fn member_roles(&self) -> &[MemberRole] {
            &self.member_roles
        }
    }

    impl RemovedElements for EditedUsGaap {
        fn removed_element(&self, concept: &ConceptName) -> Option<&RemovedElement> {
            self.removed
                .iter()
                .find(|removed| removed.reference.concept == *concept)
        }

        fn removed_elements(&self) -> &[RemovedElement] {
            &self.removed
        }
    }

    /// Returns the current unit of `us-gaap-2026` in `taxonomy_elements`.
    async fn current_unit(store: &WriteOnceFilesystemRepository) -> UnitManifestRow {
        current_unit_of::<TaxonomyElementRow>(store).await
    }

    /// Returns the current unit of `us-gaap-2026` in the dataset of `R`.
    async fn current_unit_of<R: ArrowRow>(
        store: &WriteOnceFilesystemRepository,
    ) -> UnitManifestRow {
        current_units(store, R::DATASET, None)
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
    async fn should_skip_both_units_when_a_rerun_writes_the_same_release() {
        let (_directory, store) = store();
        write(&store, 1).await;

        let expected_result = ReleaseWrite {
            taxonomy_elements: ReleaseUnitWrite::Skipped {
                current_execution_id: Uuid::from_u128(1),
            },
            segment_axes: ReleaseUnitWrite::Skipped {
                current_execution_id: Uuid::from_u128(1),
            },
        };

        let result = write(&store, 2).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_write_the_unit_again_when_only_the_removed_elements_change() {
        let (_directory, store) = store();
        write(&store, 1).await;
        let taxonomy = EditedUsGaap::without_last_removed();

        // The rows of the release, less the one removed element that the fake leaves out. The
        // segment axes are the same, so the writer skips their unit.
        let expected_result = ReleaseWrite {
            taxonomy_elements: ReleaseUnitWrite::Written { row_count: 24_633 },
            segment_axes: ReleaseUnitWrite::Skipped {
                current_execution_id: Uuid::from_u128(1),
            },
        };

        let result = write_release_units(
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
    async fn should_write_only_the_segment_axes_unit_when_only_the_member_roles_change() {
        let (_directory, store) = store();
        write(&store, 1).await;
        let taxonomy = EditedUsGaap::without_last_member_role();

        // 7 segment axes and 4 members with a role. The elements are the same, so the writer
        // skips their unit.
        let expected_result = ReleaseWrite {
            taxonomy_elements: ReleaseUnitWrite::Skipped {
                current_execution_id: Uuid::from_u128(1),
            },
            segment_axes: ReleaseUnitWrite::Written { row_count: 11 },
        };

        let result = write_release_units(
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

    /// Returns the axis kind of the axis row of `axis` among the segment axis rows of `UsGaap`.
    fn kind_of_axis(axis: &str) -> Option<SegmentAxisKind> {
        segment_axis_rows(&UsGaap::new(), sample_run())
            .into_iter()
            .find(|row| row.axis == axis && row.member.is_none())
            .map(|row| row.axis_kind)
    }

    fn sample_run() -> RunColumns {
        RunColumns {
            transform_version: TRANSFORM_VERSION,
            execution_id: Uuid::from_u128(1),
            loaded_at: time("2026-11-29T12:00:00Z"),
        }
    }

    #[test]
    fn should_give_the_kind_business_segment_for_a_business_axis() {
        let axis = "BusinessSegments";

        let expected_result = Some(SegmentAxisKind::BusinessSegment);

        let result = kind_of_axis(axis);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_kind_geography_for_a_geographic_axis() {
        let axis = "Geographical";

        let expected_result = Some(SegmentAxisKind::Geography);

        let result = kind_of_axis(axis);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_kind_business_segment_for_the_axis_of_filings_of_2011() {
        let axis = "SegmentReportingInformationBySegment";

        let expected_result = Some(SegmentAxisKind::BusinessSegment);

        let result = kind_of_axis(axis);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_role_and_the_axis_kind_for_each_member_with_a_role() {
        let taxonomy = UsGaap::new();

        let expected_result = vec![
            (
                "ConsolidationItems",
                SegmentAxisKind::ConsolidationItems,
                "OperatingSegments",
                ReconciliationRole::Segment,
            ),
            (
                "ConsolidationItems",
                SegmentAxisKind::ConsolidationItems,
                "IntersegmentElimination",
                ReconciliationRole::Elimination,
            ),
            (
                "ConsolidationItems",
                SegmentAxisKind::ConsolidationItems,
                "ConsolidationEliminations",
                ReconciliationRole::Elimination,
            ),
            (
                "ConsolidationItems",
                SegmentAxisKind::ConsolidationItems,
                "CorporateNonSegment",
                ReconciliationRole::Corporate,
            ),
            (
                "ConsolidationItems",
                SegmentAxisKind::ConsolidationItems,
                "MaterialReconcilingItems",
                ReconciliationRole::Corporate,
            ),
        ];

        let rows = segment_axis_rows(&taxonomy, sample_run());
        let result: Vec<(&str, SegmentAxisKind, &str, ReconciliationRole)> = rows
            .iter()
            .filter_map(|row| {
                let member = row.member.as_ref()?;
                Some((
                    row.axis.as_str(),
                    row.axis_kind,
                    member.name.as_str(),
                    member.role,
                ))
            })
            .collect();

        assert_eq!(result, expected_result);
    }

    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "each member should always name a segment axis")]
    fn should_panic_in_a_debug_build_when_a_member_names_an_unknown_axis() {
        let taxonomy = EditedUsGaap::with_member_of_an_unknown_axis();

        let _rows = segment_axis_rows(&taxonomy, sample_run());
    }

    #[tokio::test]
    async fn should_read_back_one_row_per_axis_and_per_member_with_a_role_when_the_unit_is_written()
    {
        let (_directory, store) = store();
        write(&store, 1).await;

        // 7 segment axes and 5 members with a role.
        let expected_result = 12;

        let unit = current_unit_of::<SegmentAxisRow>(&store).await;
        let result = read_rows::<SegmentAxisRow, _>(&store, &unit, &RowFilter::All)
            .await
            .expect("Given parts that the writer wrote, the read should always succeed")
            .len();

        assert_eq!(result, expected_result);
    }
}

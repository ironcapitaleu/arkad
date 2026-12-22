//! # Segment Axis Row
//!
//! Provides [`SegmentAxisRow`], one row of the dataset `segment_axes`: one segment axis of a
//! release with its kind, or one member of that axis with its role in the reconciliation, and its
//! [`RunColumns`].

use std::str::FromStr;
use std::sync::Arc;

use arrow::array::{ArrayRef, RecordBatch, StringArray};
use arrow::datatypes::{DataType, Field, Schema, SchemaRef};
use xbrl::core::invalid_value::InvalidValue;
use xbrl::core::release::{Sha256, TaxonomyRelease, TaxonomyReleaseId};
use xbrl::core::taxonomy::segment::{ReconciliationRole, SegmentAxisKind};

use crate::datasets::columns::{
    BatchColumns, failed_batch, nullable, unexpected_value, utf8_or_null,
};
use crate::datasets::{ArrowRow, ArrowRowError, PartOrder, RunColumns};
use crate::shared::row_digest::{ByteForm, DigestRow};

/// One row of `segment_axes`: a segment axis of the release that a release job writes, or one
/// member of that axis that has a role.
///
/// A row without `member` gives the kind of its axis. A row with `member` repeats the kind of its
/// axis, so a read of the role needs no second row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SegmentAxisRow {
    /// The release that the job writes, for example `us-gaap/2026`.
    pub release: TaxonomyRelease,
    /// The axis name as `dimensions` holds it, for example `BusinessSegments`.
    pub axis: String,
    /// The kind of the axis.
    pub axis_kind: SegmentAxisKind,
    /// The member of the axis and its role, or `None` for the row of the axis itself.
    pub member: Option<ReconciliationMember>,
    /// The version of the transform output and the run that wrote the row.
    pub run: RunColumns,
}

/// A member of a segment axis with its role in the reconciliation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReconciliationMember {
    /// The member name as `dimensions` holds it, for example `OperatingSegments`.
    pub name: String,
    /// The role of the member.
    pub role: ReconciliationRole,
}

impl SegmentAxisRow {
    /// Returns the member name, or `None` for the row of the axis.
    fn member_name(&self) -> Option<&str> {
        self.member.as_ref().map(|member| member.name.as_str())
    }

    /// Returns the name of the member role, or `None` for the row of the axis.
    fn member_role(&self) -> Option<&'static str> {
        self.member.as_ref().map(|member| member.role.as_str())
    }
}

impl ArrowRow for SegmentAxisRow {
    const DATASET: &'static str = "segment_axes";
    const SCHEMA_VERSION: u16 = 1;

    fn schema(version: u16) -> Option<SchemaRef> {
        (version == 1).then(schema_v1)
    }

    fn to_batch(rows: &[Self]) -> Result<RecordBatch, ArrowRowError> {
        let text = |value: fn(&Self) -> Option<&str>| -> ArrayRef {
            Arc::new(StringArray::from_iter(rows.iter().map(value)))
        };
        let checksums: Vec<String> = rows
            .iter()
            .map(|row| row.release.checksum.to_string())
            .collect();
        let mut columns: Vec<ArrayRef> = vec![
            text(|row| Some(row.release.id.as_str())),
            Arc::new(StringArray::from_iter_values(checksums)),
            text(|row| Some(&row.axis)),
            text(|row| Some(row.axis_kind.as_str())),
            text(Self::member_name),
            text(Self::member_role),
        ];
        let runs: Vec<RunColumns> = rows.iter().map(|row| row.run).collect();
        columns.extend(RunColumns::arrays(&runs));
        RecordBatch::try_new(schema_v1(), columns)
            .map_err(|error| failed_batch(Self::DATASET, &error))
    }

    fn from_batch(batch: &RecordBatch, version: u16) -> Result<Vec<Self>, ArrowRowError> {
        let columns = BatchColumns::check::<Self>(batch, version)?;
        let runs = RunColumns::read(&columns)?;
        let reader = AxisColumns::new(&columns)?;
        runs.into_iter()
            .enumerate()
            .map(|(row, run)| reader.row(row, run))
            .collect()
    }
}

/// Sorts by `axis`, then by `member`, the row of the axis first.
impl PartOrder for SegmentAxisRow {
    fn write_sort_key(&self, byte_form: &mut ByteForm) {
        self.write_row_key(byte_form);
    }
}

impl DigestRow for SegmentAxisRow {
    /// Appends `release_id`.
    fn write_group_id(&self, byte_form: &mut ByteForm) {
        byte_form.utf8(self.release.id.as_str());
    }

    /// Appends `axis`, then `member`.
    fn write_row_key(&self, byte_form: &mut ByteForm) {
        byte_form.utf8(&self.axis);
        utf8_or_null(byte_form, self.member_name());
    }

    fn write_row(&self, byte_form: &mut ByteForm) {
        byte_form
            .utf8(self.release.id.as_str())
            .utf8(&self.release.checksum.to_string())
            .utf8(&self.axis)
            .utf8(self.axis_kind.as_str());
        utf8_or_null(byte_form, self.member_name());
        utf8_or_null(byte_form, self.member_role());
        self.run.write_digest(byte_form);
    }
}

/// Returns the schema of version 1.
fn schema_v1() -> SchemaRef {
    let text = |name: &str, nullable: bool| Field::new(name, DataType::Utf8, nullable);
    let mut fields = vec![
        text("release_id", false),
        text("release_checksum", false),
        text("axis", false),
        text("axis_kind", false),
        text("member", true),
        text("member_role", true),
    ];
    fields.extend(RunColumns::fields());
    Arc::new(Schema::new(fields))
}

/// The arrays of the axis columns of one batch.
struct AxisColumns<'a> {
    dataset: &'static str,
    release_ids: &'a StringArray,
    release_checksums: &'a StringArray,
    axes: &'a StringArray,
    axis_kinds: &'a StringArray,
    members: &'a StringArray,
    member_roles: &'a StringArray,
}

impl<'a> AxisColumns<'a> {
    /// Takes the arrays of the axis columns from a batch that passed the schema check.
    fn new(columns: &BatchColumns<'a>) -> Result<Self, ArrowRowError> {
        Ok(Self {
            dataset: columns.dataset(),
            release_ids: columns.get("release_id")?,
            release_checksums: columns.get("release_checksum")?,
            axes: columns.get("axis")?,
            axis_kinds: columns.get("axis_kind")?,
            members: columns.get("member")?,
            member_roles: columns.get("member_role")?,
        })
    }

    /// Reads the row `row`, with its run columns `run`.
    fn row(&self, row: usize, run: RunColumns) -> Result<SegmentAxisRow, ArrowRowError> {
        let invalid = |column: &'static str| {
            move |source: InvalidValue| ArrowRowError::InvalidColumnValue {
                dataset: self.dataset,
                column,
                row,
                source,
            }
        };
        let release = TaxonomyRelease {
            id: TaxonomyReleaseId::new(self.release_ids.value(row))
                .map_err(invalid("release_id"))?,
            checksum: Sha256::from_str(self.release_checksums.value(row))
                .map_err(invalid("release_checksum"))?,
        };
        Ok(SegmentAxisRow {
            release,
            axis: self.axes.value(row).to_owned(),
            axis_kind: self.axis_kind(row)?,
            member: self.member(row)?,
            run,
        })
    }

    /// Reads the axis kind of row `row`.
    fn axis_kind(&self, row: usize) -> Result<SegmentAxisKind, ArrowRowError> {
        let text = self.axis_kinds.value(row);
        SegmentAxisKind::ALL
            .into_iter()
            .find(|kind| kind.as_str() == text)
            .ok_or_else(|| {
                unexpected_value(
                    self.dataset,
                    "axis_kind",
                    row,
                    format!("unknown axis kind '{text}'"),
                )
            })
    }

    /// Reads the member and its role of row `row`. Both columns are null, or neither is.
    fn member(&self, row: usize) -> Result<Option<ReconciliationMember>, ArrowRowError> {
        let unexpected = |reason: &str| {
            Err(unexpected_value(
                self.dataset,
                "member_role",
                row,
                reason.to_owned(),
            ))
        };
        match (
            nullable(self.members, row),
            nullable(self.member_roles, row),
        ) {
            (None, None) => Ok(None),
            (Some(_), None) => unexpected("null for a member"),
            (None, Some(_)) => unexpected("set without a member"),
            (Some(name), Some(text)) => ReconciliationRole::ALL
                .into_iter()
                .find(|role| role.as_str() == text)
                .map_or_else(
                    || unexpected(&format!("unknown role '{text}'")),
                    |role| {
                        Ok(Some(ReconciliationMember {
                            name: name.to_owned(),
                            role,
                        }))
                    },
                ),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fmt::Debug;

    use pretty_assertions::assert_eq;

    use super::*;
    use crate::datasets::fixtures::golden_digest;
    use crate::datasets::implementations::run_columns::sample_run_columns;
    use crate::datasets::{FOLDER_LABELS, schema_text};
    use crate::shared::row_digest::{content_digest, group_hashes};

    const PARSE: &str = "Given hardcoded valid parts, the creation should always succeed";

    /// Returns a row of the release `us-gaap/2026` for the axis `axis` of kind `axis_kind`.
    fn axis_row(axis: &str, axis_kind: SegmentAxisKind) -> SegmentAxisRow {
        SegmentAxisRow {
            release: TaxonomyRelease {
                id: TaxonomyReleaseId::new("us-gaap/2026").expect(PARSE),
                checksum: Sha256::from_str(
                    "a92083bfe2d99f604c258a3a192602c4e8c8292d08f51cd3d34db30b80353b3c",
                )
                .expect(PARSE),
            },
            axis: axis.to_owned(),
            axis_kind,
            member: None,
            run: sample_run_columns(),
        }
    }

    /// Returns the row of the member `name` of `ConsolidationItems` with the role `role`.
    fn member_row(name: &str, role: ReconciliationRole) -> SegmentAxisRow {
        let mut row = axis_row("ConsolidationItems", SegmentAxisKind::ConsolidationItems);
        row.member = Some(ReconciliationMember {
            name: name.to_owned(),
            role,
        });
        row
    }

    /// The fixture rows: an axis and a member with its role.
    fn sample_rows() -> Vec<SegmentAxisRow> {
        vec![
            axis_row("BusinessSegments", SegmentAxisKind::BusinessSegment),
            member_row("OperatingSegments", ReconciliationRole::Segment),
        ]
    }

    /// Returns the batch of the member row of the fixture, with the column `name` replaced by
    /// `column`.
    fn batch_with(name: &str, column: ArrayRef) -> RecordBatch {
        let batch = SegmentAxisRow::to_batch(&sample_rows()[1..])
            .expect("Given rows whose values fit their columns, the batch should always build");
        let index = batch
            .schema()
            .index_of(name)
            .expect("Given a column of the schema of version 1, the lookup should always succeed");
        let mut columns = batch.columns().to_vec();
        columns[index] = column;
        RecordBatch::try_new(batch.schema(), columns)
            .expect("Given a column of the same type, the batch should always build")
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_segment_axis_row() {
        implements_auto_traits::<SegmentAxisRow>();
    }

    const fn implements_value_traits<T: Debug + Clone + PartialEq + Eq>() {}
    #[test]
    const fn should_implement_value_traits_for_segment_axis_row() {
        implements_value_traits::<SegmentAxisRow>();
    }

    #[test]
    fn should_return_equal_rows_when_rows_pass_through_a_batch() {
        let rows = sample_rows();

        let expected_result = sample_rows();

        let batch = SegmentAxisRow::to_batch(&rows)
            .expect("Given rows whose values fit their columns, the batch should always build");
        let result = SegmentAxisRow::from_batch(&batch, SegmentAxisRow::SCHEMA_VERSION)
            .expect("Given a batch that `to_batch` built, the read should always succeed");

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_match_the_checked_in_snapshot_for_the_schema_of_version_1() {
        let schema = SegmentAxisRow::schema(1).expect("Given version 1, the schema should exist");

        let expected_result = include_str!("schema_v1.txt");

        let result = schema_text(&schema);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_no_field_after_a_folder_label_for_segment_axes() {
        let schema = SegmentAxisRow::schema(SegmentAxisRow::SCHEMA_VERSION)
            .expect("Given the version that `to_batch` writes, the schema should exist");

        let expected_result: Vec<&str> = Vec::new();

        let result: Vec<&str> = schema
            .fields()
            .iter()
            .map(|field| field.name().as_str())
            .filter(|name| FOLDER_LABELS.contains(name))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_axis_kind_is_unknown() {
        let batch = batch_with("axis_kind", Arc::new(StringArray::from(vec!["Geography"])));

        let expected_result = Err(ArrowRowError::UnexpectedColumnValue {
            dataset: "segment_axes",
            column: "axis_kind",
            row: 0,
            reason: "unknown axis kind 'Geography'".to_owned(),
        });

        let result = SegmentAxisRow::from_batch(&batch, 1);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_member_role_is_unknown() {
        let batch = batch_with("member_role", Arc::new(StringArray::from(vec!["Segment"])));

        let expected_result = Err(ArrowRowError::UnexpectedColumnValue {
            dataset: "segment_axes",
            column: "member_role",
            row: 0,
            reason: "unknown role 'Segment'".to_owned(),
        });

        let result = SegmentAxisRow::from_batch(&batch, 1);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_a_member_has_no_role() {
        let batch = batch_with(
            "member_role",
            Arc::new(StringArray::from(vec![None::<&str>])),
        );

        let expected_result = Err(ArrowRowError::UnexpectedColumnValue {
            dataset: "segment_axes",
            column: "member_role",
            row: 0,
            reason: "null for a member".to_owned(),
        });

        let result = SegmentAxisRow::from_batch(&batch, 1);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_a_role_has_no_member() {
        let batch = batch_with("member", Arc::new(StringArray::from(vec![None::<&str>])));

        let expected_result = Err(ArrowRowError::UnexpectedColumnValue {
            dataset: "segment_axes",
            column: "member_role",
            row: 0,
            reason: "set without a member".to_owned(),
        });

        let result = SegmentAxisRow::from_batch(&batch, 1);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_the_axis_and_a_null_member_as_the_row_key_for_an_axis() {
        let row = axis_row("Geographical", SegmentAxisKind::Geography);

        // axis | member null
        let expected_result: &[u8] = b"\x01\x00\x00\x00\x0cGeographical\x00";

        let mut byte_form = ByteForm::new();
        row.write_row_key(&mut byte_form);
        let result = byte_form.as_bytes();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_the_axis_and_the_member_as_the_row_key_for_a_member() {
        let row = member_row("CorporateNonSegment", ReconciliationRole::Corporate);

        // axis | member
        let expected_result: &[u8] = b"\x01\x00\x00\x00\x12ConsolidationItems\
\x01\x00\x00\x00\x13CorporateNonSegment";

        let mut byte_form = ByteForm::new();
        row.write_row_key(&mut byte_form);
        let result = byte_form.as_bytes();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_sort_the_row_of_the_axis_before_the_rows_of_its_members() {
        let axis = axis_row("ConsolidationItems", SegmentAxisKind::ConsolidationItems);
        let member = member_row("CorporateNonSegment", ReconciliationRole::Corporate);

        let expected_result = std::cmp::Ordering::Less;

        let mut axis_key = ByteForm::new();
        axis.write_sort_key(&mut axis_key);
        let mut member_key = ByteForm::new();
        member.write_sort_key(&mut member_key);
        let result = axis_key.as_bytes().cmp(member_key.as_bytes());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_every_column_but_the_run_ids_in_schema_order_as_the_row() {
        let row = member_row("CorporateNonSegment", ReconciliationRole::Corporate);

        // release_id | release_checksum | axis | axis_kind | member | member_role |
        // transform_version 1
        let expected_result: &[u8] = b"\x01\x00\x00\x00\x0cus-gaap/2026\
\x01\x00\x00\x00\x40a92083bfe2d99f604c258a3a192602c4e8c8292d08f51cd3d34db30b80353b3c\
\x01\x00\x00\x00\x12ConsolidationItems\
\x01\x00\x00\x00\x13consolidation_items\
\x01\x00\x00\x00\x13CorporateNonSegment\
\x01\x00\x00\x00\x09corporate\
\x01\x00\x00\x00\x011";

        let mut byte_form = ByteForm::new();
        row.write_row(&mut byte_form);
        let result = byte_form.as_bytes();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_match_the_golden_digest_for_the_segment_axis_rows() {
        let rows = sample_rows();

        let expected_result = golden_digest(SegmentAxisRow::DATASET);

        let result = content_digest(group_hashes(&rows))
            .ok()
            .map(|digest| digest.to_string());

        assert_eq!(result, expected_result);
    }
}

//! # Member Label Row
//!
//! Provides [`MemberLabelRow`], one row of the dataset `member_labels`: the [`MemberLabel`] that
//! one filing gives one member of an axis in one role, and its [`Provenance`].

use std::str::FromStr;
use std::sync::Arc;

use arrow::array::{ArrayRef, RecordBatch, StringArray};
use arrow::datatypes::{DataType, Field, Schema, SchemaRef};
use xbrl::core::filing::{EntityId, FilingId};
use xbrl::core::invalid_value::InvalidValue;
use xbrl::core::member_label::{LabelRole, MemberLabel};

use crate::datasets::columns::{BatchColumns, failed_batch};
use crate::datasets::{ArrowRow, ArrowRowError, PartOrder, Provenance};
use crate::shared::row_digest::{ByteForm, DigestRow};

/// One row of `member_labels`: one label of one member in one filing, and the raw document it
/// comes from.
///
/// The key of a row is `filing_id`, `member`, and `role`, within one raw document.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MemberLabelRow {
    /// The filing that gives the label.
    pub filing: FilingId,
    /// The entity of the filing.
    pub entity: EntityId,
    /// The member, the role, and the text.
    pub label: MemberLabel,
    /// The raw document of the label, and the run that wrote the row.
    pub provenance: Provenance,
}

impl ArrowRow for MemberLabelRow {
    const DATASET: &'static str = "member_labels";
    const SCHEMA_VERSION: u16 = 1;

    fn schema(version: u16) -> Option<SchemaRef> {
        (version == 1).then(schema_v1)
    }

    fn to_batch(rows: &[Self]) -> Result<RecordBatch, ArrowRowError> {
        let text = |value: fn(&Self) -> &str| -> ArrayRef {
            Arc::new(StringArray::from_iter_values(rows.iter().map(value)))
        };
        let filing_ids: Vec<String> = rows.iter().map(|row| row.filing.to_string()).collect();
        let mut columns: Vec<ArrayRef> = vec![
            Arc::new(StringArray::from_iter_values(filing_ids)),
            text(|row| row.entity.scheme()),
            text(|row| row.entity.id()),
            text(|row| &row.label.member),
            text(|row| row.label.role.as_str()),
            text(|row| &row.label.text),
        ];
        let provenances: Vec<&Provenance> = rows.iter().map(|row| &row.provenance).collect();
        columns.extend(Provenance::arrays(&provenances));
        RecordBatch::try_new(schema_v1(), columns)
            .map_err(|error| failed_batch(Self::DATASET, &error))
    }

    fn from_batch(batch: &RecordBatch, version: u16) -> Result<Vec<Self>, ArrowRowError> {
        let columns = BatchColumns::check::<Self>(batch, version)?;
        let provenances = Provenance::read(&columns)?;
        let filing_ids = columns.get::<StringArray>("filing_id")?;
        let entity_schemes = columns.get::<StringArray>("entity_scheme")?;
        let entity_ids = columns.get::<StringArray>("entity_id")?;
        let members = columns.get::<StringArray>("member")?;
        let roles = columns.get::<StringArray>("role")?;
        let labels = columns.get::<StringArray>("label")?;
        provenances
            .into_iter()
            .enumerate()
            .map(|(row, provenance)| {
                let invalid = |column: &'static str| {
                    move |source: InvalidValue| ArrowRowError::InvalidColumnValue {
                        dataset: Self::DATASET,
                        column,
                        row,
                        source,
                    }
                };
                Ok(Self {
                    filing: FilingId::from_str(filing_ids.value(row))
                        .map_err(invalid("filing_id"))?,
                    entity: EntityId::new(entity_schemes.value(row), entity_ids.value(row))
                        .map_err(invalid("entity_id"))?,
                    label: MemberLabel {
                        member: members.value(row).to_owned(),
                        role: LabelRole::from_str(roles.value(row)).map_err(invalid("role"))?,
                        text: labels.value(row).to_owned(),
                    },
                    provenance,
                })
            })
            .collect()
    }
}

/// Sorts by the key: `filing_id`, `member`, then `role`.
impl PartOrder for MemberLabelRow {
    fn write_sort_key(&self, byte_form: &mut ByteForm) {
        self.write_row_key(byte_form);
    }
}

impl DigestRow for MemberLabelRow {
    /// Appends `filing_id`.
    fn write_group_id(&self, byte_form: &mut ByteForm) {
        byte_form.utf8(&self.filing.to_string());
    }

    /// Appends `filing_id`, `member`, then `role`.
    fn write_row_key(&self, byte_form: &mut ByteForm) {
        byte_form
            .utf8(&self.filing.to_string())
            .utf8(&self.label.member)
            .utf8(self.label.role.as_str());
    }

    fn write_row(&self, byte_form: &mut ByteForm) {
        byte_form
            .utf8(&self.filing.to_string())
            .utf8(self.entity.scheme())
            .utf8(self.entity.id())
            .utf8(&self.label.member)
            .utf8(self.label.role.as_str())
            .utf8(&self.label.text);
        self.provenance.write_digest(byte_form);
    }
}

/// Returns the schema of version 1.
fn schema_v1() -> SchemaRef {
    let text = |name: &str| Field::new(name, DataType::Utf8, false);
    let mut fields = vec![
        text("filing_id"),
        text("entity_scheme"),
        text("entity_id"),
        text("member"),
        text("role"),
        text("label"),
    ];
    fields.extend(Provenance::fields());
    Arc::new(Schema::new(fields))
}

#[cfg(test)]
mod tests {
    use std::fmt::Debug;

    use pretty_assertions::assert_eq;

    use super::*;
    use crate::datasets::fixtures::golden_digest;
    use crate::datasets::implementations::provenance::sample_provenance;
    use crate::datasets::{FOLDER_LABELS, schema_text};
    use crate::shared::row_digest::{content_digest, group_hashes};

    const PARSE: &str = "Given hardcoded valid parts, the creation should always succeed";

    /// Returns a row of Apple's filing `0000320193-26-000001` for the member `member`.
    fn label_row(member: &str, role: LabelRole, text: &str) -> MemberLabelRow {
        MemberLabelRow {
            filing: FilingId::from_str("sec:0000320193-26-000001").expect(PARSE),
            entity: EntityId::new("http://www.sec.gov/CIK", "0000320193").expect(PARSE),
            label: MemberLabel {
                member: member.to_owned(),
                role,
                text: text.to_owned(),
            },
            provenance: sample_provenance(),
        }
    }

    /// The fixture rows: a member with both roles, and a label with non-ASCII text.
    fn sample_rows() -> Vec<MemberLabelRow> {
        vec![
            label_row("AmericasSegment", LabelRole::Label, "Americas"),
            label_row("AmericasSegment", LabelRole::TerseLabel, "Americas"),
            label_row(
                "RestOfAsiaPacific",
                LabelRole::Label,
                "Asie-Pacifique, 株式会社",
            ),
        ]
    }

    /// Returns the batch of the first fixture row, with the column `name` replaced by `column`.
    fn batch_with(name: &str, column: ArrayRef) -> RecordBatch {
        let batch = MemberLabelRow::to_batch(&sample_rows()[..1])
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

    /// Returns the column that the error of reading the batch names.
    fn failing_column(batch: &RecordBatch) -> Option<&'static str> {
        match MemberLabelRow::from_batch(batch, 1) {
            Err(ArrowRowError::InvalidColumnValue { column, .. }) => Some(column),
            _ => None,
        }
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_member_label_row() {
        implements_auto_traits::<MemberLabelRow>();
    }

    const fn implements_value_traits<T: Debug + Clone + PartialEq + Eq>() {}
    #[test]
    const fn should_implement_value_traits_for_member_label_row() {
        implements_value_traits::<MemberLabelRow>();
    }

    #[test]
    fn should_return_equal_rows_when_rows_pass_through_a_batch() {
        let rows = sample_rows();

        let expected_result = sample_rows();

        let batch = MemberLabelRow::to_batch(&rows)
            .expect("Given rows whose values fit their columns, the batch should always build");
        let result = MemberLabelRow::from_batch(&batch, MemberLabelRow::SCHEMA_VERSION)
            .expect("Given a batch that `to_batch` built, the read should always succeed");

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_match_the_checked_in_snapshot_for_the_schema_of_version_1() {
        let schema = MemberLabelRow::schema(1).expect("Given version 1, the schema should exist");

        let expected_result = include_str!("schema_v1.txt");

        let result = schema_text(&schema);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_no_field_after_a_folder_label_for_member_labels() {
        let schema = MemberLabelRow::schema(MemberLabelRow::SCHEMA_VERSION)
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
    fn should_fail_when_the_schema_version_is_unknown() {
        let batch = MemberLabelRow::to_batch(&sample_rows())
            .expect("Given rows whose values fit their columns, the batch should always build");

        let expected_result = Err(ArrowRowError::UnknownSchemaVersion {
            dataset: "member_labels",
            version: 2,
        });

        let result = MemberLabelRow::from_batch(&batch, 2);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_column_when_the_role_is_unknown() {
        let batch = batch_with("role", Arc::new(StringArray::from(vec!["verboseLabel"])));

        let expected_result = Some("role");

        let result = failing_column(&batch);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_column_when_the_filing_id_has_no_source() {
        let batch = batch_with(
            "filing_id",
            Arc::new(StringArray::from(vec!["0000320193-26-000001"])),
        );

        let expected_result = Some("filing_id");

        let result = failing_column(&batch);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_the_filing_id_as_the_digest_group() {
        let row = label_row("AmericasSegment", LabelRole::Label, "Americas");

        // marker 01 | length 00000018 | text sec:0000320193-26-000001
        let expected_result: &[u8] = b"\x01\x00\x00\x00\x18sec:0000320193-26-000001";

        let mut byte_form = ByteForm::new();
        row.write_group_id(&mut byte_form);
        let result = byte_form.as_bytes();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_the_filing_the_member_and_the_role_as_the_row_key() {
        let row = label_row("AmericasSegment", LabelRole::TerseLabel, "Americas");

        // filing_id | member | role
        let expected_result: &[u8] = b"\x01\x00\x00\x00\x18sec:0000320193-26-000001\
\x01\x00\x00\x00\x0fAmericasSegment\
\x01\x00\x00\x00\x0aterseLabel";

        let mut byte_form = ByteForm::new();
        row.write_row_key(&mut byte_form);
        let result = byte_form.as_bytes();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_match_the_golden_digest_for_the_member_label_rows() {
        let rows = sample_rows();

        let expected_result = golden_digest(MemberLabelRow::DATASET);

        let result = content_digest(group_hashes(&rows))
            .ok()
            .map(|digest| digest.to_string());

        assert_eq!(result, expected_result);
    }
}

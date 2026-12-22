//! # Filing Template Row
//!
//! Provides [`FilingTemplateRow`], one row of the dataset `filing_templates`: a
//! [`TemplateAssignment`] and its [`RunColumns`].

use std::str::FromStr;
use std::sync::Arc;

use arrow::array::{ArrayRef, BooleanArray, ListArray, RecordBatch, StringArray, UInt8Array};
use arrow::datatypes::{DataType, Field, Schema, SchemaRef};
use xbrl::core::filing::{EntityId, FilingId};
use xbrl::core::invalid_value::InvalidValue;
use xbrl::core::release::{Sha256, TaxonomyRelease, TaxonomyReleaseId};
use xbrl::core::rule::RuleId;
use xbrl::core::template::{Template, TemplateAssignment};

use crate::datasets::columns::{
    BatchColumns, FactKeyColumns, dimensions_array, dimensions_at, dimensions_item, fact_key_item,
    fact_keys_array, failed_batch, item_range, unexpected_value, write_dimensions, write_fact_key,
};
use crate::datasets::{ArrowRow, ArrowRowError, PartOrder, RunColumns};
use crate::shared::entity_bucket::entity_bucket;
use crate::shared::row_digest::{ByteForm, DigestRow};

/// One row of `filing_templates`: the industry template of one filing, or of one segment member of
/// it.
///
/// The key of a row is `filing_id` and `dimensions`, within one source. The `entity_bucket` column
/// holds the bucket of the entity, as [`entity_bucket()`] computes it.
/// [`FilingTemplateRow::from_batch`] rejects a row whose bucket differs from the bucket of its
/// entity.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FilingTemplateRow {
    /// The template of the filing, with the rule that chose it and what the rule read.
    pub assignment: TemplateAssignment,
    /// The version of the transform output and the run that wrote the row.
    pub run: RunColumns,
}

impl ArrowRow for FilingTemplateRow {
    const DATASET: &'static str = "filing_templates";
    const SCHEMA_VERSION: u16 = 1;

    fn schema(version: u16) -> Option<SchemaRef> {
        (version == 1).then(schema_v1)
    }

    fn to_batch(rows: &[Self]) -> Result<RecordBatch, ArrowRowError> {
        let assignments = || rows.iter().map(|row| &row.assignment);
        let text = |value: fn(&TemplateAssignment) -> String| -> ArrayRef {
            Arc::new(StringArray::from_iter_values(assignments().map(value)))
        };
        let mut columns: Vec<ArrayRef> = vec![
            text(|assignment| assignment.filing.to_string()),
            text(|assignment| assignment.entity.scheme().to_owned()),
            text(|assignment| assignment.entity.id().to_owned()),
            dimensions_array(assignments().map(|assignment| &assignment.dimensions)),
            text(|assignment| assignment.template.as_str().to_owned()),
            Arc::new(BooleanArray::from_iter(
                assignments().map(|assignment| Some(assignment.classified)),
            )),
            text(|assignment| assignment.rule.to_string()),
            text(|assignment| assignment.release.id.to_string()),
            text(|assignment| assignment.release.checksum.to_string()),
            text(|assignment| assignment.reason.clone()),
            fact_keys_array(
                Self::DATASET,
                assignments().map(|assignment| assignment.inputs.as_slice()),
            )?,
            Arc::new(UInt8Array::from_iter_values(
                assignments().map(|assignment| entity_bucket(&assignment.entity)),
            )),
        ];
        let runs: Vec<RunColumns> = rows.iter().map(|row| row.run).collect();
        columns.extend(RunColumns::arrays(&runs));
        RecordBatch::try_new(schema_v1(), columns)
            .map_err(|error| failed_batch(Self::DATASET, &error))
    }

    fn from_batch(batch: &RecordBatch, version: u16) -> Result<Vec<Self>, ArrowRowError> {
        let columns = BatchColumns::check::<Self>(batch, version)?;
        let runs = RunColumns::read(&columns)?;
        let reader = AssignmentColumns::new(&columns)?;
        runs.into_iter()
            .enumerate()
            .map(|(row, run)| {
                Ok(Self {
                    assignment: reader.assignment(row)?,
                    run,
                })
            })
            .collect()
    }
}

/// Groups by `entity_bucket`, then sorts by the key: `filing_id`, then `dimensions`. Each
/// `entity_bucket` starts a new row group.
impl PartOrder for FilingTemplateRow {
    fn write_sort_key(&self, byte_form: &mut ByteForm) {
        self.write_row_key(byte_form);
    }

    fn write_row_group_key(&self, byte_form: &mut ByteForm) {
        byte_form.integer(entity_bucket(&self.assignment.entity));
    }
}

impl DigestRow for FilingTemplateRow {
    /// Appends `filing_id`.
    fn write_group_id(&self, byte_form: &mut ByteForm) {
        byte_form.utf8(&self.assignment.filing.to_string());
    }

    /// Appends `filing_id`, then `dimensions`.
    fn write_row_key(&self, byte_form: &mut ByteForm) {
        byte_form.utf8(&self.assignment.filing.to_string());
        write_dimensions(byte_form, &self.assignment.dimensions);
    }

    fn write_row(&self, byte_form: &mut ByteForm) {
        let assignment = &self.assignment;
        byte_form
            .utf8(&assignment.filing.to_string())
            .utf8(assignment.entity.scheme())
            .utf8(assignment.entity.id());
        write_dimensions(byte_form, &assignment.dimensions);
        byte_form
            .utf8(assignment.template.as_str())
            .bool(assignment.classified)
            .utf8(assignment.rule.as_str())
            .utf8(assignment.release.id.as_str())
            .utf8(&assignment.release.checksum.to_string())
            .utf8(&assignment.reason)
            .list(assignment.inputs.len());
        for key in &assignment.inputs {
            write_fact_key(byte_form, key);
        }
        byte_form.integer(entity_bucket(&self.assignment.entity));
        self.run.write_digest(byte_form);
    }
}

/// Returns the schema of version 1.
fn schema_v1() -> SchemaRef {
    let text = |name: &str| Field::new(name, DataType::Utf8, false);
    let mut fields = vec![
        text("filing_id"),
        text("entity_scheme"),
        text("entity_id"),
        Field::new("dimensions", DataType::List(dimensions_item()), false),
        text("template"),
        Field::new("classified", DataType::Boolean, false),
        text("rule"),
        text("release_id"),
        text("release_checksum"),
        text("reason"),
        Field::new("inputs", DataType::List(fact_key_item()), false),
        Field::new("entity_bucket", DataType::UInt8, false),
    ];
    fields.extend(RunColumns::fields());
    Arc::new(Schema::new(fields))
}

/// The arrays of the [`TemplateAssignment`] columns of one batch.
struct AssignmentColumns<'a> {
    filing_ids: &'a StringArray,
    entity_schemes: &'a StringArray,
    entity_ids: &'a StringArray,
    dimensions: &'a ListArray,
    templates: &'a StringArray,
    classified: &'a BooleanArray,
    rules: &'a StringArray,
    release_ids: &'a StringArray,
    release_checksums: &'a StringArray,
    reasons: &'a StringArray,
    inputs: &'a ListArray,
    input_keys: FactKeyColumns<'a>,
    entity_buckets: &'a UInt8Array,
}

impl<'a> AssignmentColumns<'a> {
    /// Takes the arrays of the columns from a batch that passed the schema check.
    fn new(columns: &BatchColumns<'a>) -> Result<Self, ArrowRowError> {
        Ok(Self {
            filing_ids: columns.get("filing_id")?,
            entity_schemes: columns.get("entity_scheme")?,
            entity_ids: columns.get("entity_id")?,
            dimensions: columns.get("dimensions")?,
            templates: columns.get("template")?,
            classified: columns.get("classified")?,
            rules: columns.get("rule")?,
            release_ids: columns.get("release_id")?,
            release_checksums: columns.get("release_checksum")?,
            reasons: columns.get("reason")?,
            inputs: columns.get("inputs")?,
            input_keys: FactKeyColumns::new(columns)?,
            entity_buckets: columns.get("entity_bucket")?,
        })
    }

    /// Reads the assignment of one row, and checks the bucket of its entity.
    fn assignment(&self, row: usize) -> Result<TemplateAssignment, ArrowRowError> {
        let dataset = FilingTemplateRow::DATASET;
        let invalid = |column: &'static str| {
            move |source: InvalidValue| ArrowRowError::InvalidColumnValue {
                dataset,
                column,
                row,
                source,
            }
        };
        let entity = EntityId::new(self.entity_schemes.value(row), self.entity_ids.value(row))
            .map_err(invalid("entity_id"))?;
        let bucket = self.entity_buckets.value(row);
        let expected_bucket = entity_bucket(&entity);
        if bucket != expected_bucket {
            return Err(unexpected_value(
                dataset,
                "entity_bucket",
                row,
                format!("'{bucket}' differs from the bucket '{expected_bucket}' of the entity"),
            ));
        }
        Ok(TemplateAssignment {
            filing: FilingId::from_str(self.filing_ids.value(row)).map_err(invalid("filing_id"))?,
            entity,
            dimensions: dimensions_at(self.dimensions, row).map_err(invalid("dimensions"))?,
            template: self.template(row)?,
            classified: self.classified.value(row),
            rule: RuleId::from_str(self.rules.value(row)).map_err(invalid("rule"))?,
            release: TaxonomyRelease {
                id: TaxonomyReleaseId::new(self.release_ids.value(row))
                    .map_err(invalid("release_id"))?,
                checksum: Sha256::from_str(self.release_checksums.value(row))
                    .map_err(invalid("release_checksum"))?,
            },
            reason: self.reasons.value(row).to_owned(),
            inputs: item_range(self.inputs, row)
                .map(|item| self.input_keys.key(dataset, row, item))
                .collect::<Result<_, _>>()?,
        })
    }

    /// Reads the template of one row from its name.
    fn template(&self, row: usize) -> Result<Template, ArrowRowError> {
        let name = self.templates.value(row);
        Template::ALL
            .into_iter()
            .find(|template| template.as_str() == name)
            .ok_or_else(|| {
                unexpected_value(
                    FilingTemplateRow::DATASET,
                    "template",
                    row,
                    format!("unknown template '{name}'"),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use std::fmt::Debug;
    use std::hash::Hash;

    use pretty_assertions::assert_eq;
    use xbrl::core::fact::Dimensions;

    use super::*;
    use crate::datasets::columns::{list_array, string_struct_array};
    use crate::datasets::fixtures::{PARSE, entity, filing, full_key, golden_digest, sparse_key};
    use crate::datasets::implementations::run_columns::sample_run_columns;
    use crate::datasets::{FOLDER_LABELS, schema_text};
    use crate::shared::row_digest::{content_digest, group_hashes};

    /// The fixture rows: a consolidated company with one input, and a member with a non-ASCII name
    /// and two inputs.
    fn sample_rows() -> Vec<FilingTemplateRow> {
        let consolidated = FilingTemplateRow {
            assignment: TemplateAssignment {
                filing: filing("0000320193-26-000001"),
                entity: entity(),
                dimensions: Dimensions::default(),
                template: Template::Industrial,
                classified: true,
                rule: RuleId::from_str("us-gaap/template/default@1").expect(PARSE),
                release: TaxonomyRelease {
                    id: TaxonomyReleaseId::new("us-gaap/2026").expect(PARSE),
                    checksum: Sha256::from_str(
                        "a92083bfe2d99f604c258a3a192602c4e8c8292d08f51cd3d34db30b80353b3c",
                    )
                    .expect(PARSE),
                },
                reason: "No rule matched".to_owned(),
                inputs: vec![sparse_key()],
            },
            run: sample_run_columns(),
        };
        let mut member = consolidated.clone();
        member.assignment.dimensions =
            Dimensions::new([("ProductOrService", "SociétéGénérale株式会社")]).expect(PARSE);
        member.assignment.template = Template::BrokerDealer;
        member.assignment.classified = false;
        member.assignment.inputs = vec![full_key(), sparse_key()];
        vec![consolidated, member]
    }

    /// Returns the batch of the first fixture row, with the column `name` replaced by `column`.
    fn batch_with(name: &str, column: ArrayRef) -> RecordBatch {
        let batch = FilingTemplateRow::to_batch(&sample_rows()[..1])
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
        match FilingTemplateRow::from_batch(batch, 1) {
            Err(
                ArrowRowError::UnexpectedColumnValue { column, .. }
                | ArrowRowError::InvalidColumnValue { column, .. },
            ) => Some(column),
            _ => None,
        }
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_filing_template_row() {
        implements_auto_traits::<FilingTemplateRow>();
    }

    const fn implements_value_traits<T: Debug + Clone + PartialEq + Eq + Hash>() {}
    #[test]
    const fn should_implement_value_traits_for_filing_template_row() {
        implements_value_traits::<FilingTemplateRow>();
    }

    #[test]
    fn should_return_equal_rows_when_rows_pass_through_a_batch() {
        let rows = sample_rows();

        let expected_result = rows.clone();

        let batch = FilingTemplateRow::to_batch(&rows)
            .expect("Given rows whose values fit their columns, the batch should always build");
        let result = FilingTemplateRow::from_batch(&batch, FilingTemplateRow::SCHEMA_VERSION)
            .expect("Given a batch that `to_batch` built, the read should always succeed");

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_rows_when_the_batch_holds_no_rows() {
        let rows: Vec<FilingTemplateRow> = Vec::new();

        let expected_result: Vec<FilingTemplateRow> = Vec::new();

        let batch = FilingTemplateRow::to_batch(&rows)
            .expect("Given no rows, the batch should always build");
        let result = FilingTemplateRow::from_batch(&batch, FilingTemplateRow::SCHEMA_VERSION)
            .expect("Given a batch that `to_batch` built, the read should always succeed");

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_match_the_checked_in_snapshot_for_the_schema_of_version_1() {
        let schema =
            FilingTemplateRow::schema(1).expect("Given version 1, the schema should exist");

        let expected_result = include_str!("schema_v1.txt");

        let result = schema_text(&schema);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_no_field_after_a_folder_label_for_filing_templates() {
        let schema = FilingTemplateRow::schema(FilingTemplateRow::SCHEMA_VERSION)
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
    fn should_fail_when_the_entity_bucket_differs_from_the_bucket_of_the_entity() {
        let batch = batch_with("entity_bucket", Arc::new(UInt8Array::from(vec![61])));

        let expected_result = Err(ArrowRowError::UnexpectedColumnValue {
            dataset: "filing_templates",
            column: "entity_bucket",
            row: 0,
            reason: "'61' differs from the bucket '60' of the entity".to_owned(),
        });

        let result = FilingTemplateRow::from_batch(&batch, 1);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_schema_version_is_unknown() {
        let batch = FilingTemplateRow::to_batch(&sample_rows())
            .expect("Given rows whose values fit their columns, the batch should always build");

        let expected_result = Err(ArrowRowError::UnknownSchemaVersion {
            dataset: "filing_templates",
            version: 2,
        });

        let result = FilingTemplateRow::from_batch(&batch, 2);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_column_when_the_filing_id_breaks_its_form() {
        let batch = batch_with("filing_id", Arc::new(StringArray::from(vec!["0000320193"])));

        let expected_result = Some("filing_id");

        let result = failing_column(&batch);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_column_when_the_entity_id_is_empty() {
        let batch = batch_with("entity_id", Arc::new(StringArray::from(vec![""])));

        let expected_result = Some("entity_id");

        let result = failing_column(&batch);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_column_when_the_dimensions_name_an_axis_twice() {
        let item = dimensions_item();
        let pairs = string_struct_array(
            &item,
            vec![
                StringArray::from(vec!["ProductOrService", "ProductOrService"]),
                StringArray::from(vec!["Insurance", "Railroad"]),
            ],
        );
        let batch = batch_with("dimensions", list_array(item, vec![2], pairs));

        let expected_result = Some("dimensions");

        let result = failing_column(&batch);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_column_when_the_rule_breaks_its_form() {
        let batch = batch_with("rule", Arc::new(StringArray::from(vec!["deposits"])));

        let expected_result = Some("rule");

        let result = failing_column(&batch);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_column_when_the_release_id_breaks_its_form() {
        let batch = batch_with("release_id", Arc::new(StringArray::from(vec![""])));

        let expected_result = Some("release_id");

        let result = failing_column(&batch);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_column_when_the_release_checksum_is_not_hex() {
        let batch = batch_with("release_checksum", Arc::new(StringArray::from(vec!["abc"])));

        let expected_result = Some("release_checksum");

        let result = failing_column(&batch);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_template_is_unknown() {
        let batch = batch_with("template", Arc::new(StringArray::from(vec!["utility"])));

        let expected_result = Err(ArrowRowError::UnexpectedColumnValue {
            dataset: "filing_templates",
            column: "template",
            row: 0,
            reason: "unknown template 'utility'".to_owned(),
        });

        let result = FilingTemplateRow::from_batch(&batch, 1);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_the_entity_bucket_as_the_row_group_key_for_a_filing_template_row() {
        let row = sample_rows().remove(0);

        // marker 01 | length 00000002 | text 60
        let expected_result: &[u8] = b"\x01\x00\x00\x00\x0260";

        let mut byte_form = ByteForm::new();
        row.write_row_group_key(&mut byte_form);
        let result = byte_form.as_bytes();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_the_filing_id_as_the_digest_group() {
        let row = sample_rows().remove(1);

        let expected_result: &[u8] = b"\x01\x00\x00\x00\x18sec:0000320193-26-000001";

        let mut byte_form = ByteForm::new();
        row.write_group_id(&mut byte_form);
        let result = byte_form.as_bytes();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_the_filing_and_the_dimensions_as_the_row_key() {
        let mut row = sample_rows().remove(0);
        row.assignment.dimensions =
            Dimensions::new([("ProductOrService", "InsuranceAndOther")]).expect(PARSE);

        // filing_id | dimensions: list of 1, struct of 2
        let expected_result: &[u8] = b"\x01\x00\x00\x00\x18sec:0000320193-26-000001\
\x01\x00\x00\x00\x01\x01\x00\x00\x00\x02\
\x01\x00\x00\x00\x10ProductOrService\
\x01\x00\x00\x00\x11InsuranceAndOther";

        let mut byte_form = ByteForm::new();
        row.write_row_key(&mut byte_form);
        let result = byte_form.as_bytes();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_every_column_but_the_run_ids_in_schema_order_as_the_row() {
        let row = sample_rows().remove(0);

        // filing_id | entity_scheme | entity_id | dimensions empty | template | classified | rule |
        // release_id | release_checksum | reason | inputs: list of 1, struct of 9 (filing_id,
        // concept_family, concept_name, taxonomy_version null, period_end, quarters 4, unit null,
        // dimensions empty, copy_rank 1) | entity_bucket 60 | transform_version 1
        let expected_result: &[u8] = b"\x01\x00\x00\x00\x18sec:0000320193-26-000001\
\x01\x00\x00\x00\x16http://www.sec.gov/CIK\
\x01\x00\x00\x00\x0a0000320193\
\x01\x00\x00\x00\x00\
\x01\x00\x00\x00\x0aindustrial\
\x01\x00\x00\x00\x04true\
\x01\x00\x00\x00\x1aus-gaap/template/default@1\
\x01\x00\x00\x00\x0cus-gaap/2026\
\x01\x00\x00\x00\x40a92083bfe2d99f604c258a3a192602c4e8c8292d08f51cd3d34db30b80353b3c\
\x01\x00\x00\x00\x0fNo rule matched\
\x01\x00\x00\x00\x01\
\x01\x00\x00\x00\x09\
\x01\x00\x00\x00\x18sec:0000320193-26-000001\
\x01\x00\x00\x00\x07us-gaap\
\x01\x00\x00\x00\x08Revenues\
\x00\
\x01\x00\x00\x00\x0a2026-09-26\
\x01\x00\x00\x00\x014\
\x00\
\x01\x00\x00\x00\x00\
\x01\x00\x00\x00\x011\
\x01\x00\x00\x00\x0260\
\x01\x00\x00\x00\x011";

        let mut byte_form = ByteForm::new();
        row.write_row(&mut byte_form);
        let result = byte_form.as_bytes();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_match_the_golden_digest_for_the_filing_template_rows() {
        let rows = sample_rows();

        let expected_result = golden_digest(FilingTemplateRow::DATASET);

        let result = content_digest(group_hashes(&rows))
            .ok()
            .map(|digest| digest.to_string());

        assert_eq!(result, expected_result);
    }
}

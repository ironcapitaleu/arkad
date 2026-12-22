//! # Filing Template Row
//!
//! Provides [`FilingTemplateRow`], one row of the dataset `filing_templates`: a
//! [`TemplateAssignment`], its entity bucket, and its [`RunColumns`].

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
    BatchColumns, FactKeyColumns, check_entity_bucket, dimensions_array, dimensions_at,
    dimensions_item, fact_key_item, fact_keys_array, failed_batch, item_range, unexpected_value,
};
use crate::datasets::{ArrowRow, ArrowRowError, RunColumns};

/// One row of `filing_templates`: the industry template of one filing.
///
/// The key of a row is `filing_id` and `dimensions`, within one source.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FilingTemplateRow {
    /// The template of the filing, with the rule that chose it and what the rule read.
    pub assignment: TemplateAssignment,
    /// The entity bucket of the entity, from 0 to 63, as
    /// [`entity_bucket`](crate::shared::entity_bucket::entity_bucket) computes it.
    /// [`FilingTemplateRow::to_batch`] and [`FilingTemplateRow::from_batch`] reject 64 or more.
    pub entity_bucket: u8,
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
        for (index, row) in rows.iter().enumerate() {
            check_entity_bucket(Self::DATASET, index, row.entity_bucket)?;
        }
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
                rows.iter().map(|row| row.entity_bucket),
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
        let entity_buckets = columns.get::<UInt8Array>("entity_bucket")?;
        let reader = AssignmentColumns::new(&columns)?;
        runs.into_iter()
            .enumerate()
            .map(|(row, run)| {
                let entity_bucket = entity_buckets.value(row);
                check_entity_bucket(Self::DATASET, row, entity_bucket)?;
                Ok(Self {
                    assignment: reader.assignment(row)?,
                    entity_bucket,
                    run,
                })
            })
            .collect()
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
        })
    }

    /// Reads the assignment of one row.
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
        Ok(TemplateAssignment {
            filing: FilingId::from_str(self.filing_ids.value(row)).map_err(invalid("filing_id"))?,
            entity: EntityId::new(self.entity_schemes.value(row), self.entity_ids.value(row))
                .map_err(invalid("entity_id"))?,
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
    use crate::datasets::fixtures::{PARSE, entity, filing, full_key, sparse_key};
    use crate::datasets::implementations::run_columns::sample_run_columns;
    use crate::datasets::{FOLDER_LABELS, schema_text};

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
            entity_bucket: 7,
            run: sample_run_columns(),
        };
        let mut member = consolidated.clone();
        member.assignment.dimensions =
            Dimensions::new([("ProductOrService", "SociétéGénérale株式会社")]).expect(PARSE);
        member.assignment.template = Template::BrokerDealer;
        member.assignment.classified = false;
        member.assignment.inputs = vec![full_key(), sparse_key()];
        member.entity_bucket = 63;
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
    fn should_fail_to_write_when_the_entity_bucket_is_64() {
        let mut rows = sample_rows();
        rows[1].entity_bucket = 64;

        let expected_result = Err(ArrowRowError::UnexpectedColumnValue {
            dataset: "filing_templates",
            column: "entity_bucket",
            row: 1,
            reason: "'64' is not below the bucket count 64".to_owned(),
        });

        let result = FilingTemplateRow::to_batch(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_to_read_when_the_entity_bucket_is_64() {
        let batch = batch_with("entity_bucket", Arc::new(UInt8Array::from(vec![64])));

        let expected_result = Err(ArrowRowError::UnexpectedColumnValue {
            dataset: "filing_templates",
            column: "entity_bucket",
            row: 0,
            reason: "'64' is not below the bucket count 64".to_owned(),
        });

        let result = FilingTemplateRow::from_batch(&batch, 1);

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
}

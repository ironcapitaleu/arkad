//! # Taxonomy Element Row
//!
//! Provides [`TaxonomyElementRow`], one row of the dataset `taxonomy_elements`: the
//! [`ElementReference`] of one element of a release, or of an element that the release removed,
//! and its [`RunColumns`].

use std::str::FromStr;
use std::sync::Arc;

use arrow::array::{ArrayRef, RecordBatch, StringArray};
use arrow::datatypes::{DataType, Field, Schema, SchemaRef};
use xbrl::core::concept::{ConceptName, NamespaceFamily};
use xbrl::core::invalid_value::InvalidValue;
use xbrl::core::release::{Sha256, TaxonomyRelease, TaxonomyReleaseId};
use xbrl::core::taxonomy::reference::{Balance, ElementReference, PeriodType};

use crate::datasets::columns::{
    BatchColumns, failed_batch, nullable, unexpected_value, utf8_or_null,
};
use crate::datasets::{ArrowRow, ArrowRowError, PartOrder, RunColumns};
use crate::shared::row_digest::{ByteForm, DigestRow};

/// One row of `taxonomy_elements`: one element of the release that a release job writes.
///
/// The column `defined_in` holds `element.release` if it differs from `release.id`, and null
/// otherwise. So an element of the release has a null `defined_in`, and a removed element names
/// the last release that defines it. [`TaxonomyElementRow::from_batch`] rejects a `defined_in`
/// equal to `release_id`, because [`TaxonomyElementRow::to_batch`] never writes that value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaxonomyElementRow {
    /// The release that the job writes, for example `us-gaap/2026`.
    pub release: TaxonomyRelease,
    /// The reference data of the element. Its `release` names the release the data comes from.
    pub element: ElementReference,
    /// The release of the deprecation date in the standard label of a removed element, or `None`
    /// for an element of the release and for a label that names no date.
    /// [`TaxonomyElementRow::to_batch`] and [`TaxonomyElementRow::from_batch`] reject a value for
    /// an element whose `element.release` equals `release.id`.
    pub retired_in: Option<TaxonomyReleaseId>,
    /// The version of the transform output and the run that wrote the row.
    pub run: RunColumns,
}

impl TaxonomyElementRow {
    /// Returns the release the data comes from, or `None` if it is the release of the row.
    fn defined_in(&self) -> Option<&TaxonomyReleaseId> {
        (self.element.release != self.release.id).then_some(&self.element.release)
    }

    /// Returns the error for row `row` if it has a `retired_in` but no `defined_in`, because
    /// only a removed element retires.
    fn check_retired(&self, row: usize) -> Result<(), ArrowRowError> {
        if self.retired_in.is_none() || self.defined_in().is_some() {
            return Ok(());
        }
        Err(unexpected_value(
            Self::DATASET,
            "retired_in",
            row,
            "set for an element whose data comes from the release of the row".to_owned(),
        ))
    }
}

impl ArrowRow for TaxonomyElementRow {
    const DATASET: &'static str = "taxonomy_elements";
    const SCHEMA_VERSION: u16 = 1;

    fn schema(version: u16) -> Option<SchemaRef> {
        (version == 1).then(schema_v1)
    }

    fn to_batch(rows: &[Self]) -> Result<RecordBatch, ArrowRowError> {
        for (row, element_row) in rows.iter().enumerate() {
            element_row.check_retired(row)?;
        }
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
            text(|row| Some(row.element.concept.family().as_str())),
            text(|row| Some(row.element.concept.local_name())),
            text(|row| Some(&row.element.label)),
            text(|row| Some(&row.element.data_type)),
            text(|row| row.element.balance.map(balance_name)),
            text(|row| Some(period_type_name(row.element.period_type))),
            text(|row| row.defined_in().map(TaxonomyReleaseId::as_str)),
            text(|row| row.retired_in.as_ref().map(TaxonomyReleaseId::as_str)),
        ];
        let runs: Vec<RunColumns> = rows.iter().map(|row| row.run).collect();
        columns.extend(RunColumns::arrays(&runs));
        RecordBatch::try_new(schema_v1(), columns)
            .map_err(|error| failed_batch(Self::DATASET, &error))
    }

    fn from_batch(batch: &RecordBatch, version: u16) -> Result<Vec<Self>, ArrowRowError> {
        let columns = BatchColumns::check::<Self>(batch, version)?;
        let runs = RunColumns::read(&columns)?;
        let reader = ElementColumns::new(&columns)?;
        runs.into_iter()
            .enumerate()
            .map(|(row, run)| {
                let element_row = reader.row(row, run)?;
                element_row.check_retired(row)?;
                Ok(element_row)
            })
            .collect()
    }
}

/// Sorts by `concept_family`, then by `concept_name`.
impl PartOrder for TaxonomyElementRow {
    fn write_sort_key(&self, byte_form: &mut ByteForm) {
        self.write_row_key(byte_form);
    }
}

impl DigestRow for TaxonomyElementRow {
    /// Appends `release_id`.
    fn write_group_id(&self, byte_form: &mut ByteForm) {
        byte_form.utf8(self.release.id.as_str());
    }

    /// Appends `concept_family`, then `concept_name`.
    fn write_row_key(&self, byte_form: &mut ByteForm) {
        byte_form
            .utf8(self.element.concept.family().as_str())
            .utf8(self.element.concept.local_name());
    }

    fn write_row(&self, byte_form: &mut ByteForm) {
        let element = &self.element;
        byte_form
            .utf8(self.release.id.as_str())
            .utf8(&self.release.checksum.to_string())
            .utf8(element.concept.family().as_str())
            .utf8(element.concept.local_name())
            .utf8(&element.label)
            .utf8(&element.data_type);
        utf8_or_null(byte_form, element.balance.map(balance_name));
        byte_form.utf8(period_type_name(element.period_type));
        utf8_or_null(byte_form, self.defined_in().map(TaxonomyReleaseId::as_str));
        utf8_or_null(
            byte_form,
            self.retired_in.as_ref().map(TaxonomyReleaseId::as_str),
        );
        self.run.write_digest(byte_form);
    }
}

/// Returns the schema of version 1.
fn schema_v1() -> SchemaRef {
    let text = |name: &str, nullable: bool| Field::new(name, DataType::Utf8, nullable);
    let mut fields = vec![
        text("release_id", false),
        text("release_checksum", false),
        text("concept_family", false),
        text("concept_name", false),
        text("label", false),
        text("data_type", false),
        text("balance", true),
        text("period_type", false),
        text("defined_in", true),
        text("retired_in", true),
    ];
    fields.extend(RunColumns::fields());
    Arc::new(Schema::new(fields))
}

/// Returns the value of the XBRL attribute `balance`: `debit` or `credit`.
const fn balance_name(balance: Balance) -> &'static str {
    match balance {
        Balance::Debit => "debit",
        Balance::Credit => "credit",
    }
}

/// Returns the value of the XBRL attribute `periodType`: `instant` or `duration`.
const fn period_type_name(period_type: PeriodType) -> &'static str {
    match period_type {
        PeriodType::Instant => "instant",
        PeriodType::Duration => "duration",
    }
}

/// The arrays of the element columns of one batch.
struct ElementColumns<'a> {
    dataset: &'static str,
    release_ids: &'a StringArray,
    release_checksums: &'a StringArray,
    concept_families: &'a StringArray,
    concept_names: &'a StringArray,
    labels: &'a StringArray,
    data_types: &'a StringArray,
    balances: &'a StringArray,
    period_types: &'a StringArray,
    defined_in: &'a StringArray,
    retired_in: &'a StringArray,
}

impl<'a> ElementColumns<'a> {
    /// Takes the arrays of the element columns from a batch that passed the schema check.
    fn new(columns: &BatchColumns<'a>) -> Result<Self, ArrowRowError> {
        Ok(Self {
            dataset: columns.dataset(),
            release_ids: columns.get("release_id")?,
            release_checksums: columns.get("release_checksum")?,
            concept_families: columns.get("concept_family")?,
            concept_names: columns.get("concept_name")?,
            labels: columns.get("label")?,
            data_types: columns.get("data_type")?,
            balances: columns.get("balance")?,
            period_types: columns.get("period_type")?,
            defined_in: columns.get("defined_in")?,
            retired_in: columns.get("retired_in")?,
        })
    }

    /// Reads the row `row`, with its run columns `run`.
    fn row(&self, row: usize, run: RunColumns) -> Result<TaxonomyElementRow, ArrowRowError> {
        let invalid = |column: &'static str| {
            move |source: InvalidValue| ArrowRowError::InvalidColumnValue {
                dataset: self.dataset,
                column,
                row,
                source,
            }
        };
        let release_id = |column, text| TaxonomyReleaseId::new(text).map_err(invalid(column));
        let release = TaxonomyRelease {
            id: release_id("release_id", self.release_ids.value(row))?,
            checksum: Sha256::from_str(self.release_checksums.value(row))
                .map_err(invalid("release_checksum"))?,
        };
        let element = ElementReference {
            concept: ConceptName::new(
                NamespaceFamily::new(self.concept_families.value(row))
                    .map_err(invalid("concept_family"))?,
                self.concept_names.value(row),
            )
            .map_err(invalid("concept_name"))?,
            release: match nullable(self.defined_in, row) {
                Some(text) if text == release.id.as_str() => {
                    return Err(unexpected_value(
                        self.dataset,
                        "defined_in",
                        row,
                        "equal to the release of the row".to_owned(),
                    ));
                }
                Some(text) => release_id("defined_in", text)?,
                None => release.id.clone(),
            },
            label: self.labels.value(row).to_owned(),
            data_type: self.data_types.value(row).to_owned(),
            balance: nullable(self.balances, row)
                .map(|text| self.balance(row, text))
                .transpose()?,
            period_type: self.period_type(row)?,
        };
        Ok(TaxonomyElementRow {
            release,
            element,
            retired_in: nullable(self.retired_in, row)
                .map(|text| release_id("retired_in", text))
                .transpose()?,
            run,
        })
    }

    /// Reads the balance `text` of row `row`.
    fn balance(&self, row: usize, text: &str) -> Result<Balance, ArrowRowError> {
        [Balance::Debit, Balance::Credit]
            .into_iter()
            .find(|balance| balance_name(*balance) == text)
            .ok_or_else(|| {
                unexpected_value(
                    self.dataset,
                    "balance",
                    row,
                    format!("unknown balance '{text}'"),
                )
            })
    }

    /// Reads the period type of row `row`.
    fn period_type(&self, row: usize) -> Result<PeriodType, ArrowRowError> {
        let text = self.period_types.value(row);
        [PeriodType::Instant, PeriodType::Duration]
            .into_iter()
            .find(|period_type| period_type_name(*period_type) == text)
            .ok_or_else(|| {
                unexpected_value(
                    self.dataset,
                    "period_type",
                    row,
                    format!("unknown period type '{text}'"),
                )
            })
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

    /// Returns the release ID `text`.
    fn release_id(text: &str) -> TaxonomyReleaseId {
        TaxonomyReleaseId::new(text).expect(PARSE)
    }

    /// Returns a row of the release `us-gaap/2026` for the `us-gaap` element `name`, with data of
    /// the release `defined_in`.
    fn element_row(name: &str, defined_in: &str) -> TaxonomyElementRow {
        TaxonomyElementRow {
            release: TaxonomyRelease {
                id: release_id("us-gaap/2026"),
                checksum: Sha256::from_str(
                    "a92083bfe2d99f604c258a3a192602c4e8c8292d08f51cd3d34db30b80353b3c",
                )
                .expect(PARSE),
            },
            element: ElementReference {
                concept: ConceptName::new(NamespaceFamily::new("us-gaap").expect(PARSE), name)
                    .expect(PARSE),
                release: release_id(defined_in),
                label: "Revenues".to_owned(),
                data_type: "xbrli:monetaryItemType".to_owned(),
                balance: Some(Balance::Credit),
                period_type: PeriodType::Duration,
            },
            retired_in: None,
            run: sample_run_columns(),
        }
    }

    /// The fixture rows: an element of the release with a non-ASCII label, a removed element
    /// with its deprecation release, and an element with every nullable field empty.
    fn sample_rows() -> Vec<TaxonomyElementRow> {
        let mut current = element_row("Revenues", "us-gaap/2026");
        current.element.label = "Revenue from Société Générale, 株式会社".to_owned();
        let mut removed = element_row("SalesRevenueNet", "us-gaap/2020");
        removed.element.label = "Revenue, Net (Deprecated 2018-01-31)".to_owned();
        removed.retired_in = Some(release_id("us-gaap/2018"));
        let mut empty = element_row("Cash", "us-gaap/2026");
        empty.element.data_type = "xbrli:stringItemType".to_owned();
        empty.element.balance = None;
        empty.element.period_type = PeriodType::Instant;
        vec![current, removed, empty]
    }

    /// Returns the batch of the first fixture row, with the column `name` replaced by `column`.
    fn batch_with(name: &str, column: ArrayRef) -> RecordBatch {
        let batch = TaxonomyElementRow::to_batch(&sample_rows()[..1])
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
        match TaxonomyElementRow::from_batch(batch, 1) {
            Err(
                ArrowRowError::UnexpectedColumnValue { column, .. }
                | ArrowRowError::InvalidColumnValue { column, .. },
            ) => Some(column),
            _ => None,
        }
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_taxonomy_element_row() {
        implements_auto_traits::<TaxonomyElementRow>();
    }

    const fn implements_value_traits<T: Debug + Clone + PartialEq + Eq>() {}
    #[test]
    const fn should_implement_value_traits_for_taxonomy_element_row() {
        implements_value_traits::<TaxonomyElementRow>();
    }

    #[test]
    fn should_return_equal_rows_when_rows_pass_through_a_batch() {
        let rows = sample_rows();

        let expected_result = sample_rows();

        let batch = TaxonomyElementRow::to_batch(&rows)
            .expect("Given rows whose values fit their columns, the batch should always build");
        let result = TaxonomyElementRow::from_batch(&batch, TaxonomyElementRow::SCHEMA_VERSION)
            .expect("Given a batch that `to_batch` built, the read should always succeed");

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_match_the_checked_in_snapshot_for_the_schema_of_version_1() {
        let schema =
            TaxonomyElementRow::schema(1).expect("Given version 1, the schema should exist");

        let expected_result = include_str!("schema_v1.txt");

        let result = schema_text(&schema);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_no_field_after_a_folder_label_for_taxonomy_elements() {
        let schema = TaxonomyElementRow::schema(TaxonomyElementRow::SCHEMA_VERSION)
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
        let rows = sample_rows();
        let batch = TaxonomyElementRow::to_batch(&rows)
            .expect("Given rows whose values fit their columns, the batch should always build");

        let expected_result = Err(ArrowRowError::UnknownSchemaVersion {
            dataset: "taxonomy_elements",
            version: 2,
        });

        let result = TaxonomyElementRow::from_batch(&batch, 2);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_defined_in_only_when_the_data_comes_from_another_release() {
        let rows = sample_rows();

        let expected_result = StringArray::from(vec![None, Some("us-gaap/2020"), None]);

        let batch = TaxonomyElementRow::to_batch(&rows)
            .expect("Given rows whose values fit their columns, the batch should always build");
        let result = batch
            .column_by_name("defined_in")
            .and_then(|column| column.as_any().downcast_ref::<StringArray>())
            .expect("Given a batch that `to_batch` built, `defined_in` should always be text")
            .clone();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_balance_is_unknown() {
        let batch = batch_with("balance", Arc::new(StringArray::from(vec!["Credit"])));

        let expected_result = Err(ArrowRowError::UnexpectedColumnValue {
            dataset: "taxonomy_elements",
            column: "balance",
            row: 0,
            reason: "unknown balance 'Credit'".to_owned(),
        });

        let result = TaxonomyElementRow::from_batch(&batch, 1);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_period_type_is_unknown() {
        let batch = batch_with("period_type", Arc::new(StringArray::from(vec!["forever"])));

        let expected_result = Err(ArrowRowError::UnexpectedColumnValue {
            dataset: "taxonomy_elements",
            column: "period_type",
            row: 0,
            reason: "unknown period type 'forever'".to_owned(),
        });

        let result = TaxonomyElementRow::from_batch(&batch, 1);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_column_when_retired_in_is_empty() {
        let batch = batch_with("retired_in", Arc::new(StringArray::from(vec![""])));

        let expected_result = Some("retired_in");

        let result = failing_column(&batch);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_to_write_when_an_element_of_the_release_has_retired_in() {
        let mut row = element_row("Revenues", "us-gaap/2026");
        row.retired_in = Some(release_id("us-gaap/2025"));
        let rows = vec![row];

        let expected_result = Err(ArrowRowError::UnexpectedColumnValue {
            dataset: "taxonomy_elements",
            column: "retired_in",
            row: 0,
            reason: "set for an element whose data comes from the release of the row".to_owned(),
        });

        let result = TaxonomyElementRow::to_batch(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_an_element_of_the_release_has_retired_in() {
        let batch = batch_with(
            "retired_in",
            Arc::new(StringArray::from(vec!["us-gaap/2025"])),
        );

        let expected_result = Err(ArrowRowError::UnexpectedColumnValue {
            dataset: "taxonomy_elements",
            column: "retired_in",
            row: 0,
            reason: "set for an element whose data comes from the release of the row".to_owned(),
        });

        let result = TaxonomyElementRow::from_batch(&batch, 1);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_defined_in_equals_the_release_of_the_row() {
        let batch = batch_with(
            "defined_in",
            Arc::new(StringArray::from(vec!["us-gaap/2026"])),
        );

        let expected_result = Err(ArrowRowError::UnexpectedColumnValue {
            dataset: "taxonomy_elements",
            column: "defined_in",
            row: 0,
            reason: "equal to the release of the row".to_owned(),
        });

        let result = TaxonomyElementRow::from_batch(&batch, 1);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_column_when_defined_in_is_empty() {
        let batch = batch_with("defined_in", Arc::new(StringArray::from(vec![""])));

        let expected_result = Some("defined_in");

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
    fn should_name_the_column_when_the_concept_family_is_empty() {
        let batch = batch_with("concept_family", Arc::new(StringArray::from(vec![""])));

        let expected_result = Some("concept_family");

        let result = failing_column(&batch);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_the_release_as_the_digest_group() {
        let row = element_row("Revenues", "us-gaap/2026");

        // marker 01 | length 0000000c | text us-gaap/2026
        let expected_result: &[u8] = b"\x01\x00\x00\x00\x0cus-gaap/2026";

        let mut byte_form = ByteForm::new();
        row.write_group_id(&mut byte_form);
        let result = byte_form.as_bytes();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_the_family_and_the_name_as_the_row_key() {
        let row = element_row("Revenues", "us-gaap/2026");

        // concept_family | concept_name
        let expected_result: &[u8] = b"\x01\x00\x00\x00\x07us-gaap\x01\x00\x00\x00\x08Revenues";

        let mut byte_form = ByteForm::new();
        row.write_row_key(&mut byte_form);
        let result = byte_form.as_bytes();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_every_column_but_the_run_ids_in_schema_order_as_the_row() {
        let row = sample_rows().remove(1);

        // release_id | release_checksum | concept_family | concept_name | label | data_type |
        // balance | period_type | defined_in | retired_in | transform_version 1
        let expected_result: &[u8] = b"\x01\x00\x00\x00\x0cus-gaap/2026\
\x01\x00\x00\x00\x40a92083bfe2d99f604c258a3a192602c4e8c8292d08f51cd3d34db30b80353b3c\
\x01\x00\x00\x00\x07us-gaap\
\x01\x00\x00\x00\x0fSalesRevenueNet\
\x01\x00\x00\x00\x24Revenue, Net (Deprecated 2018-01-31)\
\x01\x00\x00\x00\x16xbrli:monetaryItemType\
\x01\x00\x00\x00\x06credit\
\x01\x00\x00\x00\x08duration\
\x01\x00\x00\x00\x0cus-gaap/2020\
\x01\x00\x00\x00\x0cus-gaap/2018\
\x01\x00\x00\x00\x011";

        let mut byte_form = ByteForm::new();
        row.write_row(&mut byte_form);
        let result = byte_form.as_bytes();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_match_the_golden_digest_for_the_taxonomy_element_rows() {
        let rows = sample_rows();

        let expected_result = golden_digest(TaxonomyElementRow::DATASET);

        let result = content_digest(group_hashes(&rows))
            .ok()
            .map(|digest| digest.to_string());

        assert_eq!(result, expected_result);
    }
}

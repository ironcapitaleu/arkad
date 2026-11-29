//! # Standardized Fact Row
//!
//! Provides [`StandardizedFactRow`], one row of the dataset `standardized_facts`: a
//! [`StandardizedFact`], its [`FactChange`], the start time of the series run, and its
//! [`RunColumns`].

use std::str::FromStr;
use std::sync::Arc;

use arrow::array::{
    ArrayRef, BooleanArray, Date32Array, Decimal128Array, ListArray, RecordBatch, StringArray,
    TimestampMillisecondArray, UInt8Array, UInt16Array,
};
use arrow::datatypes::{DataType, Field, Schema, SchemaRef};
use jiff::Timestamp;
use xbrl::core::elements::CanonicalElementKind;
use xbrl::core::filing::EntityId;
use xbrl::core::invalid_value::InvalidValue;
use xbrl::core::release::{Sha256, TaxonomyRelease, TaxonomyReleaseId};
use xbrl::core::rule::RuleId;
use xbrl::core::scope::Scope;
use xbrl::core::standardized::StandardizedFact;
use xbrl::core::unit::Unit;

use crate::datasets::columns::{
    BatchColumns, FactKeyColumns, confidence_from_name, date32, decimal128_array, dimensions_array,
    dimensions_at, dimensions_item, fact_key_item, fact_keys_array, failed_batch, item_range,
    nullable, number_from_decimal128, period_from_columns, timestamp_array,
    timestamp_from_milliseconds, timestamp_type, unexpected_value, utf8_or_null, write_dimensions,
    write_fact_key,
};
use crate::datasets::constants::{DECIMAL_PRECISION, DECIMAL_SCALE};
use crate::datasets::{ArrowRow, ArrowRowError, PartOrder, RunColumns, SeriesChange, SeriesRow};
use crate::shared::entity_bucket::entity_bucket;
use crate::shared::row_digest::{ByteForm, DigestRow};

/// One row of `standardized_facts`: a standardized fact as one series run wrote it.
///
/// The `entity_bucket` column holds the bucket of the entity, as [`entity_bucket()`] computes it.
/// A series task reads the row groups of its buckets. [`StandardizedFactRow::from_batch`] rejects
/// a row whose bucket differs from the bucket of its entity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StandardizedFactRow {
    /// The standardized fact.
    pub fact: StandardizedFact,
    /// The change of the fact against the current value of its key.
    pub change: FactChange,
    /// The start time of the series run that computed the row. The part below one millisecond
    /// does not reach the batch.
    pub computed_at: Timestamp,
    /// The version of the transform output and the run that wrote the row.
    pub run: RunColumns,
}

/// The change of a row of `standardized_facts`: the text of the `change` column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FactChange {
    /// The key has no current value.
    New,
    /// The value of the key differs from its current value.
    Changed,
    /// The run gives no value for a key that has a current value.
    Removed,
}

impl FactChange {
    /// Returns the text of the `change` column: `new`, `changed`, or `removed`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::New => "new",
            Self::Changed => "changed",
            Self::Removed => "removed",
        }
    }

    /// Returns the change whose text is `text`, or `None` if no change has it.
    #[must_use]
    pub fn from_name(text: &str) -> Option<Self> {
        [Self::New, Self::Changed, Self::Removed]
            .into_iter()
            .find(|change| change.as_str() == text)
    }
}

impl ArrowRow for StandardizedFactRow {
    const DATASET: &'static str = "standardized_facts";
    const SCHEMA_VERSION: u16 = 1;

    fn schema(version: u16) -> Option<SchemaRef> {
        (version == 1).then(schema_v1)
    }

    fn to_batch(rows: &[Self]) -> Result<RecordBatch, ArrowRowError> {
        let facts = || rows.iter().map(|row| &row.fact);
        let text = |value: fn(&StandardizedFact) -> Option<String>| -> ArrayRef {
            Arc::new(StringArray::from_iter(facts().map(value)))
        };
        let mut columns: Vec<ArrayRef> = vec![
            text(|fact| Some(fact.entity.scheme().to_owned())),
            text(|fact| Some(fact.entity.id().to_owned())),
            text(|fact| Some(fact.concept.name().to_owned())),
            Arc::new(Date32Array::from_iter_values(
                facts().map(|fact| date32(fact.period.end())),
            )),
            Arc::new(Date32Array::from_iter(
                facts().map(|fact| fact.period.start().map(date32)),
            )),
            Arc::new(UInt16Array::from_iter_values(
                facts().map(|fact| fact.period.quarters()),
            )),
            dimensions_array(facts().map(|fact| &fact.dimensions)),
            text(|fact| Some(fact.unit.to_string())),
            decimal128_array(
                Self::DATASET,
                "value",
                facts().map(|fact| Some(&fact.value)),
            )?,
            text(|fact| Some(fact.confidence.to_string())),
            text(|fact| Some(fact.rule.to_string())),
            text(|fact| Some(fact.release.id.to_string())),
            text(|fact| Some(fact.release.checksum.to_string())),
            fact_keys_array(Self::DATASET, facts().map(|fact| fact.inputs.as_slice()))?,
            Arc::new(BooleanArray::from_iter(
                facts().map(|fact| Some(fact.restated)),
            )),
            text(|fact| fact.scope.map(|scope| scope.to_string())),
            Arc::new(StringArray::from_iter_values(
                rows.iter().map(|row| row.change.as_str()),
            )),
            timestamp_array(rows.iter().map(|row| Some(row.computed_at))),
            Arc::new(UInt8Array::from_iter_values(
                facts().map(|fact| entity_bucket(&fact.entity)),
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
        let reader = StandardizedFactColumns::new(&columns)?;
        runs.into_iter()
            .enumerate()
            .map(|(row, run)| reader.row(row, run))
            .collect()
    }
}

/// Groups by `entity_bucket`, then sorts by the row key, which starts with the entity. Each
/// `entity_bucket` starts a new row group.
impl PartOrder for StandardizedFactRow {
    fn write_sort_key(&self, byte_form: &mut ByteForm) {
        self.write_row_key(byte_form);
    }

    fn write_row_group_key(&self, byte_form: &mut ByteForm) {
        byte_form.integer(entity_bucket(&self.fact.entity));
    }
}

impl DigestRow for StandardizedFactRow {
    /// Appends `entity_scheme`, then `entity_id`.
    fn write_group_id(&self, byte_form: &mut ByteForm) {
        byte_form
            .utf8(self.fact.entity.scheme())
            .utf8(self.fact.entity.id());
    }

    /// Appends the entity, `concept`, `period_end`, `quarters`, `period_start` if `quarters` is 0,
    /// `unit`, and `dimensions`.
    ///
    /// A duration of 0 quarters is a short duration, and its start is part of the key. An instant
    /// has 0 quarters and no start, so it appends a null.
    fn write_row_key(&self, byte_form: &mut ByteForm) {
        let fact = &self.fact;
        byte_form
            .utf8(fact.entity.scheme())
            .utf8(fact.entity.id())
            .utf8(fact.concept.name())
            .date(fact.period.end())
            .integer(fact.period.quarters());
        if fact.period.quarters() == 0 {
            write_start(byte_form, fact);
        }
        byte_form.utf8(&fact.unit.to_string());
        write_dimensions(byte_form, &fact.dimensions);
    }

    fn write_row(&self, byte_form: &mut ByteForm) {
        write_fact_columns(byte_form, &self.fact);
        byte_form
            .utf8(self.change.as_str())
            .integer(entity_bucket(&self.fact.entity));
        self.run.write_digest(byte_form);
    }
}

impl SeriesRow for StandardizedFactRow {
    /// Appends the columns of [`DigestRow::write_row`] without `change` and the run columns.
    fn write_compared(&self, byte_form: &mut ByteForm) {
        write_fact_columns(byte_form, &self.fact);
        byte_form.integer(entity_bucket(&self.fact.entity));
    }

    fn computed_at(&self) -> Option<Timestamp> {
        Some(self.computed_at)
    }

    fn is_closed(&self) -> bool {
        self.change == FactChange::Removed
    }

    fn with_change(self, change: SeriesChange, computed_at: Timestamp, run: RunColumns) -> Self {
        let change = match change {
            SeriesChange::New => FactChange::New,
            SeriesChange::Changed => FactChange::Changed,
            SeriesChange::Closed => FactChange::Removed,
        };
        Self {
            change,
            computed_at,
            run,
            ..self
        }
    }
}

/// Appends the columns from `entity_scheme` to `scope`, in schema order.
fn write_fact_columns(byte_form: &mut ByteForm, fact: &StandardizedFact) {
    byte_form
        .utf8(fact.entity.scheme())
        .utf8(fact.entity.id())
        .utf8(fact.concept.name())
        .date(fact.period.end());
    write_start(byte_form, fact);
    byte_form.integer(fact.period.quarters());
    write_dimensions(byte_form, &fact.dimensions);
    byte_form
        .utf8(&fact.unit.to_string())
        .decimal(&fact.value)
        .utf8(&fact.confidence.to_string())
        .utf8(fact.rule.as_str())
        .utf8(fact.release.id.as_str())
        .utf8(&fact.release.checksum.to_string())
        .list(fact.inputs.len());
    for key in &fact.inputs {
        write_fact_key(byte_form, key);
    }
    byte_form.bool(fact.restated);
    utf8_or_null(
        byte_form,
        fact.scope.map(|scope| scope.to_string()).as_deref(),
    );
}

/// Appends the start of the period, or a null for an instant.
fn write_start(byte_form: &mut ByteForm, fact: &StandardizedFact) {
    match fact.period.start() {
        Some(start) => byte_form.date(start),
        None => byte_form.null(),
    };
}

/// Returns the schema of version 1.
fn schema_v1() -> SchemaRef {
    let text = |name: &str, nullable: bool| Field::new(name, DataType::Utf8, nullable);
    let date = |name: &str, nullable: bool| Field::new(name, DataType::Date32, nullable);
    let mut fields = vec![
        text("entity_scheme", false),
        text("entity_id", false),
        text("concept", false),
        date("period_end", false),
        date("period_start", true),
        Field::new("quarters", DataType::UInt16, false),
        Field::new("dimensions", DataType::List(dimensions_item()), false),
        text("unit", false),
        Field::new(
            "value",
            DataType::Decimal128(DECIMAL_PRECISION, DECIMAL_SCALE),
            false,
        ),
        text("confidence", false),
        text("rule", false),
        text("release_id", false),
        text("release_checksum", false),
        Field::new("inputs", DataType::List(fact_key_item()), false),
        Field::new("restated", DataType::Boolean, false),
        text("scope", true),
        text("change", false),
        Field::new("computed_at", timestamp_type(), false),
        Field::new("entity_bucket", DataType::UInt8, false),
    ];
    fields.extend(RunColumns::fields());
    Arc::new(Schema::new(fields))
}

/// The arrays of the columns of one batch of `standardized_facts`, without the run columns.
struct StandardizedFactColumns<'a> {
    dataset: &'static str,
    entity_schemes: &'a StringArray,
    entity_ids: &'a StringArray,
    concepts: &'a StringArray,
    period_ends: &'a Date32Array,
    period_starts: &'a Date32Array,
    quarters: &'a UInt16Array,
    dimensions: &'a ListArray,
    units: &'a StringArray,
    values: &'a Decimal128Array,
    confidences: &'a StringArray,
    rules: &'a StringArray,
    release_ids: &'a StringArray,
    release_checksums: &'a StringArray,
    inputs: &'a ListArray,
    input_keys: FactKeyColumns<'a>,
    restated: &'a BooleanArray,
    scopes: &'a StringArray,
    changes: &'a StringArray,
    computed_at: &'a TimestampMillisecondArray,
    entity_buckets: &'a UInt8Array,
}

impl<'a> StandardizedFactColumns<'a> {
    /// Takes the arrays of the columns from a batch that passed the schema check.
    fn new(columns: &BatchColumns<'a>) -> Result<Self, ArrowRowError> {
        Ok(Self {
            dataset: columns.dataset(),
            entity_schemes: columns.get("entity_scheme")?,
            entity_ids: columns.get("entity_id")?,
            concepts: columns.get("concept")?,
            period_ends: columns.get("period_end")?,
            period_starts: columns.get("period_start")?,
            quarters: columns.get("quarters")?,
            dimensions: columns.get("dimensions")?,
            units: columns.get("unit")?,
            values: columns.get("value")?,
            confidences: columns.get("confidence")?,
            rules: columns.get("rule")?,
            release_ids: columns.get("release_id")?,
            release_checksums: columns.get("release_checksum")?,
            inputs: columns.get("inputs")?,
            input_keys: FactKeyColumns::new(columns)?,
            restated: columns.get("restated")?,
            scopes: columns.get("scope")?,
            changes: columns.get("change")?,
            computed_at: columns.get("computed_at")?,
            entity_buckets: columns.get("entity_bucket")?,
        })
    }

    /// Reads one row, with its run columns.
    fn row(&self, row: usize, run: RunColumns) -> Result<StandardizedFactRow, ArrowRowError> {
        let unexpected = |column: &'static str| {
            move |reason| unexpected_value(self.dataset, column, row, reason)
        };
        let fact = self.fact(row)?;
        let bucket = self.entity_buckets.value(row);
        let expected_bucket = entity_bucket(&fact.entity);
        if bucket != expected_bucket {
            return Err(unexpected("entity_bucket")(format!(
                "'{bucket}' differs from the bucket '{expected_bucket}' of the entity"
            )));
        }
        let change = self.changes.value(row);
        Ok(StandardizedFactRow {
            fact,
            change: FactChange::from_name(change)
                .ok_or_else(|| unexpected("change")(format!("unknown change '{change}'")))?,
            computed_at: timestamp_from_milliseconds(self.computed_at.value(row))
                .map_err(unexpected("computed_at"))?,
            run,
        })
    }

    /// Reads the standardized fact of one row.
    fn fact(&self, row: usize) -> Result<StandardizedFact, ArrowRowError> {
        let invalid = |column: &'static str| {
            move |source: InvalidValue| ArrowRowError::InvalidColumnValue {
                dataset: self.dataset,
                column,
                row,
                source,
            }
        };
        let confidence = self.confidences.value(row);
        Ok(StandardizedFact {
            entity: EntityId::new(self.entity_schemes.value(row), self.entity_ids.value(row))
                .map_err(invalid("entity_id"))?,
            concept: CanonicalElementKind::from_str(self.concepts.value(row))
                .map_err(invalid("concept"))?,
            period: period_from_columns(
                self.dataset,
                row,
                self.period_ends.value(row),
                nullable(self.period_starts, row),
                self.quarters.value(row),
            )?,
            unit: Unit::from_str(self.units.value(row)).map_err(invalid("unit"))?,
            dimensions: dimensions_at(self.dimensions, row).map_err(invalid("dimensions"))?,
            value: number_from_decimal128(self.values.value(row)),
            confidence: confidence_from_name(confidence).ok_or_else(|| {
                unexpected_value(
                    self.dataset,
                    "confidence",
                    row,
                    format!("unknown confidence '{confidence}'"),
                )
            })?,
            rule: RuleId::from_str(self.rules.value(row)).map_err(invalid("rule"))?,
            release: TaxonomyRelease {
                id: TaxonomyReleaseId::new(self.release_ids.value(row))
                    .map_err(invalid("release_id"))?,
                checksum: Sha256::from_str(self.release_checksums.value(row))
                    .map_err(invalid("release_checksum"))?,
            },
            inputs: item_range(self.inputs, row)
                .map(|item| self.input_keys.key(self.dataset, row, item))
                .collect::<Result<_, _>>()?,
            restated: self.restated.value(row),
            scope: nullable(self.scopes, row)
                .map(Scope::from_str)
                .transpose()
                .map_err(invalid("scope"))?,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::fmt::Debug;

    use bigdecimal::BigDecimal;
    use jiff::civil::date;
    use pretty_assertions::assert_eq;
    use uuid::Uuid;
    use xbrl::core::concept::{ConceptName, NamespaceFamily};
    use xbrl::core::confidence::Confidence;
    use xbrl::core::elements::IncomeStatementConcept;
    use xbrl::core::fact::{Dimensions, FactKey, TaxonomyVersion};
    use xbrl::core::filing::FilingId;
    use xbrl::core::period::{Duration, Period};

    use super::*;
    use crate::datasets::implementations::run_columns::sample_run_columns;
    use crate::datasets::{FOLDER_LABELS, schema_text};

    const PARSE: &str = "Given hardcoded valid parts, the creation should always succeed";

    /// A value key of `us-gaap:Revenues`, with every field set.
    fn full_key() -> FactKey {
        FactKey {
            filing: FilingId::from_str("sec:0000320193-26-000001").expect(PARSE),
            concept: ConceptName::new(NamespaceFamily::new("us-gaap").expect(PARSE), "Revenues")
                .expect(PARSE),
            taxonomy_version: Some(TaxonomyVersion::new("us-gaap/2026").expect(PARSE)),
            period_end: date(2026, 9, 26),
            quarters: 4,
            unit: Some(Unit::from_str("USD").expect(PARSE)),
            dimensions: Dimensions::new([("StatementBusinessSegmentsAxis", "IPhoneMember")])
                .expect(PARSE),
            copy_rank: 0,
        }
    }

    /// A value key with every nullable field empty and the copy rank 1.
    fn sparse_key() -> FactKey {
        FactKey {
            taxonomy_version: None,
            unit: None,
            dimensions: Dimensions::default(),
            copy_rank: 1,
            ..full_key()
        }
    }

    /// A standardized fact of revenue for the fiscal year that ends on 2026-09-26.
    fn fact(value: &str) -> StandardizedFact {
        StandardizedFact {
            entity: EntityId::new("http://www.sec.gov/CIK", "0000320193").expect(PARSE),
            concept: IncomeStatementConcept::Revenue.element(),
            period: Period::Duration(
                Duration::from_dates(date(2025, 9, 28), date(2026, 9, 26)).expect(PARSE),
            ),
            unit: Unit::from_str("USD").expect(PARSE),
            dimensions: Dimensions::default(),
            value: BigDecimal::from_str(value)
                .expect("Given a hardcoded decimal text, the parse should always succeed"),
            confidence: Confidence::Exact,
            rule: RuleId::from_str("us-gaap/alias/revenue@1").expect(PARSE),
            release: TaxonomyRelease {
                id: TaxonomyReleaseId::new("us-gaap/2026").expect(PARSE),
                checksum: Sha256::from_str(
                    "a92083bfe2d99f604c258a3a192602c4e8c8292d08f51cd3d34db30b80353b3c",
                )
                .expect(PARSE),
            },
            inputs: vec![full_key()],
            restated: false,
            scope: None,
        }
    }

    /// Returns a row of the fact, computed at 2026-11-07 06:00 UTC.
    fn row(fact: StandardizedFact, change: FactChange) -> StandardizedFactRow {
        StandardizedFactRow {
            fact,
            change,
            computed_at: Timestamp::from_millisecond(1_794_031_200_000).expect(PARSE),
            run: sample_run_columns(),
        }
    }

    /// The fixture rows: 38 digits with two keys, a restated short duration with a non-ASCII
    /// member and a scope, and an instant with every nullable field empty.
    fn sample_rows() -> Vec<StandardizedFactRow> {
        let mut digits = fact("1234567890123456789012345678.1234567890");
        digits.inputs = vec![full_key(), sparse_key()];
        let mut short = fact("-6.11");
        short.period = Period::Duration(
            Duration::from_dates(date(2026, 9, 1), date(2026, 9, 26)).expect(PARSE),
        );
        short.dimensions =
            Dimensions::new([("StatementGeographicalAxis", "SociétéGénérale株式会社Member")])
                .expect(PARSE);
        short.confidence = Confidence::Synonym;
        short.restated = true;
        short.scope = Some(Scope::ExcludesRestrictedCash);
        let mut instant = fact("0");
        instant.period = Period::Instant {
            end: date(2026, 9, 26),
        };
        instant.inputs = vec![sparse_key()];
        vec![
            row(digits, FactChange::New),
            row(short, FactChange::Changed),
            row(instant, FactChange::Removed),
        ]
    }

    /// Returns the batch of the first fixture row, with the column `name` replaced by `column`.
    fn batch_with(name: &str, column: ArrayRef) -> RecordBatch {
        let batch = StandardizedFactRow::to_batch(&sample_rows()[..1])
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

    /// Returns the bytes that `write` appends for the row.
    fn bytes(row: &StandardizedFactRow, write: fn(&StandardizedFactRow, &mut ByteForm)) -> Vec<u8> {
        let mut byte_form = ByteForm::new();
        write(row, &mut byte_form);
        byte_form.as_bytes().to_vec()
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_standardized_fact_row() {
        implements_auto_traits::<StandardizedFactRow>();
    }

    const fn implements_value_traits<T: Debug + Clone + PartialEq + Eq>() {}
    #[test]
    const fn should_implement_value_traits_for_standardized_fact_row() {
        implements_value_traits::<StandardizedFactRow>();
    }

    #[test]
    fn should_return_equal_rows_when_rows_pass_through_a_batch() {
        let rows = sample_rows();

        let expected_result = sample_rows();

        let batch = StandardizedFactRow::to_batch(&rows)
            .expect("Given rows whose values fit their columns, the batch should always build");
        let result = StandardizedFactRow::from_batch(&batch, StandardizedFactRow::SCHEMA_VERSION)
            .expect("Given a batch that `to_batch` built, the read should always succeed");

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_match_the_checked_in_snapshot_for_the_schema_of_version_1() {
        let schema =
            StandardizedFactRow::schema(1).expect("Given version 1, the schema should exist");

        let expected_result = include_str!("schema_v1.txt");

        let result = schema_text(&schema);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_no_field_after_a_folder_label_for_standardized_facts() {
        let schema = StandardizedFactRow::schema(StandardizedFactRow::SCHEMA_VERSION)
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
        let batch = StandardizedFactRow::to_batch(&sample_rows())
            .expect("Given rows whose values fit their columns, the batch should always build");

        let expected_result = Err(ArrowRowError::UnknownSchemaVersion {
            dataset: "standardized_facts",
            version: 2,
        });

        let result = StandardizedFactRow::from_batch(&batch, 2);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_rows_when_the_batch_holds_no_rows() {
        let rows: Vec<StandardizedFactRow> = Vec::new();

        let expected_result: Vec<StandardizedFactRow> = Vec::new();

        let batch = StandardizedFactRow::to_batch(&rows)
            .expect("Given no rows, the batch should always build");
        let result = StandardizedFactRow::from_batch(&batch, StandardizedFactRow::SCHEMA_VERSION)
            .expect("Given a batch that `to_batch` built, the read should always succeed");

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_the_name_of_the_innermost_variant_when_the_concept_has_a_label() {
        let rows = vec![StandardizedFactRow {
            fact: StandardizedFact {
                concept: IncomeStatementConcept::NetIncome.element(),
                ..fact("1")
            },
            ..sample_rows().remove(0)
        }];

        let expected_result = Some("NetIncome");

        let batch = StandardizedFactRow::to_batch(&rows)
            .expect("Given rows whose values fit their columns, the batch should always build");
        let result = batch
            .column_by_name("concept")
            .and_then(|column| column.as_any().downcast_ref::<StringArray>())
            .map(|concepts| concepts.value(0));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_a_value_has_more_than_10_digits_after_the_point() {
        let rows = vec![row(fact("0.12345678901"), FactChange::New)];

        let expected_result = Err(ArrowRowError::UnexpectedColumnValue {
            dataset: "standardized_facts",
            column: "value",
            row: 0,
            reason: "'0.12345678901' has more than 10 digits after the point".to_owned(),
        });

        let result = StandardizedFactRow::to_batch(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_entity_bucket_differs_from_the_bucket_of_the_entity() {
        let batch = batch_with("entity_bucket", Arc::new(UInt8Array::from(vec![61_u8])));

        let expected_result = Err(ArrowRowError::UnexpectedColumnValue {
            dataset: "standardized_facts",
            column: "entity_bucket",
            row: 0,
            reason: "'61' differs from the bucket '60' of the entity".to_owned(),
        });

        let result = StandardizedFactRow::from_batch(&batch, 1);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_change_is_unknown() {
        let batch = batch_with("change", Arc::new(StringArray::from(vec!["resolved"])));

        let expected_result = Err(ArrowRowError::UnexpectedColumnValue {
            dataset: "standardized_facts",
            column: "change",
            row: 0,
            reason: "unknown change 'resolved'".to_owned(),
        });

        let result = StandardizedFactRow::from_batch(&batch, 1);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_confidence_is_unknown() {
        let batch = batch_with("confidence", Arc::new(StringArray::from(vec!["Certain"])));

        let expected_result = Err(ArrowRowError::UnexpectedColumnValue {
            dataset: "standardized_facts",
            column: "confidence",
            row: 0,
            reason: "unknown confidence 'Certain'".to_owned(),
        });

        let result = StandardizedFactRow::from_batch(&batch, 1);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_change_of_each_text_for_the_change_column() {
        let texts = ["new", "changed", "removed"];

        let expected_result = [
            Some(FactChange::New),
            Some(FactChange::Changed),
            Some(FactChange::Removed),
        ];

        let result = texts.map(FactChange::from_name);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_the_same_digest_bytes_when_only_the_run_columns_and_computed_at_differ() {
        let first = sample_rows().remove(0);
        let second = StandardizedFactRow {
            computed_at: Timestamp::UNIX_EPOCH,
            run: RunColumns {
                execution_id: Uuid::from_u128(2),
                loaded_at: Timestamp::UNIX_EPOCH,
                ..first.run
            },
            ..first.clone()
        };

        let expected_result = bytes(&first, StandardizedFactRow::write_row);

        let result = bytes(&second, StandardizedFactRow::write_row);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_the_entity_as_the_digest_group_for_a_standardized_fact_row() {
        let row = sample_rows().remove(0);

        // entity_scheme | entity_id
        let expected_result: &[u8] = b"\x01\x00\x00\x00\x16http://www.sec.gov/CIK\
\x01\x00\x00\x00\x0a0000320193";

        let result = bytes(&row, StandardizedFactRow::write_group_id);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_leave_out_the_start_of_the_row_key_when_the_period_has_quarters() {
        let row = sample_rows().remove(0);

        // entity_scheme | entity_id | concept | period_end | quarters 4 | unit | dimensions empty
        let expected_result: &[u8] = b"\x01\x00\x00\x00\x16http://www.sec.gov/CIK\
\x01\x00\x00\x00\x0a0000320193\
\x01\x00\x00\x00\x07Revenue\
\x01\x00\x00\x00\x0a2026-09-26\
\x01\x00\x00\x00\x014\
\x01\x00\x00\x00\x03USD\
\x01\x00\x00\x00\x00";

        let result = bytes(&row, StandardizedFactRow::write_row_key);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_the_start_in_the_row_key_when_the_duration_is_short() {
        let row = StandardizedFactRow {
            fact: StandardizedFact {
                dimensions: Dimensions::default(),
                ..sample_rows().remove(1).fact
            },
            ..sample_rows().remove(1)
        };

        // entity_scheme | entity_id | concept | period_end | quarters 0 | period_start | unit |
        // dimensions empty
        let expected_result: &[u8] = b"\x01\x00\x00\x00\x16http://www.sec.gov/CIK\
\x01\x00\x00\x00\x0a0000320193\
\x01\x00\x00\x00\x07Revenue\
\x01\x00\x00\x00\x0a2026-09-26\
\x01\x00\x00\x00\x010\
\x01\x00\x00\x00\x0a2026-09-01\
\x01\x00\x00\x00\x03USD\
\x01\x00\x00\x00\x00";

        let result = bytes(&row, StandardizedFactRow::write_row_key);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_a_null_start_in_the_row_key_when_the_period_is_an_instant() {
        let row = sample_rows().remove(2);

        // entity_scheme | entity_id | concept | period_end | quarters 0 | period_start null |
        // unit | dimensions empty
        let expected_result: &[u8] = b"\x01\x00\x00\x00\x16http://www.sec.gov/CIK\
\x01\x00\x00\x00\x0a0000320193\
\x01\x00\x00\x00\x07Revenue\
\x01\x00\x00\x00\x0a2026-09-26\
\x01\x00\x00\x00\x010\
\x00\
\x01\x00\x00\x00\x03USD\
\x01\x00\x00\x00\x00";

        let result = bytes(&row, StandardizedFactRow::write_row_key);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_every_column_but_the_run_ids_and_computed_at_in_schema_order_for_a_standardized_fact_row()
     {
        let row = sample_rows().remove(2);

        // entity_scheme | entity_id | concept | period_end | period_start null | quarters 0 |
        // dimensions empty | unit | value 0 | confidence | rule | release_id | release_checksum |
        // inputs: list of 1, struct of 9 (filing_id, concept_family, concept_name,
        // taxonomy_version null, period_end, quarters 4, unit null, dimensions empty,
        // copy_rank 1) | restated false | scope null | change removed | entity_bucket 60 |
        // transform_version 1
        let expected_result: &[u8] = b"\x01\x00\x00\x00\x16http://www.sec.gov/CIK\
\x01\x00\x00\x00\x0a0000320193\
\x01\x00\x00\x00\x07Revenue\
\x01\x00\x00\x00\x0a2026-09-26\
\x00\
\x01\x00\x00\x00\x010\
\x01\x00\x00\x00\x00\
\x01\x00\x00\x00\x03USD\
\x01\x00\x00\x00\x010\
\x01\x00\x00\x00\x05Exact\
\x01\x00\x00\x00\x17us-gaap/alias/revenue@1\
\x01\x00\x00\x00\x0cus-gaap/2026\
\x01\x00\x00\x00\x40a92083bfe2d99f604c258a3a192602c4e8c8292d08f51cd3d34db30b80353b3c\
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
\x01\x00\x00\x00\x05false\
\x00\
\x01\x00\x00\x00\x07removed\
\x01\x00\x00\x00\x0260\
\x01\x00\x00\x00\x011";

        let result = bytes(&row, StandardizedFactRow::write_row);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_the_bucket_of_the_entity_as_the_row_group_key_for_a_standardized_fact_row() {
        let row = sample_rows().remove(0);

        // marker 01 | length 00000002 | text 60
        let expected_result: &[u8] = b"\x01\x00\x00\x00\x0260";

        let result = bytes(&row, StandardizedFactRow::write_row_group_key);

        assert_eq!(result, expected_result);
    }
}

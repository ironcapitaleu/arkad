//! # As-Is Fact Row
//!
//! Provides [`AsIsFactRow`], one row of the dataset `as_is_facts`: an [`AsIsFact`] and its
//! [`Provenance`].

use std::str::FromStr;
use std::sync::Arc;

use arrow::array::{
    ArrayRef, BooleanArray, Date32Array, Decimal128Array, Int32Array, ListArray, RecordBatch,
    StringArray, TimestampMillisecondArray, UInt16Array,
};
use arrow::datatypes::{DataType, Field, Schema, SchemaRef};
use xbrl::core::concept::{ConceptName, NamespaceFamily};
use xbrl::core::fact::{AsIsFact, Context, FactValue, FilingSource, TaxonomyVersion};
use xbrl::core::filing::{EntityId, FilingId};
use xbrl::core::invalid_value::InvalidValue;
use xbrl::core::unit::Unit;

use self::constants::{VALUE_KIND_NIL, VALUE_KIND_NUMERIC, VALUE_KIND_TEXT};
use crate::datasets::columns::{
    BatchColumns, date_from_days, date32, decimal128_array, decimals_arrays, decimals_from_columns,
    dimensions_array, dimensions_at, dimensions_item, failed_batch, list_array, list_item,
    list_type, member_families_array, member_families_at, member_families_item, nullable,
    number_from_decimal128, period_from_columns, string_list, timestamp_array,
    timestamp_from_milliseconds, timestamp_type, unexpected_value, utf8_or_null, write_decimals,
    write_dimensions, write_member_families,
};
use crate::datasets::constants::{DECIMAL_PRECISION, DECIMAL_SCALE};
use crate::datasets::{ArrowRow, ArrowRowError, PartOrder, Provenance};
use crate::shared::row_digest::{ByteForm, DigestRow};

pub mod constants;

/// One row of `as_is_facts`: a reported value, its filing, and the raw document it comes from.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AsIsFactRow {
    /// The fact as the source reports it.
    pub fact: AsIsFact,
    /// The raw document of the fact, and the run that wrote the row.
    pub provenance: Provenance,
}

impl ArrowRow for AsIsFactRow {
    const DATASET: &'static str = "as_is_facts";
    const SCHEMA_VERSION: u16 = 2;

    fn schema(version: u16) -> Option<SchemaRef> {
        match version {
            1 => Some(schema_v1()),
            2 => Some(schema_v2()),
            _ => None,
        }
    }

    fn to_batch(rows: &[Self]) -> Result<RecordBatch, ArrowRowError> {
        let schema = schema_v2();
        let facts = || rows.iter().map(|row| &row.fact);
        let text = |value: fn(&AsIsFact) -> Option<String>| -> ArrayRef {
            Arc::new(StringArray::from_iter(facts().map(value)))
        };
        let numbers = decimal128_array(
            Self::DATASET,
            "value_numeric",
            facts().map(|fact| match &fact.value {
                FactValue::Numeric(number) => Some(number),
                FactValue::Text(_) | FactValue::Nil => None,
            }),
        )?;
        let [decimals, decimals_infinite] = decimals_arrays(facts().map(|fact| fact.decimals));
        let footnote_item = list_item(&schema, "footnotes");
        let footnotes = facts().flat_map(|fact| fact.footnotes.iter());
        let mut columns: Vec<ArrayRef> = vec![
            text(|fact| Some(fact.source.filing.to_string())),
            text(|fact| Some(fact.context.entity.scheme().to_owned())),
            text(|fact| Some(fact.context.entity.id().to_owned())),
            text(|fact| Some(fact.concept.family().to_string())),
            text(|fact| Some(fact.concept.local_name().to_owned())),
            text(|fact| fact.taxonomy_version.as_ref().map(ToString::to_string)),
            Arc::new(Date32Array::from_iter_values(
                facts().map(|fact| date32(fact.context.period.end())),
            )),
            Arc::new(Date32Array::from_iter(
                facts().map(|fact| fact.context.period.start().map(date32)),
            )),
            Arc::new(UInt16Array::from_iter_values(
                facts().map(|fact| fact.context.period.quarters()),
            )),
            text(|fact| fact.unit.as_ref().map(ToString::to_string)),
            dimensions_array(facts().map(|fact| &fact.context.dimensions)),
            member_families_array(facts().map(|fact| &fact.context.member_families)),
            text(|fact| Some(value_kind(&fact.value).to_owned())),
            numbers,
            text(|fact| match &fact.value {
                FactValue::Text(text) => Some(text.clone()),
                FactValue::Numeric(_) | FactValue::Nil => None,
            }),
            decimals,
            decimals_infinite,
            Arc::new(UInt16Array::from_iter_values(
                facts().map(|fact| fact.copy_rank),
            )),
            list_array(
                footnote_item,
                facts().map(|fact| fact.footnotes.len()).collect(),
                Arc::new(StringArray::from_iter_values(footnotes)),
            ),
            Arc::new(Date32Array::from_iter_values(
                facts().map(|fact| date32(fact.source.filed)),
            )),
            timestamp_array(facts().map(|fact| fact.source.accepted)),
        ];
        let provenances: Vec<&Provenance> = rows.iter().map(|row| &row.provenance).collect();
        columns.extend(Provenance::arrays(&provenances));
        RecordBatch::try_new(schema, columns).map_err(|error| failed_batch(Self::DATASET, &error))
    }

    fn from_batch(batch: &RecordBatch, version: u16) -> Result<Vec<Self>, ArrowRowError> {
        let columns = BatchColumns::check::<Self>(batch, version)?;
        let provenances = Provenance::read(&columns)?;
        let reader = FactColumns::new(&columns, version)?;
        provenances
            .into_iter()
            .enumerate()
            .map(|(row, provenance)| {
                Ok(Self {
                    fact: reader.fact(row)?,
                    provenance,
                })
            })
            .collect()
    }
}

/// Sorts by the value key, which starts with `filing_id`.
impl PartOrder for AsIsFactRow {
    fn write_sort_key(&self, byte_form: &mut ByteForm) {
        self.write_row_key(byte_form);
    }
}

impl DigestRow for AsIsFactRow {
    fn write_group_id(&self, byte_form: &mut ByteForm) {
        byte_form.utf8(&self.fact.source.filing.to_string());
    }

    /// Appends the value key: `filing_id`, `concept_family`, `concept_name`, `taxonomy_version`,
    /// `period_end`, `quarters`, `unit`, `dimensions`, and `copy_rank`.
    fn write_row_key(&self, byte_form: &mut ByteForm) {
        let fact = &self.fact;
        byte_form
            .utf8(&fact.source.filing.to_string())
            .utf8(fact.concept.family().as_str())
            .utf8(fact.concept.local_name());
        utf8_or_null(
            byte_form,
            fact.taxonomy_version.as_ref().map(TaxonomyVersion::as_str),
        );
        byte_form
            .date(fact.context.period.end())
            .integer(fact.context.period.quarters());
        utf8_or_null(
            byte_form,
            fact.unit.as_ref().map(ToString::to_string).as_deref(),
        );
        write_dimensions(byte_form, &fact.context.dimensions);
        byte_form.integer(fact.copy_rank);
    }

    fn write_row(&self, byte_form: &mut ByteForm) {
        let fact = &self.fact;
        byte_form
            .utf8(&fact.source.filing.to_string())
            .utf8(fact.context.entity.scheme())
            .utf8(fact.context.entity.id())
            .utf8(fact.concept.family().as_str())
            .utf8(fact.concept.local_name());
        utf8_or_null(
            byte_form,
            fact.taxonomy_version.as_ref().map(TaxonomyVersion::as_str),
        );
        byte_form.date(fact.context.period.end());
        match fact.context.period.start() {
            Some(start) => byte_form.date(start),
            None => byte_form.null(),
        };
        byte_form.integer(fact.context.period.quarters());
        utf8_or_null(
            byte_form,
            fact.unit.as_ref().map(ToString::to_string).as_deref(),
        );
        write_dimensions(byte_form, &fact.context.dimensions);
        write_member_families(byte_form, &fact.context.member_families);
        byte_form.utf8(value_kind(&fact.value));
        match &fact.value {
            FactValue::Numeric(number) => byte_form.decimal(number).null(),
            FactValue::Text(text) => byte_form.null().utf8(text),
            FactValue::Nil => byte_form.null().null(),
        };
        write_decimals(byte_form, fact.decimals);
        byte_form.integer(fact.copy_rank).list(fact.footnotes.len());
        for footnote in &fact.footnotes {
            byte_form.utf8(footnote);
        }
        byte_form.date(fact.source.filed);
        match fact.source.accepted {
            Some(accepted) => byte_form.timestamp(accepted),
            None => byte_form.null(),
        };
        self.provenance.write_digest(byte_form);
    }
}

/// Returns the schema of version 2: the columns of version 1, with `member_families` after
/// `dimensions`.
fn schema_v2() -> SchemaRef {
    let v1 = schema_v1();
    let mut fields: Vec<Arc<Field>> = v1.fields().iter().cloned().collect();
    let place = fields
        .iter()
        .position(|field| field.name() == "dimensions")
        .map_or(fields.len(), |index| index + 1);
    fields.insert(
        place,
        Arc::new(Field::new(
            "member_families",
            DataType::List(member_families_item()),
            false,
        )),
    );
    Arc::new(Schema::new(fields))
}

/// Returns the schema of version 1.
fn schema_v1() -> SchemaRef {
    let text = |name: &str, nullable: bool| Field::new(name, DataType::Utf8, nullable);
    let date = |name: &str, nullable: bool| Field::new(name, DataType::Date32, nullable);
    let mut fields = vec![
        text("filing_id", false),
        text("entity_scheme", false),
        text("entity_id", false),
        text("concept_family", false),
        text("concept_name", false),
        text("taxonomy_version", true),
        date("period_end", false),
        date("period_start", true),
        Field::new("quarters", DataType::UInt16, false),
        text("unit", true),
        Field::new("dimensions", DataType::List(dimensions_item()), false),
        text("value_kind", false),
        Field::new(
            "value_numeric",
            DataType::Decimal128(DECIMAL_PRECISION, DECIMAL_SCALE),
            true,
        ),
        text("value_text", true),
        Field::new("decimals", DataType::Int32, true),
        Field::new("decimals_infinite", DataType::Boolean, false),
        Field::new("copy_rank", DataType::UInt16, false),
        Field::new("footnotes", list_type(DataType::Utf8), false),
        date("filed", false),
        Field::new("accepted", timestamp_type(), true),
    ];
    fields.extend(Provenance::fields());
    Arc::new(Schema::new(fields))
}

/// The arrays of the fact columns of one batch.
struct FactColumns<'a> {
    dataset: &'static str,
    filing_ids: &'a StringArray,
    entity_schemes: &'a StringArray,
    entity_ids: &'a StringArray,
    concept_families: &'a StringArray,
    concept_names: &'a StringArray,
    taxonomy_versions: &'a StringArray,
    period_ends: &'a Date32Array,
    period_starts: &'a Date32Array,
    quarters: &'a UInt16Array,
    units: &'a StringArray,
    dimensions: &'a ListArray,
    member_families: Option<&'a ListArray>,
    value_kinds: &'a StringArray,
    value_numerics: &'a Decimal128Array,
    value_texts: &'a StringArray,
    decimals: &'a Int32Array,
    decimals_infinite: &'a BooleanArray,
    copy_ranks: &'a UInt16Array,
    footnotes: &'a ListArray,
    filed_dates: &'a Date32Array,
    accepted_times: &'a TimestampMillisecondArray,
}

impl<'a> FactColumns<'a> {
    /// Takes the arrays of the fact columns from a batch that passed the schema check.
    fn new(columns: &BatchColumns<'a>, version: u16) -> Result<Self, ArrowRowError> {
        Ok(Self {
            dataset: columns.dataset(),
            filing_ids: columns.get("filing_id")?,
            entity_schemes: columns.get("entity_scheme")?,
            entity_ids: columns.get("entity_id")?,
            concept_families: columns.get("concept_family")?,
            concept_names: columns.get("concept_name")?,
            taxonomy_versions: columns.get("taxonomy_version")?,
            period_ends: columns.get("period_end")?,
            period_starts: columns.get("period_start")?,
            quarters: columns.get("quarters")?,
            units: columns.get("unit")?,
            dimensions: columns.get("dimensions")?,
            member_families: if version >= 2 {
                Some(columns.get("member_families")?)
            } else {
                None
            },
            value_kinds: columns.get("value_kind")?,
            value_numerics: columns.get("value_numeric")?,
            value_texts: columns.get("value_text")?,
            decimals: columns.get("decimals")?,
            decimals_infinite: columns.get("decimals_infinite")?,
            copy_ranks: columns.get("copy_rank")?,
            footnotes: columns.get("footnotes")?,
            filed_dates: columns.get("filed")?,
            accepted_times: columns.get("accepted")?,
        })
    }

    /// Reads the fact of one row.
    fn fact(&self, row: usize) -> Result<AsIsFact, ArrowRowError> {
        let invalid = |column: &'static str| {
            move |source: InvalidValue| ArrowRowError::InvalidColumnValue {
                dataset: self.dataset,
                column,
                row,
                source,
            }
        };
        let unexpected = |column: &'static str| {
            move |reason| unexpected_value(self.dataset, column, row, reason)
        };
        let date = |column: &'static str, days| date_from_days(days).map_err(unexpected(column));
        let period = period_from_columns(
            self.dataset,
            row,
            self.period_ends.value(row),
            nullable(self.period_starts, row),
            self.quarters.value(row),
        )?;
        Ok(AsIsFact {
            source: FilingSource {
                filing: FilingId::from_str(self.filing_ids.value(row))
                    .map_err(invalid("filing_id"))?,
                filed: date("filed", self.filed_dates.value(row))?,
                accepted: nullable(self.accepted_times, row)
                    .map(timestamp_from_milliseconds)
                    .transpose()
                    .map_err(unexpected("accepted"))?,
            },
            context: Context {
                entity: EntityId::new(self.entity_schemes.value(row), self.entity_ids.value(row))
                    .map_err(invalid("entity_id"))?,
                period,
                dimensions: dimensions_at(self.dimensions, row).map_err(invalid("dimensions"))?,
                // A unit of schema version 1 holds no member family.
                member_families: self
                    .member_families
                    .map(|array| member_families_at(array, row))
                    .transpose()
                    .map_err(invalid("member_families"))?
                    .unwrap_or_default(),
            },
            concept: ConceptName::new(
                NamespaceFamily::new(self.concept_families.value(row))
                    .map_err(invalid("concept_family"))?,
                self.concept_names.value(row),
            )
            .map_err(invalid("concept_name"))?,
            taxonomy_version: nullable(self.taxonomy_versions, row)
                .map(TaxonomyVersion::new)
                .transpose()
                .map_err(invalid("taxonomy_version"))?,
            unit: nullable(self.units, row)
                .map(Unit::from_str)
                .transpose()
                .map_err(invalid("unit"))?,
            value: self.value(row)?,
            decimals: decimals_from_columns(
                self.dataset,
                row,
                nullable(self.decimals, row),
                self.decimals_infinite.value(row),
            )?,
            copy_rank: self.copy_ranks.value(row),
            footnotes: string_list(self.footnotes, row),
        })
    }

    /// Reads the value of one row from `value_kind` and the value column of its kind.
    fn value(&self, row: usize) -> Result<FactValue, ArrowRowError> {
        let kind = self.value_kinds.value(row);
        let unexpected = |reason| unexpected_value(self.dataset, "value_kind", row, reason);
        let value = match kind {
            VALUE_KIND_NUMERIC => nullable(self.value_numerics, row)
                .map(|digits| FactValue::Numeric(number_from_decimal128(digits))),
            VALUE_KIND_TEXT => {
                nullable(self.value_texts, row).map(|text| FactValue::Text(text.to_owned()))
            }
            VALUE_KIND_NIL => Some(FactValue::Nil),
            _ => return Err(unexpected(format!("unknown kind '{kind}'"))),
        };
        value.ok_or_else(|| unexpected(format!("kind '{kind}' without a value in its column")))
    }
}

/// Returns the text of the `value_kind` column of a value.
const fn value_kind(value: &FactValue) -> &'static str {
    match value {
        FactValue::Numeric(_) => VALUE_KIND_NUMERIC,
        FactValue::Text(_) => VALUE_KIND_TEXT,
        FactValue::Nil => VALUE_KIND_NIL,
    }
}

#[cfg(test)]
mod tests {
    use std::fmt::Debug;
    use std::hash::Hash;

    use bigdecimal::BigDecimal;
    use jiff::Timestamp;
    use jiff::civil::date;
    use pretty_assertions::assert_eq;
    use uuid::Uuid;
    use xbrl::core::fact::{Decimals, Dimensions, MemberFamilies};
    use xbrl::core::invalid_value::InvalidValueReason;
    use xbrl::core::period::{Duration, Period};

    use super::*;
    use crate::datasets::implementations::provenance::sample_provenance;
    use crate::datasets::{FOLDER_LABELS, UTC_TIME_ZONE, schema_text};

    /// A fact of the filing `sec:0000320193-26-000001` with the given value and precision.
    fn fact(value: FactValue, decimals: Option<Decimals>) -> AsIsFact {
        let parse = "Given hardcoded valid parts, the creation should always succeed";
        AsIsFact {
            source: FilingSource {
                filing: FilingId::from_str("sec:0000320193-26-000001").expect(parse),
                filed: date(2026, 11, 6),
                accepted: Some(Timestamp::from_millisecond(1_793_966_700_000).expect(parse)),
            },
            context: Context {
                entity: EntityId::new("http://www.sec.gov/CIK", "0000320193").expect(parse),
                period: Period::Duration(
                    Duration::from_dates(date(2025, 9, 28), date(2026, 9, 26)).expect(parse),
                ),
                dimensions: Dimensions::new([("StatementBusinessSegmentsAxis", "IPhoneMember")])
                    .expect(parse),
                member_families: MemberFamilies::new([(
                    "StatementBusinessSegmentsAxis",
                    NamespaceFamily::new("sec:0000320193-26-000001").expect(parse),
                )]),
            },
            concept: ConceptName::new(NamespaceFamily::new("us-gaap").expect(parse), "Revenues")
                .expect(parse),
            taxonomy_version: Some(TaxonomyVersion::new("us-gaap/2026").expect(parse)),
            unit: Some(Unit::from_str("USD").expect(parse)),
            value,
            decimals,
            copy_rank: 0,
            footnotes: vec!["Restated, see note 2".to_owned()],
        }
    }

    /// A number with 28 digits before the point and 10 after it.
    fn number(text: &str) -> FactValue {
        FactValue::Numeric(
            BigDecimal::from_str(text)
                .expect("Given a hardcoded decimal text, the parse should always succeed"),
        )
    }

    /// The fixture rows: 38 digits, non-ASCII text, infinite decimals, and every nullable field
    /// empty.
    fn sample_rows() -> Vec<AsIsFactRow> {
        let row = |fact| AsIsFactRow {
            fact,
            provenance: sample_provenance(),
        };
        let mut empty = fact(FactValue::Nil, None);
        empty.source.accepted = None;
        empty.context.period = Period::Instant {
            end: date(2026, 9, 26),
        };
        empty.context.dimensions = Dimensions::default();
        empty.taxonomy_version = None;
        empty.unit = None;
        empty.footnotes = Vec::new();
        vec![
            row(fact(
                number("1234567890123456789012345678.1234567890"),
                Some(Decimals::Finite(10)),
            )),
            row(fact(
                FactValue::Text("Société Générale — 株式会社 ✓".to_owned()),
                None,
            )),
            row(fact(number("-6.11"), Some(Decimals::Infinite))),
            row(empty),
        ]
    }

    /// Returns the batch of the first fixture row, with the column `name` replaced by `column`.
    fn batch_with(name: &str, column: ArrayRef) -> RecordBatch {
        let batch = AsIsFactRow::to_batch(&sample_rows()[..1])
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

    /// Returns the text of the value of the fact after one pass through a batch.
    fn value_text_after_round_trip(text: &str) -> String {
        let rows = vec![AsIsFactRow {
            fact: fact(number(text), None),
            provenance: sample_provenance(),
        }];
        let batch = AsIsFactRow::to_batch(&rows)
            .expect("Given rows whose values fit their columns, the batch should always build");
        let rows = AsIsFactRow::from_batch(&batch, AsIsFactRow::SCHEMA_VERSION)
            .expect("Given a batch that `to_batch` built, the read should always succeed");
        match &rows[0].fact.value {
            FactValue::Numeric(number) => number.to_string(),
            FactValue::Text(_) | FactValue::Nil => String::new(),
        }
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_as_is_fact_row() {
        implements_auto_traits::<AsIsFactRow>();
    }

    const fn implements_value_traits<T: Debug + Clone + PartialEq + Eq + Hash>() {}
    #[test]
    const fn should_implement_value_traits_for_as_is_fact_row() {
        implements_value_traits::<AsIsFactRow>();
    }

    #[test]
    fn should_return_equal_rows_when_rows_pass_through_a_batch() {
        let rows = sample_rows();

        let expected_result = sample_rows();

        let batch = AsIsFactRow::to_batch(&rows)
            .expect("Given rows whose values fit their columns, the batch should always build");
        let result = AsIsFactRow::from_batch(&batch, AsIsFactRow::SCHEMA_VERSION)
            .expect("Given a batch that `to_batch` built, the read should always succeed");

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_match_the_checked_in_snapshot_for_the_schema_of_version_1() {
        let schema = AsIsFactRow::schema(1).expect("Given version 1, the schema should exist");

        let expected_result = include_str!("schema_v1.txt");

        let result = schema_text(&schema);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_match_the_checked_in_snapshot_for_the_schema_of_version_2() {
        let schema = AsIsFactRow::schema(2).expect("Given version 2, the schema should exist");

        let expected_result = include_str!("schema_v2.txt");

        let result = schema_text(&schema);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_no_field_after_a_folder_label_for_as_is_facts() {
        let schema = AsIsFactRow::schema(AsIsFactRow::SCHEMA_VERSION)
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
        let batch = AsIsFactRow::to_batch(&sample_rows())
            .expect("Given rows whose values fit their columns, the batch should always build");

        let expected_result = Err(ArrowRowError::UnknownSchemaVersion {
            dataset: "as_is_facts",
            version: 3,
        });

        let result = AsIsFactRow::from_batch(&batch, 3);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_read_no_member_family_when_the_unit_has_schema_version_1() {
        let batch = AsIsFactRow::to_batch(&sample_rows()[..1])
            .expect("Given rows whose values fit their columns, the batch should always build");
        let place = batch
            .schema()
            .index_of("member_families")
            .expect("Given a batch of schema version 2, the batch should always hold the column");
        let mut batch_v1 = batch;
        batch_v1.remove_column(place);

        let expected_result = vec![MemberFamilies::default()];

        let result: Vec<MemberFamilies> = AsIsFactRow::from_batch(&batch_v1, 1)
            .expect(
                "Given a batch of the fields of schema version 1, the read should always succeed",
            )
            .into_iter()
            .map(|row| row.fact.context.member_families)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_batch_lacks_a_field_of_the_schema() {
        let schema = Arc::new(Schema::new(vec![Field::new(
            "filing_id",
            DataType::Utf8,
            false,
        )]));
        let column: ArrayRef = Arc::new(StringArray::from(vec!["sec:0000320193-26-000001"]));
        let batch = RecordBatch::try_new(schema, vec![column])
            .expect("Given one utf8 column for one utf8 field, the batch should always build");

        let expected_result = Err(ArrowRowError::UnexpectedSchema {
            dataset: "as_is_facts",
            version: 2,
            reason: "expected field 'entity_scheme: utf8', found 'none'".to_owned(),
        });

        let result = AsIsFactRow::from_batch(&batch, AsIsFactRow::SCHEMA_VERSION);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_a_number_has_more_than_10_digits_after_the_point() {
        let rows = vec![AsIsFactRow {
            fact: fact(number("0.12345678901"), None),
            provenance: sample_provenance(),
        }];

        let expected_result = Err(ArrowRowError::UnexpectedColumnValue {
            dataset: "as_is_facts",
            column: "value_numeric",
            row: 0,
            reason: "'0.12345678901' has more than 10 digits after the point".to_owned(),
        });

        let result = AsIsFactRow::to_batch(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_a_number_has_more_than_28_digits_before_the_point() {
        let rows = vec![AsIsFactRow {
            fact: fact(number("12345678901234567890123456789"), None),
            provenance: sample_provenance(),
        }];

        let expected_result = Err(ArrowRowError::UnexpectedColumnValue {
            dataset: "as_is_facts",
            column: "value_numeric",
            row: 0,
            reason: "'12345678901234567890123456789' has more than 38 digits".to_owned(),
        });

        let result = AsIsFactRow::to_batch(&rows);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_the_same_digest_bytes_when_only_the_run_columns_differ() {
        let first = sample_rows().remove(0);
        let mut second = first.clone();
        second.provenance.run.execution_id = Uuid::from_u128(2);
        second.provenance.run.loaded_at = Timestamp::UNIX_EPOCH;
        let mut first_bytes = ByteForm::new();
        first.write_row(&mut first_bytes);

        let expected_result = first_bytes;

        let mut result = ByteForm::new();
        second.write_row(&mut result);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_rows_when_the_batch_holds_no_rows() {
        let rows: Vec<AsIsFactRow> = Vec::new();

        let expected_result: Vec<AsIsFactRow> = Vec::new();

        let batch =
            AsIsFactRow::to_batch(&rows).expect("Given no rows, the batch should always build");
        let result = AsIsFactRow::from_batch(&batch, AsIsFactRow::SCHEMA_VERSION)
            .expect("Given a batch that `to_batch` built, the read should always succeed");

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_print_the_filed_digits_when_a_number_with_a_fraction_reads_back() {
        let text = "-6.11";

        let expected_result = "-6.11";

        let result = value_text_after_round_trip(text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_print_no_exponent_when_a_whole_number_reads_back() {
        let text = "391035000000";

        let expected_result = "391035000000";

        let result = value_text_after_round_trip(text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_a_row_has_finite_decimals_and_decimals_infinite() {
        let batch = batch_with(
            "decimals_infinite",
            Arc::new(BooleanArray::from(vec![true])),
        );

        let expected_result = Err(ArrowRowError::UnexpectedColumnValue {
            dataset: "as_is_facts",
            column: "decimals",
            row: 0,
            reason: "a finite value with 'decimals_infinite' true".to_owned(),
        });

        let result = AsIsFactRow::from_batch(&batch, AsIsFactRow::SCHEMA_VERSION);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_value_kind_is_unknown() {
        let batch = batch_with("value_kind", Arc::new(StringArray::from(vec!["ratio"])));

        let expected_result = Err(ArrowRowError::UnexpectedColumnValue {
            dataset: "as_is_facts",
            column: "value_kind",
            row: 0,
            reason: "unknown kind 'ratio'".to_owned(),
        });

        let result = AsIsFactRow::from_batch(&batch, AsIsFactRow::SCHEMA_VERSION);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_quarters_differ_from_the_period_dates() {
        let batch = batch_with("quarters", Arc::new(UInt16Array::from(vec![5])));

        let expected_result = Err(ArrowRowError::UnexpectedColumnValue {
            dataset: "as_is_facts",
            column: "quarters",
            row: 0,
            reason: "the dates give '4' quarters".to_owned(),
        });

        let result = AsIsFactRow::from_batch(&batch, AsIsFactRow::SCHEMA_VERSION);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_the_rule_when_a_unit_is_empty() {
        let batch = batch_with("unit", Arc::new(StringArray::from(vec![""])));

        let expected_result = Err(ArrowRowError::InvalidColumnValue {
            dataset: "as_is_facts",
            column: "unit",
            row: 0,
            source: InvalidValue::new("Unit", InvalidValueReason::Empty, ""),
        });

        let result = AsIsFactRow::from_batch(&batch, AsIsFactRow::SCHEMA_VERSION);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_source_kind_is_unknown() {
        let batch = batch_with("source_kind", Arc::new(StringArray::from(vec!["zip"])));

        let expected_result = Err(ArrowRowError::UnexpectedColumnValue {
            dataset: "as_is_facts",
            column: "source_kind",
            row: 0,
            reason: "not 'notes' or 'instance'".to_owned(),
        });

        let result = AsIsFactRow::from_batch(&batch, AsIsFactRow::SCHEMA_VERSION);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_the_filing_id_as_the_digest_group() {
        let row = sample_rows().remove(0);

        // marker 01 | length 00000018 | text sec:0000320193-26-000001
        let expected_result: &[u8] = b"\x01\x00\x00\x00\x18sec:0000320193-26-000001";

        let mut byte_form = ByteForm::new();
        row.write_group_id(&mut byte_form);
        let result = byte_form.as_bytes();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_write_the_value_key_in_key_order_as_the_row_key() {
        let row = sample_rows().remove(3);

        // filing_id | concept_family | concept_name | taxonomy_version null | period_end |
        // quarters 0 | unit null | dimensions empty list | copy_rank 0
        let expected_result: &[u8] = b"\x01\x00\x00\x00\x18sec:0000320193-26-000001\
\x01\x00\x00\x00\x07us-gaap\
\x01\x00\x00\x00\x08Revenues\
\x00\
\x01\x00\x00\x00\x0a2026-09-26\
\x01\x00\x00\x00\x010\
\x00\
\x01\x00\x00\x00\x00\
\x01\x00\x00\x00\x010";

        let mut byte_form = ByteForm::new();
        row.write_row_key(&mut byte_form);
        let result = byte_form.as_bytes();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_print_an_exponent_when_a_number_below_a_millionth_reads_back() {
        let text = "0.0000001";

        // `bigdecimal` prints the parsed filed number as `1E-7` too.
        let expected_result = "1E-7";

        let result = value_text_after_round_trip(text);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_a_numeric_kind_has_no_number() {
        let batch = batch_with(
            "value_numeric",
            Arc::new(
                Decimal128Array::from(vec![None::<i128>])
                    .with_precision_and_scale(DECIMAL_PRECISION, DECIMAL_SCALE)
                    .expect("Given the precision and scale of the column, the array should always build"),
            ),
        );

        let expected_result = Err(ArrowRowError::UnexpectedColumnValue {
            dataset: "as_is_facts",
            column: "value_kind",
            row: 0,
            reason: "kind 'numeric' without a value in its column".to_owned(),
        });

        let result = AsIsFactRow::from_batch(&batch, AsIsFactRow::SCHEMA_VERSION);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_the_rule_when_the_period_starts_after_its_end() {
        // 2026-12-31, after the end 2026-09-26.
        let batch = batch_with("period_start", Arc::new(Date32Array::from(vec![20_818])));

        let expected_result = Err(ArrowRowError::InvalidColumnValue {
            dataset: "as_is_facts",
            column: "period_start",
            row: 0,
            source: InvalidValue::new(
                "Duration",
                InvalidValueReason::EndBeforeStart,
                "2026-12-31 to 2026-09-26",
            ),
        });

        let result = AsIsFactRow::from_batch(&batch, AsIsFactRow::SCHEMA_VERSION);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_ingestion_mode_is_unknown() {
        let batch = batch_with("ingestion_mode", Arc::new(StringArray::from(vec!["daily"])));

        let expected_result = Err(ArrowRowError::UnexpectedColumnValue {
            dataset: "as_is_facts",
            column: "ingestion_mode",
            row: 0,
            reason: "not 'backfill' or 'incremental'".to_owned(),
        });

        let result = AsIsFactRow::from_batch(&batch, AsIsFactRow::SCHEMA_VERSION);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_the_transform_version_is_not_a_number() {
        let batch = batch_with("transform_version", Arc::new(StringArray::from(vec!["v1"])));

        let expected_result = Err(ArrowRowError::UnexpectedColumnValue {
            dataset: "as_is_facts",
            column: "transform_version",
            row: 0,
            reason: "not a base-10 number".to_owned(),
        });

        let result = AsIsFactRow::from_batch(&batch, AsIsFactRow::SCHEMA_VERSION);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_column_when_the_execution_id_is_not_a_uuid() {
        let batch = batch_with("execution_id", Arc::new(StringArray::from(vec!["run-1"])));

        let expected_result = Some("execution_id");

        let result = match AsIsFactRow::from_batch(&batch, AsIsFactRow::SCHEMA_VERSION) {
            Err(ArrowRowError::UnexpectedColumnValue { column, .. }) => Some(column),
            _ => None,
        };

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_column_when_the_source_sha256_is_not_a_digest() {
        let batch = batch_with("source_sha256", Arc::new(StringArray::from(vec!["abc"])));

        let expected_result = Some("source_sha256");

        let result = match AsIsFactRow::from_batch(&batch, AsIsFactRow::SCHEMA_VERSION) {
            Err(ArrowRowError::UnexpectedColumnValue { column, .. }) => Some(column),
            _ => None,
        };

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_when_a_column_is_read_as_another_array_type() {
        let batch = AsIsFactRow::to_batch(&sample_rows()[..1])
            .expect("Given rows whose values fit their columns, the batch should always build");
        let columns = BatchColumns::check::<AsIsFactRow>(&batch, AsIsFactRow::SCHEMA_VERSION)
            .expect("Given a batch that `to_batch` built, the schema check should always pass");

        let expected_result = Err(ArrowRowError::UnexpectedSchema {
            dataset: "as_is_facts",
            version: 2,
            reason: "column 'filing_id' holds another array type".to_owned(),
        });

        let result = columns.get::<Int32Array>("filing_id").map(|_| ());

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_name_the_column_when_loaded_at_lies_past_the_times_of_jiff() {
        let batch = batch_with(
            "loaded_at",
            Arc::new(TimestampMillisecondArray::from(vec![i64::MAX]).with_timezone(UTC_TIME_ZONE)),
        );

        let expected_result = Some("loaded_at");

        let result = match AsIsFactRow::from_batch(&batch, AsIsFactRow::SCHEMA_VERSION) {
            Err(ArrowRowError::UnexpectedColumnValue { column, .. }) => Some(column),
            _ => None,
        };

        assert_eq!(result, expected_result);
    }
}

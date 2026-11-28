//! # Fact Keys
//!
//! Provides the conversions of an `inputs` column: per row, a list of value keys of as-is facts.

use std::str::FromStr;
use std::sync::Arc;

use arrow::array::{ArrayRef, Date32Array, ListArray, StringArray, StructArray, UInt16Array};
use arrow::datatypes::{DataType, Field, FieldRef, Fields};
use xbrl::core::concept::{ConceptName, NamespaceFamily};
use xbrl::core::fact::{FactKey, TaxonomyVersion};
use xbrl::core::filing::FilingId;
use xbrl::core::unit::Unit;

use super::{
    BatchColumns, date_from_days, date32, dimensions_array, dimensions_at, dimensions_item,
    failed_batch, list_array, nullable, unexpected_value, utf8_or_null, write_dimensions,
};
use crate::datasets::ArrowRowError;
use crate::shared::row_digest::ByteForm;

/// Returns the item field of an `inputs` column: a struct of the fields of a value key.
pub fn fact_key_item() -> FieldRef {
    let text = |name: &str, nullable: bool| Field::new(name, DataType::Utf8, nullable);
    let key = Fields::from(vec![
        text("filing_id", false),
        text("concept_family", false),
        text("concept_name", false),
        text("taxonomy_version", true),
        Field::new("period_end", DataType::Date32, false),
        Field::new("quarters", DataType::UInt16, false),
        text("unit", true),
        Field::new("dimensions", DataType::List(dimensions_item()), false),
        Field::new("copy_rank", DataType::UInt16, false),
    ]);
    Arc::new(Field::new_list_field(DataType::Struct(key), false))
}

/// Returns an `inputs` array: per row, the value keys of its as-is facts.
///
/// # Errors
///
/// Returns [`ArrowRowError::FailedBatchCreation`] if Arrow rejects the struct of the keys.
pub fn fact_keys_array<'k>(
    dataset: &'static str,
    rows: impl Iterator<Item = &'k [FactKey]> + Clone,
) -> Result<ArrayRef, ArrowRowError> {
    let keys = || rows.clone().flatten();
    let text = |value: fn(&FactKey) -> Option<String>| -> ArrayRef {
        Arc::new(StringArray::from_iter(keys().map(value)))
    };
    let item = fact_key_item();
    let DataType::Struct(fields) = item.data_type() else {
        unreachable!("Given the item field of `inputs`, a struct of the fields of a value key")
    };
    let key_columns: Vec<ArrayRef> = vec![
        text(|key| Some(key.filing.to_string())),
        text(|key| Some(key.concept.family().to_string())),
        text(|key| Some(key.concept.local_name().to_owned())),
        text(|key| key.taxonomy_version.as_ref().map(ToString::to_string)),
        Arc::new(Date32Array::from_iter_values(
            keys().map(|key| date32(key.period_end)),
        )),
        Arc::new(UInt16Array::from_iter_values(
            keys().map(|key| key.quarters),
        )),
        text(|key| key.unit.as_ref().map(ToString::to_string)),
        dimensions_array(keys().map(|key| &key.dimensions)),
        Arc::new(UInt16Array::from_iter_values(
            keys().map(|key| key.copy_rank),
        )),
    ];
    let items = StructArray::try_new(Fields::clone(fields), key_columns, None)
        .map_err(|error| failed_batch(dataset, &error))?;
    let lengths = rows.map(<[FactKey]>::len).collect();
    Ok(list_array(item, lengths, Arc::new(items)))
}

/// Appends a value key as a struct of its nine fields.
pub fn write_fact_key(byte_form: &mut ByteForm, key: &FactKey) {
    byte_form
        .struct_(9)
        .utf8(&key.filing.to_string())
        .utf8(key.concept.family().as_str())
        .utf8(key.concept.local_name());
    utf8_or_null(
        byte_form,
        key.taxonomy_version.as_ref().map(TaxonomyVersion::as_str),
    );
    byte_form.date(key.period_end).integer(key.quarters);
    utf8_or_null(
        byte_form,
        key.unit.as_ref().map(ToString::to_string).as_deref(),
    );
    write_dimensions(byte_form, &key.dimensions);
    byte_form.integer(key.copy_rank);
}

/// The arrays of the fields of the value keys in the `inputs` column of one batch.
///
/// Each array holds the keys of every row. The offsets of `inputs` give the keys of one row.
pub struct FactKeyColumns<'a> {
    filing_ids: &'a StringArray,
    concept_families: &'a StringArray,
    concept_names: &'a StringArray,
    taxonomy_versions: &'a StringArray,
    period_ends: &'a Date32Array,
    quarters: &'a UInt16Array,
    units: &'a StringArray,
    dimensions: &'a ListArray,
    copy_ranks: &'a UInt16Array,
}

impl<'a> FactKeyColumns<'a> {
    /// Takes the arrays of the fields of `inputs` from a batch that passed the schema check.
    ///
    /// # Errors
    ///
    /// Returns [`ArrowRowError::UnexpectedSchema`] if a field holds another array type.
    pub fn new(columns: &BatchColumns<'a>) -> Result<Self, ArrowRowError> {
        let field = |name| columns.item_field("inputs", name);
        Ok(Self {
            filing_ids: field("filing_id")?,
            concept_families: field("concept_family")?,
            concept_names: field("concept_name")?,
            taxonomy_versions: field("taxonomy_version")?,
            period_ends: columns.item_field("inputs", "period_end")?,
            quarters: columns.item_field("inputs", "quarters")?,
            units: field("unit")?,
            dimensions: columns.item_field("inputs", "dimensions")?,
            copy_ranks: columns.item_field("inputs", "copy_rank")?,
        })
    }

    /// Reads the value key at index `item` of the keys, a key of the row `row`.
    ///
    /// An error names the column `inputs` and the row.
    ///
    /// # Errors
    ///
    /// Returns [`ArrowRowError::InvalidColumnValue`] if a field breaks the rule of its type, and
    /// [`ArrowRowError::UnexpectedColumnValue`] if `period_end` lies outside the dates of `jiff`.
    pub fn key(
        &self,
        dataset: &'static str,
        row: usize,
        item: usize,
    ) -> Result<FactKey, ArrowRowError> {
        let invalid = |source| ArrowRowError::InvalidColumnValue {
            dataset,
            column: "inputs",
            row,
            source,
        };
        Ok(FactKey {
            filing: FilingId::from_str(self.filing_ids.value(item)).map_err(invalid)?,
            concept: ConceptName::new(
                NamespaceFamily::new(self.concept_families.value(item)).map_err(invalid)?,
                self.concept_names.value(item),
            )
            .map_err(invalid)?,
            taxonomy_version: nullable(self.taxonomy_versions, item)
                .map(TaxonomyVersion::new)
                .transpose()
                .map_err(invalid)?,
            period_end: date_from_days(self.period_ends.value(item))
                .map_err(|reason| unexpected_value(dataset, "inputs", row, reason))?,
            quarters: self.quarters.value(item),
            unit: nullable(self.units, item)
                .map(Unit::from_str)
                .transpose()
                .map_err(invalid)?,
            dimensions: dimensions_at(self.dimensions, item).map_err(invalid)?,
            copy_rank: self.copy_ranks.value(item),
        })
    }
}

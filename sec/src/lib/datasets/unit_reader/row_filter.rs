//! # Row Filter
//!
//! Provides [`RowFilter`], the rows of a unit that [`read_rows()`](super::read_rows()) returns.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use arrow::array::{Array, BooleanArray, RecordBatch, UInt8Array};
use arrow::compute::filter_record_batch;
use arrow::error::ArrowError;
use parquet::arrow::ProjectionMask;
use parquet::arrow::arrow_reader::statistics::StatisticsConverter;
use parquet::arrow::arrow_reader::{ArrowPredicateFn, ArrowReaderMetadata};
use parquet::schema::types::SchemaDescriptor;
use xbrl::core::filing::EntityId;

use super::constants::ENTITY_BUCKET_COLUMN;
use super::entity_reader::{ENTITY_ID, ENTITY_SCHEME, text_column};

/// The rows of a unit that [`read_rows()`](super::read_rows()) returns.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub enum RowFilter {
    /// Every row.
    #[default]
    All,
    /// The rows whose `entity_bucket` is in the set.
    ///
    /// The reader skips each row group whose minimum and maximum `entity_bucket` hold no bucket of
    /// the set. A part of `candidates` starts a new row group at each bucket, so the reader decodes
    /// only the row groups of those buckets. The part must have the column.
    EntityBuckets(BTreeSet<u8>),
    /// The rows whose entity is in the set.
    ///
    /// The reader decodes the `entity_scheme` and `entity_id` columns of a part first, and the
    /// other columns only for the rows of the set. A part of `filings` or `findings` has no
    /// `entity_bucket`, so this filter reads the rows of a task from those datasets. The part must
    /// have both columns.
    Entities(BTreeSet<EntityId>),
    /// The rows whose entity is in `entities`, in a part with the column `entity_bucket`.
    ///
    /// The reader skips the row groups as for [`RowFilter::EntityBuckets`] with `buckets`, and
    /// keeps the rows as for [`RowFilter::Entities`] with `entities`. So it holds only the rows
    /// of the entities, though a bucket holds the rows of other entities too. `buckets` must hold
    /// the bucket of each entity of `entities`. The part must have all three columns.
    EntitiesInBuckets {
        /// The buckets of the entities.
        buckets: BTreeSet<u8>,
        /// The entities whose rows the reader keeps.
        entities: BTreeSet<EntityId>,
    },
}

impl RowFilter {
    /// Returns the row groups of a part that can hold a row of the filter, or `None` for all.
    ///
    /// A row group without statistics of the column stays in.
    ///
    /// # Errors
    ///
    /// Returns the reason if the part has no `uint8` column `entity_bucket`.
    pub(crate) fn row_groups(
        &self,
        part: &ArrowReaderMetadata,
    ) -> Result<Option<Vec<usize>>, String> {
        let (Self::EntityBuckets(buckets) | Self::EntitiesInBuckets { buckets, .. }) = self else {
            return Ok(None);
        };
        let converter = StatisticsConverter::try_new(
            ENTITY_BUCKET_COLUMN,
            part.schema(),
            part.parquet_schema(),
        )
        .map_err(|error| error.to_string())?;
        let row_groups = part.metadata().row_groups();
        let minimums = converter
            .row_group_mins(row_groups)
            .map_err(|error| error.to_string())?;
        let maximums = converter
            .row_group_maxes(row_groups)
            .map_err(|error| error.to_string())?;
        let (Some(minimums), Some(maximums)) = (
            minimums.as_any().downcast_ref::<UInt8Array>(),
            maximums.as_any().downcast_ref::<UInt8Array>(),
        ) else {
            return Err(not_uint8());
        };
        let can_hold_a_bucket = |group: usize| {
            if minimums.is_null(group) || maximums.is_null(group) {
                return true;
            }
            let (minimum, maximum) = (minimums.value(group), maximums.value(group));
            // A minimum above the maximum is no valid range, so the group stays in.
            minimum > maximum || buckets.range(minimum..=maximum).next().is_some()
        };
        Ok(Some(
            (0..row_groups.len())
                .filter(|&group| can_hold_a_bucket(group))
                .collect(),
        ))
    }

    /// Returns the predicate of [`RowFilter::Entities`] and [`RowFilter::EntitiesInBuckets`] for a
    /// part with the schema, or `None` for the other filters.
    ///
    /// The predicate reads only the entity columns, and fails on a part without them.
    pub(crate) fn entity_predicate(
        &self,
        part: &SchemaDescriptor,
    ) -> Option<parquet::arrow::arrow_reader::RowFilter> {
        let (Self::Entities(entities) | Self::EntitiesInBuckets { entities, .. }) = self else {
            return None;
        };
        let mut ids_by_scheme: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for entity in entities {
            ids_by_scheme
                .entry(entity.scheme().to_owned())
                .or_default()
                .insert(entity.id().to_owned());
        }
        let ids_by_scheme = Arc::new(ids_by_scheme);
        let mask = ProjectionMask::columns(part, [ENTITY_SCHEME, ENTITY_ID]);
        let predicate = ArrowPredicateFn::new(mask, move |batch: RecordBatch| {
            let schemes = text_column(&batch, ENTITY_SCHEME).map_err(ArrowError::SchemaError)?;
            let ids = text_column(&batch, ENTITY_ID).map_err(ArrowError::SchemaError)?;
            Ok((0..batch.num_rows())
                .map(|row| {
                    Some(
                        ids_by_scheme
                            .get(schemes.value(row))
                            .is_some_and(|scheme_ids| scheme_ids.contains(ids.value(row))),
                    )
                })
                .collect::<BooleanArray>())
        });
        Some(parquet::arrow::arrow_reader::RowFilter::new(vec![
            Box::new(predicate),
        ]))
    }

    /// Returns the rows of the batch that the filter keeps.
    ///
    /// Only [`RowFilter::EntityBuckets`] drops rows here. The predicate of the entity filters
    /// drops their rows before the batch exists.
    ///
    /// # Errors
    ///
    /// Returns the reason if the batch has no `uint8` column `entity_bucket`.
    pub(crate) fn apply(&self, batch: RecordBatch) -> Result<RecordBatch, String> {
        let Self::EntityBuckets(buckets) = self else {
            return Ok(batch);
        };
        let column = batch
            .column_by_name(ENTITY_BUCKET_COLUMN)
            .and_then(|column| column.as_any().downcast_ref::<UInt8Array>())
            .ok_or_else(not_uint8)?;
        let keep: BooleanArray = column
            .iter()
            .map(|bucket| Some(bucket.is_some_and(|bucket| buckets.contains(&bucket))))
            .collect();
        filter_record_batch(&batch, &keep).map_err(|error| error.to_string())
    }
}

fn not_uint8() -> String {
    format!("the part has no uint8 column {ENTITY_BUCKET_COLUMN}")
}

#[cfg(test)]
mod tests {
    use parquet::arrow::arrow_reader::{ArrowReaderOptions, ParquetRecordBatchReaderBuilder};
    use pretty_assertions::assert_eq;
    use storage::ReadRepository;
    use storage::implementations::repository::filesystem::DocumentKey;

    use super::*;
    use crate::datasets::ArrowRow;
    use crate::datasets::unit_reader::fixtures::{
        FakeRow, cik, entity_part, notes_unit, store, unit_with_part,
    };

    /// Returns the `entity_id` of each row of the part that the filter keeps.
    fn kept_ids(part: bytes::Bytes, filter: &RowFilter) -> Result<Vec<String>, String> {
        let builder = ParquetRecordBatchReaderBuilder::try_new(part)
            .expect("Given a part that the fixture wrote, the reader should always build");
        let predicate = filter
            .entity_predicate(builder.parquet_schema())
            .expect("Given a filter of entities, the predicate should always exist");
        let reader = builder
            .with_row_filter(predicate)
            .build()
            .expect("Given a part that the fixture wrote, the reader should always build");
        let mut ids = Vec::new();
        for batch in reader {
            let batch = batch.map_err(|error| error.to_string())?;
            let column = text_column(&batch, ENTITY_ID)?;
            ids.extend(column.iter().flatten().map(str::to_owned));
        }
        Ok(ids)
    }

    #[test]
    fn should_keep_only_the_rows_of_the_entities_when_the_filter_names_entities() {
        let part = entity_part(&["0000000001", "0000000002", "0000000003", "0000000002"]);
        let filter = RowFilter::Entities(BTreeSet::from([cik("0000000002")]));

        let expected_result = Ok(vec!["0000000002".to_owned(), "0000000002".to_owned()]);

        let result = kept_ids(part, &filter);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_no_row_when_the_scheme_of_the_entity_differs() {
        let part = entity_part(&["0000000002"]);
        let other_scheme = EntityId::new("lei", "0000000002")
            .expect("Given a hardcoded scheme and ID, the entity ID should always build");
        let filter = RowFilter::Entities(BTreeSet::from([other_scheme]));

        let expected_result = Ok(Vec::new());

        let result = kept_ids(part, &filter);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_predicate_when_the_filter_names_buckets() {
        let part = entity_part(&["0000000001"]);
        let builder = ParquetRecordBatchReaderBuilder::try_new(part)
            .expect("Given a part that the fixture wrote, the reader should always build");
        let filter = RowFilter::EntityBuckets(BTreeSet::from([5]));

        let expected_result = None;

        let result = filter
            .entity_predicate(builder.parquet_schema())
            .map(|_| ());

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_keep_only_the_row_group_of_the_bucket_when_the_filter_names_one_bucket() {
        let (_directory, store) = store();
        let rows = [3, 5, 7]
            .map(|entity_bucket| FakeRow {
                filing_id: "0000320193-24-000006".to_owned(),
                entity_bucket,
                unit: None,
            })
            .to_vec();
        let unit = unit_with_part(&store, notes_unit("2024q1", 1), rows).await;
        let key = DocumentKey::new(&unit.files[0].path)
            .expect("Given a path that the writer built, the key should always form");
        let part = store
            .get(key)
            .await
            .expect("Given a part that the writer wrote, the read should always succeed")
            .expect("Given a part that the writer wrote, the part should always exist");
        let metadata = ArrowReaderMetadata::load(&part.bytes, ArrowReaderOptions::new())
            .expect("Given a part that the writer wrote, the footer should always load");
        let filter = RowFilter::EntityBuckets(BTreeSet::from([5]));

        // The part has one row group per bucket: 3, 5, and 7.
        let expected_result = Ok(Some(vec![1]));

        let result = filter.row_groups(&metadata);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_keep_only_the_row_group_of_the_bucket_when_the_filter_names_entities_in_buckets()
     {
        let (_directory, store) = store();
        let rows = [3, 5, 7]
            .map(|entity_bucket| FakeRow {
                filing_id: "0000320193-24-000006".to_owned(),
                entity_bucket,
                unit: None,
            })
            .to_vec();
        let unit = unit_with_part(&store, notes_unit("2024q1", 1), rows).await;
        let key = DocumentKey::new(&unit.files[0].path)
            .expect("Given a path that the writer built, the key should always form");
        let part = store
            .get(key)
            .await
            .expect("Given a part that the writer wrote, the read should always succeed")
            .expect("Given a part that the writer wrote, the part should always exist");
        let metadata = ArrowReaderMetadata::load(&part.bytes, ArrowReaderOptions::new())
            .expect("Given a part that the writer wrote, the footer should always load");
        let filter = RowFilter::EntitiesInBuckets {
            buckets: BTreeSet::from([5]),
            entities: BTreeSet::from([cik("0000000001")]),
        };

        // The part has one row group per bucket: 3, 5, and 7.
        let expected_result = Ok(Some(vec![1]));

        let result = filter.row_groups(&metadata);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_drop_the_rows_of_other_buckets_when_a_batch_holds_several_buckets() {
        let rows = [3, 5]
            .map(|entity_bucket| FakeRow {
                filing_id: "0000320193-24-000006".to_owned(),
                entity_bucket,
                unit: None,
            })
            .to_vec();
        let batch =
            FakeRow::to_batch(&rows).expect("Given fake rows, the batch should always build");
        let filter = RowFilter::EntityBuckets(BTreeSet::from([5]));

        let expected_result = vec![FakeRow {
            filing_id: "0000320193-24-000006".to_owned(),
            entity_bucket: 5,
            unit: None,
        }];

        let kept = filter
            .apply(batch)
            .expect("Given a batch with the bucket column, the filter should always apply");
        let result = FakeRow::from_batch(&kept, FakeRow::SCHEMA_VERSION)
            .expect("Given a batch of the current version, the rows should always read");

        assert_eq!(result, expected_result);
    }
}

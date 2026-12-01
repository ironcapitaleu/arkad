//! # Entity Reader
//!
//! Provides [`read_entities()`], which reads the entities of the rows of one unit from its
//! `entity_scheme` and `entity_id` columns.

use std::collections::BTreeSet;

use arrow::array::{RecordBatch, StringArray};
use bytes::Bytes;
use parquet::arrow::ProjectionMask;
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use storage::ReadRepository;
use storage::implementations::repository::filesystem::DocumentKey;
use storage::implementations::repository::write_once::Blob;
use xbrl::core::filing::EntityId;

use super::row_reader::read_part;
use crate::datasets::UnitReadError;
use crate::datasets::implementations::UnitFile;

/// The column of the scheme of an entity.
pub(super) const ENTITY_SCHEME: &str = "entity_scheme";

/// The column of the ID of an entity within its scheme.
pub(super) const ENTITY_ID: &str = "entity_id";

/// Returns the entities of the rows of the parts in `files`.
///
/// Reads each part whole through [`ReadRepository`] and checks its size and CRC32C against its
/// entry, as [`read_rows()`](super::read_rows) does. It decodes only the columns `entity_scheme`
/// and `entity_id`, so it reads a part of any dataset that has them, in any schema version.
///
/// # Errors
///
/// Returns:
/// - [`UnitReadError::FailedPartRead`] if the store does not read a part.
/// - [`UnitReadError::MissingPartFile`] if a part is not in the store.
/// - [`UnitReadError::InvalidPartChecksum`] if the size or the CRC32C of a part differs from its
///   entry.
/// - [`UnitReadError::FailedPartDecoding`] if a part is not Parquet, lacks a text column
///   `entity_scheme` or `entity_id`, or holds a value that is no valid part of an [`EntityId`].
pub async fn read_entities<S>(
    store: &S,
    files: &[UnitFile],
) -> Result<BTreeSet<EntityId>, UnitReadError>
where
    S: ReadRepository<Key = DocumentKey, Record = Blob>,
{
    let mut entities = BTreeSet::new();
    for file in files {
        let bytes = read_part(store, file).await?;
        decode_entities(bytes, &mut entities).map_err(|reason| {
            UnitReadError::FailedPartDecoding {
                path: file.path.clone(),
                reason,
            }
        })?;
    }
    Ok(entities)
}

/// Adds the entities of the rows of one part to `entities`.
fn decode_entities(bytes: Bytes, entities: &mut BTreeSet<EntityId>) -> Result<(), String> {
    let builder =
        ParquetRecordBatchReaderBuilder::try_new(bytes).map_err(|error| error.to_string())?;
    let mask = ProjectionMask::columns(builder.parquet_schema(), [ENTITY_SCHEME, ENTITY_ID]);
    let reader = builder
        .with_projection(mask)
        .build()
        .map_err(|error| error.to_string())?;
    for batch in reader {
        let batch = batch.map_err(|error| error.to_string())?;
        let schemes = text_column(&batch, ENTITY_SCHEME)?;
        let ids = text_column(&batch, ENTITY_ID)?;
        for row in 0..batch.num_rows() {
            let entity = EntityId::new(schemes.value(row), ids.value(row))
                .map_err(|error| error.to_string())?;
            entities.insert(entity);
        }
    }
    Ok(())
}

/// Returns the text array of a column of the batch.
pub(super) fn text_column<'b>(
    batch: &'b RecordBatch,
    column: &str,
) -> Result<&'b StringArray, String> {
    batch
        .column_by_name(column)
        .and_then(|array| array.as_any().downcast_ref::<StringArray>())
        .ok_or_else(|| format!("no text column '{column}'"))
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use storage::shared::Crc32c;

    use super::*;
    use crate::datasets::unit_reader::fixtures::{
        cik, entity_part, part_without_buckets, store, stored_part,
    };

    #[tokio::test]
    async fn should_return_each_entity_once_when_two_parts_share_an_entity() {
        let (_directory, store) = store();
        let files = vec![
            stored_part(
                &store,
                "candidates/part-0.parquet",
                entity_part(&["0000000001", "0000000002"]),
            )
            .await,
            stored_part(
                &store,
                "candidates/part-1.parquet",
                entity_part(&["0000000002", "0000000003"]),
            )
            .await,
        ];

        let expected_result =
            BTreeSet::from([cik("0000000001"), cik("0000000002"), cik("0000000003")]);

        let result = read_entities(&store, &files)
            .await
            .expect("Given stored parts with entity columns, the read should always succeed");

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_part_decoding_when_a_part_lacks_the_entity_columns() {
        let (_directory, store) = store();
        // The part holds only the column `filing_id`.
        let files =
            vec![stored_part(&store, "candidates/part-0.parquet", part_without_buckets()).await];

        let expected_result = Err(UnitReadError::FailedPartDecoding {
            path: "candidates/part-0.parquet".to_owned(),
            reason: "no text column 'entity_scheme'".to_owned(),
        });

        let result = read_entities(&store, &files).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_part_decoding_when_a_part_holds_an_entity_id_with_whitespace() {
        let (_directory, store) = store();
        let files = vec![
            stored_part(
                &store,
                "candidates/part-0.parquet",
                entity_part(&["0000 01"]),
            )
            .await,
        ];

        let expected_result = Err(UnitReadError::FailedPartDecoding {
            path: "candidates/part-0.parquet".to_owned(),
            reason: "[InvalidValue] Invalid 'EntityId', Reason: 'The value holds whitespace', Input: '0000 01'"
                .to_owned(),
        });

        let result = read_entities(&store, &files).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_invalid_part_checksum_when_a_part_differs_from_its_entry() {
        let (_directory, store) = store();
        let stored = stored_part(
            &store,
            "candidates/part-0.parquet",
            entity_part(&["0000000001"]),
        )
        .await;
        let files = vec![UnitFile {
            crc32c: Crc32c::of(b"other bytes"),
            ..stored
        }];

        let expected_result = Err(UnitReadError::InvalidPartChecksum {
            path: "candidates/part-0.parquet".to_owned(),
        });

        let result = read_entities(&store, &files).await;

        assert_eq!(result, expected_result);
    }
}

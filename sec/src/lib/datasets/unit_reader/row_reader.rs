//! # Row Reader
//!
//! Provides [`read_rows()`], which reads the rows of one unit from the parts that its
//! `unit_manifests` row names, and [`read_files()`] and [`read_files_with_inputs()`], which read them
//! from the dataset, schema version, and parts of a unit.

use bytes::Bytes;
use parquet::arrow::arrow_reader::{
    ArrowReaderMetadata, ArrowReaderOptions, ParquetRecordBatchReaderBuilder,
};
use storage::ReadRepository;
use storage::implementations::repository::filesystem::DocumentKey;
use storage::implementations::repository::write_once::Blob;
use storage::shared::{Crc32c, Sha256Digest};

use super::RowFilter;
use crate::datasets::implementations::{UnitFile, UnitInput};
use crate::datasets::{ArrowRow, UnitManifestRow, UnitReadError};

/// Returns the rows of the unit that the filter keeps, as rows of type `R`.
///
/// Reads each part of `unit.files` whole through [`ReadRepository`], in the order of the list, and
/// checks its size and CRC32C against the entry of the list. It skips the row groups that the
/// filter excludes by their statistics. For [`RowFilter::Entities`] and
/// [`RowFilter::EntitiesInBuckets`], it decodes the entity columns first, and the other columns
/// only for the rows that the filter keeps. It decodes with the
/// `schema_version` of the unit, so a unit of an older schema version reads into the current row
/// type.
///
/// # Errors
///
/// Returns:
/// - [`UnitReadError::UnexpectedDataset`] if the unit belongs to another dataset than `R`.
/// - [`UnitReadError::FailedPartRead`] if the store does not read a part.
/// - [`UnitReadError::MissingPartFile`] if a part of the unit is not in the store.
/// - [`UnitReadError::InvalidPartChecksum`] if the size or the CRC32C of a part differs from the
///   entry of the unit.
/// - [`UnitReadError::FailedPartDecoding`] if a part is not Parquet, or lacks a column of the
///   filter.
/// - [`UnitReadError::FailedPartRowConversion`] if the batches of a part do not turn into rows.
///
/// # Examples
///
/// ```rust
/// use sec::datasets::{ArrowRow, FilingRow, RowFilter, SourceKind, current_units, read_rows};
/// use storage::implementations::repository::write_once::WriteOnceFilesystemRepository;
///
/// let directory = tempfile::tempdir()
///     .expect("Given a writable temporary folder, the creation should always succeed");
/// let store = WriteOnceFilesystemRepository::new(directory.path());
///
/// let expected_result = 0;
///
/// let runtime = tokio::runtime::Runtime::new()
///     .expect("Given a fresh process, the creation of a runtime should always succeed");
/// let rows = runtime
///     .block_on(async {
///         let mut rows: Vec<FilingRow> = Vec::new();
///         for unit in current_units(&store, FilingRow::DATASET, Some(SourceKind::Notes))
///             .await?
///             .values()
///         {
///             rows.extend(read_rows(&store, unit, &RowFilter::All).await?);
///         }
///         Ok::<_, sec::datasets::UnitReadError>(rows)
///     })
///     .expect("Given an empty store, the read should always succeed");
/// let result = rows.len();
///
/// assert_eq!(result, expected_result);
/// ```
pub async fn read_rows<R, S>(
    store: &S,
    unit: &UnitManifestRow,
    filter: &RowFilter,
) -> Result<Vec<R>, UnitReadError>
where
    R: ArrowRow,
    S: ReadRepository<Key = DocumentKey, Record = Blob>,
{
    read_files(
        store,
        &unit.dataset,
        unit.schema_version,
        &unit.files,
        filter,
    )
    .await
}

/// Returns the rows that the filter keeps of a unit of `dataset`, whose parts are `files`, as
/// rows of type `R`.
///
/// It reads as [`read_rows()`] does, for a unit that a plan names by its files, not by its
/// `unit_manifests` row.
///
/// # Errors
///
/// Returns the errors of [`read_rows()`].
pub async fn read_files<R, S>(
    store: &S,
    dataset: &str,
    schema_version: u16,
    files: &[UnitFile],
    filter: &RowFilter,
) -> Result<Vec<R>, UnitReadError>
where
    R: ArrowRow,
    S: ReadRepository<Key = DocumentKey, Record = Blob>,
{
    let (rows, _) = read_parts(store, dataset, schema_version, files, filter, false).await?;
    Ok(rows)
}

/// Returns the rows that the filter keeps of a unit of `dataset`, as [`read_files()`] does, and
/// the input of each part. A caller that writes a unit lists these inputs in its `inputs`.
///
/// Each input names the path of the part and the SHA-256 of its bytes, and has no URL and no
/// time of a raw document. The inputs follow the order of `files`.
///
/// # Errors
///
/// Returns the errors of [`read_rows()`].
pub async fn read_files_with_inputs<R, S>(
    store: &S,
    dataset: &str,
    schema_version: u16,
    files: &[UnitFile],
    filter: &RowFilter,
) -> Result<(Vec<R>, Vec<UnitInput>), UnitReadError>
where
    R: ArrowRow,
    S: ReadRepository<Key = DocumentKey, Record = Blob>,
{
    read_parts(store, dataset, schema_version, files, filter, true).await
}

/// Reads and decodes each part of `files`, and returns the rows, with the input of each part if
/// `with_inputs` holds.
///
/// The hash runs on a blocking thread, as the hashes of the stores do, so a large part does not
/// block the task.
///
/// # Errors
///
/// Returns the errors of [`read_rows()`].
async fn read_parts<R, S>(
    store: &S,
    dataset: &str,
    schema_version: u16,
    files: &[UnitFile],
    filter: &RowFilter,
    with_inputs: bool,
) -> Result<(Vec<R>, Vec<UnitInput>), UnitReadError>
where
    R: ArrowRow,
    S: ReadRepository<Key = DocumentKey, Record = Blob>,
{
    if dataset != R::DATASET {
        return Err(UnitReadError::UnexpectedDataset {
            dataset: dataset.to_owned(),
            expected: R::DATASET,
        });
    }
    let mut rows = Vec::new();
    let mut inputs = Vec::new();
    for file in files {
        let mut bytes = read_part(store, file).await?;
        if with_inputs {
            let (sha256, hashed) = Sha256Digest::of_owned_async(bytes).await;
            bytes = hashed;
            inputs.push(UnitInput {
                key: file.path.clone(),
                sha256,
                requested_url: None,
                produced_at: None,
            });
        }
        rows.extend(decode_part(&file.path, bytes, schema_version, filter)?);
    }
    Ok((rows, inputs))
}

/// Returns the bytes of one part, after a check of its size and CRC32C against its entry.
///
/// # Errors
///
/// Returns [`UnitReadError::FailedPartRead`], [`UnitReadError::MissingPartFile`], or
/// [`UnitReadError::InvalidPartChecksum`], as [`read_rows()`] describes them.
pub(super) async fn read_part<S>(store: &S, file: &UnitFile) -> Result<Bytes, UnitReadError>
where
    S: ReadRepository<Key = DocumentKey, Record = Blob>,
{
    let missing = || UnitReadError::MissingPartFile {
        path: file.path.clone(),
    };
    // A path that no key can hold names no file of the store.
    let key = DocumentKey::new(&file.path).map_err(|_| missing())?;
    let blob = store
        .get(key)
        .await
        .map_err(|source| UnitReadError::FailedPartRead {
            path: file.path.clone(),
            source,
        })?
        .ok_or_else(missing)?;
    if blob.bytes.len() as u64 != file.bytes || Crc32c::of(&blob.bytes) != file.crc32c {
        return Err(UnitReadError::InvalidPartChecksum {
            path: file.path.clone(),
        });
    }
    Ok(blob.bytes)
}

/// Decodes the rows of one part that the filter keeps, with the schema version of its unit.
fn decode_part<R: ArrowRow>(
    path: &str,
    bytes: Bytes,
    version: u16,
    filter: &RowFilter,
) -> Result<Vec<R>, UnitReadError> {
    let failed_decoding = |reason: String| UnitReadError::FailedPartDecoding {
        path: path.to_owned(),
        reason,
    };
    let metadata = ArrowReaderMetadata::load(&bytes, ArrowReaderOptions::new())
        .map_err(|error| failed_decoding(error.to_string()))?;
    let row_groups = filter.row_groups(&metadata).map_err(failed_decoding)?;
    let mut builder = ParquetRecordBatchReaderBuilder::new_with_metadata(bytes, metadata);
    if let Some(row_groups) = row_groups {
        builder = builder.with_row_groups(row_groups);
    }
    if let Some(predicate) = filter.entity_predicate(builder.parquet_schema()) {
        builder = builder.with_row_filter(predicate);
    }
    let reader = builder
        .build()
        .map_err(|error| failed_decoding(error.to_string()))?;
    let mut rows = Vec::new();
    for batch in reader {
        let batch = batch.map_err(|error| failed_decoding(error.to_string()))?;
        let batch = filter.apply(batch).map_err(failed_decoding)?;
        rows.extend(R::from_batch(&batch, version).map_err(|source| {
            UnitReadError::FailedPartRowConversion {
                path: path.to_owned(),
                source: Box::new(source),
            }
        })?);
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use pretty_assertions::assert_eq;
    use storage::implementations::repository::write_once::WriteOnceFilesystemRepository;

    use super::*;
    use crate::datasets::fixtures::{entity, finding_row};
    use crate::datasets::implementations::UnitFile;
    use crate::datasets::unit_reader::fixtures::{
        FakeRow, FakeRowV1, cik, notes_unit, part_without_buckets, store, unit_with_part,
        write_units,
    };
    use crate::datasets::{FindingKind, FindingRow, FindingStep, SourceKind, current_units};

    const FILING_A: &str = "0000320193-24-000006";
    const FILING_B: &str = "0000320193-24-000007";
    const FILING_C: &str = "0000320193-24-000008";

    fn fake_row(filing_id: &str, entity_bucket: u8, unit: Option<&str>) -> FakeRow {
        FakeRow {
            filing_id: filing_id.to_owned(),
            entity_bucket,
            unit: unit.map(str::to_owned),
        }
    }

    async fn read(
        store: &WriteOnceFilesystemRepository,
        unit: &UnitManifestRow,
        filter: &RowFilter,
    ) -> Result<Vec<FakeRow>, UnitReadError> {
        read_rows::<FakeRow, _>(store, unit, filter).await
    }

    /// Returns the bytes of the part at the path.
    async fn stored_bytes(store: &WriteOnceFilesystemRepository, path: &str) -> Bytes {
        let key = DocumentKey::new(path)
            .expect("Given a path that the writer built, the key should always form");
        store
            .get(key)
            .await
            .expect("Given a part that the writer wrote, the read should always succeed")
            .expect("Given a part that the writer wrote, the part should always exist")
            .bytes
    }

    #[tokio::test]
    async fn should_name_the_path_and_the_sha256_of_each_part_when_reading_with_inputs() {
        let (_directory, store) = store();
        let first = unit_with_part(
            &store,
            notes_unit("2024q1", 1),
            vec![fake_row(FILING_A, 3, None)],
        )
        .await;
        let second = unit_with_part(
            &store,
            notes_unit("2024q2", 2),
            vec![fake_row(FILING_B, 5, None)],
        )
        .await;
        let files = vec![first.files[0].clone(), second.files[0].clone()];
        let first_bytes = stored_bytes(&store, &files[0].path).await;
        let second_bytes = stored_bytes(&store, &files[1].path).await;

        let expected_result = Ok(vec![
            UnitInput {
                key: files[0].path.clone(),
                sha256: Sha256Digest::of(&first_bytes),
                requested_url: None,
                produced_at: None,
            },
            UnitInput {
                key: files[1].path.clone(),
                sha256: Sha256Digest::of(&second_bytes),
                requested_url: None,
                produced_at: None,
            },
        ]);

        let result = read_files_with_inputs::<FakeRow, _>(
            &store,
            FakeRow::DATASET,
            FakeRow::SCHEMA_VERSION,
            &files,
            &RowFilter::All,
        )
        .await
        .map(|(_, inputs)| inputs);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_unexpected_dataset_when_the_files_belong_to_another_dataset() {
        let (_directory, store) = store();
        let files: Vec<UnitFile> = Vec::new();

        let expected_result = Err(UnitReadError::UnexpectedDataset {
            dataset: "filings".to_owned(),
            expected: FakeRow::DATASET,
        });

        let result = read_files::<FakeRow, _>(&store, "filings", 1, &files, &RowFilter::All).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_part_decoding_when_the_entity_filter_meets_a_part_without_entities()
     {
        let (_directory, store) = store();
        let unit = unit_with_part(
            &store,
            notes_unit("2024q1", 1),
            vec![fake_row(FILING_A, 3, None)],
        )
        .await;
        let filter = RowFilter::Entities(BTreeSet::from([cik("0000000001")]));

        let expected_result = Err(UnitReadError::FailedPartDecoding {
            path: unit.files[0].path.clone(),
            reason: "External: Schema error: no text column 'entity_scheme'".to_owned(),
        });

        let result = read(&store, &unit, &filter).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_read_only_the_rows_of_the_entity_when_the_filter_names_one_entity() {
        let (_directory, store) = store();
        let kept = finding_row(FindingKind::Gap, FindingStep::Filing);
        let other = FindingRow {
            entity: cik("0000000002"),
            ..finding_row(FindingKind::Gap, FindingStep::Filing)
        };
        let unit = UnitManifestRow {
            dataset: FindingRow::DATASET.to_owned(),
            ..notes_unit("2024q1", 1)
        };
        let unit = unit_with_part(&store, unit, vec![other, kept]).await;
        let filter = RowFilter::Entities(BTreeSet::from([entity()]));

        let expected_result = Ok(vec![finding_row(FindingKind::Gap, FindingStep::Filing)]);

        let result = read_files::<FindingRow, _>(
            &store,
            &unit.dataset,
            unit.schema_version,
            &unit.files,
            &filter,
        )
        .await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_read_the_rows_of_both_versions_when_two_units_have_two_schema_versions() {
        let (_directory, store) = store();
        let old_rows = vec![FakeRowV1 {
            filing_id: FILING_A,
            entity_bucket: 3,
        }];
        let new_rows = vec![fake_row(FILING_B, 5, Some("USD"))];
        let old_unit = unit_with_part(&store, notes_unit("2024q1", 1), old_rows).await;
        let new_unit = unit_with_part(&store, notes_unit("2024q2", 1), new_rows).await;
        write_units(
            &store,
            0,
            0,
            vec![old_unit, new_unit],
            "2026-11-28T12:00:00Z",
        )
        .await;

        let expected_result = vec![
            fake_row(FILING_A, 3, None),
            fake_row(FILING_B, 5, Some("USD")),
        ];

        let units = current_units(&store, FakeRow::DATASET, Some(SourceKind::Notes))
            .await
            .expect("Given list files that the writer wrote, the read should always succeed");
        let mut result = Vec::new();
        for unit in units.values() {
            result.extend(
                read(&store, unit, &RowFilter::All)
                    .await
                    .expect("Given parts that the writer wrote, the read should always succeed"),
            );
        }

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_only_the_rows_of_the_buckets_when_the_filter_names_buckets() {
        let (_directory, store) = store();
        let rows = vec![
            fake_row(FILING_A, 3, None),
            fake_row(FILING_B, 5, None),
            fake_row(FILING_C, 7, None),
        ];
        let unit = unit_with_part(&store, notes_unit("2024q1", 1), rows).await;
        let filter = RowFilter::EntityBuckets(BTreeSet::from([5, 7]));

        let expected_result = Ok(vec![
            fake_row(FILING_B, 5, None),
            fake_row(FILING_C, 7, None),
        ]);

        let result = read(&store, &unit, &filter).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_missing_part_file_when_a_part_of_the_unit_is_gone() {
        let (_directory, store) = store();
        let path = "fake_rows/source=notes/unit_key=2024q1/part-0.parquet";
        let unit = UnitManifestRow {
            files: vec![UnitFile {
                path: path.to_owned(),
                bytes: 0,
                crc32c: Crc32c::of(b""),
                row_count: 0,
            }],
            ..notes_unit("2024q1", 1)
        };

        let expected_result = Err(UnitReadError::MissingPartFile {
            path: path.to_owned(),
        });

        let result = read(&store, &unit, &RowFilter::All).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_unexpected_dataset_when_the_unit_holds_another_dataset() {
        let (_directory, store) = store();
        let unit = UnitManifestRow {
            dataset: "filings".to_owned(),
            ..notes_unit("2024q1", 1)
        };

        let expected_result = Err(UnitReadError::UnexpectedDataset {
            dataset: "filings".to_owned(),
            expected: "fake_rows",
        });

        let result = read(&store, &unit, &RowFilter::All).await;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_failed_part_decoding_when_the_part_lacks_the_bucket_column() {
        let bytes = part_without_buckets();
        let filter = RowFilter::EntityBuckets(BTreeSet::from([5]));

        let expected_result = Err(UnitReadError::FailedPartDecoding {
            path: "fake_rows/part-0.parquet".to_owned(),
            reason: "Arrow: Column 'entity_bucket' not found in schema for statistics conversion"
                .to_owned(),
        });

        let result = decode_part::<FakeRow>("fake_rows/part-0.parquet", bytes, 1, &filter);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_invalid_part_checksum_when_the_part_differs_from_its_entry() {
        let (_directory, store) = store();
        let rows = vec![fake_row(FILING_A, 3, None)];
        let unit = unit_with_part(&store, notes_unit("2024q1", 1), rows).await;
        let path = unit.files[0].path.clone();
        let mut files = unit.files.clone();
        files[0].crc32c = Crc32c::of(b"other bytes");
        let unit = UnitManifestRow { files, ..unit };

        let expected_result = Err(UnitReadError::InvalidPartChecksum { path });

        let result = read(&store, &unit, &RowFilter::All).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_invalid_part_checksum_when_the_size_differs_from_its_entry() {
        let (_directory, store) = store();
        let rows = vec![fake_row(FILING_A, 3, None)];
        let unit = unit_with_part(&store, notes_unit("2024q1", 1), rows).await;
        let path = unit.files[0].path.clone();
        let mut files = unit.files.clone();
        files[0].bytes += 1;
        let unit = UnitManifestRow { files, ..unit };

        let expected_result = Err(UnitReadError::InvalidPartChecksum { path });

        let result = read(&store, &unit, &RowFilter::All).await;

        assert_eq!(result, expected_result);
    }
}

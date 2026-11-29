//! # Filing Day Pipeline
//!
//! Provides [`write_filing_day`], which runs the threads of one filing day: one reader, N filing
//! workers, and the writer on the calling task, on bounded channels of 2 × N filings. Provides
//! [`read_filing_day_inputs`], which runs the reader alone, so the writer learns the inputs of the
//! unit before it starts.
//!
//! The reader [`read_filing_day`] is async, and blocks its thread on each send. So it runs with
//! `block_on` on a thread of its own, with a current-thread runtime for its reads.
//!
//! ## Modules
//!
//! - [`filing_day_pipeline_error`]: The [`FilingDayPipelineError`] of the threads.

use std::num::NonZeroUsize;
use std::sync::mpsc::{SyncSender, sync_channel};
use std::thread::{self, JoinHandle};

use jiff::civil::Date;
use storage::implementations::repository::filesystem::{DocumentKey, InputDocument, KeyPrefix};
use storage::implementations::repository::write_once::Blob;
use storage::{ListRepository, ReadRepository, WriteRepository};
use tokio::runtime::Builder;
use tokio::sync::mpsc;

use crate::datasets::implementations::TableRows;
use crate::datasets::{SourceRows, TransformUnitWriter};
use crate::jobs::transform::filing_workers::{
    WriteFailure, join, join_threads, spawn_workers, write_outcomes,
};
use crate::shared::filing_context::FilingContext;
use crate::shared::filing_day_reader::{FilingDayEnd, FilingDayReaderError, read_filing_day};
use crate::shared::filing_input::{FilingInput, InstanceFilingInput};
use crate::shared::raw_document::RawDocument;
use crate::shared::raw_source::{RawDailyIndex, RawSubmissions, RawXbrlInstance};

pub mod filing_day_pipeline_error;

pub use filing_day_pipeline_error::FilingDayPipelineError;

/// The table of `source_rows` of `as_is_facts` for a filing day: the fact elements of the
/// instances, as the instance parser reads them.
const INSTANCE_FACTS_TABLE: &str = "instance_facts";

/// The table of `source_rows` of `filings` for a filing day: one row per instance.
const INSTANCES_TABLE: &str = "instances";

/// The three raw stores that the filing day reader reads. The reader thread takes its own copy.
#[derive(Debug, Clone)]
pub struct FilingDayStores<D, I, S> {
    /// The store of the daily indexes.
    pub daily_indexes: D,
    /// The store of the main instances.
    pub instances: I,
    /// The store of the `submissions` files.
    pub submissions: S,
}

/// Hands every filing of the filed date `date` to `writer`, and returns the `source_rows` of the
/// unit and the [`FilingDayEnd`] of the reader.
///
/// The function runs these threads:
///
/// 1. One reader thread runs [`read_filing_day`] with `block_on`, and sends one
///    [`InstanceFilingInput`] per filing to a channel of 2 × `workers`.
/// 2. `workers` filing workers each take one filing at a time, run the filing machine on it, and
///    send the outcome to the writer, on a channel of 2 × `workers`.
/// 3. The writer, on the calling task, pushes the rows of each filing to `writer`.
///
/// `source_rows` counts the fact elements of the written instances as `instance_facts` for
/// `as_is_facts`, and one row per written instance as `instances` for `filings`. The caller
/// compares the inputs of the returned [`FilingDayEnd`] with the inputs it started `writer` with.
///
/// # Errors
///
/// Returns:
/// - [`FilingDayPipelineError::FailedDayRead`] if the reader fails to read the day.
/// - [`FilingDayPipelineError::FailedUnitWrite`] if `writer` does not take the rows of a filing.
/// - [`FilingDayPipelineError::RejectedFiling`] if the filing machine rejects a filing.
///
/// If more than one error occurs, the function returns the first one the writer receives. After
/// an error, `writer` holds part of the filings, so the caller must drop it and must not call
/// [`TransformUnitWriter::finish`]. The function joins every thread before it returns.
///
/// # Panics
///
/// Panics if the reader thread or a filing worker panics.
pub async fn write_filing_day<D, I, S, W>(
    date: Date,
    stores: FilingDayStores<D, I, S>,
    context: FilingContext,
    workers: NonZeroUsize,
    writer: &mut TransformUnitWriter<'_, W>,
) -> Result<(SourceRows, FilingDayEnd), FilingDayPipelineError>
where
    D: ReadRepository<Record = RawDocument<RawDailyIndex>, Key = DocumentKey> + 'static,
    I: ReadRepository<Record = RawDocument<RawXbrlInstance>, Key = DocumentKey> + 'static,
    S: ReadRepository<Record = RawDocument<RawSubmissions>, Key = DocumentKey> + 'static,
    W: WriteRepository<Record = Blob>
        + ReadRepository<Key = DocumentKey, Record = Blob>
        + ListRepository<Key = DocumentKey, Filter = KeyPrefix>,
{
    let capacity = 2 * workers.get();
    let (filing_sender, filing_receiver) = sync_channel(capacity);
    let (writer_sender, mut writer_receiver) = mpsc::channel(capacity);
    let reader = spawn_reader(date, stores, filing_sender);
    let filing_workers = spawn_workers(
        filing_receiver,
        &writer_sender,
        context,
        workers,
        FilingInput::Instance,
    );
    drop(writer_sender);
    let (mut instance_facts, mut instances) = (0, 0);
    let failure = write_outcomes(&mut writer_receiver, writer, |rows| {
        instance_facts += rows.counts.rows_in();
        instances += 1;
    })
    .await;
    drop(writer_receiver);
    let end = join_threads(filing_workers, reader).await;
    match failure {
        Some(WriteFailure::FailedUnitWrite(error)) => {
            Err(FilingDayPipelineError::FailedUnitWrite(error))
        }
        Some(WriteFailure::RejectedFiling { filing, error }) => {
            Err(FilingDayPipelineError::RejectedFiling {
                filing,
                source: error,
            })
        }
        // The filing day reader sends no restart message.
        Some(WriteFailure::Restart(_)) | None => {
            let end = end.map_err(FilingDayPipelineError::FailedDayRead)?;
            let source_rows = SourceRows {
                as_is_facts: vec![table_rows(INSTANCE_FACTS_TABLE, instance_facts)],
                filings: vec![table_rows(INSTANCES_TABLE, instances)],
            };
            Ok((source_rows, end))
        }
    }
}

/// Runs the filing day reader alone, drops every filing it sends, and returns the inputs of the
/// unit: the key and the SHA-256 of each instance and each `submissions` file of the day.
///
/// # Errors
///
/// Returns [`FilingDayPipelineError::FailedDayRead`] if the reader fails to read the day.
///
/// # Panics
///
/// Panics if the reader thread panics.
pub async fn read_filing_day_inputs<D, I, S>(
    date: Date,
    stores: FilingDayStores<D, I, S>,
) -> Result<Vec<InputDocument>, FilingDayPipelineError>
where
    D: ReadRepository<Record = RawDocument<RawDailyIndex>, Key = DocumentKey> + 'static,
    I: ReadRepository<Record = RawDocument<RawXbrlInstance>, Key = DocumentKey> + 'static,
    S: ReadRepository<Record = RawDocument<RawSubmissions>, Key = DocumentKey> + 'static,
{
    let (sender, receiver) = sync_channel(1);
    let reader = spawn_reader(date, stores, sender);
    tokio::task::spawn_blocking(move || {
        for _filing in receiver {}
        join(reader)
    })
    .await
    .unwrap_or_else(|error| std::panic::resume_unwind(error.into_panic()))
    .map(|end| end.inputs)
    .map_err(FilingDayPipelineError::FailedDayRead)
}

/// Starts the reader thread: a current-thread runtime that runs [`read_filing_day`] with
/// `block_on`.
fn spawn_reader<D, I, S>(
    date: Date,
    stores: FilingDayStores<D, I, S>,
    sender: SyncSender<InstanceFilingInput>,
) -> JoinHandle<Result<FilingDayEnd, FilingDayReaderError>>
where
    D: ReadRepository<Record = RawDocument<RawDailyIndex>, Key = DocumentKey> + 'static,
    I: ReadRepository<Record = RawDocument<RawXbrlInstance>, Key = DocumentKey> + 'static,
    S: ReadRepository<Record = RawDocument<RawSubmissions>, Key = DocumentKey> + 'static,
{
    thread::spawn(move || {
        let runtime = Builder::new_current_thread().enable_all().build().expect(
            "Given a thread without a runtime, building a current-thread runtime should succeed",
        );
        runtime.block_on(read_filing_day(
            date,
            &stores.daily_indexes,
            &stores.instances,
            &stores.submissions,
            &sender,
        ))
    })
}

/// Returns the `source_rows` entry of one table.
fn table_rows(table: &str, rows: u64) -> TableRows {
    TableRows {
        table: table.to_owned(),
        rows,
    }
}

#[cfg(test)]
mod tests {
    use std::fmt::Write;
    use std::path::Path;

    use jiff::civil::date;
    use pretty_assertions::assert_eq;
    use storage::implementations::repository::filesystem::{
        FilesystemRepository, IngestionMode, Read,
    };
    use storage::implementations::repository::write_once::WriteOnceFilesystemRepository;
    use storage::shared::Sha256Digest;
    use tempfile::TempDir;
    use uuid::Uuid;
    use xbrl::tests::fixtures::data::instance::INSTANCE_DOCUMENT;

    use super::*;
    use crate::datasets::implementations::{UnitInput, UnitKind};
    use crate::datasets::{SourceKind, TaskAttempt, TransformUnitStart, UnitSpec, WrittenUnit};
    use crate::implementations::states::extract::store_daily_index::daily_index_key;
    use crate::shared::accession_number::AccessionNumber;
    use crate::shared::cik::Cik;
    use crate::shared::filing_documents_ref::instance_key;
    use crate::shared::filing_ref::FilingRef;
    use crate::shared::form::{Form, ParsedForm};
    use crate::shared::stored_submissions::submissions_key;
    use crate::tests::fixtures::sample_filing_context::us_gaap_context;
    use crate::tests::fixtures::sample_raw_store::{store_raw_document, store_raw_file};

    const DAY: Date = date(2026, 10, 29);
    const WORKERS: NonZeroUsize =
        NonZeroUsize::new(2).expect("Given the literal two, the value should never be zero");
    const SUBMISSIONS: &[u8] = br#"{"cik":"1048911","sic":"4213"}"#;

    type Stores = FilingDayStores<
        FilesystemRepository<Read, RawDocument<RawDailyIndex>>,
        FilesystemRepository<Read, RawDocument<RawXbrlInstance>>,
        FilesystemRepository<Read, RawDocument<RawSubmissions>>,
    >;

    fn reader<S: crate::shared::raw_source::RawSource>(
        root: &Path,
    ) -> FilesystemRepository<Read, RawDocument<S>> {
        FilesystemRepository::builder()
            .reader()
            .document_type::<RawDocument<S>>()
            .root(root)
            .build()
    }

    fn stores(root: &Path) -> Stores {
        FilingDayStores {
            daily_indexes: reader(root),
            instances: reader(root),
            submissions: reader(root),
        }
    }

    /// Returns the 10-Q of the CIK 1048911 with the accession number `0001628280-26-0683NN`.
    fn filing(number: usize) -> FilingRef {
        FilingRef::new(
            Cik::new("1048911")
                .expect("Given a hardcoded valid CIK, parsing should always succeed"),
            AccessionNumber::new(format!("0001628280-26-0683{number:02}")).expect(
                "Given an accession number of the right shape, parsing should always succeed",
            ),
            ParsedForm::new(Form::TenQ, false),
            DAY,
        )
    }

    /// Stores a day of `count` 10-Q filings of the CIK 1048911, each with `instance` as its instance, an 8-K
    /// that is not selected, and the `submissions` file of the CIK.
    async fn store_day(root: &Path, count: usize, instance: &[u8]) {
        let mut index = String::from("Form Type   Company Name\n---\n");
        for number in 0..count {
            writeln!(
                index,
                "10-Q             FEDEX CORP                1048911     20261029    edgar/data/1048911/0001628280-26-0683{number:02}.txt"
            )
            .expect("Given a String, a write should never fail");
            store_raw_file::<RawXbrlInstance>(root, instance_key(&filing(number)), instance).await;
        }
        index.push_str("8-K              CARMAX INC                1170010     20261029    edgar/data/1170010/0001170010-26-000104.txt\n");
        store_raw_file::<RawDailyIndex>(root, daily_index_key(DAY), index.as_bytes()).await;
        let cik = Cik::new("1048911")
            .expect("Given a hardcoded valid CIK, parsing should always succeed");
        store_raw_document::<RawSubmissions>(root, submissions_key(&cik), SUBMISSIONS).await;
    }

    fn spec() -> UnitSpec {
        UnitSpec {
            source: Some(SourceKind::Instance),
            unit_kind: UnitKind::FilingDay,
            unit_key: "2026-10-29".to_owned(),
            inputs: vec![UnitInput {
                key: "sec/daily-index/form.20261029.idx".to_owned(),
                sha256: Sha256Digest::of(b"day"),
                requested_url: None,
                produced_at: None,
            }],
            transform_version: 1,
            split: None,
            computed_at: None,
            run_tasks: None,
            execution_id: Uuid::nil(),
            attempt: TaskAttempt {
                number: 0,
                is_bucket_split: false,
            },
            ingestion_mode: IngestionMode::Incremental,
        }
    }

    /// Runs the threads of the day under `root`, and returns their result and, if they succeed,
    /// the units of the writer.
    async fn run(
        root: &Path,
    ) -> (
        Result<(SourceRows, FilingDayEnd), FilingDayPipelineError>,
        Vec<WrittenUnit>,
    ) {
        let datasets = TempDir::new()
            .expect("Given a writable system temp directory, creating a directory should succeed");
        let store = WriteOnceFilesystemRepository::new(datasets.path());
        let TransformUnitStart::Write(mut writer) = TransformUnitWriter::start(&store, spec())
            .await
            .expect("Given a store in a temp directory, the start should always succeed")
        else {
            panic!("Given an empty store, the writer should not skip");
        };
        let result =
            write_filing_day(DAY, stores(root), us_gaap_context(), WORKERS, &mut writer).await;
        if result.is_err() {
            return (result, Vec::new());
        }
        let units = writer
            .finish(SourceRows::default())
            .await
            .expect("Given a store in a temp directory, the finish should always succeed");
        (result, units)
    }

    fn temp_root() -> TempDir {
        TempDir::new()
            .expect("Given a writable system temp directory, creating a directory should succeed")
    }

    #[tokio::test]
    async fn should_count_the_fact_elements_and_the_instances_for_the_fixture_day() {
        let root = temp_root();
        store_day(root.path(), 1, INSTANCE_DOCUMENT.as_bytes()).await;

        let expected_result = Ok(SourceRows {
            as_is_facts: vec![table_rows("instance_facts", 678)],
            filings: vec![table_rows("instances", 1)],
        });

        let (result, _) = run(root.path()).await;
        let result = result.map(|(source_rows, _)| source_rows);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_write_every_filing_when_the_filings_outnumber_the_channels() {
        let root = temp_root();
        store_day(root.path(), 10, INSTANCE_DOCUMENT.as_bytes()).await;

        let expected_result = vec![6130, 10, 880, 0];

        let (_, units) = run(root.path()).await;
        let result: Vec<u64> = units.into_iter().map(|unit| unit.row.row_count).collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_every_input_of_the_day_in_the_end_of_the_full_pass() {
        let root = temp_root();
        store_day(root.path(), 1, INSTANCE_DOCUMENT.as_bytes()).await;
        let cik = Cik::new("1048911")
            .expect("Given a hardcoded valid CIK, parsing should always succeed");

        let expected_result = Ok(vec![
            InputDocument::new(
                instance_key(&filing(0)),
                Sha256Digest::of(INSTANCE_DOCUMENT.as_bytes()),
            ),
            InputDocument::new(submissions_key(&cik), Sha256Digest::of(SUBMISSIONS)),
        ]);

        let (result, _) = run(root.path()).await;
        let result = result.map(|(_, end)| end.inputs);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_name_every_instance_and_the_submissions_file_as_the_inputs_of_the_day() {
        let root = temp_root();
        store_day(root.path(), 1, INSTANCE_DOCUMENT.as_bytes()).await;
        let cik = Cik::new("1048911")
            .expect("Given a hardcoded valid CIK, parsing should always succeed");

        let expected_result = vec![
            InputDocument::new(
                instance_key(&filing(0)),
                Sha256Digest::of(INSTANCE_DOCUMENT.as_bytes()),
            ),
            InputDocument::new(submissions_key(&cik), Sha256Digest::of(SUBMISSIONS)),
        ];

        let result = read_filing_day_inputs(DAY, stores(root.path()))
            .await
            .expect("Given a stored day, the read of the inputs should always succeed");

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_day_read_when_the_store_holds_no_daily_index() {
        let root = temp_root();

        let expected_result = Err(FilingDayPipelineError::FailedDayRead(
            FilingDayReaderError::MissingDailyIndex {
                key: "sec/daily-index/form.20261029.idx".to_owned(),
            },
        ));

        let (result, _) = run(root.path()).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_after_the_first_rejected_filing_when_more_filings_wait_in_the_channels()
    {
        let root = temp_root();
        store_day(root.path(), 20, b"<xbrl>").await;

        let expected_result = true;

        // Compares only the variant: the test checks that the function returns at all.
        let (result, _) =
            tokio::time::timeout(std::time::Duration::from_secs(60), run(root.path()))
                .await
                .expect("Given joins off the executor, the pipeline should return within a minute");
        let result = matches!(result, Err(FilingDayPipelineError::RejectedFiling { .. }));

        assert_eq!(result, expected_result);
    }
}

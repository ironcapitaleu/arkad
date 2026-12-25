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
use std::panic;
use std::sync::Arc;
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
use crate::implementations::filing_machine::{FilingOutcome, RejectedFiling};
use crate::jobs::transform::filing_workers::{join, join_threads, spawn_workers, write_outcomes};
use crate::shared::filing_context::FilingContext;
use crate::shared::filing_day_reader::{FilingDayEnd, FilingDayReaderError, read_filing_day};
use crate::shared::filing_input::{FilingInput, InstanceFilingInput};
use crate::shared::notes_industries::NotesIndustries;
use crate::shared::raw_document::RawDocument;
use crate::shared::raw_source::{RawDailyIndex, RawSubmissions, RawXbrlInstance, RawXbrlLabels};

pub mod filing_day_pipeline_error;

pub use filing_day_pipeline_error::FilingDayPipelineError;

/// The table of `source_rows` of `as_is_facts` for a filing day: the fact elements of the
/// instances, as the instance parser reads them.
const INSTANCE_FACTS_TABLE: &str = "instance_facts";

/// The table of `source_rows` of `filings` for a filing day: one row per instance.
const INSTANCES_TABLE: &str = "instances";

/// The four raw stores that the filing day reader reads. The reader thread takes ownership of
/// the stores, so clone them to run both passes.
#[derive(Debug, Clone)]
pub struct FilingDayStores<D, I, L, S> {
    /// The store of the daily indexes.
    pub daily_indexes: D,
    /// The store of the main instances.
    pub instances: I,
    /// The store of the label files.
    pub labels: L,
    /// The store of the `submissions` files.
    pub submissions: S,
}

/// Hands every filing of the daily index of `date` to `writer`, and returns the `source_rows` of the
/// unit and the [`FilingDayEnd`] of the reader.
///
/// The function runs these threads:
///
/// 1. One reader thread runs [`read_filing_day`] with `block_on`, and sends one
///    [`InstanceFilingInput`] per filing to a channel of 2 × `workers`.
/// 2. `workers` filing workers each take one filing at a time, run the filing machine on it, and
///    send the outcome to the writer, on a channel of 2 × `workers`.
/// 3. The writer, on the calling task, pushes the rows of each written filing to `writer`. It
///    counts each rejected filing in `writer`, and calls `on_rejected` with it.
///
/// `source_rows` counts the fact elements of the instances as `instance_facts` for `as_is_facts`,
/// and one row per instance as `instances` for `filings`. A rejected instance whose parse failed
/// has no fact element in the count. The caller
/// compares the inputs of the returned [`FilingDayEnd`] with the inputs it started `writer` with.
///
/// # Errors
///
/// Returns:
/// - [`FilingDayPipelineError::FailedDayRead`] if the reader fails to read the day.
/// - [`FilingDayPipelineError::FailedUnitWrite`] if `writer` does not take the rows of a filing.
///
/// If the writer fails, the function returns that failure. Otherwise it returns the error of the
/// reader, if any. After an error, `writer` holds part of the filings, so the caller must drop it
/// and must not call [`TransformUnitWriter::finish`]. The function joins every thread before it
/// returns.
///
/// # Panics
///
/// Panics if the reader thread or a filing worker panics, or if a restart message reaches the
/// writer. The filing day path has no sender of restart messages, so this does not occur.
pub async fn write_filing_day<D, I, L, S, W>(
    date: Date,
    stores: FilingDayStores<D, I, L, S>,
    notes_industries: Arc<NotesIndustries>,
    context: FilingContext,
    workers: NonZeroUsize,
    writer: &mut TransformUnitWriter<'_, W>,
    mut on_rejected: impl FnMut(&RejectedFiling),
) -> Result<(SourceRows, FilingDayEnd), FilingDayPipelineError>
where
    D: ReadRepository<Record = RawDocument<RawDailyIndex>, Key = DocumentKey> + 'static,
    I: ReadRepository<Record = RawDocument<RawXbrlInstance>, Key = DocumentKey> + 'static,
    L: ReadRepository<Record = RawDocument<RawXbrlLabels>, Key = DocumentKey> + 'static,
    S: ReadRepository<Record = RawDocument<RawSubmissions>, Key = DocumentKey> + 'static,
    W: WriteRepository<Record = Blob>
        + ReadRepository<Key = DocumentKey, Record = Blob>
        + ListRepository<Key = DocumentKey, Filter = KeyPrefix>,
{
    let capacity = 2 * workers.get();
    let (filing_sender, filing_receiver) = sync_channel(capacity);
    let (writer_sender, mut writer_receiver) = mpsc::channel(capacity);
    let reader = spawn_reader(date, stores, notes_industries, filing_sender);
    let filing_workers =
        spawn_workers(filing_receiver, &writer_sender, context, workers, |input| {
            (FilingInput::Instance(input), None)
        });
    drop(writer_sender);
    let (mut instance_facts, mut instances) = (0, 0);
    let failure = write_outcomes(&mut writer_receiver, writer, |outcome| {
        instance_facts += match outcome {
            FilingOutcome::Written(rows) => rows.counts.rows_in(),
            FilingOutcome::Rejected(rejected) => {
                on_rejected(rejected);
                rejected.counts.rows_in()
            }
        };
        instances += 1;
    })
    .await;
    drop(writer_receiver);
    let end = join_threads(filing_workers, reader).await;
    failure.map_err(FilingDayPipelineError::FailedUnitWrite)?;
    let end = end.map_err(FilingDayPipelineError::FailedDayRead)?;
    let source_rows = SourceRows {
        as_is_facts: vec![table_rows(INSTANCE_FACTS_TABLE, instance_facts)],
        filings: vec![table_rows(INSTANCES_TABLE, instances)],
    };
    Ok((source_rows, end))
}

/// Runs the filing day reader alone, drops every filing it sends, and returns the inputs of the
/// unit.
///
/// The inputs are the documents of the day: each instance, label file, and `submissions` file. Each
/// Notes file that gives a SIC is also an input. An input is a key and a SHA-256.
///
/// # Errors
///
/// Returns [`FilingDayPipelineError::FailedDayRead`] if the reader fails to read the day.
///
/// # Panics
///
/// Panics if the reader thread panics.
pub async fn read_filing_day_inputs<D, I, L, S>(
    date: Date,
    stores: FilingDayStores<D, I, L, S>,
    notes_industries: Arc<NotesIndustries>,
) -> Result<Vec<InputDocument>, FilingDayPipelineError>
where
    D: ReadRepository<Record = RawDocument<RawDailyIndex>, Key = DocumentKey> + 'static,
    I: ReadRepository<Record = RawDocument<RawXbrlInstance>, Key = DocumentKey> + 'static,
    L: ReadRepository<Record = RawDocument<RawXbrlLabels>, Key = DocumentKey> + 'static,
    S: ReadRepository<Record = RawDocument<RawSubmissions>, Key = DocumentKey> + 'static,
{
    let (sender, receiver) = sync_channel(1);
    let reader = spawn_reader(date, stores, notes_industries, sender);
    tokio::task::spawn_blocking(move || {
        for _filing in receiver {}
        join(reader)
    })
    .await
    .unwrap_or_else(|error| panic::resume_unwind(error.into_panic()))
    .map(|end| end.inputs)
    .map_err(FilingDayPipelineError::FailedDayRead)
}

/// Starts the reader thread: a current-thread runtime that runs [`read_filing_day`] with
/// `block_on`.
fn spawn_reader<D, I, L, S>(
    date: Date,
    stores: FilingDayStores<D, I, L, S>,
    notes_industries: Arc<NotesIndustries>,
    sender: SyncSender<InstanceFilingInput>,
) -> JoinHandle<Result<FilingDayEnd, FilingDayReaderError>>
where
    D: ReadRepository<Record = RawDocument<RawDailyIndex>, Key = DocumentKey> + 'static,
    I: ReadRepository<Record = RawDocument<RawXbrlInstance>, Key = DocumentKey> + 'static,
    L: ReadRepository<Record = RawDocument<RawXbrlLabels>, Key = DocumentKey> + 'static,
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
            &stores.labels,
            &stores.submissions,
            &notes_industries,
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
    use std::path::Path;

    use pretty_assertions::assert_eq;
    use storage::implementations::repository::filesystem::IngestionMode;
    use storage::implementations::repository::write_once::WriteOnceFilesystemRepository;
    use storage::shared::Sha256Digest;
    use tempfile::TempDir;
    use uuid::Uuid;
    use xbrl::tests::fixtures::data::instance::INSTANCE_DOCUMENT;

    use super::*;
    use crate::datasets::implementations::{DroppedRows, UnitInput, UnitKind};
    use crate::datasets::{
        SourceKind, TaskAttempt, TransformUnitStart, UnitSpec, UnitWriteError, WrittenUnit,
    };
    use crate::implementations::states::extract::store_daily_index::daily_index_key;
    use crate::shared::accession_number::AccessionNumber;
    use crate::shared::cik::Cik;
    use crate::shared::filing_documents_ref::{instance_key, labels_key};
    use crate::shared::filing_ref::FilingRef;
    use crate::shared::form::{Form, ParsedForm};
    use crate::shared::stored_submissions::submissions_key;
    use crate::tests::fixtures::sample_filing_context::us_gaap_context;
    use crate::tests::fixtures::sample_filing_day::{
        DAY, SUBMISSIONS, daily_index_entry, day_stores, filing, store_day, store_day_of,
    };
    use crate::tests::fixtures::sample_raw_store::{store_raw_document, store_raw_file};

    const WORKERS: NonZeroUsize =
        NonZeroUsize::new(2).expect("Given the literal two, the value should never be zero");

    fn spec() -> UnitSpec {
        UnitSpec {
            source: Some(SourceKind::Instance),
            unit_kind: UnitKind::FilingDay,
            unit_key: "2026-10-29".to_owned(),
            inputs: vec![UnitInput {
                key: "sec/daily-index/index.20261029.json".to_owned(),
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
        let (result, finished) = run_to_finish(root).await;
        let units = finished.map(|finished| {
            finished.expect("Given a store in a temp directory, the finish should always succeed")
        });
        (result, units.unwrap_or_default())
    }

    /// Runs the threads of the day under `root`, and returns their result and, if they succeed,
    /// the result of the finish of the writer.
    async fn run_to_finish(
        root: &Path,
    ) -> (
        Result<(SourceRows, FilingDayEnd), FilingDayPipelineError>,
        Option<Result<Vec<WrittenUnit>, UnitWriteError>>,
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
        let result = write_filing_day(
            DAY,
            day_stores(root),
            Arc::default(),
            us_gaap_context(),
            WORKERS,
            &mut writer,
            |_| {},
        )
        .await;
        let Ok((source_rows, _)) = &result else {
            return (result, None);
        };
        let finished = writer.finish(source_rows.clone()).await;
        (result, Some(finished))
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
    async fn should_write_one_member_label_row_per_label_when_the_store_holds_the_label_file() {
        let root = temp_root();
        store_day(root.path(), 1, INSTANCE_DOCUMENT.as_bytes()).await;
        let label_file = r#"<link:linkbase xmlns:link="http://www.xbrl.org/2003/linkbase" xmlns:xlink="http://www.w3.org/1999/xlink">
<link:labelLink xlink:type="extended">
<link:loc xlink:type="locator" xlink:href="fdx-20260831.xsd#fdx_FedExExpressSegmentMember" xlink:label="loc_express"/>
<link:labelArc xlink:type="arc" xlink:from="loc_express" xlink:to="lab_express"/>
<link:label xlink:type="resource" xlink:label="lab_express" xlink:role="http://www.xbrl.org/2003/role/label" xml:lang="en-US">FedEx Express Segment [Member]</link:label>
<link:label xlink:type="resource" xlink:label="lab_express" xlink:role="http://www.xbrl.org/2003/role/terseLabel" xml:lang="en-US">FedEx Express</link:label>
</link:labelLink>
</link:linkbase>"#;
        store_raw_file::<RawXbrlLabels>(root.path(), labels_key(&filing(0)), label_file.as_bytes())
            .await;

        let expected_result = vec![613, 1, 151, 0, 2, 1];

        let (_, units) = run(root.path()).await;
        let result: Vec<u64> = units.into_iter().map(|unit| unit.row.row_count).collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_write_every_filing_when_the_filings_outnumber_the_channels() {
        let root = temp_root();
        store_day(root.path(), 10, INSTANCE_DOCUMENT.as_bytes()).await;

        let expected_result = vec![6130, 10, 1510, 0, 0, 10];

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

        let result = read_filing_day_inputs(DAY, day_stores(root.path()), Arc::default())
            .await
            .expect("Given a stored day, the read of the inputs should always succeed");

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_day_read_when_the_store_holds_no_daily_index() {
        let root = temp_root();

        let expected_result = Err(FilingDayPipelineError::FailedDayRead(
            FilingDayReaderError::MissingDailyIndex {
                key: "sec/daily-index/index.20261029.json".to_owned(),
            },
        ));

        let (result, _) = run(root.path()).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_day_read_when_the_reader_fails_after_the_first_filing() {
        let root = temp_root();
        store_day(root.path(), 1, INSTANCE_DOCUMENT.as_bytes()).await;
        let apple = FilingRef::new(
            Cik::new("320193").expect("Given a hardcoded valid CIK, parsing should always succeed"),
            AccessionNumber::new("0000320193-26-000106").expect(
                "Given an accession number of the right shape, parsing should always succeed",
            ),
            ParsedForm::new(Form::TenQ, false),
            DAY,
        );
        // Replaces the daily index of `store_day` with a FEDEX entry and an Apple entry.
        let index = serde_json::Value::from(vec![
            daily_index_entry(
                "1048911",
                "10-Q",
                "edgar/data/1048911/0001628280-26-068300.txt",
            ),
            daily_index_entry(
                "320193",
                "10-Q",
                "edgar/data/320193/0000320193-26-000106.txt",
            ),
        ])
        .to_string();
        store_raw_file::<RawDailyIndex>(root.path(), daily_index_key(DAY), index.as_bytes()).await;
        store_raw_file::<RawXbrlInstance>(
            root.path(),
            instance_key(&apple),
            INSTANCE_DOCUMENT.as_bytes(),
        )
        .await;
        store_raw_document::<RawSubmissions>(
            root.path(),
            submissions_key(apple.cik()),
            b"not json",
        )
        .await;

        let expected_result = true;

        // Compares only the variant: the inner error holds the text of the JSON parser.
        let (result, _) = run(root.path()).await;
        let result = matches!(
            result,
            Err(FilingDayPipelineError::FailedDayRead(
                FilingDayReaderError::InvalidSubmissions { .. }
            ))
        );

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_count_the_rejected_instance_in_the_source_rows_of_both_datasets() {
        let root = temp_root();
        store_day_of(root.path(), &[INSTANCE_DOCUMENT.as_bytes(), b"<xbrl>"]).await;

        let expected_result = Ok(SourceRows {
            as_is_facts: vec![table_rows("instance_facts", 678)],
            filings: vec![table_rows("instances", 2)],
        });

        let (result, _) = run(root.path()).await;
        let result = result.map(|(source_rows, _)| source_rows);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_count_the_rejected_instance_in_the_dropped_rows_of_filings() {
        let root = temp_root();
        store_day_of(root.path(), &[INSTANCE_DOCUMENT.as_bytes(), b"<xbrl>"]).await;

        let expected_result = vec![DroppedRows {
            reason: "RejectedFiling".to_owned(),
            rows: 1,
        }];

        let (_, units) = run(root.path()).await;
        let result = units[1].row.dropped_rows.clone();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_hand_every_filing_to_the_writer_when_every_filing_is_rejected() {
        let root = temp_root();
        store_day(root.path(), 20, b"<xbrl>").await;

        let expected_result = Ok(SourceRows {
            as_is_facts: vec![table_rows("instance_facts", 0)],
            filings: vec![table_rows("instances", 20)],
        });

        let (result, _) = tokio::time::timeout(
            std::time::Duration::from_secs(60),
            run_to_finish(root.path()),
        )
        .await
        .expect("Given joins off the executor, the pipeline should return within a minute");
        let result = result.map(|(source_rows, _)| source_rows);

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_fail_the_unit_when_both_filings_of_a_day_of_2_are_rejected() {
        let root = temp_root();
        store_day(root.path(), 2, b"<xbrl>").await;

        let expected_result = Some(Err(UnitWriteError::TooManyRejectedFilings {
            rejected: 2,
            selected: 2,
        }));

        let (_, finished) = run_to_finish(root.path()).await;
        let result = finished.map(|finished| finished.map(|_| ()));

        assert_eq!(result, expected_result);
    }
}

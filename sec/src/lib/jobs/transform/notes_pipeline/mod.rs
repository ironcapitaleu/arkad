//! # Notes Pipeline
//!
//! Provides [`write_notes_filings`], which runs the threads of one Notes unit: one reader, N
//! filing workers, and the writer on the calling task, on bounded channels of 2 × N filings.
//!
//! ## Modules
//!
//! - [`notes_pipeline_error`]: The [`NotesPipelineError`] of the threads.

use std::num::NonZeroUsize;
use std::sync::mpsc::{SyncSender, sync_channel};
use std::thread;

use storage::implementations::repository::filesystem::{DocumentKey, KeyPrefix};
use storage::implementations::repository::write_once::Blob;
use storage::{ListRepository, ReadRepository, WriteRepository};
use tokio::sync::mpsc::{self, Sender};

use crate::datasets::implementations::{NotesSplit, TableRows};
use crate::datasets::{SourceRows, TransformUnitWriter};
use crate::implementations::filing_machine::{FilingOutcome, RejectedFiling};
use crate::jobs::transform::filing_workers::{
    WriterMessage, join_threads, spawn_workers, write_outcomes,
};
use crate::shared::filing_context::FilingContext;
use crate::shared::filing_input::FilingInput;
use crate::shared::notes_archive::{NotesArchive, NotesTable};
use crate::shared::notes_reader::{
    NotesMaps, NotesReaderError, SplitFiling, StreamEnd, bucket_count, bucket_filings,
    stream_filings,
};
use crate::shared::source_counts::SourceCounts;
use crate::shared::source_document::SourceDocument;

pub mod notes_pipeline_error;

pub use notes_pipeline_error::NotesPipelineError;

/// Hands every selected filing of `archive` to `writer`, and returns the `source_rows` of the unit.
///
/// The function runs these threads:
///
/// 1. One reader thread reads the [`NotesMaps`] and sends one [`SplitFiling`] per filing to a
///    channel of 2 × `workers`. It runs [`stream_filings`], which reads `num.tsv` and `txt.tsv` on
///    a thread each. If `writer` has the split [`NotesSplit::Buckets`], it runs [`bucket_filings`]
///    instead.
/// 2. `workers` filing workers each take one filing at a time, run
///    [`run_filing`](crate::implementations::filing_machine::run_filing) on it, and send the
///    outcome with the split of the filing to the writer, on a channel of 2 × `workers`.
/// 3. The writer, on the calling task, pushes the rows of each written filing to `writer`. It
///    counts each rejected filing in `writer`, and calls `on_rejected` with it.
///
/// If the stream stops at a row out of order, the reader thread sends the restart message to the
/// writer, and then runs [`bucket_filings`] with [`bucket_count()`] buckets. The writer then calls
/// [`TransformUnitWriter::restart_with_buckets`], and drops each outcome of the stream that arrives
/// after the restart message. `on_rejected` can receive a filing twice: once from the stream
/// before the restart, and once from the bucket split.
///
/// Once the channel to the writer closes, the function joins the reader thread. It checks that
/// `writer` took as many filings as the reader sent, and adds the drop counts of the reader to
/// `writer`.
///
/// # Errors
///
/// Returns:
/// - [`NotesPipelineError::FailedNotesRead`] if the reader fails to read the Notes file.
/// - [`NotesPipelineError::FailedUnitWrite`] if `writer` does not take the rows of a filing.
/// - [`NotesPipelineError::UnexpectedFilingCount`] if `writer` took a different number of
///   filings than the reader sent.
///
/// If more than one error occurs, the function returns the first one the writer receives. After
/// an error, `writer` holds part of the filings, so the caller must drop it and must not call
/// [`TransformUnitWriter::finish`]. The function joins every thread before it returns. If the
/// caller drops the future, the threads end on their own, and a panic in them is lost.
///
/// # Panics
///
/// Panics if a reader thread or a filing worker panics.
pub async fn write_notes_filings<S>(
    archive: NotesArchive,
    source: SourceDocument,
    context: FilingContext,
    workers: NonZeroUsize,
    writer: &mut TransformUnitWriter<'_, S>,
    mut on_rejected: impl FnMut(&RejectedFiling),
) -> Result<SourceRows, NotesPipelineError>
where
    S: WriteRepository<Record = Blob>
        + ReadRepository<Key = DocumentKey, Record = Blob>
        + ListRepository<Key = DocumentKey, Filter = KeyPrefix>,
{
    let capacity = 2 * workers.get();
    let (filing_sender, filing_receiver) = sync_channel(capacity);
    let (writer_sender, mut writer_receiver) = mpsc::channel(capacity);
    let restart_sender = writer_sender.clone();
    let split = writer.split();
    let reader = thread::spawn(move || {
        read_filings(&archive, &source, split, &filing_sender, &restart_sender)
    });
    let filing_workers = spawn_workers(
        filing_receiver,
        &writer_sender,
        context,
        workers,
        |filing: SplitFiling| (FilingInput::Notes(filing.input), Some(filing.split)),
    );
    drop(writer_sender);
    let written = write_outcomes(&mut writer_receiver, writer, |outcome| {
        if let FilingOutcome::Rejected(rejected) = outcome {
            on_rejected(rejected);
        }
    })
    .await;
    drop(writer_receiver);
    let end = join_threads(filing_workers, reader).await;
    written.map_err(NotesPipelineError::FailedUnitWrite)?;
    let end = end.map_err(NotesPipelineError::FailedNotesRead)?;
    let received = writer.selected_filings();
    if received != end.sent_filings {
        return Err(NotesPipelineError::UnexpectedFilingCount {
            sent: end.sent_filings,
            received,
        });
    }
    writer.add_reader_drops(&end.as_is_facts, &end.filings);
    Ok(SourceRows {
        as_is_facts: vec![
            table_rows(NotesTable::Num, end.num_rows),
            table_rows(NotesTable::Txt, end.txt_rows),
        ],
        filings: vec![table_rows(NotesTable::Sub, end.sub_rows)],
    })
}

/// The counts of the reader thread after its last filing.
struct ReaderEnd {
    /// The `num` and `txt` rows the reader dropped, for the `as_is_facts` dataset.
    as_is_facts: SourceCounts,
    /// The `sub` rows the reader dropped, for the `filings` dataset.
    filings: SourceCounts,
    /// Every row of `num.tsv`.
    num_rows: u64,
    /// Every row of `txt.tsv`.
    txt_rows: u64,
    /// Every row of `sub.tsv`.
    sub_rows: u64,
    /// The filings the split that finished sent to the filing workers.
    sent_filings: u64,
}

/// Reads the maps of the Notes file and sends its filings to `filing_sender`: with the stream
/// split, unless `split` is [`NotesSplit::Buckets`]. If the stream stops at a row out of order,
/// sends the restart message to the writer, and runs the bucket split.
///
/// # Errors
///
/// Returns the [`NotesReaderError`] of [`NotesMaps::read`], of [`stream_filings`], or of
/// [`bucket_filings`], and [`NotesReaderError::ClosedChannel`] if the writer is gone at the
/// restart.
fn read_filings(
    archive: &NotesArchive,
    source: &SourceDocument,
    split: Option<NotesSplit>,
    filing_sender: &SyncSender<SplitFiling>,
    restart_sender: &Sender<WriterMessage>,
) -> Result<ReaderEnd, NotesReaderError> {
    let maps = NotesMaps::read(archive)?;
    let selected = maps.selected().count() as u64;
    let sub_rows = selected + maps.not_selected_sub_rows();
    if split != Some(NotesSplit::Buckets) {
        match stream_filings(archive, &maps, source, filing_sender)? {
            StreamEnd::Finished {
                as_is_facts,
                filings,
                num_rows,
                txt_rows,
            } => {
                return Ok(ReaderEnd {
                    as_is_facts,
                    filings,
                    num_rows,
                    txt_rows,
                    sub_rows,
                    sent_filings: selected,
                });
            }
            StreamEnd::Stopped(_) => {
                // A send fails only if the writer is gone. Its error then reaches the caller first.
                restart_sender
                    .blocking_send(WriterMessage::Restart)
                    .map_err(|_| NotesReaderError::ClosedChannel)?;
            }
        }
    }
    let end = bucket_filings(archive, &maps, source, bucket_count(archive), filing_sender)?;
    Ok(ReaderEnd {
        as_is_facts: end.as_is_facts,
        filings: end.filings,
        num_rows: end.num_rows,
        txt_rows: end.txt_rows,
        sub_rows,
        sent_filings: end.pass_filings.iter().sum(),
    })
}

/// Returns the `source_rows` entry of one table.
fn table_rows(table: NotesTable, rows: u64) -> TableRows {
    TableRows {
        table: table.member_name().to_owned(),
        rows,
    }
}

#[cfg(test)]
mod tests {
    use bytes::Bytes;
    use pretty_assertions::assert_eq;
    use storage::implementations::repository::filesystem::IngestionMode;
    use storage::implementations::repository::write_once::WriteOnceFilesystemRepository;
    use storage::shared::Sha256Digest;
    use tempfile::TempDir;
    use uuid::Uuid;

    use super::*;
    use crate::datasets::implementations::{DroppedRows, UnitInput, UnitKind};
    use crate::datasets::{
        SourceKind, TaskAttempt, TransformUnitStart, UnitSpec, UnitWriteError, WrittenUnit,
    };
    use crate::tests::fixtures::sample_filing_context::us_gaap_context;
    use crate::tests::fixtures::sample_notes_archive::{
        NotesZipBuilder, SUB_HEADER, SampleMember, fixture_filing_members, sample_tsv,
    };
    use crate::tests::fixtures::sample_source_document::notes_source;

    const WORKERS: NonZeroUsize =
        NonZeroUsize::new(2).expect("Given the literal two, the value should never be zero");

    fn spec() -> UnitSpec {
        UnitSpec {
            source: Some(SourceKind::Notes),
            unit_kind: UnitKind::NotesFile,
            unit_key: "2025q3".to_owned(),
            inputs: vec![UnitInput {
                key: "sec/notes/2025q3_notes.zip".to_owned(),
                sha256: Sha256Digest::of(b"notes"),
                requested_url: None,
                produced_at: None,
            }],
            transform_version: 1,
            split: Some(NotesSplit::Stream),
            computed_at: None,
            run_tasks: None,
            execution_id: Uuid::nil(),
            attempt: TaskAttempt {
                number: 0,
                is_bucket_split: false,
            },
            ingestion_mode: IngestionMode::Backfill,
        }
    }

    fn open(members: Vec<SampleMember>) -> NotesArchive {
        NotesArchive::open(&Bytes::from(NotesZipBuilder::with_members(members).build()))
            .expect("Given valid sample members, the container checks should always pass")
    }

    /// The fixture filing, with `content` in place of the member `name`.
    fn fixture_with(name: &str, content: String) -> NotesArchive {
        let mut members = fixture_filing_members();
        members
            .iter_mut()
            .find(|member| member.name == name)
            .expect("Given a table name, the fixture should always hold the member")
            .content = content.into_bytes();
        open(members)
    }

    /// Runs the pipeline on `archive` into a new store, and returns the result of the pipeline
    /// and, if it succeeds, the units of the writer.
    async fn run(
        archive: NotesArchive,
    ) -> (Result<SourceRows, NotesPipelineError>, Vec<WrittenUnit>) {
        let (result, finished, _) = run_to_finish(archive).await;
        let units = finished.map(|finished| {
            finished.expect("Given a store in a temp directory, the finish should always succeed")
        });
        (result, units.unwrap_or_default())
    }

    /// Runs the pipeline on `archive` into a new store, and returns the result of the pipeline,
    /// the result of the finish of the writer if the pipeline succeeds, and the rejected filings.
    async fn run_to_finish(
        archive: NotesArchive,
    ) -> (
        Result<SourceRows, NotesPipelineError>,
        Option<Result<Vec<WrittenUnit>, UnitWriteError>>,
        Vec<String>,
    ) {
        let root = TempDir::new()
            .expect("Given a writable system temp directory, creating a directory should succeed");
        let store = WriteOnceFilesystemRepository::new(root.path());
        let TransformUnitStart::Write(mut writer) = TransformUnitWriter::start(&store, spec())
            .await
            .expect("Given a store in a temp directory, the start should always succeed")
        else {
            panic!("Given an empty store, the writer should not skip");
        };
        let mut rejected_filings = Vec::new();
        let result = write_notes_filings(
            archive,
            notes_source(),
            us_gaap_context(),
            WORKERS,
            &mut writer,
            |rejected| rejected_filings.push(rejected.filing.clone()),
        )
        .await;
        let Ok(source_rows) = &result else {
            return (result, None, rejected_filings);
        };
        let finished = writer.finish(source_rows.clone()).await;
        (result, Some(finished), rejected_filings)
    }

    /// The fixture filing `count` times, as [`filings_of`] gives it, with the first `rejected`
    /// copies broken so that the filing machine rejects them.
    fn filings_with_rejected(count: usize, rejected: usize) -> NotesArchive {
        let mut members = copies_of(fixture_filing_members(), count);
        let sub = members
            .iter_mut()
            .find(|member| member.name == "sub.tsv")
            .expect("Given the fixture, it should always hold sub.tsv");
        let table = String::from_utf8(sub.content.clone())
            .expect("Given the fixture, sub.tsv should always be UTF-8");
        let mut lines: Vec<String> = table.lines().map(str::to_owned).collect();
        // The first line is the header, so the copies start at the second line.
        for line in lines.iter_mut().skip(1).take(rejected) {
            *line = line.replace("\t2082247\t", "\tabc\t");
        }
        sub.content = format!("{}\n", lines.join("\n")).into_bytes();
        open(members)
    }

    /// The filing of `members` `count` times, each copy under its own `adsh`, in the order of
    /// `adsh`.
    fn filings_of(members: Vec<SampleMember>, count: usize) -> NotesArchive {
        open(copies_of(members, count))
    }

    /// The members of [`filings_of`], before the archive opens.
    fn copies_of(members: Vec<SampleMember>, count: usize) -> Vec<SampleMember> {
        let order: Vec<usize> = (0..count).collect();
        copies_in_order(members, count, &order)
    }

    /// The members of [`filings_of`], with the copies of `num.tsv` in the reverse order of `adsh`.
    fn unsorted_copies_of(members: Vec<SampleMember>, count: usize) -> Vec<SampleMember> {
        let order: Vec<usize> = (0..count).rev().collect();
        copies_in_order(members, count, &order)
    }

    /// The members of [`filings_of`], with the copy of the smallest `adsh` last in `num.tsv`. The
    /// stream sends the other copies before it stops.
    fn tail_unsorted_copies_of(members: Vec<SampleMember>, count: usize) -> Vec<SampleMember> {
        let order: Vec<usize> = (1..count).chain([0]).collect();
        copies_in_order(members, count, &order)
    }

    /// The members of [`filings_of`], with the copies of `num.tsv` in `num_order`.
    fn copies_in_order(
        mut members: Vec<SampleMember>,
        count: usize,
        num_order: &[usize],
    ) -> Vec<SampleMember> {
        for member in &mut members {
            if !["sub.tsv", "num.tsv", "txt.tsv"].contains(&member.name.as_str()) {
                continue;
            }
            let table = String::from_utf8(member.content.clone())
                .expect("Given the fixture, each table should always be UTF-8");
            let (header, rows) = table
                .split_once('\n')
                .expect("Given the fixture, each table should always have a header line");
            let order: Vec<usize> = if member.name == "num.tsv" {
                num_order.to_vec()
            } else {
                (0..count).collect()
            };
            let copies: String = order
                .into_iter()
                .map(|copy| {
                    rows.replace(
                        "0001628280-26-068246",
                        &format!("0001628280-26-0683{copy:02}"),
                    )
                })
                .collect();
            member.content = format!("{header}\n{copies}").into_bytes();
        }
        members
    }

    /// Runs [`read_filings`] on `archive` with `split`, and returns the split of each filing it
    /// sent and the number of restart messages.
    fn read_with(archive: &NotesArchive, split: Option<NotesSplit>) -> (Vec<NotesSplit>, usize) {
        let (filing_sender, filing_receiver) = sync_channel(64);
        let (restart_sender, mut restart_receiver) = mpsc::channel(1);
        read_filings(
            archive,
            &notes_source(),
            split,
            &filing_sender,
            &restart_sender,
        )
        .expect("Given a fixture with valid tables, the read should always succeed");
        drop(filing_sender);
        drop(restart_sender);
        let splits = filing_receiver
            .into_iter()
            .map(|filing| filing.split)
            .collect();
        let mut restarts = 0;
        while matches!(restart_receiver.try_recv(), Ok(WriterMessage::Restart)) {
            restarts += 1;
        }
        (splits, restarts)
    }

    #[tokio::test]
    async fn should_count_every_row_of_the_tables_for_the_fixture_filing() {
        let archive = open(fixture_filing_members());

        let expected_result = Ok(SourceRows {
            as_is_facts: vec![
                table_rows(NotesTable::Num, 603),
                table_rows(NotesTable::Txt, 75),
            ],
            filings: vec![table_rows(NotesTable::Sub, 1)],
        });

        let (result, _) = run(archive).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_push_the_rows_of_the_fixture_filing_to_the_writer() {
        let archive = open(fixture_filing_members());

        let expected_result = vec![613, 1, 104, 0, 0];

        let (_, units) = run(archive).await;
        let result: Vec<u64> = units.into_iter().map(|unit| unit.row.row_count).collect();

        assert_eq!(result, expected_result);
    }

    /// The fixture filing, with the `tag.tsv` rows of two standard members that its `dim.tsv`
    /// names. The fixture `tag.tsv` holds only the tags that its `num` rows name. The labels are
    /// those of the US GAAP 2026 label linkbase.
    fn fixture_with_member_tags() -> NotesArchive {
        let tag = fixture_filing_members()
            .into_iter()
            .find(|member| member.name == "tag.tsv")
            .expect("Given the fixture filing, it should always hold tag.tsv")
            .content;
        let tag =
            String::from_utf8(tag).expect("Given the fixture, tag.tsv should always be UTF-8");
        let member_rows = "AdditionalPaidInCapitalMember\tus-gaap/2026\t0\t1\tmember\t\t\t\
Additional Paid-in Capital [Member]\t\n\
RestrictedStockUnitsRSUMember\tus-gaap/2026\t0\t1\tmember\t\t\t\
Restricted Stock Units (RSUs) [Member]\t\n";
        fixture_with("tag.tsv", format!("{tag}{member_rows}"))
    }

    #[tokio::test]
    async fn should_write_one_member_label_row_per_named_member_when_tag_tsv_holds_the_member_rows()
    {
        let archive = fixture_with_member_tags();

        let expected_result = vec![613, 1, 104, 0, 2];

        let (_, units) = run(archive).await;
        let result: Vec<u64> = units.into_iter().map(|unit| unit.row.row_count).collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_write_every_filing_when_the_filings_outnumber_the_channels() {
        let archive = filings_of(fixture_filing_members(), 10);

        let expected_result = vec![6130, 10, 1040, 0, 0];

        let (_, units) = run(archive).await;
        let result: Vec<u64> = units.into_iter().map(|unit| unit.row.row_count).collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_failed_notes_read_when_num_tsv_lacks_a_required_column() {
        let archive = fixture_with("num.tsv", "adsh\ttag\n".to_owned());

        let expected_result = true;

        // Compares only the variant: the inner error holds the header text of the table check.
        let (result, _) = run(archive).await;
        let result = matches!(result, Err(NotesPipelineError::FailedNotesRead(_)));

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_add_the_reader_drops_to_the_filings_unit() {
        let sub = String::from_utf8(
            fixture_filing_members()
                .into_iter()
                .find(|member| member.name == "sub.tsv")
                .expect("Given the fixture, it should always hold sub.tsv")
                .content,
        )
        .expect("Given the fixture, sub.tsv should always be UTF-8");
        let current_report = sample_tsv(
            SUB_HEADER,
            &[&[("adsh", "0000000000-26-000001"), ("form", "8-K")]],
        );
        let current_report_row = current_report
            .lines()
            .nth(1)
            .expect("Given a sample with one row, the second line should always exist");
        let archive = fixture_with("sub.tsv", format!("{sub}{current_report_row}\n"));

        let expected_result = vec![DroppedRows {
            reason: "FormNotSelected".to_owned(),
            rows: 1,
        }];

        let (_, units) = run(archive).await;
        let result = units[1].row.dropped_rows.clone();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_write_every_filing_with_the_bucket_split_when_num_tsv_is_not_sorted_by_adsh() {
        let archive = open(unsorted_copies_of(fixture_filing_members(), 10));

        let expected_result = vec![
            (Some(NotesSplit::Buckets), 6130),
            (Some(NotesSplit::Buckets), 10),
            (Some(NotesSplit::Buckets), 1040),
            (Some(NotesSplit::Buckets), 0),
            (Some(NotesSplit::Buckets), 0),
        ];

        let (_, units) = run(archive).await;
        let result: Vec<(Option<NotesSplit>, u64)> = units
            .into_iter()
            .map(|unit| (unit.row.split, unit.row.row_count))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_give_the_content_of_the_sorted_copy_when_num_tsv_is_not_sorted_by_adsh() {
        let unsorted = open(unsorted_copies_of(fixture_filing_members(), 10));
        let (_, sorted_units) = run(filings_of(fixture_filing_members(), 10)).await;

        // The property under test is the equality with the sorted copy, so the expected digests
        // and counts come from the run of the sorted copy.
        let expected_result: Vec<_> = sorted_units
            .into_iter()
            .map(|unit| {
                (
                    unit.row.content_digest,
                    unit.row.source_rows,
                    unit.row.dropped_rows,
                )
            })
            .collect();

        let (_, units) = run(unsorted).await;
        let result: Vec<_> = units
            .into_iter()
            .map(|unit| {
                (
                    unit.row.content_digest,
                    unit.row.source_rows,
                    unit.row.dropped_rows,
                )
            })
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_give_the_content_of_the_sorted_copy_when_the_stream_sent_filings_to_the_workers_before_the_restart()
     {
        let unsorted = open(tail_unsorted_copies_of(fixture_filing_members(), 10));
        let (_, sorted_units) = run(filings_of(fixture_filing_members(), 10)).await;

        // The property under test is the equality with the sorted copy, so the expected digests
        // and counts come from the run of the sorted copy.
        let expected_result: Vec<_> = sorted_units
            .into_iter()
            .map(|unit| {
                (
                    unit.row.content_digest,
                    unit.row.source_rows,
                    unit.row.dropped_rows,
                )
            })
            .collect();

        let (_, units) = run(unsorted).await;
        let result: Vec<_> = units
            .into_iter()
            .map(|unit| {
                (
                    unit.row.content_digest,
                    unit.row.source_rows,
                    unit.row.dropped_rows,
                )
            })
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_return_unexpected_filing_count_when_the_writer_took_a_different_number_of_filings()
     {
        let archive = open(fixture_filing_members());
        let root = TempDir::new()
            .expect("Given a writable system temp directory, creating a directory should succeed");
        let store = WriteOnceFilesystemRepository::new(root.path());
        let TransformUnitStart::Write(mut writer) = TransformUnitWriter::start(&store, spec())
            .await
            .expect("Given a store in a temp directory, the start should always succeed")
        else {
            panic!("Given an empty store, the writer should not skip");
        };
        let filing_before_the_pipeline = SourceCounts::default();
        writer.reject_filing(&filing_before_the_pipeline);

        let expected_result = Err(NotesPipelineError::UnexpectedFilingCount {
            sent: 1,
            received: 2,
        });

        let result = write_notes_filings(
            archive,
            notes_source(),
            us_gaap_context(),
            WORKERS,
            &mut writer,
            |_| {},
        )
        .await;

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_closed_channel_when_the_writer_is_gone_at_the_restart() {
        let archive = open(unsorted_copies_of(fixture_filing_members(), 3));
        let (filing_sender, _filing_receiver) = sync_channel(64);
        let (restart_sender, restart_receiver) = mpsc::channel(1);
        drop(restart_receiver);

        let expected_result = Err(NotesReaderError::ClosedChannel);

        let result = read_filings(
            &archive,
            &notes_source(),
            Some(NotesSplit::Stream),
            &filing_sender,
            &restart_sender,
        )
        .map(|end| end.sent_filings);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_send_one_restart_and_then_only_bucket_filings_when_num_tsv_is_not_sorted() {
        let archive = open(unsorted_copies_of(fixture_filing_members(), 3));

        let expected_result = (
            vec![
                NotesSplit::Buckets,
                NotesSplit::Buckets,
                NotesSplit::Buckets,
            ],
            1,
        );

        // The `num` reader finds the row out of order before it sends its first group, so the
        // stream sends no filing before the restart.
        let result = read_with(&archive, Some(NotesSplit::Stream));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_start_with_the_bucket_split_when_the_writer_has_the_bucket_split() {
        let archive = filings_of(fixture_filing_members(), 3);

        let expected_result = (
            vec![
                NotesSplit::Buckets,
                NotesSplit::Buckets,
                NotesSplit::Buckets,
            ],
            0,
        );

        let result = read_with(&archive, Some(NotesSplit::Buckets));

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_write_the_unit_when_one_of_20_filings_is_rejected() {
        let archive = filings_with_rejected(20, 1);

        let expected_result = vec![11_647, 19, 1976, 0, 0];

        let (_, finished, _) = run_to_finish(archive).await;
        let result: Vec<u64> = finished
            .expect("Given 20 filings with one rejected, the pipeline should always succeed")
            .expect("Given one rejected filing of 20, the finish should always succeed")
            .into_iter()
            .map(|unit| unit.row.row_count)
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_hold_the_row_count_check_when_a_filing_is_rejected() {
        let archive = filings_with_rejected(20, 1);

        // The source rows, and the written plus the dropped rows, of `as_is_facts` and `filings`.
        let expected_result = vec![(13_560, 13_560), (20, 20)];

        let (_, finished, _) = run_to_finish(archive).await;
        let result: Vec<(u64, u64)> = finished
            .expect("Given 20 filings with one rejected, the pipeline should always succeed")
            .expect("Given one rejected filing of 20, the finish should always succeed")
            .into_iter()
            .take(2)
            .map(|unit| {
                let source: u64 = unit.row.source_rows.iter().map(|table| table.rows).sum();
                let dropped: u64 = unit.row.dropped_rows.iter().map(|drop| drop.rows).sum();
                (source, unit.row.row_count + dropped)
            })
            .collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_fail_the_unit_when_6_of_100_filings_are_rejected() {
        let archive = filings_with_rejected(100, 6);

        let expected_result = Some(Err(UnitWriteError::TooManyRejectedFilings {
            rejected: 6,
            selected: 100,
        }));

        let (_, finished, _) = run_to_finish(archive).await;
        let result = finished.map(|finished| finished.map(|_| ()));

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_report_each_rejected_filing_once_when_the_unit_fails() {
        let archive = filings_with_rejected(100, 6);

        let expected_result = vec![
            "0001628280-26-068300".to_owned(),
            "0001628280-26-068301".to_owned(),
            "0001628280-26-068302".to_owned(),
            "0001628280-26-068303".to_owned(),
            "0001628280-26-068304".to_owned(),
            "0001628280-26-068305".to_owned(),
        ];

        let (_, _, mut result) = run_to_finish(archive).await;
        // The workers send the filings in any order.
        result.sort();

        assert_eq!(result, expected_result);
    }
}

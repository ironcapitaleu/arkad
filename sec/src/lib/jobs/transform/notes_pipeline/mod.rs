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

use crate::datasets::implementations::TableRows;
use crate::datasets::{SourceRows, TransformUnitWriter};
use crate::implementations::filing_machine::{FilingOutcome, RejectedFiling};
use crate::jobs::transform::filing_workers::{
    WriteFailure, WriterMessage, join_threads, spawn_workers, write_outcomes,
};
use crate::shared::filing_context::FilingContext;
use crate::shared::filing_input::FilingInput;
use crate::shared::notes_archive::{NotesArchive, NotesTable};
use crate::shared::notes_reader::{
    NotesMaps, NotesReaderError, OutOfOrderRow, SplitFiling, StreamEnd, stream_filings,
};
use crate::shared::source_document::SourceDocument;

pub mod notes_pipeline_error;

pub use notes_pipeline_error::NotesPipelineError;

/// Hands every selected filing of `archive` to `writer`, and returns the `source_rows` of the unit.
///
/// The function runs these threads:
///
/// 1. One reader thread reads the [`NotesMaps`] and runs [`stream_filings`], which reads `num.tsv` and `txt.tsv` on a thread
///    each, and sends one [`SplitFiling`] per filing to a channel of 2 × `workers`.
/// 2. `workers` filing workers each take one filing at a time, run
///    [`run_filing`](crate::implementations::filing_machine::run_filing) on it, and send the
///    outcome to the writer, on a channel of 2 × `workers`.
/// 3. The writer, on the calling task, pushes the rows of each written filing to `writer`. It
///    counts each rejected filing in `writer`, and calls `on_rejected` with it.
///
/// The reader thread returns the [`StreamEnd`]. Once the channel to the writer closes, the function
/// joins the reader thread and adds the drop counts of [`StreamEnd::Finished`] to `writer`. If the
/// reader stops at a row out of order, it sends the restart message on the channel to the writer.
///
/// # Errors
///
/// Returns:
/// - [`NotesPipelineError::FailedNotesRead`] if the reader fails to read the Notes file.
/// - [`NotesPipelineError::FailedUnitWrite`] if `writer` does not take the rows of a filing.
/// - [`NotesPipelineError::UnexpectedRowOrder`] if the reader stops at a row out of order.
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
    let reader =
        thread::spawn(move || read_filings(&archive, &source, &filing_sender, &restart_sender));
    let filing_workers = spawn_workers(
        filing_receiver,
        &writer_sender,
        context,
        workers,
        |filing: SplitFiling| FilingInput::Notes(filing.input),
    );
    drop(writer_sender);
    let failure = write_outcomes(&mut writer_receiver, writer, |outcome| {
        if let FilingOutcome::Rejected(rejected) = outcome {
            on_rejected(rejected);
        }
    })
    .await
    .map(|failure| match failure {
        WriteFailure::FailedUnitWrite(error) => NotesPipelineError::FailedUnitWrite(error),
        WriteFailure::Restart(row) => unexpected_row_order(row),
    });
    drop(writer_receiver);
    let end = join_threads(filing_workers, reader).await;
    if let Some(error) = failure {
        return Err(error);
    }
    match end {
        Ok((
            StreamEnd::Finished {
                as_is_facts,
                filings,
                num_rows,
                txt_rows,
            },
            sub_rows,
        )) => {
            writer.add_reader_drops(&as_is_facts, &filings);
            Ok(SourceRows {
                as_is_facts: vec![
                    table_rows(NotesTable::Num, num_rows),
                    table_rows(NotesTable::Txt, txt_rows),
                ],
                filings: vec![table_rows(NotesTable::Sub, sub_rows)],
            })
        }
        Ok((StreamEnd::Stopped(row), _)) => Err(unexpected_row_order(row)),
        Err(error) => Err(NotesPipelineError::FailedNotesRead(error)),
    }
}

/// Reads the maps of the Notes file and streams its filings to `filing_sender`. On a row out of
/// order, sends the restart message to the writer.
///
/// # Returns
///
/// The [`StreamEnd`] and every row of `sub.tsv`.
///
/// # Errors
///
/// Returns the [`NotesReaderError`] of [`NotesMaps::read`] or of [`stream_filings`].
fn read_filings(
    archive: &NotesArchive,
    source: &SourceDocument,
    filing_sender: &SyncSender<SplitFiling>,
    restart_sender: &Sender<WriterMessage>,
) -> Result<(StreamEnd, u64), NotesReaderError> {
    let maps = NotesMaps::read(archive)?;
    let sub_rows = maps.selected().count() as u64 + maps.not_selected_sub_rows();
    let end = stream_filings(archive, &maps, source, filing_sender)?;
    if let StreamEnd::Stopped(row) = &end {
        // A send fails only if the writer is gone, and then no one waits for the message.
        let _ = restart_sender.blocking_send(WriterMessage::Restart(row.clone()));
    }
    Ok((end, sub_rows))
}

/// Returns the `source_rows` entry of one table.
fn table_rows(table: NotesTable, rows: u64) -> TableRows {
    TableRows {
        table: table.member_name().to_owned(),
        rows,
    }
}

/// Returns the error of a reader that stopped at a row out of order.
fn unexpected_row_order(row: OutOfOrderRow) -> NotesPipelineError {
    NotesPipelineError::UnexpectedRowOrder {
        table: row.table,
        adsh: row.adsh,
        previous_adsh: row.previous_adsh,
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
    use crate::datasets::implementations::{DroppedRows, NotesSplit, UnitInput, UnitKind};
    use crate::datasets::{
        SourceKind, TaskAttempt, TransformUnitStart, UnitSpec, UnitWriteError, WrittenUnit,
    };
    use crate::tests::fixtures::sample_filing_context::us_gaap_context;
    use crate::tests::fixtures::sample_notes_archive::{
        NUM_HEADER, NotesZipBuilder, SUB_HEADER, SampleMember, fixture_filing_members, sample_tsv,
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
    fn copies_of(mut members: Vec<SampleMember>, count: usize) -> Vec<SampleMember> {
        for member in &mut members {
            if !["sub.tsv", "num.tsv", "txt.tsv"].contains(&member.name.as_str()) {
                continue;
            }
            let table = String::from_utf8(member.content.clone())
                .expect("Given the fixture, each table should always be UTF-8");
            let (header, rows) = table
                .split_once('\n')
                .expect("Given the fixture, each table should always have a header line");
            let copies: String = (0..count)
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

        let expected_result = vec![613, 1, 88, 0];

        let (_, units) = run(archive).await;
        let result: Vec<u64> = units.into_iter().map(|unit| unit.row.row_count).collect();

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_write_every_filing_when_the_filings_outnumber_the_channels() {
        let archive = filings_of(fixture_filing_members(), 10);

        let expected_result = vec![6130, 10, 880, 0];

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
    async fn should_return_unexpected_row_order_when_num_tsv_is_not_sorted_by_adsh() {
        let archive = fixture_with(
            "num.tsv",
            sample_tsv(
                NUM_HEADER,
                &[
                    &[("adsh", "0001628280-26-068246"), ("tag", "Revenues")],
                    &[("adsh", "0000000000-26-000001"), ("tag", "Revenues")],
                ],
            ),
        );

        let expected_result = Err(NotesPipelineError::UnexpectedRowOrder {
            table: NotesTable::Num,
            adsh: "0000000000-26-000001".to_owned(),
            previous_adsh: "0001628280-26-068246".to_owned(),
        });

        let (result, _) = run(archive).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn should_write_the_unit_when_one_of_20_filings_is_rejected() {
        let archive = filings_with_rejected(20, 1);

        let expected_result = vec![11_647, 19, 1672, 0];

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

//! # Filing Workers
//!
//! Provides the parts that the threads of a Notes unit and of a filing day share: the filing
//! workers, the writer loop on the calling task, and the join of the threads.

use std::num::NonZeroUsize;
use std::panic;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use storage::implementations::repository::filesystem::{DocumentKey, KeyPrefix};
use storage::implementations::repository::write_once::Blob;
use storage::{ListRepository, ReadRepository, WriteRepository};
use tokio::runtime::Builder;
use tokio::sync::mpsc::{self, Sender};

use crate::datasets::implementations::NotesSplit;
use crate::datasets::{TransformUnitWriter, UnitWriteError};
use crate::implementations::filing_machine::{FilingOutcome, run_filing};
use crate::shared::filing_context::FilingContext;
use crate::shared::filing_input::FilingInput;

/// The outcome of the filing machine for one filing, and the split that cut the filing from its
/// Notes file.
pub struct WorkerOutcome {
    /// The split that cut the filing from its Notes file, or `None` for an instance.
    pub split: Option<NotesSplit>,
    /// The outcome of the filing machine.
    pub outcome: FilingOutcome,
}

/// One message of the channel from the filing workers and the reader to the writer.
pub enum WriterMessage {
    /// The outcome of one filing.
    Filing(WorkerOutcome),
    /// The Notes reader stopped the stream at a row out of order, and starts the bucket split.
    Restart,
}

/// Starts `workers` filing workers. Each takes one item of `receiver` at a time, turns it into a
/// [`FilingInput`] and its split with `into_input`, runs the filing machine on it, and sends the
/// [`WorkerOutcome`] on `sender`.
///
/// The workers hold the only handles of `receiver`, so it closes when the last worker ends. Each
/// worker ends when the reader closes its channel, or when the writer is gone.
pub fn spawn_workers<T: Send + 'static>(
    receiver: Receiver<T>,
    sender: &Sender<WriterMessage>,
    context: FilingContext,
    workers: NonZeroUsize,
    into_input: fn(T) -> (FilingInput, Option<NotesSplit>),
) -> Vec<JoinHandle<()>> {
    let receiver = Arc::new(Mutex::new(receiver));
    (0..workers.get())
        .map(|_| {
            let receiver = Arc::clone(&receiver);
            let sender = sender.clone();
            thread::spawn(move || run_worker(&receiver, &sender, context, into_input))
        })
        .collect()
}

/// Hands the outcome of each filing of `receiver` to `writer`, and calls `on_filing` with it first.
/// The writer pushes the rows of a written filing, and counts a rejected filing. Stops at the end
/// of the channel, or at the first failure.
///
/// On [`WriterMessage::Restart`], the loop calls
/// [`TransformUnitWriter::restart_with_buckets`]. Once the writer has the split
/// [`NotesSplit::Buckets`], the loop drops each outcome of the split [`NotesSplit::Stream`]
/// without a call to `on_filing`. Such outcomes still sit in the channels at the restart.
///
/// # Errors
///
/// Returns the first [`UnitWriteError`] of [`TransformUnitWriter::push_filing`].
pub async fn write_outcomes<S>(
    receiver: &mut mpsc::Receiver<WriterMessage>,
    writer: &mut TransformUnitWriter<'_, S>,
    mut on_filing: impl FnMut(&FilingOutcome),
) -> Result<(), UnitWriteError>
where
    S: WriteRepository<Record = Blob>
        + ReadRepository<Key = DocumentKey, Record = Blob>
        + ListRepository<Key = DocumentKey, Filter = KeyPrefix>,
{
    while let Some(message) = receiver.recv().await {
        let outcome = match message {
            WriterMessage::Restart => {
                writer.restart_with_buckets();
                continue;
            }
            WriterMessage::Filing(WorkerOutcome { split, outcome }) => {
                if split == Some(NotesSplit::Stream) && writer.split() == Some(NotesSplit::Buckets)
                {
                    continue;
                }
                outcome
            }
        };
        on_filing(&outcome);
        match outcome {
            FilingOutcome::Written(rows) => writer.push_filing(*rows).await?,
            FilingOutcome::Rejected(rejected) => writer.reject_filing(&rejected.counts),
        }
    }
    Ok(())
}

/// Joins the workers and then the reader, off the executor, and returns the result of the reader.
///
/// Once the channel to the writer is gone, each worker ends after at most one filing. The reader
/// ends at its next send, or at the end of its input.
///
/// # Panics
///
/// Panics if a worker or the reader panicked.
pub async fn join_threads<T: Send + 'static>(
    workers: Vec<JoinHandle<()>>,
    reader: JoinHandle<T>,
) -> T {
    tokio::task::spawn_blocking(move || {
        for worker in workers {
            join(worker);
        }
        join(reader)
    })
    .await
    .unwrap_or_else(|error| panic::resume_unwind(error.into_panic()))
}

/// Joins a thread, and passes its panic on to the caller.
pub fn join<T>(handle: JoinHandle<T>) -> T {
    handle
        .join()
        .unwrap_or_else(|payload| panic::resume_unwind(payload))
}

/// Runs the filing machine on each item of `receiver`, and sends each outcome to the writer.
fn run_worker<T>(
    receiver: &Mutex<Receiver<T>>,
    sender: &Sender<WriterMessage>,
    context: FilingContext,
    into_input: fn(T) -> (FilingInput, Option<NotesSplit>),
) {
    // The filing machine does no I/O, so the runtime needs no driver.
    let runtime = Builder::new_current_thread()
        .build()
        .expect("Given no I/O or time driver, building a current-thread runtime should succeed");
    loop {
        let next = receiver
            .lock()
            .expect("Given no worker panics while it holds the lock, the lock should never poison")
            .recv();
        let Ok(item) = next else {
            return;
        };
        let (input, split) = into_input(item);
        let outcome = runtime.block_on(run_filing(input, &context));
        if sender
            .blocking_send(WriterMessage::Filing(WorkerOutcome { split, outcome }))
            .is_err()
        {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use storage::implementations::repository::filesystem::IngestionMode;
    use storage::implementations::repository::write_once::WriteOnceFilesystemRepository;
    use storage::shared::Sha256Digest;
    use tempfile::TempDir;
    use uuid::Uuid;
    use xbrl::tests::fixtures::data::notes::notes_fixture_rows;

    use super::*;
    use crate::datasets::implementations::{UnitInput, UnitKind};
    use crate::datasets::{SourceKind, TaskAttempt, TransformUnitStart, UnitSpec};
    use crate::shared::filing_input::NotesFilingInput;
    use crate::tests::fixtures::sample_filing_context::us_gaap_context;
    use crate::tests::fixtures::sample_source_document::notes_source;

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

    /// The outcome of the Notes fixture filing, with `split`.
    async fn fixture_outcome(split: NotesSplit) -> WriterMessage {
        let input = FilingInput::Notes(NotesFilingInput {
            rows: notes_fixture_rows(),
            source: notes_source(),
        });
        WriterMessage::Filing(WorkerOutcome {
            split: Some(split),
            outcome: run_filing(input, &us_gaap_context()).await,
        })
    }

    #[tokio::test]
    async fn should_drop_a_stream_outcome_when_it_arrives_after_the_restart() {
        let root = TempDir::new()
            .expect("Given a writable system temp directory, creating a directory should succeed");
        let store = WriteOnceFilesystemRepository::new(root.path());
        let TransformUnitStart::Write(mut writer) = TransformUnitWriter::start(&store, spec())
            .await
            .expect("Given a store in a temp directory, the start should always succeed")
        else {
            panic!("Given an empty store, the writer should not skip");
        };
        let messages = [
            fixture_outcome(NotesSplit::Stream).await,
            WriterMessage::Restart,
            fixture_outcome(NotesSplit::Stream).await,
            fixture_outcome(NotesSplit::Buckets).await,
        ];
        let (sender, mut receiver) = mpsc::channel(messages.len());
        for message in messages {
            sender
                .send(message)
                .await
                .map_err(|_| ())
                .expect("Given a channel that holds every message, the send should succeed");
        }
        drop(sender);

        // The bucket outcome is the only filing after the restart. A second push of the same
        // filing fails with a split digest group.
        let expected_result = Ok(1);

        let result = write_outcomes(&mut receiver, &mut writer, |_| {})
            .await
            .map(|()| writer.selected_filings());

        assert_eq!(result, expected_result);
    }
}

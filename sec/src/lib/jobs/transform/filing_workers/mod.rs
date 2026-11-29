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

use crate::datasets::{TransformUnitWriter, UnitWriteError};
use crate::error::StateMachine as StateMachineError;
use crate::implementations::filing_machine::{FilingOutcome, run_filing};
use crate::shared::filing_context::FilingContext;
use crate::shared::filing_input::FilingInput;
use crate::shared::filing_rows::FilingRows;
use crate::shared::notes_reader::OutOfOrderRow;

/// One message of the channel from the filing workers and the reader to the writer.
pub enum WriterMessage {
    /// The outcome of the filing machine for one filing.
    Filing(FilingOutcome),
    /// The Notes reader stopped at a row out of order. The writer drops the unit.
    Restart(OutOfOrderRow),
}

/// Why the writer loop stopped before the channel closed.
pub enum WriteFailure {
    /// The writer did not take the rows of a filing.
    FailedUnitWrite(UnitWriteError),
    /// The filing machine rejected a filing.
    RejectedFiling {
        /// The accession number of the filing.
        filing: String,
        /// The error of the state or the transition that failed.
        error: StateMachineError,
    },
    /// The Notes reader sent the restart message.
    Restart(OutOfOrderRow),
}

/// Starts `workers` filing workers. Each takes one item of `receiver` at a time, turns it into a
/// [`FilingInput`] with `into_input`, runs the filing machine on it, and sends the outcome on
/// `sender`.
///
/// The workers hold the only handles of `receiver`, so it closes when the last worker ends. Each
/// worker ends when the reader closes its channel, or when the writer is gone.
pub fn spawn_workers<T: Send + 'static>(
    receiver: Receiver<T>,
    sender: &Sender<WriterMessage>,
    context: FilingContext,
    workers: NonZeroUsize,
    into_input: fn(T) -> FilingInput,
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

/// Pushes the rows of each written filing of `receiver` to `writer`, and calls `on_written` with
/// them first. Stops at the end of the channel, or at the first failure.
///
/// # Returns
///
/// `None` once the channel closed, or the first [`WriteFailure`].
pub async fn write_outcomes<S>(
    receiver: &mut mpsc::Receiver<WriterMessage>,
    writer: &mut TransformUnitWriter<'_, S>,
    mut on_written: impl FnMut(&FilingRows),
) -> Option<WriteFailure>
where
    S: WriteRepository<Record = Blob>
        + ReadRepository<Key = DocumentKey, Record = Blob>
        + ListRepository<Key = DocumentKey, Filter = KeyPrefix>,
{
    while let Some(message) = receiver.recv().await {
        match message {
            WriterMessage::Filing(FilingOutcome::Written(rows)) => {
                on_written(&rows);
                if let Err(error) = writer.push_filing(*rows).await {
                    return Some(WriteFailure::FailedUnitWrite(error));
                }
            }
            WriterMessage::Filing(FilingOutcome::Rejected(rejected)) => {
                return Some(WriteFailure::RejectedFiling {
                    filing: rejected.filing,
                    error: rejected.error,
                });
            }
            WriterMessage::Restart(row) => return Some(WriteFailure::Restart(row)),
        }
    }
    None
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
    into_input: fn(T) -> FilingInput,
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
        let outcome = runtime.block_on(run_filing(into_input(item), &context));
        if sender
            .blocking_send(WriterMessage::Filing(outcome))
            .is_err()
        {
            return;
        }
    }
}

//! # Stream Split
//!
//! Provides [`stream_filings`], which streams `num.tsv` and `txt.tsv` of one Notes file side by
//! side, and sends one [`SplitFiling`] per selected filing to a channel.
//!
//! One reader thread per table groups the rows of each `adsh`, and checks that each `adsh` is not
//! smaller than the one before it. The join merges the groups of both tables with the selected
//! `sub` rows by `adsh`. On the first row out of order, the reader thread tells the join, and the
//! join returns [`StreamEnd::Stopped`].

use std::collections::BTreeMap;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::thread;

use xbrl::adapter::edgar::notes::row::{NumRow, TxtRow};

use super::NotesMaps;
use super::columns::{Columns, NUM_COLUMNS, TXT_COLUMNS, num_row, txt_row};
use super::notes_reader_error::NotesReaderError;
use crate::datasets::implementations::NotesSplit;
use crate::shared::filing_input::NotesFilingInput;
use crate::shared::notes_archive::{NotesArchive, NotesTable, TableReader, TableRow};
use crate::shared::source_counts::{DropReason, SourceCounts};
use crate::shared::source_document::SourceDocument;

/// The capacity of the channel from one reader thread to the join. Beyond the group the join
/// holds, a reader thread holds up to three groups: one in the channel, one in a blocked send, and
/// the group it builds.
const GROUP_CHANNEL_CAPACITY: usize = 1;

/// One message of the channel from the Notes reader to the filing workers: one selected filing
/// and the split that cut it from the Notes file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplitFiling {
    /// The rows of the filing and the Notes file they came from.
    pub input: NotesFilingInput,
    /// The split that cut the filing from the Notes file.
    pub split: NotesSplit,
}

/// The first row of `num.tsv` or `txt.tsv` whose `adsh` is smaller than the `adsh` before it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OutOfOrderRow {
    /// The table of the row.
    pub table: NotesTable,
    /// The `adsh` of the row.
    pub adsh: String,
    /// The `adsh` of the row before it.
    pub previous_adsh: String,
}

/// How the stream of one Notes file ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StreamEnd {
    /// The reader sent every selected filing.
    Finished {
        /// The `num` and `txt` rows the reader dropped, under [`DropReason::FormNotSelected`] and
        /// [`DropReason::NoSubRow`], for the `as_is_facts` dataset.
        as_is_facts: SourceCounts,
        /// The `sub` rows the reader dropped, under [`DropReason::FormNotSelected`], for the
        /// `filings` dataset.
        filings: SourceCounts,
        /// Every row of `num.tsv`, the rows the reader sent and the rows it dropped.
        num_rows: u64,
        /// Every row of `txt.tsv`, the rows the reader sent and the rows it dropped.
        txt_rows: u64,
    },
    /// The reader stopped at the first row out of order. The filings it sent before stay in the
    /// channel, and the unit needs the bucket split.
    Stopped(OutOfOrderRow),
}

/// Streams `num.tsv` and `txt.tsv` of the archive on one reader thread each, and sends one
/// [`SplitFiling`] with the split [`NotesSplit::Stream`] per selected filing to `sender`, in the
/// order of `adsh`.
///
/// A selected filing with no `num` or `txt` row still gives a filing.
///
/// # Errors
///
/// Returns [`NotesReaderError::FailedTableRead`] if `num.tsv` or `txt.tsv` fails its table format
/// checks, [`NotesReaderError::MissingColumn`] if a header lacks a column of its row type, and
/// [`NotesReaderError::ClosedChannel`] if the receiver of `sender` is gone.
pub fn stream_filings(
    archive: &NotesArchive,
    maps: &NotesMaps,
    source: &SourceDocument,
    sender: &SyncSender<SplitFiling>,
) -> Result<StreamEnd, NotesReaderError> {
    let nums = archive.table(NotesTable::Num)?;
    let num_columns = Columns::new(NotesTable::Num, nums.columns(), NUM_COLUMNS)?;
    let txts = archive.table(NotesTable::Txt)?;
    let txt_columns = Columns::new(NotesTable::Txt, txts.columns(), TXT_COLUMNS)?;
    thread::scope(|scope| {
        let (num_sender, num_receiver) = sync_channel(GROUP_CHANNEL_CAPACITY);
        let (txt_sender, txt_receiver) = sync_channel(GROUP_CHANNEL_CAPACITY);
        scope.spawn(move || read_groups(nums, |row| num_row(&num_columns, row), &num_sender));
        scope.spawn(move || read_groups(txts, |row| txt_row(&txt_columns, row), &txt_sender));
        let join = Join {
            maps,
            source,
            nums: GroupStream::new(num_receiver),
            txts: GroupStream::new(txt_receiver),
        };
        join.run(sender)
    })
}

/// One item that a reader thread sends to the join.
enum TableGroup<R> {
    /// The rows of one `adsh`, in the order of the table.
    Rows { adsh: String, rows: Vec<R> },
    /// The first row out of order. The reader thread sends nothing after it.
    OutOfOrder(OutOfOrderRow),
    /// The table failed a check. The reader thread sends nothing after it.
    Failed(NotesReaderError),
}

/// Reads one table, and sends the rows of each `adsh` as one group. Ends when the table ends, on
/// the first row out of order, on the first error, or when the join is gone.
fn read_groups<R>(
    reader: TableReader,
    to_row: impl Fn(&TableRow) -> (String, R),
    sender: &SyncSender<TableGroup<R>>,
) {
    let table = reader.table();
    let mut current: Option<(String, Vec<R>)> = None;
    for item in reader {
        let row = match item {
            Ok(row) => row,
            Err(error) => {
                // A send fails only if the join is gone, and then no one waits for the result.
                let _ = sender.send(TableGroup::Failed(error.into()));
                return;
            }
        };
        let (adsh, row) = to_row(&row);
        match current.as_mut() {
            Some((current_adsh, rows)) if *current_adsh == adsh => rows.push(row),
            Some((current_adsh, _)) if adsh < *current_adsh => {
                let _ = sender.send(TableGroup::OutOfOrder(OutOfOrderRow {
                    table,
                    adsh,
                    previous_adsh: current_adsh.clone(),
                }));
                return;
            }
            _ => {
                if let Some((adsh, rows)) = current.replace((adsh, vec![row]))
                    && sender.send(TableGroup::Rows { adsh, rows }).is_err()
                {
                    return;
                }
            }
        }
    }
    if let Some((adsh, rows)) = current {
        let _ = sender.send(TableGroup::Rows { adsh, rows });
    }
}

/// The groups of one table as the join reads them, with the next group held back.
struct GroupStream<R> {
    receiver: Receiver<TableGroup<R>>,
    next: Option<(String, Vec<R>)>,
}

impl<R> GroupStream<R> {
    const fn new(receiver: Receiver<TableGroup<R>>) -> Self {
        Self {
            receiver,
            next: None,
        }
    }

    /// Receives the next group if the stream holds none. Returns the row out of order if the
    /// reader thread found one.
    fn fill(&mut self) -> Result<Option<OutOfOrderRow>, NotesReaderError> {
        if self.next.is_some() {
            return Ok(None);
        }
        // A receive fails only when the reader thread has ended, so the table has no more group.
        match self.receiver.recv() {
            Ok(TableGroup::Rows { adsh, rows }) => {
                self.next = Some((adsh, rows));
                Ok(None)
            }
            Ok(TableGroup::OutOfOrder(row)) => Ok(Some(row)),
            Ok(TableGroup::Failed(error)) => Err(error),
            Err(_) => Ok(None),
        }
    }

    /// Returns the `adsh` of the next group, or `None` if the table has no more group.
    fn next_adsh(&self) -> Option<&str> {
        self.next.as_ref().map(|(adsh, _)| adsh.as_str())
    }

    /// Takes the rows of the next group if its `adsh` is `adsh`, or returns no row.
    fn take(&mut self, adsh: &str) -> Vec<R> {
        if self.next_adsh() == Some(adsh) {
            self.next.take().map(|(_, rows)| rows).unwrap_or_default()
        } else {
            Vec::new()
        }
    }
}

/// The merge of the selected `sub` rows and the groups of `num.tsv` and `txt.tsv` by `adsh`.
struct Join<'a> {
    maps: &'a NotesMaps,
    source: &'a SourceDocument,
    nums: GroupStream<NumRow>,
    txts: GroupStream<TxtRow>,
}

impl Join<'_> {
    fn run(mut self, sender: &SyncSender<SplitFiling>) -> Result<StreamEnd, NotesReaderError> {
        let mut subs = self.maps.selected().peekable();
        let mut dropped = BTreeMap::new();
        let (mut num_rows, mut txt_rows) = (0, 0);
        loop {
            if let Some(row) = self.nums.fill()? {
                return Ok(StreamEnd::Stopped(row));
            }
            if let Some(row) = self.txts.fill()? {
                return Ok(StreamEnd::Stopped(row));
            }
            let Some(adsh) = [
                self.nums.next_adsh(),
                self.txts.next_adsh(),
                subs.peek().map(|sub| sub.adsh.as_str()),
            ]
            .into_iter()
            .flatten()
            .min()
            .map(str::to_owned) else {
                return Ok(StreamEnd::Finished {
                    as_is_facts: SourceCounts::dropped_before_parse(dropped),
                    filings: SourceCounts::dropped_before_parse(BTreeMap::from([(
                        DropReason::FormNotSelected,
                        self.maps.not_selected_sub_rows(),
                    )])),
                    num_rows,
                    txt_rows,
                });
            };
            let num = self.nums.take(&adsh);
            let txt = self.txts.take(&adsh);
            num_rows += num.len() as u64;
            txt_rows += txt.len() as u64;
            if let Some(sub) = subs.next_if(|sub| sub.adsh == adsh) {
                let input = NotesFilingInput {
                    rows: self.maps.filing(sub, num, txt),
                    source: self.source.clone(),
                };
                sender
                    .send(SplitFiling {
                        input,
                        split: NotesSplit::Stream,
                    })
                    .map_err(|_| NotesReaderError::ClosedChannel)?;
            } else {
                // The selected filing of the smallest `adsh` is the next `sub` row, so a group
                // that reaches this branch belongs to no selected filing and has a drop reason.
                let reason = self.maps.drop_reason(&adsh).unwrap_or(DropReason::NoSubRow);
                *dropped.entry(reason).or_insert(0) += (num.len() + txt.len()) as u64;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use bytes::Bytes;
    use pretty_assertions::assert_eq;
    use xbrl::adapter::edgar::notes::NotesFiling;
    use xbrl::adapter::edgar::notes::row::SubRow;

    use super::*;
    use crate::shared::notes_archive::TableReadError;
    use crate::tests::fixtures::sample_notes_archive::{
        NUM_HEADER, NotesZipBuilder, SUB_HEADER, TXT_HEADER, sample_tsv,
    };
    use crate::tests::fixtures::sample_source_document::notes_source;

    const ANNUAL_ADSH: &str = "0000320193-24-000001";
    const CURRENT_ADSH: &str = "0000320193-24-000002";
    const QUARTERLY_ADSH: &str = "0000320193-24-000003";
    const ORPHAN_ADSH: &str = "0000320193-24-000009";

    /// The channel holds every filing of a sample, so the stream never waits for a receiver.
    const SAMPLE_CHANNEL_CAPACITY: usize = 16;

    /// Builds a table whose rows give only `adsh` and `tag`.
    fn rows_tsv(header: &str, rows: &[(&str, &str)]) -> String {
        let rows: Vec<[(&str, &str); 2]> = rows
            .iter()
            .map(|&(adsh, tag)| [("adsh", adsh), ("tag", tag)])
            .collect();
        let rows: Vec<&[(&str, &str)]> = rows.iter().map(<[_; 2]>::as_slice).collect();
        sample_tsv(header, &rows)
    }

    /// Opens a sample with a 10-K, an 8-K, and a 10-Q that has no row, and the given `num` rows.
    /// `txt.tsv` holds one row of the 10-K.
    fn sample_archive(nums: &[(&str, &str)]) -> NotesArchive {
        sample_archive_with(
            rows_tsv(NUM_HEADER, nums),
            rows_tsv(TXT_HEADER, &[(ANNUAL_ADSH, "DocumentType")]),
        )
    }

    /// Opens a sample with a 10-K, an 8-K, and a 10-Q that has no row, and the given `num.tsv` and
    /// `txt.tsv`.
    fn sample_archive_with(num_tsv: String, txt_tsv: String) -> NotesArchive {
        let mut builder = NotesZipBuilder::sample();
        builder.member_mut("sub.tsv").content = sample_tsv(
            SUB_HEADER,
            &[
                &[("adsh", ANNUAL_ADSH), ("form", "10-K")],
                &[("adsh", CURRENT_ADSH), ("form", "8-K")],
                &[("adsh", QUARTERLY_ADSH), ("form", "10-Q")],
            ],
        )
        .into_bytes();
        builder.member_mut("num.tsv").content = num_tsv.into_bytes();
        builder.member_mut("txt.tsv").content = txt_tsv.into_bytes();
        NotesArchive::open(&Bytes::from(builder.build()))
            .expect("Given the sample members, the container checks should always pass")
    }

    /// The `num` rows of a sorted sample: two of the 10-K, one of the 8-K, and one with no `sub` row.
    fn sorted_nums() -> Vec<(&'static str, &'static str)> {
        vec![
            (ANNUAL_ADSH, "Revenues"),
            (ANNUAL_ADSH, "Assets"),
            (CURRENT_ADSH, "Revenues"),
            (ORPHAN_ADSH, "Revenues"),
        ]
    }

    /// Streams the archive, and returns the filings it sent and how the stream ended.
    fn stream(archive: &NotesArchive) -> (Vec<SplitFiling>, Result<StreamEnd, NotesReaderError>) {
        let maps = NotesMaps::read(archive)
            .expect("Given a sample with one sub row per adsh, the read should always succeed");
        let (sender, receiver) = sync_channel(SAMPLE_CHANNEL_CAPACITY);
        let end = stream_filings(archive, &maps, &notes_source(), &sender);
        drop(sender);
        (receiver.into_iter().collect(), end)
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_split_filing() {
        implements_auto_traits::<SplitFiling>();
    }

    #[test]
    const fn should_implement_auto_traits_for_stream_end() {
        implements_auto_traits::<StreamEnd>();
    }

    #[test]
    fn should_send_each_selected_filing_in_the_order_of_adsh_when_the_tables_are_sorted() {
        let archive = sample_archive(&sorted_nums());

        let expected_result = vec![
            (ANNUAL_ADSH.to_owned(), 2, 1, NotesSplit::Stream),
            (QUARTERLY_ADSH.to_owned(), 0, 0, NotesSplit::Stream),
        ];

        let (filings, _) = stream(&archive);
        let result: Vec<(String, usize, usize, NotesSplit)> = filings
            .into_iter()
            .map(|filing| {
                let rows = filing.input.rows;
                (rows.sub.adsh, rows.num.len(), rows.txt.len(), filing.split)
            })
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_the_rows_of_other_forms_and_of_no_sub_row_when_the_stream_finishes() {
        let archive = sample_archive(&sorted_nums());

        let expected_result = Ok(StreamEnd::Finished {
            as_is_facts: SourceCounts::dropped_before_parse(BTreeMap::from([
                (DropReason::FormNotSelected, 1),
                (DropReason::NoSubRow, 1),
            ])),
            filings: SourceCounts::dropped_before_parse(BTreeMap::from([(
                DropReason::FormNotSelected,
                1,
            )])),
            num_rows: 4,
            txt_rows: 1,
        });

        let (_, result) = stream(&archive);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_send_a_filing_with_no_rows_when_a_sub_row_has_no_num_or_txt_row() {
        let archive = sample_archive(&sorted_nums());

        let expected_result = Some(NotesFiling {
            sub: SubRow {
                adsh: QUARTERLY_ADSH.to_owned(),
                form: "10-Q".to_owned(),
                ..SubRow::default()
            },
            ..NotesFiling::default()
        });

        let (filings, _) = stream(&archive);
        let result = filings
            .into_iter()
            .map(|filing| filing.input.rows)
            .find(|rows| rows.sub.adsh == QUARTERLY_ADSH);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_stop_the_stream_when_a_num_row_is_out_of_order() {
        let archive = sample_archive(&[(CURRENT_ADSH, "Revenues"), (ANNUAL_ADSH, "Revenues")]);

        let expected_result = Ok(StreamEnd::Stopped(OutOfOrderRow {
            table: NotesTable::Num,
            adsh: ANNUAL_ADSH.to_owned(),
            previous_adsh: CURRENT_ADSH.to_owned(),
        }));

        let (_, result) = stream(&archive);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_stop_the_stream_when_a_txt_row_is_out_of_order() {
        let archive = sample_archive_with(
            rows_tsv(NUM_HEADER, &sorted_nums()),
            rows_tsv(
                TXT_HEADER,
                &[
                    (CURRENT_ADSH, "DocumentType"),
                    (ANNUAL_ADSH, "DocumentType"),
                ],
            ),
        );

        let expected_result = Ok(StreamEnd::Stopped(OutOfOrderRow {
            table: NotesTable::Txt,
            adsh: ANNUAL_ADSH.to_owned(),
            previous_adsh: CURRENT_ADSH.to_owned(),
        }));

        let (_, result) = stream(&archive);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_failed_table_read_when_a_num_row_has_too_few_fields() {
        let archive = sample_archive_with(
            format!("{NUM_HEADER}\n{ANNUAL_ADSH}\tRevenues\n"),
            rows_tsv(TXT_HEADER, &[]),
        );

        let expected_result = Err(NotesReaderError::FailedTableRead(
            TableReadError::UnexpectedFieldCount {
                table: NotesTable::Num,
                line: 2,
                expected: 16,
                actual: 2,
            },
        ));

        let (_, result) = stream(&archive);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_closed_channel_when_the_receiver_is_gone() {
        let archive = sample_archive(&sorted_nums());
        let maps = NotesMaps::read(&archive)
            .expect("Given a sample with one sub row per adsh, the read should always succeed");
        let (sender, receiver) = sync_channel(SAMPLE_CHANNEL_CAPACITY);
        drop(receiver);

        let expected_result = Err(NotesReaderError::ClosedChannel);

        let result = stream_filings(&archive, &maps, &notes_source(), &sender);

        assert_eq!(result, expected_result);
    }
}

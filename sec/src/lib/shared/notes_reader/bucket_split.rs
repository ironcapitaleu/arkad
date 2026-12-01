//! # Bucket Split
//!
//! Provides [`bucket_filings`], which reads `num.tsv` and `txt.tsv` of one Notes file in K passes
//! over hash buckets of `adsh`, and sends one [`SplitFiling`] per selected filing to a channel.
//! Provides [`bucket_of`], the bucket of a filing.
//!
//! The bucket split needs no order of the rows. Each pass reads both tables whole, keeps the rows
//! of its bucket, and groups them by `adsh`. It then walks the selected `sub` rows of its bucket,
//! so each selected filing is in exactly one pass.

use std::collections::{BTreeMap, HashMap};
use std::num::NonZeroU64;
use std::panic;
use std::sync::mpsc::SyncSender;
use std::thread;

use twox_hash::XxHash3_64;

use super::NotesMaps;
use super::columns::{Columns, NUM_COLUMNS, TXT_COLUMNS, num_row, txt_row};
use super::notes_reader_error::NotesReaderError;
use super::stream_split::SplitFiling;
use crate::datasets::implementations::NotesSplit;
use crate::shared::filing_input::NotesFilingInput;
use crate::shared::notes_archive::{NotesArchive, NotesTable, TableRow};
use crate::shared::source_counts::{DropReason, SourceCounts};
use crate::shared::source_document::SourceDocument;

/// The seed of the hash of an `adsh`.
const SEED: u64 = 0;

/// How the bucket split of one Notes file ended: the counts of the reader after the last pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BucketEnd {
    /// The `num` and `txt` rows the reader dropped, under [`DropReason::FormNotSelected`] and
    /// [`DropReason::NoSubRow`], for the `as_is_facts` dataset.
    pub as_is_facts: SourceCounts,
    /// The `sub` rows the reader dropped, under [`DropReason::FormNotSelected`], for the
    /// `filings` dataset.
    pub filings: SourceCounts,
    /// Every row of `num.tsv`, the rows the reader sent and the rows it dropped.
    pub num_rows: u64,
    /// Every row of `txt.tsv`, the rows the reader sent and the rows it dropped.
    pub txt_rows: u64,
    /// The number of filings the reader sent in each pass, in the order of the passes.
    pub pass_filings: Vec<u64>,
}

/// Returns the bucket of the filing `adsh`: XXH3-64 with seed 0 over the UTF-8 bytes of `adsh`,
/// modulo `buckets`.
#[must_use]
pub fn bucket_of(adsh: &str, buckets: NonZeroU64) -> u64 {
    XxHash3_64::oneshot_with_seed(SEED, adsh.as_bytes()) % buckets
}

/// Reads `num.tsv` and `txt.tsv` of the archive in `buckets` passes, and sends one [`SplitFiling`]
/// with the split [`NotesSplit::Buckets`] per selected filing to `sender`.
///
/// Pass `p` keeps the rows whose `adsh` has the bucket `p`, and reads the two tables on one thread
/// each. It sends the selected filings of its bucket in the order of `adsh`. A selected filing with
/// no `num` or `txt` row still gives a filing.
///
/// # Errors
///
/// Returns [`NotesReaderError::FailedTableRead`] if `num.tsv` or `txt.tsv` fails its table format
/// checks, [`NotesReaderError::MissingColumn`] if a header lacks a column of its row type, and
/// [`NotesReaderError::ClosedChannel`] if the receiver of `sender` is gone.
///
/// # Panics
///
/// Panics if the thread that reads `txt.tsv` panics.
pub fn bucket_filings(
    archive: &NotesArchive,
    maps: &NotesMaps,
    source: &SourceDocument,
    buckets: NonZeroU64,
    sender: &SyncSender<SplitFiling>,
) -> Result<BucketEnd, NotesReaderError> {
    let mut dropped = BTreeMap::new();
    let (mut num_rows, mut txt_rows) = (0, 0);
    let mut pass_filings = Vec::new();
    for pass in 0..buckets.get() {
        let (mut nums, mut txts) = thread::scope(|scope| {
            let txts = scope.spawn(|| {
                read_bucket(
                    archive,
                    NotesTable::Txt,
                    TXT_COLUMNS,
                    txt_row,
                    pass,
                    buckets,
                )
            });
            let nums = read_bucket(
                archive,
                NotesTable::Num,
                NUM_COLUMNS,
                num_row,
                pass,
                buckets,
            );
            let txts = txts
                .join()
                .unwrap_or_else(|payload| panic::resume_unwind(payload));
            Ok::<_, NotesReaderError>((nums?, txts?))
        })?;
        num_rows += row_count(&nums);
        txt_rows += row_count(&txts);
        let mut filings = 0;
        for sub in maps
            .selected()
            .filter(|sub| bucket_of(&sub.adsh, buckets) == pass)
        {
            let num = nums.remove(&sub.adsh).unwrap_or_default();
            let txt = txts.remove(&sub.adsh).unwrap_or_default();
            let input = NotesFilingInput {
                rows: maps.filing(sub, num, txt),
                source: source.clone(),
            };
            sender
                .send(SplitFiling {
                    input,
                    split: NotesSplit::Buckets,
                })
                .map_err(|_| NotesReaderError::ClosedChannel)?;
            filings += 1;
        }
        add_drops(&mut dropped, maps, &nums);
        add_drops(&mut dropped, maps, &txts);
        pass_filings.push(filings);
    }
    Ok(BucketEnd {
        as_is_facts: SourceCounts::dropped_before_parse(dropped),
        filings: SourceCounts::dropped_before_parse(BTreeMap::from([(
            DropReason::FormNotSelected,
            maps.not_selected_sub_rows(),
        )])),
        num_rows,
        txt_rows,
        pass_filings,
    })
}

/// The rows of one bucket of one table, by `adsh`, in the order of the table.
type BucketRows<R> = HashMap<String, Vec<R>>;

/// Reads one table whole, and keeps the rows whose `adsh` has the bucket `pass`.
fn read_bucket<R, const N: usize>(
    archive: &NotesArchive,
    table: NotesTable,
    names: [&str; N],
    to_row: fn(&Columns<N>, &TableRow) -> (String, R),
    pass: u64,
    buckets: NonZeroU64,
) -> Result<BucketRows<R>, NotesReaderError> {
    let reader = archive.table(table)?;
    let columns = Columns::new(table, reader.columns(), names)?;
    let mut rows: BucketRows<R> = HashMap::new();
    for row in reader {
        let row = row?;
        if bucket_of(columns.first(&row), buckets) != pass {
            continue;
        }
        let (adsh, row) = to_row(&columns, &row);
        rows.entry(adsh).or_default().push(row);
    }
    Ok(rows)
}

/// Returns the number of rows of a bucket.
fn row_count<R>(rows: &BucketRows<R>) -> u64 {
    rows.values().map(|rows| rows.len() as u64).sum()
}

/// Counts the rows that no selected filing took, by their drop reason.
fn add_drops<R>(dropped: &mut BTreeMap<DropReason, u64>, maps: &NotesMaps, rows: &BucketRows<R>) {
    for (adsh, rows) in rows {
        // The selected filings of the pass took their rows, so each row left has a drop reason.
        let reason = maps.drop_reason(adsh).unwrap_or(DropReason::NoSubRow);
        *dropped.entry(reason).or_insert(0) += rows.len() as u64;
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::sync_channel;

    use pretty_assertions::assert_eq;
    use xbrl::adapter::edgar::notes::NotesFiling;

    use super::*;
    use crate::shared::notes_archive::TableReadError;
    use crate::shared::notes_reader::stream_filings;
    use crate::tests::fixtures::sample_notes_archive::{
        ANNUAL_ADSH, CURRENT_ADSH, NUM_HEADER, ORPHAN_ADSH, QUARTERLY_ADSH, TXT_HEADER,
        adsh_tag_tsv, split_sample_archive,
    };
    use crate::tests::fixtures::sample_source_document::notes_source;

    /// The channel holds every filing of a sample, so a pass never waits for a receiver.
    const SAMPLE_CHANNEL_CAPACITY: usize = 16;

    const TWO_BUCKETS: NonZeroU64 =
        NonZeroU64::new(2).expect("Given the literal two, the value should never be zero");

    /// Opens the split sample with the given `num` rows. `txt.tsv` holds one row of the 10-K.
    fn sample_archive(nums: &[(&str, &str)]) -> NotesArchive {
        split_sample_archive(
            adsh_tag_tsv(NUM_HEADER, nums),
            adsh_tag_tsv(TXT_HEADER, &[(ANNUAL_ADSH, "DocumentType")]),
        )
    }

    /// The `num` rows of a sample out of order: one of the 8-K, one with no `sub` row, and two of
    /// the 10-K.
    fn unsorted_nums() -> Vec<(&'static str, &'static str)> {
        vec![
            (CURRENT_ADSH, "Revenues"),
            (ORPHAN_ADSH, "Revenues"),
            (ANNUAL_ADSH, "Revenues"),
            (ANNUAL_ADSH, "Assets"),
        ]
    }

    fn maps(archive: &NotesArchive) -> NotesMaps {
        NotesMaps::read(archive)
            .expect("Given a sample with one sub row per adsh, the read should always succeed")
    }

    /// Splits the archive into `buckets`, and returns the filings it sent and how the split ended.
    fn split(
        archive: &NotesArchive,
        buckets: NonZeroU64,
    ) -> (Vec<SplitFiling>, Result<BucketEnd, NotesReaderError>) {
        let (sender, receiver) = sync_channel(SAMPLE_CHANNEL_CAPACITY);
        let end = bucket_filings(archive, &maps(archive), &notes_source(), buckets, &sender);
        drop(sender);
        (receiver.into_iter().collect(), end)
    }

    /// Returns the rows of each filing, in the order of `adsh`.
    fn rows_by_adsh(filings: Vec<SplitFiling>) -> Vec<NotesFiling> {
        let mut rows: Vec<NotesFiling> = filings
            .into_iter()
            .map(|filing| filing.input.rows)
            .collect();
        rows.sort_by(|left, right| left.sub.adsh.cmp(&right.sub.adsh));
        rows
    }

    const fn implements_auto_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_bucket_end() {
        implements_auto_traits::<BucketEnd>();
    }

    // The expected buckets come from the reference implementation of XXH3-64 (the `xxhash`
    // package of Python): `0000320193-24-000001` hashes to 4946675172681313109.

    #[test]
    fn should_return_bucket_2_of_3_for_the_adsh_0000320193_24_000001() {
        let buckets =
            NonZeroU64::new(3).expect("Given the literal three, the value should never be zero");

        let expected_result = 2;

        let result = bucket_of(ANNUAL_ADSH, buckets);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_send_each_selected_filing_once_when_the_file_has_two_buckets() {
        let archive = sample_archive(&unsorted_nums());

        let expected_result = vec![ANNUAL_ADSH.to_owned(), QUARTERLY_ADSH.to_owned()];

        let (filings, _) = split(&archive, TWO_BUCKETS);
        let mut result: Vec<String> = filings
            .into_iter()
            .map(|filing| filing.input.rows.sub.adsh)
            .collect();
        result.sort();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_mark_each_filing_with_the_split_buckets_for_an_unsorted_file() {
        let archive = sample_archive(&unsorted_nums());

        let expected_result = vec![NotesSplit::Buckets, NotesSplit::Buckets];

        let (filings, _) = split(&archive, TWO_BUCKETS);
        let result: Vec<NotesSplit> = filings.into_iter().map(|filing| filing.split).collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_filings_of_the_sorted_copy_when_the_file_is_unsorted() {
        let archive = sample_archive(&unsorted_nums());
        let sorted_copy = sample_archive(&[
            (ANNUAL_ADSH, "Revenues"),
            (ANNUAL_ADSH, "Assets"),
            (CURRENT_ADSH, "Revenues"),
            (ORPHAN_ADSH, "Revenues"),
        ]);
        let (sender, receiver) = sync_channel(SAMPLE_CHANNEL_CAPACITY);
        stream_filings(&sorted_copy, &maps(&sorted_copy), &notes_source(), &sender)
            .expect("Given a sorted sample, the stream should always finish");
        drop(sender);

        // The property under test is the equality with the stream of the sorted copy, so the
        // expected filings come from that stream.
        let expected_result = rows_by_adsh(receiver.into_iter().collect());

        let (filings, _) = split(&archive, TWO_BUCKETS);
        let result = rows_by_adsh(filings);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_count_the_rows_of_other_forms_and_of_no_sub_row_when_the_split_ends() {
        let archive = sample_archive(&unsorted_nums());

        let expected_result = Ok(BucketEnd {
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
            pass_filings: vec![1, 1],
        });

        let (_, result) = split(&archive, TWO_BUCKETS);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_give_the_filings_of_the_sorted_copy_when_txt_tsv_is_unsorted() {
        let txts = [
            (QUARTERLY_ADSH, "DocumentType"),
            (ANNUAL_ADSH, "DocumentType"),
        ];
        let archive = split_sample_archive(
            adsh_tag_tsv(NUM_HEADER, &[]),
            adsh_tag_tsv(TXT_HEADER, &txts),
        );
        let sorted_copy = split_sample_archive(
            adsh_tag_tsv(NUM_HEADER, &[]),
            adsh_tag_tsv(TXT_HEADER, &[txts[1], txts[0]]),
        );
        let (sender, receiver) = sync_channel(SAMPLE_CHANNEL_CAPACITY);
        stream_filings(&sorted_copy, &maps(&sorted_copy), &notes_source(), &sender)
            .expect("Given a sorted sample, the stream should always finish");
        drop(sender);

        // The property under test is the equality with the stream of the sorted copy, so the
        // expected filings come from that stream.
        let expected_result = rows_by_adsh(receiver.into_iter().collect());

        let (filings, _) = split(&archive, TWO_BUCKETS);
        let result = rows_by_adsh(filings);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_failed_table_read_when_a_num_row_has_too_few_fields() {
        let archive = split_sample_archive(
            format!("{NUM_HEADER}\n{ANNUAL_ADSH}\tRevenues\n"),
            adsh_tag_tsv(TXT_HEADER, &[]),
        );

        let expected_result = Err(NotesReaderError::FailedTableRead(
            TableReadError::UnexpectedFieldCount {
                table: NotesTable::Num,
                line: 2,
                expected: 16,
                actual: 2,
            },
        ));

        let (_, result) = split(&archive, TWO_BUCKETS);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_closed_channel_when_the_receiver_is_gone() {
        let archive = sample_archive(&unsorted_nums());
        let (sender, receiver) = sync_channel(SAMPLE_CHANNEL_CAPACITY);
        drop(receiver);

        let expected_result = Err(NotesReaderError::ClosedChannel);

        let result = bucket_filings(
            &archive,
            &maps(&archive),
            &notes_source(),
            TWO_BUCKETS,
            &sender,
        );

        assert_eq!(result, expected_result);
    }
}

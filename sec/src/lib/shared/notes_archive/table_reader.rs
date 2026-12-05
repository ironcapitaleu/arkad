//! # Table Reader
//!
//! Provides [`TableReader`], which unzips one table of a Notes file and reads it row by row, and
//! [`TableRow`], one row of a table.

use std::fmt::{self, Display, Formatter};
use std::io::{self, Cursor, Read, Take};

use bytes::Bytes;
use csv::{ErrorKind, ReaderBuilder, StringRecord};
use flate2::Crc;
use flate2::read::DeflateDecoder;

use super::notes_table::NotesTable;
use super::table_read_error::TableReadError;

/// Reads the rows of one table of a Notes file, in the order of the member.
///
/// The reader follows the dialect of the Notes files: one row per line and a tab between fields.
/// A field is quoted if it starts with `"`, doubles each `"` inside, and ends with a `"` before the
/// next tab or the end of the line. The reader takes the text between the quotes, with each `""`
/// as one `"`. Any other field is text as written. Some SEC files hold a `"` that breaks these
/// rules, such as a `"` at the start of a field that no `"` closes. Each item is one row, or the
/// first error. After an error, the reader returns `None`.
///
/// A row needs one field per column. If the quoted fields give another count, the row fails with
/// [`TableReadError::UnexpectedFieldCount`]. One exception: a `txt.tsv` row with more fields. Its
/// last column `value` holds free text, and some rows of the SEC hold a tab in it without quotes.
/// The reader joins the extra fields back into `value` with a tab, so the row keeps its text. It
/// tries the quoted fields first. If `footlen` or `context` then moves, it tries the split at each
/// tab.
///
/// The reader holds its own reference to the zipped bytes, so readers of two tables can run on two
/// threads. It checks the CRC-32 and a member shorter than its unzipped size after the last row,
/// so a caller must read to the end to know that the table is valid. If an item is an error, a row
/// before it can hold cut data. A member longer than its unzipped size fails at the first item
/// after the reader passes the size, or in [`NotesArchive::table`](super::NotesArchive::table) if
/// the first read passes it.
#[derive(Debug)]
pub struct TableReader {
    table: NotesTable,
    columns: Vec<String>,
    rows: csv::Reader<MemberStream>,
    done: bool,
}

impl TableReader {
    /// Starts to read the member, and checks its header against the expected columns.
    pub(super) fn new(
        table: NotesTable,
        member: &ZippedMember,
        columns: &[String],
    ) -> Result<Self, TableReadError> {
        let mut rows = ReaderBuilder::new()
            .delimiter(b'\t')
            .quoting(false)
            .has_headers(false)
            .flexible(true)
            .from_reader(member.stream());
        let mut header = StringRecord::new();
        rows.read_record(&mut header)
            .map_err(|error| read_error(table, rows.get_ref(), &error))?;
        if let Some(mismatch) = rows.get_ref().overflow() {
            return Err(mismatch.for_table(table));
        }
        let actual: Vec<String> = header.iter().map(str::to_owned).collect();
        if actual != columns {
            return Err(TableReadError::UnexpectedHeader {
                table,
                expected: columns.to_vec(),
                actual,
            });
        }
        Ok(Self {
            table,
            columns: actual,
            rows,
            done: false,
        })
    }

    /// Returns the table this reader reads.
    #[must_use]
    pub const fn table(&self) -> NotesTable {
        self.table
    }

    /// Returns the columns of the header, in order.
    #[must_use]
    pub fn columns(&self) -> &[String] {
        &self.columns
    }
}

impl Iterator for TableReader {
    type Item = Result<TableRow, TableReadError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        let mut record = StringRecord::new();
        match self.rows.read_record(&mut record) {
            Ok(true) => match self.rows.get_ref().overflow() {
                Some(mismatch) => {
                    self.done = true;
                    Some(Err(mismatch.for_table(self.table)))
                }
                None => Some(self.row(record)),
            },
            Ok(false) => {
                self.done = true;
                self.rows
                    .get_ref()
                    .check_end()
                    .err()
                    .map(|mismatch| Err(mismatch.for_table(self.table)))
            }
            Err(error) => {
                self.done = true;
                Some(Err(read_error(self.table, self.rows.get_ref(), &error)))
            }
        }
    }
}

impl TableReader {
    /// Returns the fields of the record, with its quoted fields read, if their count matches the
    /// header. Joins the extra fields of a `txt.tsv` row into its last column, as the type docs
    /// say. Any other count is an error that ends the read.
    fn row(&mut self, record: StringRecord) -> Result<TableRow, TableReadError> {
        let expected = self.columns.len();
        let quoted = unquoted(&record);
        let actual = quoted.as_ref().map_or(record.len(), StringRecord::len);
        if actual == expected {
            return Ok(TableRow(quoted.unwrap_or(record)));
        }
        if self.table == NotesTable::Txt {
            let sources = quoted.iter().chain(std::iter::once(&record));
            for source in sources.filter(|source| source.len() > expected) {
                let row = joined_into_last_column(source, expected);
                if self.holds_fixed_fields_in_place(&row) {
                    return Ok(TableRow(row));
                }
            }
        }
        self.done = true;
        Err(TableReadError::UnexpectedFieldCount {
            table: self.table,
            line: record.position().map_or(0, csv::Position::line),
            expected: field_count(expected),
            actual: field_count(actual),
        })
    }

    /// Returns `true` if `footlen` is empty or all digits, and `context` starts with a character
    /// other than a digit. A tab in the free text of `footnote` shifts each later field: `footlen`
    /// gets text, or `context` gets the count of `footlen`. A context ID is an XML name, which
    /// never starts with a digit.
    fn holds_fixed_fields_in_place(&self, row: &StringRecord) -> bool {
        let field = |name: &str| {
            self.columns
                .iter()
                .position(|column| column == name)
                .and_then(|index| row.get(index))
        };
        field("footlen").is_some_and(|footlen| footlen.bytes().all(|byte| byte.is_ascii_digit()))
            && field("context")
                .and_then(|context| context.bytes().next())
                .is_some_and(|byte| !byte.is_ascii_digit())
    }
}

/// Returns a field count as `u64`, the type of the counts in [`TableReadError`].
fn field_count(count: usize) -> u64 {
    u64::try_from(count).unwrap_or(u64::MAX)
}

/// Returns the fields of the line of the record with each quoted field read, or `None` if the
/// line holds no `"`. The record holds the line split at each tab.
fn unquoted(record: &StringRecord) -> Option<StringRecord> {
    if !record.iter().any(|field| field.contains('"')) {
        return None;
    }
    let line = record.iter().collect::<Vec<&str>>().join("\t");
    let mut fields = StringRecord::new();
    let mut rest = line.as_str();
    loop {
        let (field, after) = quoted_field(rest).unwrap_or_else(|| {
            rest.find('\t').map_or_else(
                || (rest.to_owned(), ""),
                |tab| (rest[..tab].to_owned(), &rest[tab..]),
            )
        });
        fields.push_field(&field);
        match after.strip_prefix('\t') {
            Some(next) => rest = next,
            None => return Some(fields),
        }
    }
}

/// Returns the text of the quoted field at the start of `rest`, and the rest after its closing
/// quote, or `None` if `rest` does not start with a quoted field.
fn quoted_field(rest: &str) -> Option<(String, &str)> {
    let mut inner = rest.strip_prefix('"')?;
    let mut text = String::new();
    loop {
        let quote = inner.find('"')?;
        text.push_str(&inner[..quote]);
        let after = &inner[quote + 1..];
        if let Some(escaped) = after.strip_prefix('"') {
            text.push('"');
            inner = escaped;
        } else if after.is_empty() || after.starts_with('\t') {
            return Some((text, after));
        } else {
            return None;
        }
    }
}

/// Returns the first `columns - 1` fields of the record, and the rest joined with a tab as the last
/// field.
fn joined_into_last_column(record: &StringRecord, columns: usize) -> StringRecord {
    let last = columns.saturating_sub(1);
    let mut row: StringRecord = record.iter().take(last).collect();
    row.push_field(&record.iter().skip(last).collect::<Vec<&str>>().join("\t"));
    row
}

/// One row of a table: the text of each field, in the order of the header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableRow(StringRecord);

impl TableRow {
    /// Returns the field at the given index, or `None` if the row has no such field.
    #[must_use]
    pub fn get(&self, index: usize) -> Option<&str> {
        self.0.get(index)
    }

    /// Returns the number of fields.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Returns `true` if the row has no field.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Returns the fields, in the order of the header.
    pub fn fields(&self) -> impl Iterator<Item = &str> {
        self.0.iter()
    }
}

/// The zipped bytes of one member, and the unzipped size and the CRC-32 of its ZIP index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ZippedMember {
    pub(super) zipped: Bytes,
    pub(super) unzipped_size: u64,
    pub(super) crc32: u32,
}

impl ZippedMember {
    /// Returns a stream of the unzipped bytes, which stops one byte after the unzipped size.
    pub(super) fn stream(&self) -> MemberStream {
        MemberStream {
            inflated: DeflateDecoder::new(Cursor::new(self.zipped.clone()))
                .take(self.unzipped_size.saturating_add(1)),
            crc: Crc::new(),
            count: 0,
            unzipped_size: self.unzipped_size,
            crc32: self.crc32,
        }
    }
}

/// The unzipped bytes of one member, with their count and their CRC-32.
pub(super) struct MemberStream {
    inflated: Take<DeflateDecoder<Cursor<Bytes>>>,
    crc: Crc,
    count: u64,
    unzipped_size: u64,
    crc32: u32,
}

impl MemberStream {
    /// Returns the size mismatch if the stream has unzipped more bytes than the ZIP index records.
    const fn overflow(&self) -> Option<MemberMismatch> {
        if self.count > self.unzipped_size {
            Some(MemberMismatch::Size {
                expected: self.unzipped_size,
                actual: self.count,
            })
        } else {
            None
        }
    }

    /// Checks the count and the CRC-32 of the bytes read against the ZIP index.
    pub(super) fn check_end(&self) -> Result<(), MemberMismatch> {
        if self.count != self.unzipped_size {
            return Err(MemberMismatch::Size {
                expected: self.unzipped_size,
                actual: self.count,
            });
        }
        if self.crc.sum() != self.crc32 {
            return Err(MemberMismatch::Checksum {
                expected: self.crc32,
                actual: self.crc.sum(),
            });
        }
        Ok(())
    }
}

impl Read for MemberStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let read = self.inflated.read(buf)?;
        self.crc.update(&buf[..read]);
        self.count += read as u64;
        Ok(read)
    }
}

impl fmt::Debug for MemberStream {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        f.debug_struct("MemberStream")
            .field("count", &self.count)
            .field("unzipped_size", &self.unzipped_size)
            .field("crc32", &self.crc32)
            .finish_non_exhaustive()
    }
}

/// A difference between the unzipped bytes of a member and its ZIP index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MemberMismatch {
    Size { expected: u64, actual: u64 },
    Checksum { expected: u32, actual: u32 },
}

impl MemberMismatch {
    const fn for_table(self, table: NotesTable) -> TableReadError {
        match self {
            Self::Size { expected, actual } => TableReadError::InvalidMemberSize {
                table,
                expected,
                actual,
            },
            Self::Checksum { expected, actual } => TableReadError::InvalidMemberChecksum {
                table,
                expected,
                actual,
            },
        }
    }
}

/// Formats as `Size: <actual> bytes, Expected: <expected> bytes`, or the same for the CRC-32.
impl Display for MemberMismatch {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        match self {
            Self::Size { expected, actual } => {
                write!(f, "Size: {actual} bytes, Expected: {expected} bytes")
            }
            Self::Checksum { expected, actual } => {
                write!(f, "CRC-32: {actual:08x}, Expected: {expected:08x}")
            }
        }
    }
}

/// Maps a read error of the rows. If the member unzipped to more bytes than the ZIP index records,
/// the stream stopped inside a row, so the size is the cause of the error.
fn read_error(table: NotesTable, stream: &MemberStream, error: &csv::Error) -> TableReadError {
    stream.overflow().map_or_else(
        || table_error(table, error),
        |mismatch| mismatch.for_table(table),
    )
}

fn table_error(table: NotesTable, error: &csv::Error) -> TableReadError {
    match error.kind() {
        ErrorKind::Utf8 { pos, .. } => TableReadError::InvalidUtf8 {
            table,
            line: pos.as_ref().map_or(0, csv::Position::line),
        },
        _ => TableReadError::FailedTableRead {
            table,
            reason: error.to_string(),
        },
    }
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;

    use pretty_assertions::assert_eq;

    use super::*;
    use crate::shared::notes_archive::NotesArchive;
    use crate::tests::fixtures::sample_notes_archive::{
        NotesZipBuilder, TXT_HEADER, fixture_filing_members,
    };

    fn open(builder: &NotesZipBuilder) -> NotesArchive {
        NotesArchive::open(&Bytes::from(builder.build()))
            .expect("Given a sample whose container is valid, the open should always succeed")
    }

    fn sample_with_dim(content: &[u8]) -> NotesZipBuilder {
        let mut builder = NotesZipBuilder::sample();
        builder.member_mut("dim.tsv").content = content.to_vec();
        builder
    }

    const fn implements_auto_traits<T: Sized + Send + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_table_reader() {
        implements_auto_traits::<TableReader>();
    }

    const fn implements_thread_safe_traits<T: Sized + Send + Sync + Unpin>() {}
    #[test]
    const fn should_implement_auto_traits_for_table_row() {
        implements_thread_safe_traits::<TableRow>();
    }

    #[test]
    fn should_read_a_quoted_field_with_a_tab_as_one_field() {
        let archive = open(&NotesZipBuilder::sample());
        let reader = archive
            .table(NotesTable::Dim)
            .expect("Given the sample dim.tsv, its header should always match");

        let expected_result: Result<Vec<Vec<&str>>, TableReadError> = Ok(vec![
            vec!["0x00000000", "", "0"],
            vec!["0x1a2b3c4d", "Axis=A\tB;", "0"],
        ]);

        let result: Result<Vec<TableRow>, TableReadError> = reader.collect();
        let result = result.as_ref().map(|rows| {
            rows.iter()
                .map(|row| row.fields().collect::<Vec<&str>>())
                .collect::<Vec<_>>()
        });
        let result = result.map_err(Clone::clone);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_the_header_names_as_columns_for_dim_table() {
        let archive = open(&NotesZipBuilder::sample());
        let reader = archive
            .table(NotesTable::Dim)
            .expect("Given the sample dim.tsv, its header should always match");

        let expected_result = ["dimhash", "segments", "segt"];

        let result = reader.columns();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_unexpected_header_when_the_header_differs_from_the_metadata() {
        let archive = open(&sample_with_dim(b"dimh\tsegments\tsegt\n"));

        let expected_result = Some(TableReadError::UnexpectedHeader {
            table: NotesTable::Dim,
            expected: vec![
                "dimhash".to_owned(),
                "segments".to_owned(),
                "segt".to_owned(),
            ],
            actual: vec!["dimh".to_owned(), "segments".to_owned(), "segt".to_owned()],
        });

        let result = archive.table(NotesTable::Dim).err();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_unexpected_header_when_the_member_is_empty() {
        let archive = open(&sample_with_dim(b""));

        let expected_result = Some(TableReadError::UnexpectedHeader {
            table: NotesTable::Dim,
            expected: vec![
                "dimhash".to_owned(),
                "segments".to_owned(),
                "segt".to_owned(),
            ],
            actual: vec![],
        });

        let result = archive.table(NotesTable::Dim).err();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_invalid_utf8_when_a_row_is_not_utf8() {
        let archive = open(&sample_with_dim(
            b"dimhash\tsegments\tsegt\n0x00\t\xff\t0\n",
        ));
        let mut reader = archive
            .table(NotesTable::Dim)
            .expect("Given a valid header, the start of the read should always succeed");

        let expected_result = Some(Err(TableReadError::InvalidUtf8 {
            table: NotesTable::Dim,
            line: 2,
        }));

        let result = reader.next();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_unexpected_field_count_when_a_row_has_fewer_fields_than_the_header() {
        let archive = open(&sample_with_dim(
            b"dimhash\tsegments\tsegt\n0x00\t\t0\n0x01\t0\n",
        ));
        let mut reader = archive
            .table(NotesTable::Dim)
            .expect("Given a valid header, the start of the read should always succeed");

        let expected_result = Some(TableReadError::UnexpectedFieldCount {
            table: NotesTable::Dim,
            line: 3,
            expected: 3,
            actual: 2,
        });

        let result = reader.find_map(Result::err);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_unexpected_field_count_when_a_tab_splits_an_unquoted_field() {
        let archive = open(&sample_with_dim(
            b"dimhash\tsegments\tsegt\n0x01\tAxis=A\tB;\t0\n",
        ));
        let mut reader = archive
            .table(NotesTable::Dim)
            .expect("Given a valid header, the start of the read should always succeed");

        let expected_result = Some(Err(TableReadError::UnexpectedFieldCount {
            table: NotesTable::Dim,
            line: 2,
            expected: 3,
            actual: 4,
        }));

        let result = reader.next();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_a_quote_as_text_when_a_field_starts_with_a_quote_that_no_quote_closes() {
        // Models the row of `tag.tsv` in `2015q1`, line 464,198: `tlabel` starts with `"`.
        let content = b"dimhash\tsegments\tsegt\n0x01\t\" Axis=A;\t0\n0x02\tAxis=B;\t1\n";
        let archive = open(&sample_with_dim(content));
        let reader = archive
            .table(NotesTable::Dim)
            .expect("Given a valid header, the start of the read should always succeed");

        let expected_result: Result<Vec<Vec<String>>, TableReadError> = Ok(vec![
            vec!["0x01".to_owned(), "\" Axis=A;".to_owned(), "0".to_owned()],
            vec!["0x02".to_owned(), "Axis=B;".to_owned(), "1".to_owned()],
        ]);

        let result: Result<Vec<Vec<String>>, TableReadError> = reader
            .map(|row| row.map(|row| row.fields().map(str::to_owned).collect()))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_quotes_as_text_when_a_field_without_a_tab_is_in_quotes() {
        // Models `num.tsv` in `2020q1`: `"Net sales" and "Sundry income (expense) - net."`.
        let content = b"dimhash\tsegments\tsegt\n0x01\t\"Net sales\" and \"Other.\"\t0\n";
        let archive = open(&sample_with_dim(content));
        let mut reader = archive
            .table(NotesTable::Dim)
            .expect("Given a valid header, the start of the read should always succeed");

        let expected_result = Some(Ok(Some("\"Net sales\" and \"Other.\"".to_owned())));

        let result = reader
            .next()
            .map(|row| row.map(|row| row.get(1).map(str::to_owned)));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_read_each_doubled_quote_as_one_quote_when_a_field_is_quoted() {
        // Models `dim.tsv` in `2024q1`: `"InvestmentIdentifier=Corbett (""CTSI"");"`.
        let content = b"dimhash\tsegments\tsegt\n0x01\t\"Id=Corbett (\"\"CTSI\"\");\"\t0\n";
        let archive = open(&sample_with_dim(content));
        let mut reader = archive
            .table(NotesTable::Dim)
            .expect("Given a valid header, the start of the read should always succeed");

        let expected_result = Some(Ok(Some("Id=Corbett (\"CTSI\");".to_owned())));

        let result = reader
            .next()
            .map(|row| row.map(|row| row.get(1).map(str::to_owned)));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_unexpected_field_count_when_the_quoted_fields_give_another_count() {
        // `"A\tB"` reads as one quoted field, so the row has 2 fields. The split at each tab would
        // give 3.
        let content = b"dimhash\tsegments\tsegt\n0x01\t\"A\tB\"\n";
        let archive = open(&sample_with_dim(content));
        let mut reader = archive
            .table(NotesTable::Dim)
            .expect("Given a valid header, the start of the read should always succeed");

        let expected_result = Some(TableReadError::UnexpectedFieldCount {
            table: NotesTable::Dim,
            line: 2,
            expected: 3,
            actual: 2,
        });

        let result = reader.find_map(Result::err);

        assert_eq!(result, expected_result);
    }

    fn sample_with_txt(rows: &str) -> NotesZipBuilder {
        let mut builder = NotesZipBuilder::sample();
        builder.member_mut("txt.tsv").content = format!("{TXT_HEADER}\n{rows}").into_bytes();
        builder
    }

    #[test]
    fn should_join_the_extra_fields_into_value_when_a_txt_value_holds_unquoted_tabs() {
        // Models the row of `2015q3`, line 51,013: a `value` with raw tabs and no quotes.
        let archive = open(&sample_with_txt(
            "0001104659-15-053836\tAmendmentDescription\tdei/2014\t20141231\t4\t0\ten-US\t32767\t0.01\t0.0\t0x00000000\t0\t\t0\t30\t30\t\t0\tDuration_1\tFirst part.\tSecond part.\tThird\n",
        ));
        let mut reader = archive
            .table(NotesTable::Txt)
            .expect("Given the sample txt.tsv header, the start of the read should always succeed");

        let expected_result = Some(Some("First part.\tSecond part.\tThird".to_owned()));

        let result = reader
            .next()
            .map(|row| row.ok().and_then(|row| row.get(19).map(str::to_owned)));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_join_the_extra_fields_into_value_when_a_txt_row_also_holds_a_quoted_footnote_with_a_tab()
     {
        let rows = "0x\tTag\tv\t20141231\t4\t0\ten-US\t32767\t0\t0\t0x0\t0\t\t0\t3\t3\t\"Note\ta\"\t6\tc\tFirst\tSecond\n";
        let archive = open(&sample_with_txt(rows));
        let mut reader = archive
            .table(NotesTable::Txt)
            .expect("Given the sample txt.tsv header, the start of the read should always succeed");

        let expected_result = Some(Ok(Some("First\tSecond".to_owned())));

        let result = reader
            .next()
            .map(|row| row.map(|row| row.get(19).map(str::to_owned)));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_unexpected_field_count_when_the_quoted_fields_of_a_txt_row_give_fewer_fields()
     {
        // The quoted pair `"a\tb"` gives 19 fields. The split at each tab gives 20, with `footlen`
        // and `context` in place.
        let rows = "0x\tTag\tv\t20141231\t4\t0\ten-US\t32767\t0\t0\t0x0\t0\t\"a\tb\"\t3\t3\tNote\t6\tc\tx\n";
        let archive = open(&sample_with_txt(rows));
        let mut reader = archive
            .table(NotesTable::Txt)
            .expect("Given the sample txt.tsv header, the start of the read should always succeed");

        let expected_result = Some(TableReadError::UnexpectedFieldCount {
            table: NotesTable::Txt,
            line: 2,
            expected: 20,
            actual: 19,
        });

        let result = reader.find_map(Result::err);

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_keep_the_field_count_of_the_header_when_a_txt_value_holds_unquoted_tabs() {
        let archive = open(&sample_with_txt(
            "0x\tTag\tv\t20141231\t4\t0\ten-US\t32767\t0\t0\t0x0\t0\t\t0\t3\t3\t\t0\tc\ta\tb\n",
        ));
        let mut reader = archive
            .table(NotesTable::Txt)
            .expect("Given the sample txt.tsv header, the start of the read should always succeed");

        let expected_result = Some(Ok(20));

        let result = reader.next().map(|row| row.map(|row| row.len()));

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_unexpected_field_count_when_a_txt_footnote_holds_an_unquoted_tab() {
        let rows = "0x\tTag\tv\t20141231\t4\t0\ten-US\t32767\t0\t0\t0x0\t0\t\t0\t3\t3\tNote a\tnote b\t12\tc\tvalue\n";
        let archive = open(&sample_with_txt(rows));
        let mut reader = archive
            .table(NotesTable::Txt)
            .expect("Given the sample txt.tsv header, the start of the read should always succeed");

        let expected_result = Some(Err(TableReadError::UnexpectedFieldCount {
            table: NotesTable::Txt,
            line: 2,
            expected: 20,
            actual: 21,
        }));

        let result = reader.next();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_unexpected_field_count_when_a_txt_footnote_holds_an_unquoted_tab_before_digits()
     {
        let rows = "0x\tTag\tv\t20141231\t4\t0\ten-US\t32767\t0\t0\t0x0\t0\t\t0\t3\t3\tNote a\t12\t11\tc\tvalue\n";
        let archive = open(&sample_with_txt(rows));
        let mut reader = archive
            .table(NotesTable::Txt)
            .expect("Given the sample txt.tsv header, the start of the read should always succeed");

        let expected_result = Some(Err(TableReadError::UnexpectedFieldCount {
            table: NotesTable::Txt,
            line: 2,
            expected: 20,
            actual: 21,
        }));

        let result = reader.next();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_unexpected_field_count_when_a_txt_row_has_fewer_fields_than_the_header() {
        let archive = open(&sample_with_txt("0x\tTag\tv\n"));
        let mut reader = archive
            .table(NotesTable::Txt)
            .expect("Given the sample txt.tsv header, the start of the read should always succeed");

        let expected_result = Some(Err(TableReadError::UnexpectedFieldCount {
            table: NotesTable::Txt,
            line: 2,
            expected: 20,
            actual: 3,
        }));

        let result = reader.next();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_invalid_member_checksum_after_the_last_row_when_the_crc_differs() {
        let mut builder = NotesZipBuilder::sample();
        builder.member_mut("dim.tsv").crc32 = Some(0x0000_0001);
        let archive = open(&builder);
        let reader = archive
            .table(NotesTable::Dim)
            .expect("Given the sample dim.tsv, its header should always match");

        let expected_result = Some(Err(TableReadError::InvalidMemberChecksum {
            table: NotesTable::Dim,
            expected: 0x0000_0001,
            actual: 0xc081_79a8,
        }));

        let result = reader.last();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_invalid_member_size_when_the_member_unzips_to_fewer_bytes() {
        let mut builder = NotesZipBuilder::sample();
        builder.member_mut("dim.tsv").unzipped_size = Some(70);
        let archive = open(&builder);
        let reader = archive
            .table(NotesTable::Dim)
            .expect("Given the sample dim.tsv, its header should always match");

        let expected_result = Some(Err(TableReadError::InvalidMemberSize {
            table: NotesTable::Dim,
            expected: 70,
            actual: 61,
        }));

        let result = reader.last();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_return_no_cut_row_when_the_cut_falls_inside_the_last_field_of_a_row() {
        let rows = (0..1_000_u32).fold(String::new(), |mut rows, hash| {
            writeln!(rows, "0x{hash:08x}\t\t0")
                .expect("Given a String, a write should always succeed");
            rows
        });
        let content = format!("dimhash\tsegments\tsegt\n{rows}");
        let mut builder = sample_with_dim(content.as_bytes());
        // 14,022 bytes. The stream stops one byte after the size 14,019, so the last row ends
        // `\t\t` and its last field reads empty.
        builder.member_mut("dim.tsv").unzipped_size = Some(14_019);
        let archive = open(&builder);
        let reader = archive.table(NotesTable::Dim).expect(
            "Given a header in the first 8 KiB, the start of the read should always succeed",
        );

        let expected_result = vec![Err(TableReadError::InvalidMemberSize {
            table: NotesTable::Dim,
            expected: 14_019,
            actual: 14_020,
        })];

        let result: Vec<Result<TableRow, TableReadError>> = reader
            .filter(|item| !matches!(item, Ok(row) if row.get(2) == Some("0")))
            .collect();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_invalid_member_size_when_the_cut_falls_inside_the_header() {
        let mut builder = NotesZipBuilder::sample();
        builder.member_mut("dim.tsv").unzipped_size = Some(5);
        let archive = open(&builder);

        let expected_result = Some(TableReadError::InvalidMemberSize {
            table: NotesTable::Dim,
            expected: 5,
            actual: 6,
        });

        let result = archive.table(NotesTable::Dim).err();

        assert_eq!(result, expected_result);
    }

    #[test]
    fn should_fail_with_failed_table_read_when_the_deflate_stream_is_damaged() {
        let mut builder = NotesZipBuilder::sample();
        builder.member_mut("dim.tsv").data = Some(vec![0xff; 16]);
        let archive = open(&builder);

        let result = archive.table(NotesTable::Dim).err();

        // The reason is the text of `flate2`, which the test leaves out.
        assert!(matches!(
            result,
            Some(TableReadError::FailedTableRead {
                table: NotesTable::Dim,
                ..
            })
        ));
    }

    #[test]
    fn should_read_every_row_of_the_fixture_filing() {
        let members = fixture_filing_members();
        let archive = open(&NotesZipBuilder::with_members(members));
        let read_tables = [
            NotesTable::Sub,
            NotesTable::Num,
            NotesTable::Txt,
            NotesTable::Dim,
            NotesTable::Tag,
        ];

        let expected_result = Ok(vec![
            (NotesTable::Sub, 1),
            (NotesTable::Num, 603),
            (NotesTable::Txt, 75),
            (NotesTable::Dim, 38),
            (NotesTable::Tag, 178),
        ]);

        let result: Result<Vec<(NotesTable, usize)>, TableReadError> = read_tables
            .into_iter()
            .map(|table| {
                let rows = archive.table(table)?.collect::<Result<Vec<_>, _>>()?;
                Ok((table, rows.len()))
            })
            .collect();

        assert_eq!(result, expected_result);
    }
}

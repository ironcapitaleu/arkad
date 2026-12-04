# ADR 0065: `zip`, `flate2`, and `csv` for the Notes Files

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project owner on 2026-11-28 ([STA-566 comment `dfd39b27`](https://linear.app/state-machine/issue/STA-566#comment-dfd39b27), accessed 2026-11-28). Amendment 1 accepted by the project owner on 2026-12-04 in the session chat, recorded in the PR ([#840](https://github.com/ironcapitaleu/arkad/pull/840), accessed 2026-12-04). Amendment 2 accepted by the project owner on 2026-12-04 ([STA-686 comment `0e21e8eb`](https://linear.app/state-machine/issue/STA-686#comment-0e21e8eb), accessed 2026-12-04) |
| Date | 2026-11-28 |
| Deciders | The project owner |
| Ticket | [STA-566](https://linear.app/state-machine/issue/STA-566), accessed 2026-11-28 |

## Context

The Notes reader of the transform opens one stored Notes file and reads its tables. A Notes file
is a ZIP of eight tab-separated tables, a readme, and a metadata member. The reader runs two layers
of checks on it:

- **Layer 2, the container:** the ZIP signature, the ZIP index, the eight tables and one metadata
  member, deflate for every member, no path separator in a member name, and two size limits.
- **Layer 3, the table format:** UTF-8, fields split on tabs with quotes, a header equal to the
  columns of the metadata member, one field count per table, and the CRC-32 of each member.

The fields of a table follow the CSVW default dialect: a tab between fields, and `"` around a field
that holds a tab. Two rows of `dim.tsv` in `2024q1` hold such a field. A split on every tab reads
them with 4 fields instead of 3.

`sec` had no ZIP crate and no TSV crate. The choice binds the Notes reader of STA-566, the stream
split of STA-573, and the bucket split of STA-577. The bucket split reads `num.tsv` and `txt.tsv`
on two threads at the same time.

Terms:

- **Raw read:** a read of the zipped bytes of a member, as the ZIP stores them, without unzipping.
- **Size limit:** at most 16 GB unzipped per file, and at most 50 times the zipped size per member.

## Decision

1. **`zip` reads only the ZIP index.** `sec` depends on `zip` 9.4 with no default features, and
   with the feature `deflate-flate2` for the name of the deflate method. A raw read gives the
   offset and the zipped size of each member.
2. **`flate2` unzips each member.** The reader wraps the zipped bytes of one member in a
   `DeflateDecoder`. It counts the unzipped bytes and computes their CRC-32 with `flate2::Crc`. It
   stops one byte after the unzipped size of the ZIP index, so a member cannot unzip past its size
   limit.
3. **`csv` reads the fields.** The reader sets a tab as the delimiter, `"` as the quote, no header
   row, and a fixed field count. `csv` checks UTF-8 and the field count of each row.
4. **No type of `zip` or `csv` crosses the public interface of the reader.** The errors hold the
   text of a crate error, and a row is a type of `sec`.

## Amendment 1: A Quote Is Text Unless It Quotes the Whole Field

Date: 2026-12-04. Ticket: [STA-686](https://linear.app/state-machine/issue/STA-686), accessed
2026-12-04.

### Reason

Execution `transform-notes-work-z829d` of `silver-backfill` ran on the full history of 80 Notes
files on 2026-12-03. By 00:32 UTC, nine units had failed with `UnexpectedFieldCount` in `tag.tsv`:
2014q1, 2015q1, 2016q1, 2017q1, 2018q1, 2018q2, 2019q2, 2020q1, and 2020q2. The files use two forms
of quotes. Measured on 2026-12-04:

| File | Form | Example |
| ---- | ---- | ------- |
| 2024q1 | Each field with a `"` or a tab is in quotes, and each `"` inside is doubled | `"Information pertaining to the revolving line of credit loan agreement (the ""A-1 Line of Credit"") …"` in `tag.tsv` |
| 2015q1, 2020q1 | A `"` is text as the filer wrote it | `" Funds Receivable Held For The Benefit Of Members [Table Text Block]` in `tag.tsv` of 2015q1, line 464,198, with no closing `"` |

With `"` as the quote, `csv` reads this field of 2015q1 to the next `"`, past the tabs and the end
of the row. In 2015q1 and 2020q1, a split on every tab reads every row of all eight tables with the
expected field count.

### Decision

1. **`csv` splits each line at each tab.** The reader sets a tab as the delimiter, no quote, no
   header row, and no fixed field count. `csv` checks UTF-8.
2. **`sec` reads a quoted field.** A field is quoted if it starts with `"`, doubles each `"` inside,
   and ends with a `"` before the next tab or the end of the line. The reader takes the text
   between the quotes, with each `""` as one `"`. Any other field is text as written.
3. **The reader checks the field count.** If the quoted fields give another count than the header,
   the reader takes the split at each tab if that count matches. If a row of `txt.tsv` has more
   fields, the reader joins the extra fields into `value`. It tries the quoted fields first. If
   `footlen` or `context` then moves, it tries the split at each tab.

### Consequences

- `sec` keeps a parser of quoted fields of about 40 lines, with its own tests.
- 2024q1 reads to the same rows as with `"` as the quote of `csv`: 0 differences in all eight
  tables, measured on 2026-12-04.
- All 80 Notes files of the raw store of development read every row of all eight tables without
  an error, measured on 2026-12-04.
- In the same 80 files, no row takes the split at each tab after its quoted fields give another
  count. The rule keeps this split for old files with a stray `"`. In a file with quoted fields,
  the split can read a row that is missing a field as a row with stray `"`, with no error.
- In the same 80 files, 162 rows of `txt.tsv` join extra fields into `value`: 45 rows after the
  quoted fields are read, and 117 rows after the split at each tab. All 162 rows are in files from
  2009q2 to 2016q1.
- A field of an old file that is wrapped in `"` with no `"` inside, such as `"CNA"`, loses its
  quotes, as with `"` as the quote of `csv`.
- The rule needs no field to hold a newline. In 2015q1, 2020q1, and 2024q1, no field does.

## Amendment 2: A Row Whose Quoted Fields Give Another Count Fails

Date: 2026-12-04. Ticket: [STA-686](https://linear.app/state-machine/issue/STA-686), accessed
2026-12-04.

### Reason

Rule 3 of Amendment 1 lets the reader take the split at each tab if the quoted fields give another
count than the header. In the 80 Notes files of the raw store of development, no row takes this
split, measured on 2026-12-04. The split can read a row that is missing a field as a row with a
stray `"`, with no error.

### Decision

1. **A row whose quoted fields give another count than the header fails** with
   `UnexpectedFieldCount`. The reader no longer takes the split at each tab for such a row.
2. **`txt.tsv` keeps both sources of its join.** It joins the extra fields of the quoted fields
   into `value` first, then those of the split at each tab. 117 rows of the 80 files need the
   split at each tab.

### Consequences

- The 80 Notes files read the same rows as with Amendment 1.
- A future file with a stray `"` pair that encloses a tab fails the unit instead of reading the
  row. The error names the table, the line, and both counts.

## Options Considered

Measured on 2026-11-28 on `79f7276`, with `zip` 9.4.1, `flate2` 1.1.11, and `csv` 1.4.0.

| Option | New packages in `Cargo.lock` | Two tables at once | Own CRC-32 and size errors | Quote-aware reader |
| ------ | ---------------------------- | ------------------ | -------------------------- | ------------------ |
| **A (chosen): `zip` index, `flate2`, `csv`** | 2: `csv`, `csv-core` | Yes: each reader holds its own slice of the bytes | Yes | From `csv` |
| B: `zip` index, `flate2`, a reader written in `sec` | 0 | Yes | Yes | About 80 lines of code and their tests in `sec` |
| C: `zip` unzips, `csv` reads | 2 | No: `ZipArchive::by_index` borrows the archive as `&mut` | No: one `io::Error` with the text `Invalid checksum` | From `csv` |

- `zip` 9.4.1 was already in `Cargo.lock`, through the build dependency `utoipa-swagger-ui` of
  `api`. `flate2` was already a dependency of `sec`, behind the feature `test-fixtures`.
- `cargo tree -i openssl-sys --workspace` finds no package with option A. All three crates are
  pure Rust.
- A wins over B: `csv` is a reader with many users, and `sec` keeps no parser of its own to test.
- A wins over C: each table reader is independent of the archive, so two threads can read two
  tables. Each check fails with its own error, which names the table and both values.

## Consequences

- A table reader checks the CRC-32 and the size after its last row. A caller that stops early
  does not learn whether the member is intact.
- `csv` reads a quoted field with a newline, and a line that ends with CRLF, without an error. The
  Notes files hold neither, as measured on `2024q1`. Layer 3 does not check them.
- A move to another TSV crate changes only the table reader of `sec`, because no `csv` type is
  public.

## Open Questions

- If a Notes file uses another compression method than deflate, layer 2 fails the file. A new
  method reopens decision 2.

## Sources

- `zip` 9.4.1, `src/read/zip_archive.rs`: `by_index` and `by_index_raw` take `&mut self`.
- `zip` 9.4.1, `src/crc32.rs`: the CRC-32 error is `io::Error::new(io::ErrorKind::InvalidData,
  "Invalid checksum")`.
- `git diff 79f7276 -- Cargo.lock` on 2026-11-28: the packages `csv` 1.4.0 and `csv-core` 0.1.13
  are new.
- `cargo tree -i zip --workspace --target all -e all` on 2026-11-28: `zip` 9.4.1 comes through
  `utoipa-swagger-ui`.

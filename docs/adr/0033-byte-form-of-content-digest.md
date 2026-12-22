# ADR 0033: The Byte Form of `content_digest` Prints Each Value as Text With a Length Prefix

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project owner on 2026-11-21 ([STA-463 comment `5fa1a8f7`](https://linear.app/state-machine/issue/STA-463#comment-5fa1a8f7)). The project owner accepted [Amendment 1](#amendment-1-the-cost-of-the-print-and-the-hash) on 2026-11-21 ([STA-552 comment `c186ca1d`](https://linear.app/state-machine/issue/STA-552#comment-c186ca1d)). [Amendment 2](#amendment-2-a-schema-change-before-the-first-release-keeps-version-1): Accepted by the project owner on 2026-11-29 ([STA-621 comment `b25c5db5`](https://linear.app/state-machine/issue/STA-621#comment-b25c5db5), accessed 2026-11-29) |
| Date | 2026-11-16 |
| Deciders | The project owner |
| Ticket | [STA-463](https://linear.app/state-machine/issue/STA-463/design-silver-writer-and-transform-job-plan) |

## Context

Each `unit_manifests` row holds a `content_digest`. Integrity check 4 runs the transform again on the
same input with the same `transform_version`, and compares the digests. Silver stores the digest of
every unit for good, so a change of the byte form makes every stored digest unequal to a new one.

The silver contract fixes the frame:

- A digest group is one filing, or the entity or the taxonomy release for rows without a filing.
- A digest group hash is the SHA-256 over the rows of the group, sorted by the row key.
- `content_digest` is the SHA-256 over the group IDs and group hashes, sorted by group ID.
- Each row enters in a fixed byte form, without `execution_id`, `loaded_at`, and `computed_at`.
- The transform code prints the values, not the Arrow crate, so an Arrow upgrade keeps the digest.

The owner decided on 2026-11-08 that the digest does not depend on the split or the parts. The
prototype gave five digests for the same 8,634,541 rows of `2024q1`, one per split and bucket count
(Linear document "STA-424 Findings: Silver Parquet Layer and Polars for the Transform Step",
section 8, finding 3).

The column `quarters` changed from `uint8` to `uint16` on 2026-11-08, after `qtrs` reached 4,007 in
`2024q1` (same document, finding 1). A column type can change again.

This ADR fixes the byte form of one value, one row, and the frame around them.

## Decision

1. **Every value starts with a marker byte:** `0x00` for null, `0x01` for a value. A null has no
   more bytes.
2. **A scalar prints as UTF-8 text, then enters as a 4-byte big-endian length and the text.**

   | Arrow type | Text | Example |
   | ---------- | ---- | ------- |
   | `utf8` | The string as stored | `us-gaap` |
   | `bool` | `true` or `false` | `true` |
   | Every integer type | Base 10, no leading zero, `-` before a negative value | `4007` |
   | `decimal128` | Base 10, no leading zero before the point, `0` before the point if the integer part is zero. A `.` and the fraction only if the fraction is not zero, with no trailing zero. No `-0` | `-0.25`, `1234.5`, `100` |
   | `date32` | `YYYY-MM-DD` | `2026-11-06` |
   | `timestamp[ms, UTC]` | `YYYY-MM-DDTHH:MM:SS.mmmZ` | `2026-11-06T13:05:00.000Z` |

3. **A list enters as its marker, a 4-byte big-endian element count, and each element** in its own
   byte form.
4. **A struct enters as its marker, a 4-byte big-endian field count, and each field** in the order
   of the schema.
5. **A row is its columns in the order of the schema of its dataset,** without `execution_id`,
   `loaded_at`, and `computed_at`.
6. **Rows of a group sort by the bytes of their row key**, and then by the bytes of the whole row.
   The group hash is the SHA-256 over the sorted rows, one after the other.
7. **A group ID is the byte form of its key columns,** for example `filing_id`, or
   `entity_scheme` then `entity_id`. Groups sort by these bytes.
   `content_digest` is the SHA-256 over each group ID followed by its 32 hash bytes, printed as 64
   lowercase hex characters. A unit with no rows has the SHA-256 of no bytes.
8. **A golden test pins the form to `transform_version`.** It holds one fixture unit per dataset
   and the expected digest for each `transform_version`. If the digest of the fixtures changes and
   the version does not, the test fails.

## Amendment 1: The Cost of the Print and the Hash

> **Proposed on 2026-11-21, accepted by the project owner on 2026-11-21.** It answers the open question on cost. It keeps the byte form.

### Why

"Consequences" says the cost of the print is not measured, and "Open Questions" asks for it on
`2024q1`. The code of the digest measured it on 2026-11-21
([ironcapitaleu/arkad#631](https://github.com/ironcapitaleu/arkad/pull/631)):

- Input: `num.tsv` of `2024q1_notes.zip`, 9,101,360 rows in 7,573 filings. Each row has 14
  columns: 7 `utf8`, 1 `date32`, 3 integers, and 3 `decimal128`.
- The print, the sort, and the hash of all rows took 10.3 s to 12.8 s in 3 runs, median 10.9 s.
  That is about 1.2 µs per row. The print alone took 7.6 s to 8.4 s.
- The byte form of the rows and the row keys was 3.0 GB. All 3 runs gave one digest.
- A path that prints the digits of a `decimal128` through `u128` instead of a big integer saved
  about 3 %.
- Machine: a cloud container, Intel Xeon at 2.10 GHz, 4 vCPU, x86-64 Linux, release build, one
  thread.

### Decision

1. The cost is about 11 s per largest Notes file, on one thread. The target of 15 minutes per Notes
   file holds it. The byte form stays as it is.
2. The print of a decimal stays on the plain path. A faster path needs a measurement that saves more
   than 3 %.

### Consequences

- The open question on cost is closed.
- A change of the row count of a Notes file by a factor of 10 needs a new measurement.

## Amendment 2: A Schema Change Before the First Release Keeps Version 1

> **Proposed on 2026-11-29, accepted by the project owner on 2026-11-29.** It narrows the fourth item of "Consequences" until the first
> release. It keeps the byte form.

### Why

"Consequences" says a new column comes with a new `schema_version`, and so with a new
`transform_version`. The two versions protect stored units: a reader of an old unit needs its
schema, and a rebuild of an old unit needs its digest. Before the first release, silver stores no
unit that a reader or a rebuild needs. A new version then adds a schema and a read path that no
file uses.

The case: `findings` adds a nullable `period_start` to the struct of `periods`
([STA-621](https://linear.app/state-machine/issue/STA-621), accessed 2026-11-29). Each row with a
period gets other digest bytes.

### Decision

Before the first release, a change of the schema of a dataset keeps its `schema_version` and
`TRANSFORM_VERSION` at 1. The change replaces the schema of version 1 and its snapshot. The row
type keeps no read path for the old schema. A change of a print rule, the sort order, or the frame
still needs a new `transform_version`, as decision 8 says.

### Consequences

- From the first release on, the fourth item of "Consequences" holds again.
- A unit written before the first release does not read with the schema of a later build. Delete
  such units before the first release.
- The amendment does not say when the first release is. The project owner names it.

## Amendment 3: A New Dataset Keeps `TRANSFORM_VERSION`

| Field | Value |
| ----- | ----- |
| Date | 2026-12-22 |
| Decided by | The agent of STA-875 |
| Ticket | ([STA-875](https://linear.app/state-machine/issue/STA-875), accessed 2026-12-22) |

### Why

The transform task writes the new dataset `filing_templates` next to five existing datasets. No
decision above says whether a new dataset needs a new `transform_version`.
[ADR 0029](0029-segment-values-keep-their-dimensions.md), Amendment 3, kept the version for
`member_labels`. This amendment makes that a rule for each new dataset.

- The new dataset changes no row and no byte form of the five others, so their digests stay equal.
- The writer skips a unit per dataset, if the current unit has the same `input_digest` and
  `transform_version`. A new dataset has no current unit, so a rerun writes it.
  A test of the transform unit writer shows this for `filing_templates`.
- A new version makes a full replay write the units of all six datasets again, five of them with
  the same rows.

### Decision

A new dataset does not change `TRANSFORM_VERSION`. If the inputs and the version of a unit key are
unchanged, a rerun writes only its unit of the new dataset.

### Consequences

- The `transform_version` of a unit does not show whether its unit key has a unit of the new
  dataset. A reader finds this in `unit_manifests`.
- If the inputs or the version of a unit key changed, a rerun writes its units of all datasets. A
  filing day has new inputs after a new fetch of a `submissions` file that it used.
- The daily run lists the filing days of its window again, so it writes their units of the new
  dataset. A filing day outside the window gets its unit only from a replay. So does each Notes
  file.
- The amendment does not cover a new column, or a new row in an existing dataset.

## Options Considered

Compared on 2026-11-16, on the facts in "Context".

| Option | Arrow upgrade | Wider column type | Two values with one byte form |
| ------ | ------------- | ----------------- | ----------------------------- |
| **A (chosen). Text per value, length prefix, marker byte** | No change | No change | None. The length and the marker frame each value |
| B. Fixed-width binary per Arrow type, little-endian | No change | New digest | None |
| C. The Arrow IPC bytes of the rows | New digest if the IPC layout changes | New digest | None |
| D. One JSON line per row through `serde_json` | No change | No change | The number text depends on `serde_json` and on its `arbitrary_precision` feature, which `xbrl` turns on |

- A keeps the digest when a column widens, as `quarters` did, and when the scale of a decimal
  changes, because the text has no trailing zero.
- B gives a new digest for every unit of a dataset when one integer column widens.
- C breaks the rule of the contract that the Arrow crate prints no value.
- D leaves the print of numbers and the escape of strings to a crate.

## Consequences

- The same rows give the same digest across splits, parts, Arrow releases, and integer widths.
- A change of the column order or of a print rule changes every digest. It needs a new
  `transform_version`, and the golden test enforces this.
- A new column changes every digest of its dataset. It comes with a new `schema_version`, and so
  with a new `transform_version`.
- The writer prints each value once more for the digest. The cost is not measured.

## Open Questions

- The cost of the print and the hash per Notes file. The feature of the digest measures it on
  `2024q1`.

## Sources

- Linear document "STA-424 Findings: Silver Parquet Layer and Polars for the Transform Step",
  2026-11-08, section 8, findings 1 and 3, and the decisions of the owner of 2026-11-08 in it.
- Linear document "Silver Prototype Findings", 2026-11-09, "Notes for the Silver Writer": the
  `arbitrary_precision` feature of `serde_json`.
- [STA-425](https://linear.app/state-machine/issue/STA-425): the silver contract of
  `content_digest`, read on 2026-11-16.
- [STA-463](https://linear.app/state-machine/issue/STA-463/design-silver-writer-and-transform-job-plan),
  Definition of Done item "The byte form of `content_digest`", read on 2026-11-16.

# ADR 0072: A Filing Day Unit Reads Its Day Twice

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project owner on 2026-11-29 ([STA-635 comment `8f28c5ec`](https://linear.app/state-machine/issue/STA-635#comment-8f28c5ec), accessed 2026-11-29) |
| Date | 2026-11-29 |
| Deciders | The project owner |
| Ticket | Follow-up of [STA-635](https://linear.app/state-machine/issue/STA-635), accessed 2026-11-29 |

## Context

A transform task writes one unit key in four datasets through `UnitWriter`. Rule 1 of a write
computes `input_digest` from the inputs of the unit at `UnitWriter::start`. The first 16 hex
characters of the digest name the folder of each part. Rule 2 skips the unit at the same call, if
the current unit of the key has the same digest and `transform_version`.

The filing day reader `read_filing_day` streams one `InstanceFilingInput` per filing to a channel.
It hands the inputs of the unit, the key and the SHA-256 of each instance and each `submissions`
file, in its end value `FilingDayEnd`, after the last filing. So the inputs arrive after the rows
that the writer must already have placed in parts.

Each run of `transform-daily` takes the filed dates of the window of `daily_filings`, the last four
days ("Where Units Come From" in `sec/design/pipeline/silver_writer_and_jobs.md`). A day that
gained no filing since the last run skips by rule 2. So most units of a run skip. A day unit holds
about 10 MB of Parquet (measured in that design: 10.2 MB for 167 filings). The size of the raw
documents of a day is not measured.

## Decision

1. **A filing day unit reads its day twice.** The first read runs `read_filing_day` alone, drops
   every filing, and takes the inputs from `FilingDayEnd`. The writer then starts with these
   inputs. If the day skips by rule 2, the unit ends without a parse.
2. **The second read runs the reader, the filing workers, and the writer.** It compares the inputs
   of its `FilingDayEnd` with the inputs of the first read. If they differ, the unit fails, and a
   later run writes the day again.

## Options Considered

| Option | Reads of the raw documents | Parse of a day that skips | Memory | Code paths that list the inputs |
| ------ | -------------------------- | ------------------------- | ------ | ------------------------------- |
| **A (chosen): two reads** | Two per day that does not skip, one per day that skips | None | One filing per channel slot | One, `read_filing_day` |
| B: keep the rows of the day until the reader ends | One | Every filing | The rows of a whole day | One |
| C: a second function that reads only the daily index and the metadata of each document | One, plus the metadata | None | Small | Two, which must stay in step |

- A parses nothing for a day that skips, the common case, and keeps one reader as the only source
  of the inputs. It reads the raw documents of a written day twice.
- B reads once, but parses every filing of a day that then skips, and holds the rows of the whole
  day in memory.
- C reads the least, but a second listing of the inputs can drift from what the reader reads.

## Consequences

- `sec::jobs::transform::read_filing_day_inputs` runs the first read. `FilingDayUnitWork` runs both
  reads and the comparison.
- A filing that arrives between the two reads fails the unit with `UnexpectedInputChange`. The
  carry-over of the plan runs the unit again in the next run.
- The inputs of a day unit name no requested URL and no time of storage, because `InputDocument`
  holds only a key and a SHA-256.

## Open Questions

- The cost of the second read is not measured. If it matters, option C can replace the first read.

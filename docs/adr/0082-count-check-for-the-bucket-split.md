# ADR 0082: The Bucket Split Checks Its Filing Count at the End

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project owner on 2026-12-01 ([STA-577 comment `f9b06e33`](https://linear.app/state-machine/issue/STA-577#comment-f9b06e33), accessed 2026-12-01). Amendment 1 accepted by the project owner on 2026-12-04 ([STA-723 comment `0f529e14`](https://linear.app/state-machine/issue/STA-723#comment-0f529e14), accessed 2026-12-04) |
| Date | 2026-12-01 |
| Deciders | The project owner |
| Ticket | [STA-577](https://linear.app/state-machine/issue/STA-577), accessed 2026-12-01 |

## Context

A Notes unit whose `num.tsv` or `txt.tsv` is not sorted by `adsh` falls back to the bucket split.
The reader runs K passes. Pass `p` keeps the rows whose `adsh` has the bucket `p`, and sends one
filing at a time to a channel. N filing workers take the filings from the channel, and send each
outcome to one writer. The writer writes Parquet parts. It writes a part when the rows it holds
reach 256 MB (`PART_FLUSH_BYTES`), so it never holds a whole Notes file.

The design of the split asked for one more message: at the end of each pass, the reader sends the
count of filings of the pass, and the writer writes the part of the bucket once it has received
that many outcomes. The design had two goals for that message: a part per bucket, and a check that
every filing of a pass reached the writer.

The N workers finish their filings in any order. A worker can still hold a filing of pass `p` while
another worker sends an outcome of pass `p + 1`. The outcome carries the split of its filing, but
not its pass. So the writer cannot tell where a pass ends.

## Decision

1. **The reader counts the filings of each pass, and returns the counts after the last pass.** The
   counts go in `pass_filings` of the end value of the bucket split. No count travels on a channel.
2. **The writer checks the sum.** After the last outcome, the task runner compares the filings that
   the writer took, written and rejected, with the filings that the reader sent. If the two
   differ, the unit fails.
3. **The writer writes parts by size in both splits.** It writes a part per about 256 MB of rows,
   in the stream split and in the bucket split. A part can hold the filings of two passes.

## Amendment 1: A Part per About 64 MB of Rows

Date: 2026-12-04. Ticket: [STA-723](https://linear.app/state-machine/issue/STA-723), accessed
2026-12-04.

### Reason

A transform task runs one unit writer per dataset: `as_is_facts`, `filings`, `candidates`, and
`findings`. Each writer holds up to `PART_FLUSH_BYTES` of rows, so the 4 writers of a Notes task
held about 1.1 GiB at the peak. The memory of a task sets how many tasks fit in the Cloud Run quota
of 40 GiB.

Measured on 2026-12-04 in a cloud container, x86-64 Linux, 2 of 4 CPU (`taskset`), the binary
`transform` of `main` at `65c781e` with mimalloc, local disk. The flush size came from a scratch
build only:

| Unit | Split | Flush at 256 MB | Flush at 64 MB |
| ---- | ----- | --------------- | -------------- |
| 2021q1, 850 MB zipped | Bucket | 248 s, 3.47 GiB, 255 MiB of output | 250 s, 2.65 GiB, 261 MiB of output |
| 2025q1, 663 MB zipped | Stream | 154 s, 2.79 GiB, 268 MiB of output | 149 s, 1.93 GiB, 273 MiB of output |

Both sizes wrote the same row counts.

### Decision

1. **The writer writes a part per about 64 MB of rows**, in both splits. Decision 3 stays
   otherwise: parts follow the size of the rows, and a part can hold the filings of two passes.

### Consequences

- The peak memory of a large Notes task drops by about 0.8 GiB, with no change in time.
- A unit writes about 4 times as many Parquet files, and 2% more bytes.
- The writers of `transform-daily` and `series` use the same constant, so their parts get smaller
  too. Their memory and time are not measured.
- A series task reads every part of its `candidates`, `filings`, `findings`, and
  `standardized_facts` units whole, and records one input per part. For a unit past 64 MB, it
  sends about 4 times as many reads for the same bytes, and its list of inputs grows about 4
  times. Its time is not measured.
- The peak memory of the writer stays at about one part, now 64 MB of rows, in both splits.

## Options Considered

| Option | A part per bucket | Check of every filing | Messages and state |
| ------ | ----------------- | --------------------- | ------------------ |
| **A. Count at the end, parts by size (chosen)** | No | Yes, for the whole unit | None on a channel |
| B. End-of-pass message, flush at the running total | No: outcomes of two passes mix before the total is reached | Yes, for the whole unit | One message per pass, and a running total in the writer |
| C. End-of-pass message, and the pass in each outcome | Yes | Yes, per pass | One message per pass, the pass in each outcome, and the rows of K passes held apart in the writer |

- A gives the same check as B, with no message and no state in the writer.
- B does not give a part per bucket, because the workers finish out of order. So its message buys
  nothing over A.
- C gives a part per bucket. The writer then holds the rows of each open pass apart, and up to
  2 × N filings can belong to the next pass. No reader of silver depends on a part per bucket:
  `content_digest` does not depend on the parts, and the rows of each part are sorted.

## Consequences

- The reader needs no channel to the writer for counts. The restart message is the only message
  of the reader to the writer.
- A lost or doubled filing fails the unit with `UnexpectedFilingCount`. The check covers the unit,
  not each pass, so the error does not name the pass.
- A part of the bucket split can hold filings of two passes. The number of parts depends on the
  size of the rows, as in the stream split.
- The peak memory of the writer stays at about one part, 256 MB of rows, in both splits.

## Open Questions

- If a reader of silver needs a part per bucket, this decision reopens. Option C then applies.

## Sources

- The answer of the project owner to the question "The design says the writer flushes a part per
  bucket when it has received the end-of-pass count. Workers finish out of order, so pass
  boundaries blur at the writer. Which shape?": "Count as a check", in the session of 2026-12-01.
- `PART_FLUSH_BYTES = 256_000_000` in `sec/src/lib/datasets/unit_writer/constants.rs` at commit
  `e976a3a2f38da18d5a571d6d91c6a7abba0f3d8b`.
- Amendment 1: the local runs of 2026-12-04 above, sampled every 0.5 s from `/proc/<pid>/status`
  (`VmRSS`).
  [Linear document "STA-690 Findings: Memory and Time of the Notes Silver Job"](https://linear.app/state-machine/document/sta-690-findings-memory-and-time-of-the-notes-silver-job-957f873f73f2)
  (accessed 2026-12-04) holds the profile.
- The channels of 2 × N filings: `let capacity = 2 * workers.get();` in
  `sec/src/lib/jobs/transform/notes_pipeline/mod.rs` at commit
  `e976a3a2f38da18d5a571d6d91c6a7abba0f3d8b`.
- The sorted rows of each part: the rustdoc of `write_part` in
  `sec/src/lib/datasets/part_writer/mod.rs` at commit `e976a3a2f38da18d5a571d6d91c6a7abba0f3d8b`.

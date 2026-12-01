# ADR 0081: A Series Task Gets 4 GiB

| Field | Value |
| ----- | ----- |
| Status | Accepted by the owner on 2026-12-01 ([STA-559 comment `d15d2519`](https://linear.app/state-machine/issue/STA-559#comment-d15d2519), accessed 2026-12-01) |
| Date | 2026-12-01 |
| Deciders | The owner |
| Ticket | [STA-559](https://linear.app/state-machine/issue/STA-559), accessed 2026-12-01 |

## Context

A task of the worker step of the series job runs the series machine on the entities of its
buckets. Its read holds every candidate row of those entities in memory. The table of the jobs in
the design of the silver writer set the memory of a series task to 2 GiB, from an estimate of
270 MB per bucket.

A measurement on synthetic data at production scale shows that one base task needs more. The
choice binds the Cloud Run job of `series`, and every later change to the read of a series task.

## Decision

1. **A task of the worker step of `series` gets 4 GiB.** The table of the jobs in the design of
   the silver writer holds the value.
2. **A read that holds fewer candidates at once is later work.**
   [STA-664](https://linear.app/state-machine/issue/STA-664) (accessed 2026-12-01) holds it. If it
   lands, a new measurement can lower the memory again.

## Options Considered

Measured on 2026-12-01 with the example `series_measure` of `sec`, on 58,643,200 synthetic
candidate rows in 56 quarterly Notes units: 11,900 entities, 783,552 candidate rows in task 0 of
64. Local disk, 4 cores, 4 workers, release build with glibc. 3 runs each.

| Option | Peak of one base task | Change to the code | Time of a task |
| ------ | --------------------- | ------------------ | -------------- |
| **A (chosen): 4 GiB per task** | 2,304 MiB, 56% of the limit | None | 14 s with the write |
| B: a read that holds fewer candidates at once | Not measured. The read alone peaks at 1,874 MiB | New read in `ReadSeriesInputs` and `StandardizeSeries` | Not measured |
| C: fewer workers per task | Not measured. The read alone peaks at 1,874 MiB, so 2 GiB leaves 174 MiB for the rest | One constant | Longer |
| E: more tasks per run, with more entity buckets | Not measured. A task holds the rows of fewer entities | A new bucket count in silver, and a new write of `candidates` | Not measured |
| D: 2 GiB as before | 2,304 MiB, 113% of the limit | None | The task runs out of memory |

- A fits the measured peak with room for real data, whose rows are larger than the synthetic
  ones, and for the musl allocator, which is not measured.
- B needs new code and a new measurement before production.
- C cannot fit: the read alone takes 1,874 MiB of the 2 GiB.
- E changes the layout of silver, and nobody has measured it.
- D fails.

## Consequences

- Each series task reserves 4 GiB while it runs.
- The code does not change.
- The measurement ran with glibc. The binary in production is static musl, whose allocator can
  give a different peak.
- The peak grows with the worker count, so a change to the CPU of a series task changes it.

## Open Questions

- The peak of the static musl binary on real data. The first base run on GCS measures it. If it
  passes 3 GiB, this decision reopens.
- The read that holds fewer candidates at once, in
  [STA-664](https://linear.app/state-machine/issue/STA-664) (accessed 2026-12-01).

## Sources

- The measurement: ironcapitaleu/arkad#782, PR description, "Numbers"
  ([ironcapitaleu/arkad#782](https://github.com/ironcapitaleu/arkad/pull/782), accessed
  2026-12-01).
- The choice of the owner: two forms on 2026-12-01, quoted in
  ([STA-559 comment `d15d2519`](https://linear.app/state-machine/issue/STA-559#comment-d15d2519),
  accessed 2026-12-01).

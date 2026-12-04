# ADR 0081: A Series Task Gets 4 GiB

| Field | Value |
| ----- | ----- |
| Status | Accepted by the owner on 2026-12-01 ([STA-559 comment `d15d2519`](https://linear.app/state-machine/issue/STA-559#comment-d15d2519), accessed 2026-12-01). Amendment 1, decisions 1 to 3, accepted by the owner on 2026-12-04 ([STA-686 comment `51365e5d`](https://linear.app/state-machine/issue/STA-686#comment-51365e5d), accessed 2026-12-04). Decision 4 accepted by the owner on 2026-12-04 ([STA-686 comment `75a1d94e`](https://linear.app/state-machine/issue/STA-686#comment-75a1d94e), accessed 2026-12-04) |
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

## Amendment 1: A Series Task Gets 8 GiB and 2 CPU

Date: 2026-12-04. Ticket: [STA-686](https://linear.app/state-machine/issue/STA-686), accessed
2026-12-04.

### Reason

The first delta run of `series` on real data ran out of memory. On 2026-12-04, `silver-daily` ran
the days from 2026-10-26 to 2026-12-03 after a base run of `silver-backfill`. Its worker step
`series-work-vk6zr` had 50 tasks of 4 GiB. 11 tasks failed on both attempts, and Cloud Run reported
"The configured memory limit was reached" for each.

The Cloud Run metric `container/memory/utilizations` of `series-work`, as the 99th percentile per
minute and the maximum over the tasks, read on 2026-12-04:

| Run | Tasks | Highest value | Result |
| --- | ----- | ------------- | ------ |
| Base, `series-work-rffb4` | 64 | 66% of 4 GiB, about 2.7 GiB | All tasks passed |
| Delta, `series-work-vk6zr` | 50 | 88% of 4 GiB before the first task was stopped | 11 tasks failed |

No measurement shows why a delta task needs more memory than a base task.

### Decision

1. **Decision 1 no longer holds. A task of the worker step of `series` gets 8 GiB and 2 CPU.**
   Cloud Run needs at least 2 CPU for a task of more than 4 GiB.
2. **The series run has 4 parallel tasks**, as ADR 0098, Amendment 2, decides.
3. **Decision 2 stays.** A read that holds fewer candidates at once is later work in
   [STA-664](https://linear.app/state-machine/issue/STA-664) (accessed 2026-12-04).
4. **The memory does not grow past 8 GiB.** A larger task at 4 parallel tasks leaves less than
   8 GiB of the quota of 40 GiB, so `backfill` cannot run beside the series run. If a delta task
   runs out of memory at 8 GiB, the fix is the read of STA-664, or 1 worker per task.

| Option | Memory of the step | Parallel tasks | Room for an extract job under 40 GiB |
| ------ | ------------------ | -------------- | ------------------------------------ |
| **8 GiB and 2 CPU, 4 tasks (chosen)** | 32 GiB | 4 | 8 GiB, which fits `backfill` |
| 6 GiB and 2 CPU, 6 tasks | 36 GiB | 6 | 4 GiB, which does not fit `backfill` |
| 4 GiB, shorter date ranges per run | 32 GiB | 8 | 8 GiB. No measurement shows that a shorter delta fits |
| 8 GiB and 2 CPU, 8 tasks | 64 GiB | 8 | None, the apply fails |

### Consequences

- A base run of 64 tasks takes 16 waves, not 8.
- The binary `series` starts one worker per CPU, so a task runs 2 workers, not 1. The second worker adds to
  the peak memory of a task.
- The peak of a delta task at 8 GiB is not measured. The next `silver-daily` run records it from
  `container/memory/utilizations`. If the peak is far below 8 GiB, a smaller task allows more
  parallel tasks.
- The open question on the peak of the static binary on real data is answered for a base run:
  about 2.7 GiB.

## Options Considered

Measured on 2026-12-01 with the example `series_measure` of `sec`, on 58,643,200 synthetic
candidate rows in 56 quarterly Notes units: 11,900 entities, 783,552 candidate rows in task 0 of
64. Local disk, 4 cores, 4 workers, release build with glibc. 3 runs each.

| Option | Peak of one base task | Change to the code | Time of a task |
| ------ | --------------------- | ------------------ | -------------- |
| **A (chosen): 4 GiB per task** | 2,304 MiB, 56% of the limit | None | 14 s with the write |
| B: a read that holds fewer candidates at once | Not measured. The read alone peaks at 1,874 MiB | New read in `ReadSeriesInputs` and `StandardizeSeries` | Not measured |
| C: fewer workers per task | Not measured. The read alone peaks at 1,874 MiB, so 2 GiB leaves 174 MiB for the rest | One constant | Longer |
| D: 2 GiB as before | 2,304 MiB, 113% of the limit | None | The task runs out of memory |
| E: more tasks per run, with more entity buckets | Not measured. A task holds the rows of fewer entities | A new bucket count in silver, and a new write of `candidates` | Not measured |

- A fits the measured peak with room for real data, whose rows are larger than the synthetic
  ones, and for the musl allocator, which is not measured.
- B needs new code and a new measurement before production.
- C cannot fit: the read alone takes 1,874 MiB of the 2 GiB.
- D fails.
- E changes the layout of silver, and nobody has measured it.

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

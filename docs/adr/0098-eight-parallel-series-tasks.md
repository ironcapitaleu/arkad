# ADR 0098: A Series Run Has 8 Parallel Tasks

| Field | Value |
| ----- | ----- |
| Status | Accepted by the owner on 2026-12-03 ([STA-674 comment `9f01db6d`](https://linear.app/state-machine/issue/STA-674#comment-9f01db6d), accessed 2026-12-03). The owner accepted decision 2 on 2026-12-03 ([STA-674 comment `4abdbdc6`](https://linear.app/state-machine/issue/STA-674#comment-4abdbdc6), accessed 2026-12-03). Amendment 1 accepted by the owner on 2026-12-03 ([STA-686 comment `257d7a5a`](https://linear.app/state-machine/issue/STA-686#comment-257d7a5a), accessed 2026-12-03). Amendment 2 accepted by the owner on 2026-12-04 ([STA-686 comment `51365e5d`](https://linear.app/state-machine/issue/STA-686#comment-51365e5d), accessed 2026-12-04) |
| Date | 2026-12-03 |
| Deciders | The owner |
| Ticket | [STA-674](https://linear.app/state-machine/issue/STA-674), accessed 2026-12-03 |

## Context

The worker step of a series run had 16 parallel tasks of 4 GiB each
([ADR 0081](0081-memory-of-a-series-task.md)). Cloud Run checks the memory of all parallel tasks of
a job against the quota "Total memory allocation, in bytes, per project per region"
(`MemAllocPerProjectRegion`).

The quota of `arkad-dev-516509` in `europe-west6` is 40 GiB. An apply of the job `series-work`
asked for 64 GiB and failed. Google denied a request to raise the quota to 80 GiB on the same day.

The parallel tasks are a lease term. The binary `series`, the workflows `silver-daily` and
`silver-backfill`, and the job `series-work` must hold the same number, or `leased-job` fails the
run. Other jobs run while a series run runs: the extract job of the same day, such as `backfill`
with 8 GiB or `daily-filings` with 1 GiB. The quota covers them too.

The two path workflows can also overlap, because each job kind has its own lease. While
`silver-daily` runs `series-work` (32 GiB with 8 tasks), a manual `silver-backfill` can run
`transform-notes-work` (10 tasks of 2 GiB, 20 GiB). Together they take 52 GiB.

## Decision

1. **A series run has 8 parallel tasks.** The 8 tasks take 32 GiB. That leaves 8 GiB for an
   extract job that runs at the same time.
2. **`silver-backfill` and `silver-daily` never run at the same time.** A person starts
   `silver-backfill` only while no `silver-daily` runs, and pauses the schedule of `silver-daily`
   until `silver-backfill` ends. `series-work` of one path workflow (32 GiB) and
   `transform-notes-work` of the other (20 GiB) take 52 GiB. With `backfill` (8 GiB), `series-work`
   and `transform-daily-work` (4 GiB) take 44 GiB. Both sums are more than the quota of 40 GiB.
3. **The memory of a task stays at 4 GiB**, as [ADR 0081](0081-memory-of-a-series-task.md)
   decides.

## Amendment 1: Four Notes Tasks of 8 GiB

Date: 2026-12-03. Ticket: [STA-686](https://linear.app/state-machine/issue/STA-686), accessed
2026-12-03.

### Reason

The first `silver-backfill` run in development ran `transform-notes-work` with 10 tasks of 2 GiB and
1 CPU on the full history of 80 Notes files. 65 of 80 tasks failed. Cloud Run reported "The
configured memory limit was reached" for the tasks it listed. The owner chose 8 GiB and 2 CPU per
task. At 10 parallel tasks, the step then asks for 80 GiB, twice the quota of 40 GiB.

### Decision

1. **A task of `transform-notes-work` has 8 GiB and 2 CPU.**
2. **`transform-notes-work` has 4 parallel tasks.** The 4 tasks take 32 GiB. That leaves 8 GiB for
   an extract job that runs at the same time: `backfill` with 8 GiB, or `daily-filings` with 1 GiB.
3. **Decision 2 stays.** `series-work` of one path workflow (32 GiB) and `transform-notes-work` of
   the other (32 GiB) take 64 GiB.

| Option | Memory of the step | Room for an extract job under 40 GiB | Rounds for 80 Notes files |
| ------ | ------------------ | ------------------------------------ | ------------------------- |
| 10 tasks of 8 GiB | 80 GiB | None, the apply fails | 8 |
| 5 tasks of 8 GiB | 40 GiB | None | 16 |
| **4 tasks of 8 GiB (chosen)** | 32 GiB | 8 GiB, which fits `backfill` | 20 |

### Consequences

- A full Notes backfill takes 20 rounds of the slowest task, not 8.
- The binary `transform`, the workflow `silver-backfill`, and the job `transform-notes-work` hold the
  same terms: 4 parallel tasks and 8 GiB.
- Cloud Run needs at least 2 CPU for a task of more than 4 GiB. The binary `transform` starts one
  worker per CPU, so a task now runs 2 workers, not 1. The peak memory of a task can grow with the
  second worker.
- The peak memory of a Notes task on the full history is not measured. The peak of 714 MB was
  measured on `2024q1` with 1 worker, and tasks of 2 GiB still ran out of memory on the full
  history. The next `silver-backfill` run records the peak per task from the Cloud Run metric
  `container/memory/utilizations`. If the peak is far below 8 GiB, a smaller task allows more
  parallel tasks.

## Amendment 2: Four Series Tasks of 8 GiB

Date: 2026-12-04. Ticket: [STA-686](https://linear.app/state-machine/issue/STA-686), accessed
2026-12-04.

### Reason

Delta tasks of `series` ran out of memory at 4 GiB on 2026-12-04. A series task now gets 8 GiB and
2 CPU ([ADR 0081](0081-memory-of-a-series-task.md), Amendment 1). At 8 parallel tasks, the step
asks for 64 GiB, more than the quota of 40 GiB.

### Decision

1. **A series run has 4 parallel tasks.** The 4 tasks of 8 GiB take 32 GiB. That leaves 8 GiB for an
   extract job that runs at the same time: `backfill` with 8 GiB, or `daily-filings` with 1 GiB.
2. **Decision 2 stays.** `series-work` of one path workflow (32 GiB) and `transform-notes-work` of
   the other (32 GiB) take 64 GiB.
3. **Decision 3 no longer holds.** A series task gets 8 GiB and 2 CPU, as
   [ADR 0081](0081-memory-of-a-series-task.md), Amendment 1, decides.

### Consequences

- A series run with more than 4 tasks takes more waves. A base run of 64 tasks takes 16.
- The binary `series`, the workflows `silver-daily` and `silver-backfill`, and the job `series-work`
  hold the same terms: 4 parallel tasks and 8 GiB.

## Options Considered

| Option | Memory of the worker step | Room for an extract job under 40 GiB | Waves of tasks for 64 run tasks |
| ------ | ------------------------- | ------------------------------------ | ------------------------------- |
| A: 16 tasks, with a raised quota | 64 GiB | Needs a quota of at least 72 GiB | 4 |
| B: 10 tasks | 40 GiB | None | 7 |
| **C (chosen): 8 tasks** | 32 GiB | 8 GiB, which fits `backfill` | 8 |
| D: 2 GiB per task | 32 GiB at 16 tasks | 8 GiB | 4 |

- A needs a quota that Google denied for this project.
- B takes the whole quota. A task of the worker step can then fail to start while `backfill` runs.
- C fits the quota with an extract job beside it. A run of many tasks takes up to twice as long.
- D runs out of memory: the measured peak of one task is 2,304 MiB
  ([ADR 0081](0081-memory-of-a-series-task.md)).

## Consequences

- A series run with more than 8 tasks takes more waves. The plan step computes a longer lease from
  the parallel tasks, so the lease still covers the run.
- The binary, the two workflows, and the job change in one PR. The unit tests of the binary check
  that the workflows pass the same terms.

## Open Questions

- If Google grants a quota of at least 72 GiB, option A becomes open again.
- The quota of production. Check `MemAllocPerProjectRegion` of the production project before its
  first apply.
- How Cloud Run treats an execution whose tasks pass the quota at run time: it can queue a task or
  fail it.
- The time of a series run on real data. The first base run on GCS measures it.

## Sources

- The error of `tofu apply` for `google_cloud_run_v2_job.etl["series-work"]` on 2026-12-03:
  "Quota violated: MemAllocPerProjectRegion requested: 68719476736 allowed: 42949672960".
- `gcloud beta quotas preferences describe run-memory-europe-west6 --project=arkad-dev-516509` on
  2026-12-03: `preferredValue: '85899345920'`, `grantedValue: '42949672960'`, `stateDetail: Quota
  request denied`.
- The choice of the owner in the session of 2026-12-03: "Lower to 8 tasks".
- The review of ([ironcapitaleu/arkad#818](https://github.com/ironcapitaleu/arkad/pull/818), accessed 2026-12-03): the overlap of the two path workflows.
- [ADR 0081](0081-memory-of-a-series-task.md), accepted.
- `gcloud workflows executions describe b7639881-9f04-4a87-8b11-92b6d8e7ede0 --workflow
  silver-backfill` on 2026-12-03: execution `transform-notes-work-4gwqw`, 80 tasks, parallelism 10,
  limits 1 CPU and 2Gi, "Total of 65 tasks failed".
- The choice of the owner in the session of 2026-12-03: "8 GiB, 2 CPU".

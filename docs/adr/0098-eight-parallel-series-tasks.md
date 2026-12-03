# ADR 0098: A Series Run Has 8 Parallel Tasks

| Field | Value |
| ----- | ----- |
| Status | Accepted by the owner on 2026-12-03 ([STA-674 comment `9f01db6d`](https://linear.app/state-machine/issue/STA-674#comment-9f01db6d), accessed 2026-12-03). The owner accepted decision 2 on 2026-12-03 ([STA-674 comment `4abdbdc6`](https://linear.app/state-machine/issue/STA-674#comment-4abdbdc6), accessed 2026-12-03) |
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

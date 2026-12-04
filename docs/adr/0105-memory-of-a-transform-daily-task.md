# ADR 0105: A Task of `transform-daily-work` Has 4 GiB

| Field | Value |
| ----- | ----- |
| Status | Accepted by the owner on 2026-12-04 ([STA-686 comment `4ceb51ef`](https://linear.app/state-machine/issue/STA-686), accessed 2026-12-04) |
| Date | 2026-12-04 |
| Deciders | The owner |
| Ticket | [STA-686](https://linear.app/state-machine/issue/STA-686), accessed 2026-12-04 |

## Context

A task of `transform-daily-work` transforms the filings of one day into silver. The job had 1 CPU,
1 GiB per task, 4 parallel tasks, and 2 attempts per task.

Measured on 2026-12-04 in `arkad-dev-516509`, execution `transform-daily-work-lxfxx` of
`silver-daily` with `{"from":"2026-10-24"}`:

- 23 of 27 tasks succeeded. Tasks 7 to 10, the days 2026-11-04, 2026-11-05, 2026-11-06, and
  2026-11-09, ended with "Container terminated on signal 9" on both attempts. These are the peak
  days of 10-Q filings.
- The 99th percentile of the Cloud Run metric `container/memory/utilizations` over the job was 91%
  of 1 GiB.

A task of 1 GiB fails on a peak day. Over the job, the 99th percentile of memory use was 91%. The peak memory of a
peak day is not measured.

The memory is a lease term. The job `transform-daily-work` and the workflow `silver-daily` must
hold the same value, or `leased-job` fails the run.

## Decision

1. **A task of `transform-daily-work` has 4 GiB and 1 CPU.** 4 GiB is the most that Cloud Run
   allows for 1 CPU.
2. **The job keeps 4 parallel tasks and 2 attempts.**

## Options Considered

| Option | Memory of the step | CPU | Room under the quota of 40 GiB, with `backfill` (8 GiB) |
| ------ | ------------------ | --- | ------------------------------------------------------- |
| 2 GiB per task | 8 GiB | 1 | 24 GiB |
| **4 GiB per task (chosen)** | 16 GiB | 1 | 16 GiB |
| 8 GiB per task | 32 GiB | 2, which Cloud Run needs above 4 GiB | None |

- 2 GiB is twice the size that failed. No measurement shows that a peak day fits in it.
- 8 GiB needs 2 CPU, and the binary `transform` then starts 2 workers, so the peak can grow.

## Consequences

- The step asks for 16 GiB, not 4 GiB. `silver-daily` runs its transform step and its series step
  one after the other, so the two never add up.
- The step costs up to 4 times as much memory per task-second. A day task runs for minutes.
- The peak memory of a peak day is still not measured. The next run of a peak day records it from
  `container/memory/utilizations`. If the peak is far below 4 GiB, a smaller task fits.
- If a peak day needs more than 4 GiB, the task needs 2 CPU, and this decision reopens.
- ADR 0098 counts `transform-daily-work` at 4 GiB. The step now takes 16 GiB. With `backfill`
  (8 GiB), `series-work` (32 GiB) and `transform-daily-work` take 56 GiB, still more than the quota
  of 40 GiB. So the rule of ADR 0098 that the two path workflows never overlap still holds.
- `transform-notes-work` (32 GiB) and `transform-daily-work` (16 GiB) take 48 GiB, more than the
  quota of 40 GiB. At 1 GiB per task they took 36 GiB. The rule of ADR 0098 keeps them apart.

## Sources

- Cloud Run logs and metrics of `transform-daily-work-lxfxx` in `arkad-dev-516509`, read on
  2026-12-04.
- `deploy/tofu/locals.tf` and `deploy/workflows/silver-daily.yaml` at commit `b6443308`.
- [ADR 0098](0098-eight-parallel-series-tasks.md): the quota of 40 GiB.

# ADR 0130: The Plan Step of `series` Has 2 GiB

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project lead on 2026-12-16 ([STA-772 comment `ed2e9f7b`](https://linear.app/state-machine/issue/STA-772#comment-ed2e9f7b), accessed 2026-12-16) |
| Date | 2026-12-16 |
| Deciders | The project lead |
| Ticket | [STA-772](https://linear.app/state-machine/issue/STA-772), accessed 2026-12-16 |

## Context

The job `series-plan` writes the plan of a series run in one task of 1 CPU and 512 MiB. Its peak
was 283 MiB when the size was set (`sec/design/pipeline/silver_writer_and_jobs.md`, "Plan steps").

Measured on 2026-12-16 in `arkad-dev-516509`, after the replay of the transform at
`TRANSFORM_VERSION` 6:

- Base plans at 15:00 UTC (16,334 entities) and 16:30 UTC (16,337 entities) succeeded.
- The delta plan of `silver-daily` with `{"from":"2026-10-26","to":"2026-12-04"}`, execution
  `series-plan-6grmv`, ended with "The configured memory limit was reached".
- A base plan at 20:14 UTC, through `leased-job` with `ARKAD_SERIES_MODE=base`, ended with
  "Out-of-memory event detected in container".

A plan that runs out of memory keeps the lease `leases/series` until it expires, about 13 hours
later. Each run of `daily-run` in that time fails at the series step and builds no gold.

## Decision

1. **A task of `series-plan` has 2 GiB.** The CPU, the timeout, and the attempts stay.
2. **The plan steps of `transform` keep 512 MiB.** None of them ran out of memory.

## Options Considered

| Option | Memory | Risk |
| ------ | ------ | ---- |
| **A (chosen): 2 GiB** | 4 times the size that failed | A plan that grows past 2 GiB fails the same way |
| B: 1 GiB | 2 times the size that failed | The peak of the failed plans is not measured, so 1 GiB can fail too |
| C: stream the plan | 512 MiB | A code change that takes days. `daily-run` fails until it lands |

The peak memory of the failed plans is not measured. A task of `series-plan` runs about 5 minutes
a day, so 2 GiB costs little more than 512 MiB.

## Consequences

- The plan steps of `series` fit the full history again, by the margin above.
- A plan that fails after it takes the lease still keeps the lease until it expires. This ADR does
  not change that.
- Why the plan needs more memory than its measured peak of 283 MiB stays open. A measurement of the
  peak of a base plan answers it.

## Sources

- `deploy/tofu/locals.tf`, `series-plan`: 1 CPU, 512 MiB, timeout 600 s, 1 attempt.
- Cloud Logging of `series-plan` on 2026-12-16: the executions `series-plan-6grmv` and the plan of
  20:14 UTC, and the plans `2026-12-16T150002.091Z` and `2026-12-16T163014.544Z`.
- `gs://arkad-dev-516509-control/leases/series` on 2026-12-16: `expires_at` 2026-12-17 12:34 UTC.

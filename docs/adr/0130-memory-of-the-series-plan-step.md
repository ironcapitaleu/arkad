# ADR 0130: The Plan Step of `series` Has 2 GiB

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project lead on 2026-12-16 ([STA-772 comment `ed2e9f7b`](https://linear.app/state-machine/issue/STA-772#comment-ed2e9f7b), accessed 2026-12-16). Amendment 1 accepted by the project lead on 2026-12-17 ([STA-852 comment `15ded43f`](https://linear.app/state-machine/issue/STA-852#comment-15ded43f), accessed 2026-12-17) |
| Date | 2026-12-16 |
| Deciders | The project lead |
| Ticket | [STA-772](https://linear.app/state-machine/issue/STA-772), accessed 2026-12-16 |

## Context

The job `series-plan` writes the plan of a series run in one task of 1 CPU and 512 MiB. Its peak
was 283 MiB on 2026-12-01, measured with the example `series_measure` on synthetic data at
production scale (commit `9a456f6d`). The rows of real data are larger than the synthetic rows
([ADR 0081](0081-memory-of-a-series-task.md)).

Measured on 2026-12-16 in `arkad-dev-516509`, after the replay of the transform at
`TRANSFORM_VERSION` 6:

- Base plans at 15:00 UTC (16,334 entities) and 16:30 UTC (16,337 entities) succeeded.
- The delta plan of `silver-daily` with `{"from":"2026-10-26","to":"2026-12-04"}`, execution
  `series-plan-6grmv`, ended with "The configured memory limit was reached".
- A base plan at 20:14 UTC, through `leased-job` with `ARKAD_SERIES_MODE=base`, ended with
  "Out-of-memory event detected in container".

A plan that runs out of memory after it takes the lease `leases/series` keeps the lease until it
expires. The expiry depends on the task count of the plan. The lease of the plan of 20:14 UTC
expires at 2026-12-17 12:34 UTC. Each run of `daily-run` until then fails at the series step and
builds no gold.

## Decision

1. **A task of `series-plan` has 2 GiB.** The CPU, the timeout, and the attempts stay.
2. **The plan steps of `transform` keep 512 MiB.** None of them ran out of memory.

## Amendment 1: The Plan Step Holds No Series Inputs and One Entity Set

Date: 2026-12-16. Ticket: [STA-852](https://linear.app/state-machine/issue/STA-852), accessed
2026-12-16.

### Reason

The open question of this ADR asks why the plan needs more than 283 MiB. On 2026-12-16, a copy of
the inputs of `series-plan-6grmv` on a local disk answered it. The copy held the `unit_manifests`
of `arkad-dev-516509`, the `candidates` parts of the current units and of the plan
`2026-12-16T163014.544Z`, and that plan. The binary `series` with `ARKAD_JOB_STEP=plan` ran on it,
and `VmHWM` of `/proc` gave the peak resident memory:

| Binary | Peak resident memory | Plan |
| ------ | -------------------- | ---- |
| Commit `bbb99a1d` | 626 MiB | Delta, 4,998 entities, 50 tasks |
| With decision 3 only | 443 to 462 MiB | The same plan |
| With decisions 3 and 4 | 98 to 120 MiB | The same plan |

Two parts of the step grow with the history of the store, not with the entities of the run:

- Each read of `unit_manifests` decoded the rows of every list file before it filtered them. The
  step keeps every current series unit: 523 of `standardized_facts` and 523 of `findings`. A series
  task names each part that it read in the `inputs` of its unit. On 2026-12-16 the current units
  of each series dataset named 237,551 inputs, with 27.5 MB of key text. Each series run adds to
  them.
- The step held the entities of each `candidates` unit up to three times. The 115 current units
  hold 47.8 million rows in 474 parts, and most entities are in many units.

The Cloud Run metric `container/memory/utilizations` of `series-plan`, as the 99th percentile per
minute, read on 2026-12-16, shows the growth. From 2026-12-10 to 2026-12-16 every plan peaked at
60% to 84% of 512 MiB, a delta of 59 entities included. The delta after the replay did not cause
the peak. Before it, plans used up to 84% of the limit. The delta added the rest, at least
82 MiB.

Option C of this ADR reads only 2 columns of each part. The step already decodes only
`entity_scheme` and `entity_id`, and the largest part has 2.3 MiB. So option C does not reach the
cause.

### Decision

3. **The plan step keeps one set of the entities of all current `candidates` units, and one set of
   the entities of the changed units.** Its memory grows with the count of entities, not with the
   count of units.
4. **The plan step reads every unit with no `inputs`, and decodes one list file at a time.** The
   plan names no `inputs`.
5. **A task of `series-plan` keeps 2 GiB.** Decision 1 stands. The base runs and the lookbacks of
   the next days show the peak in Cloud Run. A later amendment can lower the memory on that
   measurement.

### Consequences

- The test `sec/tests/series_plan_peak_memory.rs` fails if the peak of the step grows by more than
  half when the store holds four times the `candidates` units and four times the older series
  units.
- The worker step of `series` still reads the series units with their `inputs`. This amendment
  does not change it.
- A plan that fails after it takes the lease still keeps the lease until it expires.

## Options Considered

Measured on 2026-12-16 in `arkad-dev-516509`, from the executions above.

| Option | Memory | Risk |
| ------ | ------ | ---- |
| **A (chosen): 2 GiB** | 4 times the size that failed | A plan that grows past 2 GiB fails the same way |
| B: 1 GiB | 2 times the size that failed | The peak of the failed plans is not measured, so 1 GiB can fail too |
| C: read less per part | 512 MiB | A code change: read only the footer and the 2 entity columns of each part, not the whole part. `daily-run` fails until it lands |

The peak memory of the failed plans is not measured. A task of `series-plan` runs about 5 minutes
a day, so 2 GiB costs little more than 512 MiB.

## Consequences

- The base run after the apply shows whether 2 GiB fits. If it does not, the plan needs option C.
- A plan that fails after it takes the lease still keeps the lease until it expires. This ADR does
  not change that.

## Open Questions

- Why the plan needs more than 283 MiB, and how far over 512 MiB it went.
  [STA-852](https://linear.app/state-machine/issue/STA-852) (accessed 2026-12-16) measures the peak
  and reviews how a killed plan step can free the lease. An out-of-memory event of `series-plan` at
  2 GiB, or a measured peak, reopens this decision.

## Sources

- `deploy/tofu/locals.tf` at commit `bbb99a1d`, `series-plan`: 1 CPU, 512 MiB, timeout 600 s, 1
  attempt.
- `sec/examples/series_measure` at commit `9a456f6d`: the peak of 283 MiB on synthetic data.
- Cloud Logging of `series-plan` on 2026-12-16: the executions `series-plan-6grmv` and the plan of
  20:14 UTC, and the plans `2026-12-16T150002.091Z` and `2026-12-16T163014.544Z`.
- `gs://arkad-dev-516509-control/leases/series` on 2026-12-16: `expires_at` 2026-12-17 12:34 UTC.

# ADR 0073: The Series Plan Step Reads Before the Lease and Checks for a Stale Read

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project owner on 2026-11-29 ([STA-641 comment `d2833bba`](https://linear.app/state-machine/issue/STA-641#comment-d2833bba), accessed 2026-11-29) |
| Date | 2026-11-29 |
| Deciders | The project owner |
| Ticket | [STA-641](https://linear.app/state-machine/issue/STA-641), accessed 2026-11-29 |

## Context

The plan step of a series run reads `unit_manifests`, the plan of the latest run that counts, and
the entities of each `candidates` unit. It then decides the mode and the task count `run_tasks`,
takes the lease `series`, and writes the plan.

[ADR 0032](0032-one-writer-per-silver-unit-key.md) sets one lease per job kind, so two series runs
never overlap. The expiry of the lease is the start of the lease, plus
`ceil(run_tasks / parallel tasks)` times the task timeout times the attempts per task, plus 20
minutes. So the expiry needs `run_tasks`, and `run_tasks` needs the reads.

If the step reads before it takes the lease, another run can plan, run, and free the lease during
the reads. The step then plans from stale reads: its "then" and its counted runs miss that run.

Terms:

- **Stale read:** after the step takes the lease, the control store holds a plan at or after the
  plan ID of the step, or the series runs that count differ from those the step read.
- **Clock read:** the one read of the system clock by the step. It gives the plan ID, the
  `computed_at` of the run, and the start of the lease.

## Decision

1. **The series plan step reads first, takes the lease, then checks for a stale read.** After
   `acquire`, it lists the plans of `series` and reads the counted series units again. On a stale
   read it fails with `StaleSeriesPlan`, writes no plan, and returns the generation of the lease.
2. **The caller deletes the lease after `StaleSeriesPlan`** with that generation, and starts the
   plan step again. The series binary holds this rule.
3. **The lease starts at the clock read.** The 20 minutes of the margin cover the reads of the
   step, which the platform stops after the timeout of a plan step, 10 minutes.

## Amendment 1: One Read Serves the Check and the Unit Keys

Date: 2026-12-24. Decided by: the agent that wrote the change.

### Reason

After `acquire`, the step read the `unit_manifests` list files 4 times: twice for the check, and
twice for the units that decide the unit keys. The time of the step grows with the count of list
files.

Measured on 2026-12-24 in `arkad-dev-516509`: the step took 177 s with 2,520 list files. Its limit
is 600 s. The time is the run time of the execution of `series-plan` in `daily-run`, from 07:14:34
to 07:17:31 UTC. The count is that of the objects below `unit_manifests/`. The last deploy before
the run was commit `c879874`. Its code reads each file 12 times, 8 of them before `acquire`. Commit
`67361af` merged after the run and added 2 reads before `acquire`.

### Decision

4. **After `acquire`, one read of the list files gives the counted series units and the units that
   decide the unit keys.** The read is under the lease, so no other series run writes these units
   then. Decisions 1 to 3 stand.

### Consequences

- The step reads the list files twice per plan: once before `acquire` and once after.
- The last bullet of "Consequences" below changes in one point: the step reads the units that decide
  the unit keys in the read of the check, not after it. The read stays under the lease.
- The time of the step still grows with the count of list files.

## Options Considered

Values of the planned job settings on 2026-11-29: a series task has a timeout of 30 minutes and 16
parallel tasks. A plan step has a timeout of 10 minutes. Cloud Run
retries a task once, so a task has 2 attempts.

| Option | Expiry of a crashed one-task delta | Stale read | Reads after `acquire` |
| ------ | ---------------------------------- | ---------- | --------------------- |
| **A (chosen): read, lease, check** | 1 h 20 min: `1 × 30 min × 2 + 20 min` | Detected, the step fails | One listing of the plans and one read of the list files |
| B: lease first, with the expiry of a base run | 4 h 20 min: `ceil(64 / 16) × 30 min × 2 + 20 min` | Cannot happen | None |

- A keeps the expiry of each run at its own task count. A crashed delta blocks the next run for 1
  hour 20 minutes, not 4 hours 20 minutes.
- B needs no check, but every run holds the lease for the expiry of a base run.

## Consequences

- The series binary must handle `StaleSeriesPlan`: it deletes the lease with the generation of the
  error, then plans again.
- A stale read costs one more plan step. The reads of the entities run again.
- The check adds one listing of `plans/series/` and one read of the `unit_manifests` list files.
  It reads no Parquet part.
- A run that does not count can still write units, and these units decide the unit keys of a base
  run. The step reads them after the check, under the lease, so no other series run writes them
  then.

## Open Questions

- The job table can change the parallel tasks or the timeouts of a series task. If a series run
  gets 64 parallel tasks, B costs the same expiry as A, and the choice reopens.

## Sources

- [ADR 0032](0032-one-writer-per-silver-unit-key.md): the lease per job kind, and its expiry from
  the clock read that gives the plan ID (Amendment 2).
- `sec/src/lib/jobs/plan/mod.rs` at commit `9ae8add`: `LeaseTerms::expires_at`.
- `sec/src/lib/datasets/series_plan/constants.rs` at commit `9ae8add`: `MAX_RUN_TASKS = 64`.

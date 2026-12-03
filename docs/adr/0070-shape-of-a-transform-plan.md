# ADR 0070: A Transform Plan Lists Its Units with Key and Size, Largest First

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project owner on 2026-11-29 ([STA-634 comment `2d1ffe49`](https://linear.app/state-machine/issue/STA-634#comment-2d1ffe49), accessed 2026-11-29). Amendment 1 accepted by the project owner on 2026-11-29 ([STA-634 comment `632d80c4`](https://linear.app/state-machine/issue/STA-634#comment-632d80c4), accessed 2026-11-29). Amendment 2 accepted by the project owner on 2026-11-29 ([STA-635 comment `bad15bdc`](https://linear.app/state-machine/issue/STA-635#comment-bad15bdc), accessed 2026-11-29). Amendment 3 accepted by the project owner on 2026-11-29 ([STA-635 comment `a3e6e750`](https://linear.app/state-machine/issue/STA-635#comment-a3e6e750), accessed 2026-11-29), with the expiry condition accepted on 2026-11-29 ([STA-635 comment `32191560`](https://linear.app/state-machine/issue/STA-635#comment-32191560), accessed 2026-11-29). Amendment 4 accepted by the project owner on 2026-12-01 ([STA-648 comment `4e6b0344`](https://linear.app/state-machine/issue/STA-648#comment-4e6b0344), accessed 2026-12-01). Amendment 5 accepted by the project owner on 2026-12-03 ([STA-685 comment `775c25c7`](https://linear.app/state-machine/issue/STA-685#comment-775c25c7), accessed 2026-12-03), with option D confirmed on 2026-12-03 ([STA-685 comment `aa0e3c31`](https://linear.app/state-machine/issue/STA-685#comment-aa0e3c31), accessed 2026-12-03) |
| Date | 2026-11-29 |
| Deciders | The project owner |
| Ticket | [STA-634](https://linear.app/state-machine/issue/STA-634), accessed 2026-11-29 |

## Context

The transform plan step writes one plan per run to `plans/<job kind>/<plan id>.json` in the
write-once control store. Two readers depend on the content of that file:

- **The worker step** (the task runner, ticket STA-635). Task `i` must find its unit at index `i`.
- **The next plan step.** It carries over each unit of the latest plan that has no done object.
  It must sort those units with the units it took from its source.

The plan of `transform-notes` puts the largest Notes files at the lowest task indexes
([ADR 0035](0035-one-task-per-notes-file.md), Amendment 1). A carried-over unit has no reference
of the source in the new run, so the source gives no size for it. A filing reference names no size.

A **unit key** is a Notes period, such as `2024q1`, or a filed date, such as `2026-10-27`. The
worker task builds a unit from every stored raw document of its key, so the key alone names the
work.

## Decision

1. **A plan is a JSON object with one field `units`, a list in task order.** Task `i` of the
   worker step takes `units[i]`. Example:
   `{"units":[{"unit_key":"2024q1","size_in_bytes":81234567}]}`.
2. **Each unit holds `unit_key` and `size_in_bytes`.** `size_in_bytes` is the sum of the sizes of
   the Notes files of the unit, or 0 for a filed date.
3. **The plan step sorts by `size_in_bytes`, largest first, then by `unit_key`.** A carried-over
   unit keeps the size of the plan it came from, unless the new take names its key again. Then
   the size of the take holds.

## Amendment 1: A Run without Units Writes No Plan

Date: 2026-11-29.

**Reason.** A run can find no unit: the take is empty and every unit of the latest plan has a done
object. A plan of 0 units would take the lease for 20 minutes and start a worker step with 0 tasks.
Cloud Run rejects a task count of 0.

**Decision.** If the run has no unit, the plan step acknowledges the take, takes no lease, writes
no plan, and returns no plan. The binary ends the workflow without a worker step.

**Consequences.**

- Every stored plan has at least one unit.
- The latest plan stays the plan of the last run with units, so its unfinished units still carry
  over.

## Amendment 2: A Failed Acknowledgement Runs the Worker Step

Date: 2026-11-29.

**Reason.** The plan step can write the plan and take the lease, and then the source rejects the
acknowledgement of the take. The step then returns `FailedAcknowledgement` with the written plan
and the generation of the lease. The binary must choose: run the worker step for that plan, or
delete the lease and fail.

**Decision.** The `transform` binary logs the failure as `warn` and ends the plan step with
success. The workflow then runs the worker step of the written plan.

**Options considered.**

| Option | Work done in this run | Lease | Next run |
| ------ | --------------------- | ----- | -------- |
| **A (chosen): run the worker step** | The units of the plan | Held until the workflow deletes it, as on success | The source hands out the same references again. Rule 2 of a write skips each written unit |
| B: delete the lease and fail | None | Deleted by the binary | Carries over every unit of the plan, because none has a done object |

- A does the work the plan holds, and the lease covers it with the expiry of a normal run.
- B gives the same end state one run later, and the run fails although the plan is valid.

**Consequences.**

- A failed acknowledgement does not fail the workflow. Only the `warn` event
  `transform_plan_unacknowledged` shows it.
- The next run plans the same keys again. Each unit that this run wrote is skipped by rule 2, so a
  repeat costs the read of the raw files and the start of the writers.

## Amendment 3: The Workflow Learns of a Run without Units from the Lease

Date: 2026-11-29.

**Reason.** Amendment 1 says that the binary ends the workflow without a worker step. A Cloud Run
job reports only success or failure, and the plan step ends with success both after it writes a
plan and after a run without units. The workflow reads the latest plan object
([ADR 0034](0034-transform-jobs-chained-by-a-workflow.md), Decision 2). After a run without units,
that object is the plan of an earlier run. A worker step on it fails every task with `LostLease`,
because the workflow deleted the lease of that run.

**Decision.** After the plan step succeeds, the workflow reads `leases/<kind>` in the control
bucket. It starts the worker step only if the lease exists, names the latest plan, and expires
later than one task timeout plus 1 minute from now. Otherwise it ends without a worker step. A task
fails with `LostLease` on a lease with less time left, so a worker step on it would fail.

The rule holds for every way a plan step can succeed:

- A written plan holds the lease, also after a failed acknowledgement (Amendment 2).
- A run without units takes no lease.
- The workflow deletes the lease after each worker step, so no lease of an earlier run remains.

**Options considered.**

| Option | New object or format | A normal run without units |
| ------ | -------------------- | -------------------------- |
| **A (chosen): the workflow checks the lease** | None | Ends with success |
| B: the plan step writes a result object that names its plan or no plan | A new control object and its format | Ends with success |
| C: the plan step exits with an error on a run without units | None | Ends as failed |

- A reads objects that exist for every run, and the binary stays as it is.
- B adds an object that only the workflow reads.
- C reports a normal run as a failure, so an alert cannot tell it from a real failure.

**Consequences.**

- The workflow definition, which belongs to the deployment, implements the check.
- If the workflow failed to delete the lease after a worker step, and the lease has not expired,
  the next run without units runs that plan again. The lease check passes, and each task whose
  unit has a done object ends at once. An expired lease ends the run without a worker step.

## Amendment 4: A Plan Holds the Ingestion Mode of Its Run

Date: 2026-12-01.

**Reason.** Each unit of `transform-daily` writes its `unit_manifests` row with the ingestion mode
of the run: `backfill` if the plan step took every stored filing (`ARKAD_UNITS=all`), and
`incremental` otherwise ([ADR 0083](0083-lookback-run-writes-incremental.md)). The plan holds no
mode, so the worker step reads `ARKAD_UNITS` again. If the workflow passes another value to the
worker step, every unit gets the wrong mode, and the run still succeeds. A Notes unit takes the
mode of its Notes file, so a plan of `transform-notes` needs no mode.

**Decision.**

1. **A plan holds an optional field `ingestion_mode` next to `units`.** The plan step of
   `transform-daily` writes `backfill` or `incremental`. The plan step of `transform-notes` writes
   no field. Example: `{"units":[{"unit_key":"2026-10-27","size_in_bytes":0}],"ingestion_mode":"backfill"}`.
2. **The worker step of `transform-daily` takes the mode from the plan, and reads no
   `ARKAD_UNITS`.** If the plan has no mode, each task fails with `MissingIngestionMode` before
   its unit starts. The failure kind is `bad_unit`.
3. **A stored plan without the field reads as a plan without a mode.** A plan of
   `transform-notes` reads as before. A plan of `transform-daily` from before this amendment fails
   its tasks by item 2. Its units have no done object, so the next plan carries them over and
   writes them in the mode of that run.
4. **A later field of the run goes next to `ingestion_mode` as its own optional field.** It does
   not change `ingestion_mode` or the units.

**Options considered.**

| Option | Worker reads `ARKAD_UNITS` | Plan of `transform-notes` changes | Old plan of `transform-daily` |
| ------ | -------------------------- | --------------------------------- | ----------------------------- |
| **A (chosen): optional field of the plan** | No | No | Fails its tasks, units carry over |
| B: a mode in each unit | No | Each unit gets a field | Needs a default per unit |
| C: a required field with the default `incremental` | No | Gets a field | Writes `incremental`, also for a backfill plan |
| D: the worker step keeps `ARKAD_UNITS` | Yes | No | Runs as before |

- A stores the mode once per run, as the run has one mode. The JSON of a Notes plan stays the same.
- B repeats the mode in every unit, and a carried-over unit keeps the mode of an earlier run.
- C writes the wrong mode for a plan of a backfill run from before this amendment, which is the
  failure this amendment removes.
- D keeps the failure: a worker step with another `ARKAD_UNITS` writes in the wrong mode.

**Consequences.**

- The workflow passes `ARKAD_UNITS` only to the plan step. The worker step ignores it.
- A plan of `transform-daily` from before this amendment costs one failed worker step. The next
  run carries its units over.
- The plan step logs `ingestion_mode` with `transform_plan_written`, and each task of
  `transform-daily` logs it with its unit events.

## Amendment 5: The Unit Key of a Filing Is the Day of Its Daily Index

Date: 2026-12-03.

**Reason.** The worker of a filing day unit reads the daily index of its unit key, and transforms
every selected filing of that index. The plan step named the unit of a filing by its filed date.
The SEC can list a late filing in the index of a later day, with its earlier filed date. On
2026-12-03 the daily index of 2026-12-01 listed a 10-K/A with the filed date 2025-08-26. The plan of
the first daily run in development held a unit `2025-08-26`. No daily index of that day was stored,
so its task failed twice, and the carry-over keeps the unit in every later plan. The filing itself
was already in unit `2026-12-01`, whose worker read the index that lists it.

**Decision.**

1. **The unit key of a filing is the day of the daily index that lists it.** The source hands out
   each filing with that day. For a filing that the SEC lists on its own filed date, the key does
   not change.
2. **The filed date of a filing stays the filed date of its rows.** The `filings` dataset and the
   other datasets keep the filed date of the index row.
3. **A unit that an earlier plan named by the filed date of a late filing has no daily index.** Its
   task fails in every carry-over. A person writes its empty done object once, in the latest plan,
   to end the carry-over.

**Options considered.**

| Option | Late filing transformed | Plan and worker read the same index | Extra reads |
| ------ | ----------------------- | ----------------------------------- | ----------- |
| **A (chosen): key by the day of the index** | Yes, in the unit of its index day | Yes | None |
| B: key by filed date, the worker finds each index that lists the date | Yes, in the unit of its filed date | Yes | Every stored index, for each unit |
| C: leave out a filing whose filed date differs from its index day | No | Yes | None |
| D: as A, and the carry-over drops a filing day unit with no stored daily index | Yes, in the unit of its index day | Yes | One read per carried unit |

- A changes only the plan step. The worker already reads by the index day.
- B reads every stored daily index for each unit, and writes the unit of a past day again, with
  the rows of the past day.
- C loses the late filing.
- D ends a stale unit without a person. But a missing daily index also means a lost index, and D
  would drop that unit without a failure. With A, only a plan from before this amendment holds a
  stale unit, so item 3 is a one-time step in development.

**Consequences.**

- A unit `filing_day` holds the filings that one daily index lists, which can include a late filing
  with an earlier filed date.
- A lookback run over a range of days takes the indexes of those days, and so the late filings that
  they list.
- The stale unit `2025-08-26` of development needs one done object after the fix is deployed.

## Options Considered

| Option | Carried-over Notes units sort by size | Runner reads |
| ------ | ------------------------------------- | ------------ |
| **A (chosen): key and size per unit** | Yes, the plan keeps the size | `units[i].unit_key` |
| B: list of keys only | No, they go after the taken units | `units[i]` |
| C: the references of each unit | Yes | The references, which the runner does not need |

- A keeps the order rule of ADR 0035 for every unit and adds one integer per unit.
- B loses the size of a carried-over unit. A failed large Notes file then runs last, which is the
  case the order rule exists for.
- C stores the key, size, and digest of each file. The runner reads the raw store by key, so these
  fields add nothing. A change of `NotesArchiveRef` would also change the plan format.

## Consequences

- The runner (STA-635) decodes `TransformPlan` from `sec::jobs::transform` and reads the key of
  unit `i`.
- One rule sorts both job kinds. Each filed date has size 0, so a `transform-daily` plan is in key
  order.
- The order stays a hint. With more than one parallel task, Cloud Run does not keep the index
  order (ADR 0035, Amendment 1).
- A new field in a unit needs a default for plans already stored.

## Open Questions

None.

## Sources

- The question of the plan shape and the answer of the owner:
  [STA-634 comment `2d1ffe49`](https://linear.app/state-machine/issue/STA-634#comment-2d1ffe49),
  accessed 2026-11-29.
- [ADR 0035](0035-one-task-per-notes-file.md), Amendment 1: the largest Notes files at the lowest
  task indexes.

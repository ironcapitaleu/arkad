# ADR 0095: A Series Run Is the Units of One `computed_at`

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project owner on 2026-12-03 ([STA-678 comment `9da3c4c3`](https://linear.app/state-machine/issue/STA-678#comment-9da3c4c3), accessed 2026-12-03) |
| Date | 2026-12-03 |
| Deciders | The project owner |
| Ticket | [STA-678](https://linear.app/state-machine/issue/STA-678), accessed 2026-12-03 |

## Context

A series run has one plan and `run_tasks` tasks. Each task writes one unit per series dataset and
one row per unit in `unit_manifests`. A reader of the series units takes only the units of a run
that counts: a run that holds `run_tasks` distinct unit keys. So a reader must know which units
belong to one run.

The reader grouped the units by `execution_id`. The binary `series` gives each task a new random
`execution_id`, so that each task writes its own list file
`unit_manifests/execution=<execution_id>/task=<n>-<attempt>.parquet` and its own part folders. So
each group held one unit, and no run with more than one task counted.

A run of the binaries on a local disk on 2026-12-03 showed the effect. The first series plan was
`base` with 64 tasks, and task 23 wrote 92 fact rows and 2 finding rows. After the transform skipped
its unchanged unit, the second series plan was `base` with 64 tasks again, and wrote the same 92 and
2 rows again. A read of the series units returned none. The test `sec/tests/raw_to_silver.rs` did
not show it, because it passes one `execution_id` to every task of a run.

Each unit row of a series run carries `computed_at`, the time of its plan. The plan ID prints the
same time. The lease of the series job lets one plan step run at a time. A plan whose ID is not
newer than the stored latest plan is stale and writes nothing. So two plans never share a
`computed_at`.

The choice binds the reader `series_units`, the series plan step that calls it, the binary `series`,
and every `unit_manifests` row that a series task writes.

## Decision

1. **A series run is the set of series units of a dataset with one `computed_at`.** The reader
   groups by `computed_at`. A run counts when it holds `run_tasks` distinct unit keys. Per unit
   key, the unit with the latest `written_at` enters.
2. **Each task keeps its own random `execution_id`.** The `execution_id` names the writer of a
   list file and of a part folder. It does not name the run.

## Options Considered

Read on 2026-12-03 on `main` at commit `08cbfba2`.

| Option | Changes the writer | Changes the reader | A second worker step on one plan |
| ------ | ------------------ | ------------------ | -------------------------------- |
| **A (chosen). Group by `computed_at`** | No | The group key | Writes new list files with new execution IDs |
| B. One `execution_id` per plan, shared by its tasks | Each task derives the ID from the plan | No | Writes list files and part folders with the names of the first worker step, so the write-once store rejects them |
| C. Group by plan ID | Each row needs a new column `plan_id` | The group key | As A |

- A changes one group key in the reader. The writer and the stored rows stay as they are.
- B keeps the reader, but a task with the same index and attempt in a second worker step on the
  same plan gets the same names. The store writes each name once, so that task fails.
- C carries the same fact as `computed_at`, because the plan ID prints `computed_at`. It adds a
  column and a schema version for no new fact.

## Consequences

- A run of the binary `series` counts once all its tasks wrote their units. The next plan can be
  `delta`, and a reader takes the units of the run.
- Rows of two plans never mix, because the lease keeps two plans from sharing a `computed_at`. If
  the lease fails and two plans share one, their units form one group. The group counts only if the
  distinct keys equal `run_tasks`.
- No series run has written to GCP yet, so no stored row needs a migration.

## Open Questions

- None.

## Sources

- `sec/src/lib/jobs/series/plan_step/mod.rs` on `main` at commit `08cbfba2`: the plan step fails
  with a stale plan if the latest stored plan ID is at or after its own.
- `sec/src/lib/datasets/unit_reader/mod.rs` on `main` at commit `08cbfba2`: `series_units` groups
  the series units by `execution_id`.
- `sec/src/bin/series/main.rs` on `main` at commit `08cbfba2`: the worker step passes
  `Uuid::new_v4()` as the `execution_id` of each task.
- The run of the binaries `transform` and `series` on a local disk on 2026-12-03, with the Notes
  file of the 10-Q `0001628280-26-068246`: both series plans logged `"mode":"base"` and
  `"run_tasks":64`, and both runs logged 92 fact rows and 2 finding rows.
- [STA-678](https://linear.app/state-machine/issue/STA-678), accessed 2026-12-03: the owner chose
  to group a run by `computed_at`.

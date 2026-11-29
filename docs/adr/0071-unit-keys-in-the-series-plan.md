# ADR 0071: The Series Plan Holds the Unit Key of Each Task

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project owner on 2026-11-29 ([STA-632 comment `399182e4`](https://linear.app/state-machine/issue/STA-632#comment-399182e4), accessed 2026-11-29) |
| Date | 2026-11-29 |
| Deciders | The project owner |
| Ticket | [STA-632](https://linear.app/state-machine/issue/STA-632), accessed 2026-11-29 |

## Context

A series run has a plan step and a worker step. The plan step reads `unit_manifests` and writes the
plan. Each task of the worker step reads only the plan, never `unit_manifests`. So every task of a
run reads the same units, even if a transform run writes during the series run.

Each task writes one unit per series dataset. The key of that unit depends on the run:

- A delta run has the keys `<computed_at>-t<n>`.
- A base run has the keys `base-t<n>` if `unit_manifests` holds no `series_base` unit. Otherwise it
  has `base-<computed_at>-t<n>`. So a base that follows a failed base gets new keys, and the write
  of a task cannot skip a unit that the failed base left behind.

`<computed_at>` prints as the plan ID, `YYYY-MM-DDTHHMMSS.mmmZ`. The function
`sec::datasets::series_plan::unit_keys` computes the keys from the mode, the current series units,
`computed_at`, and the task count.

The fields of the plan were `plan_id`, `computed_at`, `mode`, `run_tasks`, `transform_version`,
`inputs`, and `entities`. None of them tells a task whether `unit_manifests` held a `series_base`
unit at plan time. So a task of a base run cannot pick between `base-t<n>` and
`base-<computed_at>-t<n>`.

The choice binds the plan step and the worker step of the series job (the series super-state and
the binary `series`), and every plan file that the control bucket keeps.

## Decision

1. **The plan holds a field `unit_keys`: the unit key of each task, in task order.** Task `t`
   writes its units with the key at index `t`. The field holds `run_tasks` keys.
2. **The plan step computes the keys with `unit_keys` of `sec::datasets::series_plan`.** No task
   computes a key.

## Options Considered

| Option | Plan fields | Code that prints a key | A task reads |
| ------ | ----------- | ---------------------- | ------------ |
| **A (chosen)** | Adds `unit_keys`, a list of `run_tasks` texts | The plan step only | The plan |
| B. A flag "the base gets new keys" | Adds one boolean | The plan step and each task | The plan |
| C. Each task reads `unit_manifests` | None | Each task | The plan and `unit_manifests` |

- A keeps one place that prints a key. A task looks up its key by its index. A base run has 64
  tasks, so the field adds 64 short texts to the plan.
- B needs the rule of the keys in two places: the plan step for the plan, and each task for its
  write. The two copies can drift.
- C breaks the rule that every task reads only the plan. A task that reads `unit_manifests` after
  another task of the same run wrote its unit sees a `series_base` unit, and picks other keys than
  the first task did.

## Consequences

- The plan states the keys of the run. The run counts when `unit_manifests` holds `run_tasks`
  distinct unit keys of its `execution_id`, and an operator can compare those keys with the plan.
- A change of the key rule changes only `unit_keys` of `sec::datasets::series_plan`. A plan written
  before the change keeps its keys, so a retry of its tasks writes the same keys.

## Open Questions

- None.

## Sources

- `sec/src/lib/datasets/series_plan/mod.rs` on `main` at commit `db1d796`: `unit_keys`, which
  computes the keys from the mode, the current series units, `computed_at`, and the task count.
- [STA-632 comment `d55a89fa`](https://linear.app/state-machine/issue/STA-632#comment-d55a89fa),
  accessed 2026-11-29: the plan fields hold no unit keys, and a task reads only the plan.
- [STA-632 comment `399182e4`](https://linear.app/state-machine/issue/STA-632#comment-399182e4),
  accessed 2026-11-29: the owner accepted option A.

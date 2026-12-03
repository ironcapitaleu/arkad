# ADR 0085: One Workflow Runs Each Job Kind That Takes a Lease

| Field | Value |
| ----- | ----- |
| Status | Accepted by the owner on 2026-12-01 ([STA-645 comment `5f7e340f`](https://linear.app/state-machine/issue/STA-645#comment-5f7e340f), accessed 2026-12-01) |
| Date | 2026-12-01 |
| Deciders | The owner |
| Ticket | [STA-645](https://linear.app/state-machine/issue/STA-645), accessed 2026-12-01 |

## Context

[ADR 0034](0034-transform-jobs-chained-by-a-workflow.md) chains the plan step and the worker step
of each job kind in two workflows, `silver-daily` and `silver-backfill`. Three job kinds take a
lease: `transform-notes`, `transform-daily`, and `series`. For each, the run has the same steps:

1. The plan step.
2. The lease check of [ADR 0070](0070-shape-of-a-transform-plan.md), Amendment 3: the lease
   exists, names the latest plan, and expires later than one task timeout plus 1 minute from now.
3. The worker step, with the task count of the plan.
4. The delete of the lease, with its generation.

`silver-daily` runs `transform-daily` and then `series`. `silver-backfill` runs `transform-notes`
and then `series`. So each workflow runs these steps more than once.

Facts that bound the choice:

- A Cloud Workflows workflow is one source file. A subworkflow is visible only inside its file.
  ([Subworkflows](https://docs.cloud.google.com/workflows/docs/reference/syntax/subworkflows),
  accessed 2026-12-01.)
- A workflow can start another workflow and wait for its result, through the connector
  `googleapis.workflowexecutions.v1.projects.locations.workflows.executions.run`
  ([Method: googleapis.workflowexecutions.v1.projects.locations.workflows.executions.run](https://docs.cloud.google.com/workflows/docs/reference/googleapis/workflowexecutions/v1/projects.locations.workflows.executions/run),
  accessed 2026-12-01).
- A Cloud Run execution takes only the variables, the arguments, the task count, and the timeout as
  overrides. The parallel tasks, the retries, and the memory are settings of the job
  ([Method: namespaces.jobs.run](https://docs.cloud.google.com/run/docs/reference/rest/v1/namespaces.jobs/run),
  accessed 2026-12-01).

The choice binds every later job kind that takes a lease, and the work on the workflows of the
checks and of load.

## Decision

1. **The workflow `leased-job` runs the four steps for one job kind.** `silver-daily` and
   `silver-backfill` start it once per job kind, with the job kind, the variables of both steps,
   and the lease terms. They hold no step of the run themselves.
2. **Each job kind has two Cloud Run jobs, `<kind>-plan` and `<kind>-work`.** The plan step and the
   worker step need other memory and other parallel tasks, and an execution cannot override these.
3. **`leased-job` checks the settings of `<kind>-work` before the plan step.** It fails if the
   parallel tasks, the attempts, or the memory differ from the lease terms. The plan step computes
   the expiry of the lease from these terms, so a job with other settings can outlive its lease.

## Options Considered

Compared on 2026-12-01.

| Option | Copies of the four steps | Deployed workflows | A run fails before the plan step if the job differs from the lease terms |
| ------ | ------------------------ | ------------------ | ------------------------------------------------------------------------ |
| **A (chosen): `leased-job`, started by the two workflows** | 1 | 3 | Yes |
| B: a subworkflow, copied into each of the two files | 2 | 2 | Yes |
| C: the steps written out per job kind | 4 | 2 | Yes |
| D: one workflow with an argument for the path | 1 | 1 | Yes |

- A keeps one copy of the rule of ADR 0070, Amendment 3. A change of the rule changes one file.
- B and C keep copies that can drift apart. No tool checks that two copies match.
- D merges the two workflows of ADR 0034, Decision 4, into one.
- The check of Decision 3 does not depend on the option. A, B, C, and D can all run it.

## Consequences

- A run of `silver-daily` starts one execution of `leased-job` per job kind. Its logs and its
  result show the job kind, and whether the worker step ran.
- The service account of `silver-daily` and `silver-backfill` needs the right to start a workflow.
- A job kind that takes a lease runs through `leased-job`, with its own `<kind>-plan` and
  `<kind>-work`.
- The `checks` job takes no lease, so it does not run through `leased-job`.

## Open Questions

- The checks and load have no design of their workflow steps yet. Their tickets decide whether
  they start `leased-job` or a workflow of their own.

## Sources

- [ADR 0034](0034-transform-jobs-chained-by-a-workflow.md), Decision 4: the two workflows.
- [ADR 0070](0070-shape-of-a-transform-plan.md), Amendment 3: the lease check.
- The pages of Google Cloud named in "Context", accessed 2026-12-01.

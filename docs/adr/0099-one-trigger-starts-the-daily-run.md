# ADR 0099: One Trigger Starts a Workflow That Runs the Whole Daily Run

| Field | Value |
| ----- | ----- |
| Status | Accepted by the owner on 2026-12-03 ([STA-675 comment `462e33f7`](https://linear.app/state-machine/issue/STA-675#comment-462e33f7), accessed 2026-12-03). Amendment 1: Accepted by the owner on 2026-12-09 ([STA-814 comment `c05ea905`](https://linear.app/state-machine/issue/STA-814#comment-c05ea905-f39b-4fac-810e-df5dbb74ef78), accessed 2026-12-09). Decision 2 of Amendment 1 superseded by Amendment 2. Amendment 2: Accepted by the owner on 2026-12-09 ([STA-814 comment `8b87ad36`](https://linear.app/state-machine/issue/STA-814#comment-8b87ad36-98d0-4074-bea7-44710315f596), accessed 2026-12-09) |
| Date | 2026-12-03 |
| Deciders | The owner |
| Ticket | [STA-675](https://linear.app/state-machine/issue/STA-675), accessed 2026-12-03 |

## Context

The daily run has two parts. The Cloud Run job `daily-filings` writes the filings of the last days
to the raw store. Then the workflow `silver-daily` transforms them and runs the series step.
`silver-daily` must start only after `daily-filings` ends. Otherwise the transform reads a day that
the extract has not finished.

`daily-filings` runs at 07:13 UTC with `ARKAD_FROM=yesterday-3`. Its task timeout is 30 minutes,
and it has 2 attempts. So an execution ends within about 60 minutes. The job fails at startup
without `ARKAD_FROM`.

The choice binds the OpenTofu module, the files of `deploy/workflows/`, the account of Cloud
Scheduler, and each later alert on the daily run.

## Decision

1. **One Cloud Scheduler job starts the workflow `daily-run` once a day at 07:13 UTC.** `daily-run`
   runs the job `daily-filings` with `ARKAD_FROM=yesterday-3`, waits for its end, and then starts
   `silver-daily` with its default window.
2. **A failed `daily-filings` fails `daily-run` before `silver-daily` starts.** A person reruns the
   missing dates with the job `daily-filings`, and then a lookback run of `silver-daily`.
3. **The time is a constant of the module, not a variable.** Both environments run at the same
   time, so no value differs between them.

## Amendment 1: The Run Goes On After a Run That Failed Only on Missing Daily Indexes

| Field | Value |
| ----- | ----- |
| Status | Accepted by the owner on 2026-12-09 ([STA-814 comment `c05ea905`](https://linear.app/state-machine/issue/STA-814#comment-c05ea905-f39b-4fac-810e-df5dbb74ef78), accessed 2026-12-09). Decision 2 superseded by Amendment 2 |
| Date | 2026-12-09 |
| Ticket | [STA-814](https://linear.app/state-machine/issue/STA-814), accessed 2026-12-09 |

### Context

On 2026-12-09, `daily-filings` failed in `daily-run` because the SEC published no daily index after
2026-12-04. The first date of the window, Sat 2026-12-05, had no index and no later index, so it
failed with `MissingDailyIndex`. Under decision 2 of the ADR, `silver-daily`, `gold-daily`,
`gold-export`, and the deploy hook did not run. Each run of the gap fails the same way, so the gold files stop for as
long as the SEC publishes nothing.

The owner decided on 2026-12-09: when the only failure of `daily_filings` is `MissingDailyIndex`,
`daily-run` goes on to silver, gold, the export, and the deploy hook. Every other failure still
stops the run ([STA-814 comment `c86e75fc`](https://linear.app/state-machine/issue/STA-814#comment-c86e75fc-1ece-48a9-aba5-96a4e33bdebb),
accessed 2026-12-09).

The connector `googleapis.run.v1.namespaces.jobs.run` returns the execution. The status of an
execution holds counts of tasks, not an exit code. The exit code is on each task. The Cloud Run
Admin API v2 lists the tasks of an execution, and each task holds the code in
`lastAttemptResult.exitCode`.

### Decision

1. **`daily_filings` exits with code 3 if each failure of its run is a date that failed with
   `MissingDailyIndex`.** Every other failure exits with code 1. The job execution still fails, so
   the planned alert on a failed `daily-filings` execution fires on it. No such alert exists yet.
2. **After a failed `daily-filings`, `daily-run` lists the tasks of the execution and reads the exit
   code of the one task through the Cloud Run Admin API v2.** On code 3, it logs
   `daily_index_missing` as `WARNING` and starts `silver-daily`. On every other code, or if the
   read fails, the run fails before `silver-daily`, as decision 2 of the ADR says.
3. **The custom role `jobReader` of `workflow-runtime` gets `run.tasks.list`.**

### Options Considered

| Option | Where the rule lives | Alert on the job | Other failures |
| ------ | -------------------- | ---------------- | -------------- |
| **A (chosen): exit code 3, read by the workflow** | Job decides the kind, workflow decides the step | Can fire: the execution fails | Stop the run |
| B: the job exits with 0 on a missing daily index | Job only | Cannot fire: the execution succeeds | Stop the run |
| C: the workflow reads the log of the job | Workflow only | Can fire | Stop the run, if the log query finds the event |
| D: the workflow goes on after every failure of the job | Workflow only | Can fire | Go on, against the owner's decision |

- A keeps the error kind in the code that knows it, the summary of the run. The workflow reads one
  integer.
- B hides a date that leaves the window without data. The design of the window needs an alert on
  that date.
- C binds the workflow to the text of a log event and to the delay of the log index.
- D breaks the rule that the other failures stop the run.

### Consequences

- The binary and the workflow share the code 3. A `tofu test` reads the constant from the binary
  and compares it with the condition of the workflow.
- `daily-filings` has 2 attempts, so a run with code 3 runs the job twice. Both attempts read the
  same 4 dates. Every write is idempotent.
- On a gap, the gold files keep the data of the dates that have an index, and the site still gets
  a new build. Once the SEC publishes, a person reruns the dates of the gap with `ARKAD_FROM` and
  `ARKAD_TO`.
- A gap day ends with a passed `daily-run`. Until the alert on a failed `daily-filings` execution
  exists, nobody gets a page on such a day. The signals are the failed job execution and the
  `WARNING` event `daily_index_missing`.
- A `MissingFullIndexDate` still stops the run. The owner's decision names `MissingDailyIndex`
  only.

### Sources

- [STA-814](https://linear.app/state-machine/issue/STA-814), accessed 2026-12-09: the failed run
  `dbfd06f4` and its cause.
- [STA-814 comment `c86e75fc`](https://linear.app/state-machine/issue/STA-814#comment-c86e75fc-1ece-48a9-aba5-96a4e33bdebb),
  accessed 2026-12-09: the owner's decision.
- ([Cloud Run Admin API v1, `namespaces.executions`](https://cloud.google.com/run/docs/reference/rest/v1/namespaces.executions),
  accessed 2026-12-09): `ExecutionStatus` holds no exit code.
- ([Cloud Run Admin API v2, `projects.locations.jobs.executions.tasks`](https://cloud.google.com/run/docs/reference/rest/v2/projects.locations.jobs.executions.tasks),
  accessed 2026-12-09): `Task.lastAttemptResult.exitCode`.
- ([Cloud Run Admin API v2, `projects.locations.jobs.executions.tasks.list`](https://cloud.google.com/run/docs/reference/rest/v2/projects.locations.jobs.executions.tasks/list),
  accessed 2026-12-09): the list needs `run.tasks.list`.
- `sec/design/pipeline/ingestion_paths.md` and `deploy/` at commit `cd3d79ed`: the alert on a
  failed `daily-filings` execution is planned under "MVP Operations", and no
  `google_monitoring_*` resource exists.

## Amendment 2: The Run Catches the Error of the Connector and Fails After the Hook

| Field | Value |
| ----- | ----- |
| Status | Accepted by the owner on 2026-12-09 ([STA-814 comment `8b87ad36`](https://linear.app/state-machine/issue/STA-814#comment-8b87ad36-98d0-4074-bea7-44710315f596), accessed 2026-12-09) |
| Date | 2026-12-09 |
| Ticket | [STA-814](https://linear.app/state-machine/issue/STA-814), accessed 2026-12-09 |

### Context

Amendment 1 rests on a false fact. It says the connector `googleapis.run.v1.namespaces.jobs.run`
returns the execution after a failed task. The connector raises when the execution fails. The error
has the tag `OperationError` and holds the execution as `operation`. The run `dbfd06f4` of
2026-12-09 failed this way in its step `daily_filings`. So the check of the exit code after the
call never runs, and a gap day still stops the run before `silver-daily`.

Amendment 1 also ends a gap day with a passed run and a `WARNING` log. No alert exists on a failed
job or a failed workflow. So a passed run hides the dates that need a rerun.

The status of an execution holds counts of tasks, not an exit code. The exit code is on each task.
The Cloud Run Admin API v2 lists the tasks of an execution, and each task holds the code in
`lastAttemptResult.exitCode`.

### Decision

This amendment supersedes decision 2 of Amendment 1. Decisions 1 and 3 of Amendment 1, the exit
code 3 and the grant of `run.tasks.list`, stay.

1. **The step `daily_filings` of `daily-run` catches the error of the connector, lists the tasks of
   the failed execution through the Cloud Run Admin API v2, and reads the exit code of the one
   task.** On every code but 3, on an error without an execution, or if the read fails, the run
   fails before `silver-daily`, as decision 2 of the ADR says.
2. **On code 3, the run goes on to `silver-daily`, the export, and the deploy hook, and then fails
   with the event `missing_daily_index`.** The site gets the data of the dates with an index. The
   failed execution shows the gap until a person reruns its dates.

### Options Considered

How a gap day ends, chosen by the owner on 2026-12-09 (STA-814 comment `8b87ad36`):

| Option | State of `daily-run` | Signal without an alert |
| ------ | -------------------- | ----------------------- |
| **A (chosen): fail after the hook** | Failed, event `missing_daily_index` | The failed execution in the list of executions |
| B: pass with a `WARNING` log | Succeeded | A failed job execution and a log line |

- No alert exists on a failed job or a failed workflow. So under B, nothing in the list of
  executions shows the dates that need a rerun.

### Consequences

- Each run of a gap ends as failed, also after the site got a new build. A failed `daily-run` does
  not always mean that the site kept its last build: the event of the error says which case it is.
- The step `daily_filings` holds a second `try` of the workflow. Only it and `call_deploy_hook`
  catch an error, and a `tofu test` checks each path of both.

### Sources

- [STA-814 comment `8b87ad36`](https://linear.app/state-machine/issue/STA-814#comment-8b87ad36-98d0-4074-bea7-44710315f596),
  accessed 2026-12-09: the owner's choice to fail after the hook, and the acceptance of this
  decision.
- `gcloud workflows executions describe dbfd06f4-a8bd-44c4-b107-2023a9314a09 --workflow=daily-run
  --location=europe-west6`, run on 2026-12-09 in `arkad-dev-516509`: the error of step
  `daily_filings` has the tag `OperationError` and holds the execution `daily-filings-vsdmm` as
  `operation`.
- ([Cloud Run Admin API v2, `projects.locations.jobs.executions.tasks`](https://cloud.google.com/run/docs/reference/rest/v2/projects.locations.jobs.executions.tasks),
  accessed 2026-12-09): `Task.lastAttemptResult.exitCode`.
- `deploy/` at commit `1bafaee0`: no `google_monitoring_*` resource exists.

## Options Considered

| Option | Triggers | New workflow | `silver-daily` after a failed or slow `daily-filings` |
| ------ | -------- | ------------ | ----------------------------------------------------- |
| **A (chosen): one trigger, workflow `daily-run`** | 1 | Yes, about 50 lines | Does not start |
| B: two triggers, 07:13 UTC and 08:43 UTC | 2 | No | Starts anyway, on a day that can be partial |

- A orders the two parts by their result, not by the clock. A slow day of the SEC cannot make
  `silver-daily` read a partial day.
- B needs a margin that covers the worst case of `daily-filings`: 2 attempts of 30 minutes, plus
  the start of each attempt. Each change of the job terms changes the margin.
- B starts `silver-daily` after a failed extract. The transform then reads a day with some filings
  missing.

## Consequences

- `deploy/workflows/` holds a fourth workflow, `daily-run`. It runs as the same account as the
  other three.
- The account of Cloud Scheduler needs only `roles/workflows.invoker`. It runs no job.
- The execution of `daily-run` shows both parts of a day in one place.
- An alert on the daily run watches `daily-run`. An alert on `daily-filings` alone still works,
  because the job execution exists as before.

## Open Questions

- A production project with the same `sec_user_agent` runs at the same time as development. If the
  two runs together pass the rate limit of the SEC, the time becomes a variable of the module.

## Sources

- [STA-675](https://linear.app/state-machine/issue/STA-675), Definition of Done, accessed
  2026-12-03: the schedule starts `daily_filings`, then `silver-daily`, at the time of the design of
  the ingestion paths, 07:13 UTC. `git log -S '07:13 UTC' -- sec/design/pipeline/ingestion_paths.md`
  names commit `c2967c7` of 2026-12-01.
- `sec/src/bin/shared/run_dates.rs` on `main` at commit `e5eb7d9`: the scheduled run sets
  `ARKAD_FROM=yesterday-3`.
- `deploy/tofu/locals.tf` on `main` at commit `e5eb7d9`: the task timeout `1800s` and 2 attempts of
  `daily-filings`.
- The choice of the owner in the session of 2026-12-03, through a form: "One trigger".

## Amendment 3: The Run Fails After the Hook if the Benchmark Did Not Pass

| Field | Value |
| ----- | ----- |
| Date | 2026-12-28 |
| Decided by | The owner: each release gets a score automatically. The agent of STA-1105: the points below |
| Ticket | [STA-1105](https://linear.app/state-machine/issue/STA-1105), accessed 2026-12-28 |

### Context

`gold-export` scores each release against the answer key of the benchmark and logs a warning if a
figure is wrong or missing ([ADR 0190](0190-the-benchmark-is-a-module-of-data-quality-and-its-key-stays-private.md),
Amendment 3). A log line in a passed run hides the warning, as Amendment 2 says about a missing index.

### Decision

1. **`gold-export` exits with code 3 if it wrote the release, but the benchmark did not pass.** The
   same code covers an unread answer key and a key without a figure that counts. In both cases, the
   release has no score.
2. **On code 3, `daily-run` calls the deploy hook, and then fails with the event
   `benchmark_not_passed`.** A stock split can turn a correct figure into a wrong one until a person
   updates the key. A stop before the hook then keeps the new filings of all companies from the site
   (ADR 0190, Amendment 3, point 3). On every other failure of the export, the run fails before the
   hook.
3. **If a daily index is missing too, the run raises `missing_daily_index`.** A run raises one error
   only, and the context of this error says that the benchmark did not pass. A failed benchmark fails
   each later run too. A missing date can fail one run only, so its event must not hide.

### Consequences

- The site gets each release, also one that did not pass the benchmark.
- This replaces the consequence of ADR 0190, Amendment 3, that a warning reaches a person only if
  somebody reads the log. The list of executions shows the failed run.
- Each run ends as failed until a person fixes the rule or updates the answer key.
- The error of the run holds no score, no company, and no figure.

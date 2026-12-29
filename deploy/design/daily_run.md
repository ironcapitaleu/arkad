# Daily Run

The workflow `daily-run` runs the daily path once a day. It takes the filings of the last days into
the raw store, builds silver and gold, writes a release of the gold files, and starts a build of
the frontend. This document describes its steps and what happens when a step fails.
[`environments.md`](environments.md) lists the resources, and
[`daily_build.md`](../../gold/design/daily_build.md) describes the gold build and the export.

## Trigger

The Cloud Scheduler job `daily-run` starts the workflow at 07:13 UTC as `scheduler-runtime`
([ADR 0099](../../docs/adr/0099-one-trigger-starts-the-daily-run.md)). The workflow runs as
`workflow-runtime`. It takes no argument.

## Steps

```mermaid
flowchart LR
    filings["job daily-filings<br/>ARKAD_FROM=yesterday-3"] -- "exit code 0 or 3" --> silver["workflow silver-daily"]
    silver --> gold["workflow gold-daily<br/>parent_execution"]
    gold --> export["job gold-export<br/>GOLD_BUILD_ID"]
    export -- "exit code 0 or 3" --> secret["secret pages-deploy-hook"]
    secret --> hook["POST to the deploy hook<br/>of branch dev"]
    hook -- "after exit code 3 of daily-filings" --> missing["raise missing_daily_index"]
    hook -- "after exit code 3 of gold-export only" --> benchmark["raise benchmark_not_passed"]
```

| Step | Kind | Input | Result |
| ---- | ---- | ----- | ------ |
| `daily_filings` | Cloud Run job `daily-filings` | The override `ARKAD_FROM=yesterday-3` | The filings of the last 4 days in the raw store |
| `silver_daily` | Workflow `silver-daily` | No argument, so the default window | The silver datasets of the filed dates, and the series |
| `gold_daily` | Workflow `gold-daily` | `parent_execution`: the execution ID of this run | The tables of the dataset `gold`, and a result with `build_id` |
| `gold_export` | Cloud Run job `gold-export` | The override `GOLD_BUILD_ID`: the `build_id` of `gold-daily` | A release in `<project_id>-gold-files` and the pointer `latest.json` |
| `read_deploy_hook` | Secret Manager | The latest version of the secret `pages-deploy-hook` | The URL of the deploy hook of the branch `dev` of the Pages project `arkad-frontend` |
| `call_deploy_hook` | `POST` to the URL, 60 seconds timeout | No body | A build of `dev`, which downloads the release of `latest.json` |
| `check_missing_daily_index` | Raise, only after exit code 3 of `daily-filings` | The execution of `daily-filings` | The event `missing_daily_index` |
| `check_benchmark` | Raise, only after exit code 3 of `gold-export` | The execution of `gold-export` | The event `benchmark_not_passed` |

`daily-run` passes its execution ID as `parent_execution`, so step 0 of `gold-daily` skips this run
([`daily_build.md`](../../gold/design/daily_build.md), "Daily Order").

`build_id` is the execution ID of `gold-daily`, which returns it in its result. The export names
the release after it. The override sets the variable for this execution of the job only.

## Failure

Each step runs only after the step before it succeeded, with one exception for each of the two jobs
([ADR 0099](../../docs/adr/0099-one-trigger-starts-the-daily-run.md), Amendments 1 to 3):

- A connector of a workflow raises when the execution fails, so a failed `silver-daily` or
  `gold-daily` fails `daily-run`.
- The connector of a job raises an error with the tag `OperationError` when the execution fails.
  The error holds the execution as `operation`. The check step after `gold_export` also raises
  `job_execution_failed` if the execution has no succeeded task and `gold-export` did not exit with
  code 3.
- `daily-filings` exits with code 3 if each failure of its run is a date that failed with
  `MissingDailyIndex`, and with code 1 on every other failure. A date whose quarter listing names
  other daily files but not `index.YYYYMMDD.json` fails with `UnexpectedDailyIndexFormat`, so it
  exits with code 1 and fails the run before silver
  ([ADR 0125](../../docs/adr/0125-unexpected-daily-index-format-fails-the-run.md)). The step `daily_filings` catches the
  error of the connector. It lists the tasks of the failed execution through the Cloud Run Admin
  API v2 and reads `lastAttemptResult.exitCode` of the one task. A task without an exit code, such
  as one that never started, gets -1. On every code but 3, and on an error without an execution,
  the step raises the error of the connector again. If the request fails, or its body holds no
  task, the run fails at that step. A failed request raises the error of the request. A body
  without a task raises the error of the read.
- On code 3, the run goes on to `silver_daily`, the export, and the hook call. After the hook call,
  `check_missing_daily_index` raises the event `missing_daily_index`. So the site gets the data of
  the dates with an index. Each run of the gap ends as failed until a person reruns the dates of
  the gap. If a later step up to the hook call fails, its error ends the run, and the run raises no
  `missing_daily_index`.
- A result of `gold-daily` without a `build_id` that is a string and not empty raises
  `missing_build_id` before the export.
- `gold-export` exits with code 3 if it wrote the release, but a required benchmark did not pass
  or the job did not read its answer key
  ([`daily_build.md`](../../gold/design/daily_build.md), "Benchmark of a Release"). The step
  `gold_export` reads the code as `daily_filings` does. On code 3, the run calls the hook, and then
  `check_benchmark` raises the event `benchmark_not_passed`. So the site gets the release, and the
  failed run shows that a required benchmark did not pass. If the hook call fails, the run raises
  `deploy_hook_failed` and no `benchmark_not_passed`.
- If both jobs exit with code 3, the run raises only `missing_daily_index`, and
  `benchmark_not_passed` in its context is `true`. If a required benchmark fails, each
  later run fails too, but no later run reads the first date of the window, `yesterday-3`, again.
- Every other failure of the export raises before the run reads the secret. So no hook call follows a
  failed export, and the site keeps its last build.

No step retries. To repeat a failed step, a person starts `daily-run` again, which runs every step
([`../README.md`](../README.md), "Run by Hand").

## Deploy Hook

The URL of the hook holds its secret. A `POST` to it starts a build of one branch and grants nothing
else ([ADR 0109](../../docs/adr/0109-gold-files-fetched-by-the-pages-build.md)). The run handles
the URL in four ways:

- It reads the URL from Secret Manager at run time. No file and no OpenTofu state holds it.
- It removes whitespace at the end of the value, such as the newline that `echo` adds when a person
  stores it.
- It sends the request only if the URL matches
  `^https://api\.cloudflare\.com/client/v4/pages/webhooks/deploy_hooks/[A-Za-z0-9-]+$`. A value of
  another form raises `invalid_deploy_hook`, and the run sends no request.
- An error of the request raises `deploy_hook_failed` with the status code only, so the error of
  the execution holds no URL. The result of the run holds the status code, not the URL.

The secret has no version until a person stores the URL of the hook
([`../README.md`](../README.md), "Store the Deploy Hook"). Until then, `read_deploy_hook` fails each
run after the export, and the release and `latest.json` stay in the bucket. In production, no
person stores a URL, because a GitHub workflow of the frontend calls the hook of `main` (ADR 0109,
Amendment 3). So each `daily-run` of production fails at `read_deploy_hook`, after the export writes
the release. Neither the OpenTofu
provider of Cloudflare nor the Cloudflare API creates a deploy hook. The API only starts one
([Cloudflare API schema](https://github.com/cloudflare/api-schemas/blob/main/openapi.json),
accessed 2026-12-05).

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
    export --> secret["secret pages-deploy-hook"]
    secret --> hook["POST to the deploy hook<br/>of branch dev"]
```

| Step | Kind | Input | Result |
| ---- | ---- | ----- | ------ |
| `daily_filings` | Cloud Run job `daily-filings` | The override `ARKAD_FROM=yesterday-3` | The filings of the last 4 days in the raw store |
| `list_daily_filings_tasks` | `GET` of the tasks of the execution, only after a failed execution | The execution name of `daily_filings` | The exit code of `daily-filings` |
| `silver_daily` | Workflow `silver-daily` | No argument, so the default window | The silver datasets of the filed dates, and the series |
| `gold_daily` | Workflow `gold-daily` | `parent_execution`: the execution ID of this run | The tables of the dataset `gold`, and a result with `build_id` |
| `gold_export` | Cloud Run job `gold-export` | The override `GOLD_BUILD_ID`: the `build_id` of `gold-daily` | A release in `<project_id>-gold-files` and the pointer `latest.json` |
| `read_deploy_hook` | Secret Manager | The latest version of the secret `pages-deploy-hook` | The URL of the deploy hook of the branch `dev` of the Pages project `arkad-frontend` |
| `call_deploy_hook` | `POST` to the URL, 60 seconds timeout | No body | A build of `dev`, which downloads the release of `latest.json` |

`daily-run` passes its execution ID as `parent_execution`, so step 0 of `gold-daily` skips this run
([`daily_build.md`](../../gold/design/daily_build.md), "Daily Order").

`build_id` is the execution ID of `gold-daily`, which returns it in its result. The export names
the release after it. The override sets the variable for this execution of the job only.

## Failure

Each step runs only after the step before it succeeded, with one exception for `daily_filings`
([ADR 0099](../../docs/adr/0099-one-trigger-starts-the-daily-run.md), Amendment 1):

- A connector of a workflow raises when the execution fails, so a failed `silver-daily` or
  `gold-daily` fails `daily-run`.
- The connector of a job returns the execution also after a failed task. So a check step after
  each job raises the event `job_execution_failed` when the execution has no succeeded task.
- `daily_filings` exits with code 3 if each failure of its run is a date that failed with
  `MissingDailyIndex`, and with code 1 on every other failure. The connector returns no exit code,
  so after a failed execution the run lists the tasks of the execution through the Cloud Run Admin
  API v2 and reads `lastAttemptResult.exitCode` of the one task. On code 3, the run logs the event
  `daily_index_missing` as `WARNING` and goes on to `silver_daily`. On every other code, it raises
  `job_execution_failed` with the code. A task without an exit code, such as one that never
  started, gets -1. If the request fails, or its body holds no task, the run fails at that step.
- A result of `gold-daily` without a `build_id` that is a string and not empty raises
  `missing_build_id` before the export.
- A failed export raises before the run reads the secret. So no hook call follows a failed export,
  and the site keeps its last build.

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
person stores a URL, because ADR 0109 leaves the hook of `main` open. So each `daily-run` of
production fails at `read_deploy_hook`, after the export writes the release. Neither the OpenTofu
provider of Cloudflare nor the Cloudflare API creates a deploy hook. The API only starts one
([Cloudflare API schema](https://github.com/cloudflare/api-schemas/blob/main/openapi.json),
accessed 2026-12-05).

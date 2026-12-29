# Deployment

This folder holds the files that deploy the jobs of the data pipeline to Google Cloud
([ADR 0084](../docs/adr/0084-deployment-files-in-deploy.md)). No file holds a project ID, a
secret, or a key. The deploy commands pass each value as a variable.

[`design/environments.md`](design/environments.md) describes the environments `development` and `production`,
their identities, and the path from a merge to a running job.

[`tofu/`](tofu/README.md) holds the OpenTofu configuration of every environment, and the script
that prepares a project for it.

## Agent Sessions

An agent session in the cloud environment `arkad` reaches the dev project through the network
secret "GCP access token" ([ADR 0089](../docs/adr/0089-stored-key-for-agent-sessions-in-dev.md)).
The environment sets `CLOUDSDK_CORE_PROJECT` to the dev project and `CLOUDSDK_AUTH_ACCESS_TOKEN`
to a placeholder that the proxy replaces. So `gcloud` works with no login step:

```bash
gcloud storage buckets list
```

## Workflows

`workflows/` holds one Cloud Workflows workflow per file. The file name is the name of the
workflow.

| Workflow | Started by | Runs |
| -------- | ---------- | ---- |
| `daily-run` | Cloud Scheduler, once a day at 07:13 UTC | The job `daily-filings` with `ARKAD_FROM=yesterday-3`, then `silver-daily`, `gold-daily`, the job `gold-export`, and the deploy hook. Each step runs only if the step before it succeeded. The run goes on and fails after the hook call in two cases: `daily-filings` failed only on dates without a daily index, or `gold-export` failed only on a required benchmark ([ADR 0099](../docs/adr/0099-one-trigger-starts-the-daily-run.md), [`design/daily_run.md`](design/daily_run.md)) |
| `silver-daily` | `daily-run`, or a person | `leased-job` for `transform-daily`, then for `series` |
| `silver-backfill` | A person | `leased-job` for `transform-notes`, then for `series` |
| `leased-job` | `silver-daily` and `silver-backfill` | The plan step, the lease check, the worker step, and the lease delete of one job kind |

A failed transform does not stop the series step, also after a busy transform lease
([ADR 0034, Amendment 1](../docs/adr/0034-transform-jobs-chained-by-a-workflow.md#amendment-1-a-busy-lease-stops-only-its-job-kind)).
The path workflow then fails after the series step. If both fail, the error
`silver_steps_failed` holds both errors. [ADR 0034](../docs/adr/0034-transform-jobs-chained-by-a-workflow.md) sets the chain, and
[ADR 0085](../docs/adr/0085-one-workflow-runs-each-leased-job.md) sets `leased-job`.

### A Run of `leased-job`

1. It fails if `tasks_from` is neither `units` nor `run_tasks`. It reads the Cloud Run job
   `<kind>-work`. If its parallel tasks, its attempts, or the memory of
   its container differ from the terms in the table below, the workflow fails. The plan step
   computes the expiry of the lease from the parallel tasks, the task timeout, and the attempts.
2. It runs one task of `<kind>-plan`, with `ARKAD_JOB_STEP=plan`, the variables of both steps, and
   the variables of the plan step. The task timeout is 10 minutes.
3. It reads the object `leases/<kind>` of the control bucket and its GCS generation. It lists the
   plans of the job kind from the plan of the lease, and takes the plan with the highest name as
   the latest plan. The plan step writes the plan before it ends, so the latest plan is the plan
   it logged.
4. It ends without a worker step if the lease does not exist, if it names another plan than the
   latest plan, or if it expires before one task timeout plus 1 minute from now
   ([ADR 0070, Amendment 3](../docs/adr/0070-shape-of-a-transform-plan.md#amendment-3-the-workflow-learns-of-a-run-without-units-from-the-lease)).
   It logs `worker_step_skipped` with the reason.
5. It reads the task count of the plan, and runs `<kind>-work` with that many tasks,
   `ARKAD_JOB_STEP=work`, `ARKAD_PLAN`, the variables of both steps, and the task timeout of the
   lease terms. A transform plan has one task per entry of `units`. A series plan names its count
   in `run_tasks`. The workflow reads `run_tasks` from the first KiB of the plan, because the
   entities of a base plan can pass the 512 KB that a workflow holds in its variables.
6. It deletes `leases/<kind>` with the generation of step 3, also after a failed read of the plan
   or a failed worker step. A lease that no longer exists counts as deleted. Then it fails if the
   read or the worker step failed.

The lease object is the object that `GcsLeaseRepository` of `storage` writes: the JSON of a
`Lease` at `leases/<kind>`, with the generation that GCS gives it.

### Job Kinds

| Job kind | Variables of both steps | Variables of the plan step | Parallel tasks | Task timeout | Attempts | Memory of a worker task |
| -------- | ----------------------- | -------------------------- | -------------- | ------------ | -------- | ----------------------- |
| `transform-daily` | `ARKAD_JOB_KIND=transform-daily` | `ARKAD_UNITS=<units>` if the argument `units` is set. The binary accepts only `all`. `ARKAD_FROM=<from>` if the argument `from` is set, and `ARKAD_TO=<to>` if `to` is set, for a lookback run | 4 | 1 hour | 2 | 4 GiB ([ADR 0105](../docs/adr/0105-memory-of-a-transform-daily-task.md)) |
| `transform-notes` | `ARKAD_JOB_KIND=transform-notes` | None | 8 ([ADR 0098, Amendment 3](../docs/adr/0098-eight-parallel-series-tasks.md#amendment-3-eight-notes-tasks-of-4-gib)) | 1 hour | 2 | 4 GiB and 2 CPU ([ADR 0098, Amendment 3](../docs/adr/0098-eight-parallel-series-tasks.md#amendment-3-eight-notes-tasks-of-4-gib)) |
| `series` | None | `ARKAD_SERIES_MODE=base` if the argument `series_mode` is `base` | 4 ([ADR 0098, Amendment 2](../docs/adr/0098-eight-parallel-series-tasks.md#amendment-2-four-series-tasks-of-8-gib)) | 30 minutes | 2 | 8 GiB and 2 CPU ([ADR 0081, Amendment 1](../docs/adr/0081-memory-of-a-series-task.md#amendment-1-a-series-task-gets-8-gib-and-2-cpu)) |

Both path workflows take the argument `series_mode`. Any value other than `base` fails the
workflow before the transform starts.

The terms come from "Jobs and Steps" and "Time per Task" in
[`silver_writer_and_jobs.md`](../sec/design/pipeline/silver_writer_and_jobs.md). Unit tests of
the `transform` and `series` binaries check that `silver-daily` and `silver-backfill` pass their
parallel tasks, task timeout, and attempts.

### Cloud Run Jobs

[`tofu/jobs.tf`](tofu/jobs.tf) defines every Cloud Run job of the data path in the region of the
workflows. Each job kind has two jobs, `<kind>-plan` and `<kind>-work`. The extract paths have one
job each. The variable `images` of the module pins the image of each binary by digest.

| Job | Image | Account | Memory | CPU | Parallel tasks | Task timeout | Attempts |
| --- | ----- | ------- | ------ | --- | -------------- | ------------ | -------- |
| `<kind>-plan` | `transform` or `series` | `transform-runtime` | 512 MiB, 2 GiB for `series-plan` ([ADR 0130](../docs/adr/0130-memory-of-the-series-plan-step.md)) | 1 | 1 | 10 minutes | 1 |
| `<kind>-work` | `transform` or `series` | `transform-runtime` | "Job Kinds" | 1, or 2 if the memory is more than 4 GiB. `transform-notes-work` has 2 | "Job Kinds" | "Job Kinds" | "Job Kinds" |
| `backfill` | `backfill` | `extract-runtime` | 8 GiB | 2 | 1 | 12 hours | 2 |
| `daily-filings` | `daily-filings` | `extract-runtime` | 1 GiB | 1 | 1 | 30 minutes | 2 |

A job runs one task unless an execution sets the task count. `leased-job` sets the task count of a
worker step from the plan. Cloud Run counts retries, so `max_retries` is the attempts minus 1. A
plan job runs one attempt. If the plan step fails, `leased-job` fails, and the next run plans again.
The sizes of the extract jobs are the estimates of
[`ingestion_paths.md`](../sec/design/pipeline/ingestion_paths.md), "Deployment". Cloud Run requires
2 CPUs for more than 4 GiB of memory.

The jobs of `backfill`, `daily-filings`, and `transform` mount the raw store bucket at `/mnt/raw`
and set `ARKAD_STORAGE_ROOT` to that path. The mount is read-only for `transform-runtime`. `series`
reads no raw store, so its jobs have no mount. The jobs of `transform` and `series` set
`ARKAD_DATASET_ROOT` and `ARKAD_CONTROL_ROOT` to `gs://<bucket>`, with no prefix.
[`design/environments.md`](design/environments.md), "Data Path from Bronze to Silver", names their
values. A Cloud Storage mount has no hard links, so on Cloud Run a path fails at startup. The binary
takes the lease as the object `leases/<kind>` of the control bucket, where step 3 reads it with its
generation.

Each job also sets the variables that follow from its name: `ARKAD_JOB_STEP` on the jobs of `transform`
and `series`, and `ARKAD_JOB_KIND` on the jobs of `transform`. So a manual execution of a plan job
needs no override. `leased-job` sets the same values. The extract jobs set `ARKAD_SEC_USER_AGENT`
from the variable `sec_user_agent` of the module.

### Variables

| Variable | Set on | Meaning |
| -------- | ------ | ------- |
| `ARKAD_STORAGE_ROOT` | The jobs of `backfill`, `daily-filings`, and `transform` | The raw store: a path, or `gs://<bucket>/<prefix>` with an optional prefix. `data` if unset or empty |
| `ARKAD_DATASET_ROOT` | The jobs `<kind>-plan` and `<kind>-work` | The datasets: a path, or `gs://<bucket>`. `datasets` if unset or empty |
| `ARKAD_CONTROL_ROOT` | The jobs `<kind>-plan` and `<kind>-work` | The plans, the done objects, and the leases: a path, or `gs://<bucket>`. `control` if unset or empty |
| `ARKAD_CONTROL_BUCKET` | `leased-job` | The bucket that holds `leases/<kind>` and `plans/<kind>/<plan id>.json`. It names the bucket of `ARKAD_CONTROL_ROOT` |
| `ARKAD_GCS_STORAGE_URL` | No job | The base URL of a GCS emulator, such as `http://localhost:4443`. `backfill`, `daily_filings`, `transform`, and `series` read it when a store names `gs://`. `RunToken` sends a fixed placeholder token when the variable is set, and runs no `gcloud`. So the variable must not point to a Google endpoint. If the variable is unset, the GCS JSON API is `https://storage.googleapis.com`. A value that is empty, is no URL, or takes no path fails |

The workflows read the project and the region from the built-in variables
`GOOGLE_CLOUD_PROJECT_ID` and `GOOGLE_CLOUD_LOCATION`.

### Deploy

The OpenTofu module deploys each file of `workflows/` as the workflow of its name, and the Cloud
Scheduler job `daily-run` ([`tofu/README.md`](tofu/README.md)). A change to a file reaches an
environment on its next apply. `workflows.tf` sets `ARKAD_CONTROL_BUCKET` of `leased-job` to the
control bucket.

Every workflow runs as `workflow-runtime`. It has these roles:

- `roles/run.jobsExecutorWithOverrides` to run the jobs and to set their overrides
- the custom role `jobReader`, which holds only `run.jobs.get`, `run.executions.get`, and
  `run.tasks.list`, to read the jobs, to wait for the end of each execution, and to read the exit
  code of `daily-filings` and of `gold-export`
- `roles/workflows.invoker` to start `leased-job`, `silver-daily`, and `gold-daily`
- `roles/logging.logWriter` for `sys.log`
- `roles/storage.objectViewer` on the control bucket, to read the leases and the plans
- the custom role `leaseDeleter`, which holds only `storage.objects.delete`, on `leases/` of the
  control bucket
- `roles/secretmanager.secretAccessor` on the secret `pages-deploy-hook`, to read the URL of the
  deploy hook

Cloud Scheduler starts `daily-run` as `scheduler-runtime`, which has `roles/workflows.invoker` only.

### Store the Deploy Hook

The Pages project `arkad-frontend` has one deploy hook per site. A person creates each hook, and the
URL lives where its caller reads it
([ADR 0109](../docs/adr/0109-gold-files-fetched-by-the-pages-build.md)):

| Hook | Branch | Site | Caller | Where the URL lives |
| ---- | ------ | ---- | ------ | ------------------- |
| `daily-run` | `dev` | `arkadic.dev` | The workflow `daily-run` | The secret `pages-deploy-hook` in Secret Manager |
| `production-data` | `main` | `arkadic.com` | The GitHub workflow `production-data.yaml` of `ironcapitaleu/frontend` | The secret `PRODUCTION_DEPLOY_HOOK_URL` of that repository |

GitHub runs the schedule of `production-data.yaml` only from the file on the branch `main` of the
frontend.

Never store the URL of `production-data` in `pages-deploy-hook`. `daily-run` calls the URL in the
latest version of that secret. If that URL is the hook of `main`, `daily-run` builds `main`, and
`arkadic.dev` gets no new data.

**The hook `daily-run`.** OpenTofu creates the secret `pages-deploy-hook` without a value. Store the
URL as a version of the secret, in the project of development only:

1. In the Cloudflare dashboard, open **Workers & Pages**, then the project `arkad-frontend`, then
   **Settings** > **Build**, and select **Add deploy hook**
   ([Deploy Hooks](https://developers.cloudflare.com/pages/configuration/deploy-hooks/), accessed
   2026-12-05).
2. Name the hook `daily-run`, set the branch to `dev`, and copy the URL.
3. Store the URL. `read -rs` keeps it out of the shell history and the screen, and `printf '%s'`
   adds no newline:

```bash
read -rs HOOK_URL
printf '%s' "$HOOK_URL" | gcloud secrets versions add pages-deploy-hook --project=arkad-dev-516509 --data-file=-
unset HOOK_URL
```

**The hook `production-data`.** Store the URL as a secret of the frontend repository:

1. In the same settings of `arkad-frontend`, select **Add deploy hook**.
2. Name the hook `production-data`, set the branch to `main`, and copy the URL.
3. Store the URL. This command asks for it and does not show it:

```bash
gh secret set PRODUCTION_DEPLOY_HOOK_URL --repo ironcapitaleu/frontend
```

The URL is the secret of the hook. Never put it in a file, a ticket, or a chat. If the URL leaks,
delete the hook, create a new one, and store its URL in the same place.

### Run by Hand

`silver-backfill` and `silver-daily` never run at the same time. `series-work` of one path workflow
(32 GiB) and `transform-notes-work` of the other (32 GiB) take more than the Cloud Run quota of
40 GiB in the region of development ([ADR 0098](../docs/adr/0098-eight-parallel-series-tasks.md)).
Start `silver-backfill` only while no `silver-daily` runs. Before you start it, pause the schedule:

```bash
gcloud scheduler jobs pause daily-run --location="$REGION"
```

After `silver-backfill` ends, resume the schedule. An apply leaves a paused schedule paused.

```bash
gcloud scheduler jobs resume daily-run --location="$REGION"
```

To start the daily run out of its schedule, as Cloud Scheduler does:

```bash
gcloud scheduler jobs run daily-run --location="$REGION"
```

```bash
gcloud workflows run silver-daily --location="$REGION" --data='{"units":"all"}'
```

A lookback run transforms a range of past filed dates. Run `daily_filings` over the same range
first, so the raw store holds the filings that the SEC added:

```bash
gcloud workflows run silver-daily --location="$REGION" --data='{"from":"yesterday-30"}'
```

```bash
gcloud workflows run silver-backfill --location="$REGION" --data='{"series_mode":"base"}'
```

```bash
gcloud workflows run silver-backfill --location="$REGION"
```

### Run on a Local Disk

A local run uses the same binaries as Cloud Run, with paths as locations. The raw store must hold
a Notes file below `data/sec/notes/`, as `backfill` stores it. Build the binaries:

```bash
cargo build --release -p sec --features tracing-logging --bin transform --bin series
```

Set the locations:

```bash
export ARKAD_STORAGE_ROOT=data ARKAD_DATASET_ROOT=datasets ARKAD_CONTROL_ROOT=control
```

Run the plan step of `transform-notes`. Its event `transform_plan_written` logs `plan_id`,
`units`, and `lease_generation`:

```bash
ARKAD_JOB_KIND=transform-notes ARKAD_JOB_STEP=plan target/release/transform
```

Run each task of the worker step, with `CLOUD_RUN_TASK_INDEX` from 0 to `units` minus 1:

```bash
ARKAD_JOB_KIND=transform-notes ARKAD_JOB_STEP=work ARKAD_PLAN="$PLAN_ID" CLOUD_RUN_TASK_INDEX=0 CLOUD_RUN_TASK_COUNT="$UNITS" target/release/transform
```

No workflow deletes the lease of a local run. After every task ends, mark the generation of the
plan as deleted, as `FilesystemLeaseRepository` does. The next plan step then takes the next
generation:

```bash
touch "control/leases/transform-notes/$LEASE_GENERATION.deleted"
```

Run `series` the same way. Its event `series_plan_written` logs `plan_id`, `run_tasks`, and
`lease_generation`:

```bash
ARKAD_JOB_STEP=plan target/release/series
```

```bash
ARKAD_JOB_STEP=work ARKAD_PLAN="$PLAN_ID" CLOUD_RUN_TASK_INDEX=0 CLOUD_RUN_TASK_COUNT="$RUN_TASKS" target/release/series
```

```bash
touch "control/leases/series/$LEASE_GENERATION.deleted"
```

A second run of both jobs on the same stores skips the unit of each unchanged Notes file, and
plans a `delta` series run. The test `sec/tests/it/silver_run.rs` runs both runs on a local disk, and
against a GCS emulator with `gs://` locations and `ARKAD_GCS_STORAGE_URL`. CI runs the emulator
tests with `fake-gcs-server` 1.56.1. It honors `ifGenerationMatch` on an upload, but not on a
delete, so the tests do not check a delete of a lease of another generation.

### Run on GCS From a Laptop

A run from a laptop uses the binaries of "Run on a Local Disk", with `gs://` locations. Outside
Cloud Run, a binary takes its access token from the `gcloud` login. The login needs read access
to the raw bucket, and read and write access to the datasets bucket and the control bucket. Leave
`ARKAD_GCS_STORAGE_URL` unset. Set the bucket names:

```bash
export RAW_BUCKET=<raw bucket> DATASET_BUCKET=<datasets bucket> CONTROL_BUCKET=<control bucket>
```

The raw store must hold a Notes file below `sec/notes/`. A raw store on a local disk has the same
layout as the bucket. Set the quarter of the Notes file:

```bash
export QUARTER=2026q4
```

Copy the Notes file and its metadata:

```bash
gcloud storage cp "data/sec/notes/${QUARTER}_notes.zip" "data/sec/notes/${QUARTER}_notes.zip.meta.json" "gs://$RAW_BUCKET/sec/notes/"
```

The run takes the lease of each job kind, as `silver-daily` does. Pause the schedule as in "Run by
Hand" before the first plan step, and resume it after the last lease delete.

Set the locations:

```bash
export ARKAD_STORAGE_ROOT="gs://$RAW_BUCKET" ARKAD_DATASET_ROOT="gs://$DATASET_BUCKET" ARKAD_CONTROL_ROOT="gs://$CONTROL_BUCKET"
```

Run the plan step and every task of the worker step as on a local disk:

```bash
ARKAD_JOB_KIND=transform-notes ARKAD_JOB_STEP=plan target/release/transform
```

```bash
ARKAD_JOB_KIND=transform-notes ARKAD_JOB_STEP=work ARKAD_PLAN="$PLAN_ID" CLOUD_RUN_TASK_INDEX=0 CLOUD_RUN_TASK_COUNT="$UNITS" target/release/transform
```

After every task ends, delete the lease with the generation of the plan, as `leased-job` does:

```bash
gcloud storage rm --if-generation-match="$LEASE_GENERATION" "gs://$CONTROL_BUCKET/leases/transform-notes"
```

Run `series` the same way:

```bash
ARKAD_JOB_STEP=plan target/release/series
```

```bash
ARKAD_JOB_STEP=work ARKAD_PLAN="$PLAN_ID" CLOUD_RUN_TASK_INDEX=0 CLOUD_RUN_TASK_COUNT="$RUN_TASKS" target/release/series
```

```bash
gcloud storage rm --if-generation-match="$LEASE_GENERATION" "gs://$CONTROL_BUCKET/leases/series"
```

A first run on empty datasets logs the events that `sec/tests/it/silver_run.rs` expects of a first
run. A second run logs the events of a second run.

### Run `leased-job` on Cloud Run

The jobs read the raw store through the mount `/mnt/raw`, so the Notes file must be in the raw
bucket below `sec/notes/`, as above. If the datasets already hold the unit of the Notes file, the
plan step plans the unit, and its task skips it. A run of `leased-job` uses as much Cloud Run
memory as a path workflow. Start it only while no `silver-daily` and no `silver-backfill` runs.
Pause the schedule as in "Run by Hand". Start `leased-job` for `transform-notes`, with the argument that
`silver-backfill` passes:

```bash
gcloud workflows run leased-job --location="$REGION" --data='{"kind":"transform-notes","env":[{"name":"ARKAD_JOB_KIND","value":"transform-notes"}],"tasks_from":"units","terms":{"parallel_tasks":8,"task_timeout_seconds":3600,"attempts":2,"memory":"4Gi"}}'
```

Then start it for `series`:

```bash
gcloud workflows run leased-job --location="$REGION" --data='{"kind":"series","env":[],"tasks_from":"run_tasks","terms":{"parallel_tasks":4,"task_timeout_seconds":1800,"attempts":2,"memory":"8Gi"}}'
```

If the run has a worker step, its result names `plan_id` and `tasks`. The lease exists from the
plan step until the end of the worker step, so list it in that time:

```bash
gcloud storage ls "gs://$CONTROL_BUCKET/leases/"
```

After both runs end, resume the schedule as in "Run by Hand". Then list the plans, the done
objects, and the units:

```bash
gcloud storage ls -r "gs://$CONTROL_BUCKET/plans/"
```

```bash
gcloud storage ls -r "gs://$DATASET_BUCKET/"
```

The logs of the tasks hold one event per unit or task, with the row counts, and every event of
level `warn` or `error`:

```bash
gcloud logging read 'resource.type="cloud_run_job" AND (jsonPayload.event=("unit_written" OR "unit_skipped" OR "unit_failed" OR "series_task_finished" OR "series_task_failed") OR jsonPayload.level=("warn" OR "error"))' --freshness=1h --format=json
```

## Database Migrations

On a merge to `main`, `cd.yaml` calls `deploy-tofu.yml`. Its job `migrate` runs `supabase db push`
against the Supabase project of `development`, after the plan and before the apply
([ADR 0077](../docs/adr/0077-migrations-through-the-supabase-cli.md), Amendment 1).

- **New migrations only.** The database lists each migration that ran in
  `supabase_migrations.schema_migrations`, and the push skips it.
- **A failed migration changes nothing.** The database undoes the whole file, the job fails, and the
  apply does not run. The old revision of `api` keeps the traffic. Migrations before the failed one in
  the same run stay.
- **The password** comes from the secret `api-database-url` in Secret Manager. The job reads it as
  `deployer` and masks it in the log.
- **A paused project** fails the job. Restore the project in the dashboard of Supabase, and run the
  job again.

Follow these rules for a new migration:

1. Write each migration so that the running revision of `api` still works with it. To drop a column or a
   table, first merge the code that no longer uses it. Drop it in a later merge.
2. Never edit or delete a migration that ran. To change its result, add a new migration.
3. Before you merge, compare your migration with the newest file in `supabase/migrations/` on `main`.
   If your timestamp is older, rename your file with a newer one. Otherwise the push rejects it, and
   each later deploy fails until a merge renames the file.

## Roll Back `api`

If a new revision of `api` is faulty, send the traffic back to the previous revision. This takes
seconds and holds only until the next deploy:

1. List the revisions. The newest one is first:

   ```bash
   gcloud run revisions list --service=api --region=<region> --project=<project_id>
   ```

2. Send all traffic to the previous one:

   ```bash
   gcloud run services update-traffic api --to-revisions=<revision>=100 --region=<region> --project=<project_id>
   ```

3. Revert the faulty commit on `main` before the next merge. Each deploy sends the traffic to the
   latest revision again. If the commit added a migration, keep its file in the revert.

A rollback does not undo these changes in the database:

- **Migrations.** The tables stay as the newest migration left them. To undo one, add a new migration.
  If the push fails with "Remote migration versions not found in local migrations directory", put the
  missing file back. Do not run the `migration repair` command that the CLI suggests, because it only
  changes the list of migrations.
- **Data.** Each row that the faulty revision wrote stays, such as an API key or a count of calls.

After each deploy, the job `apply` calls `/health` of the service for about 10 minutes at
most, and fails if it never answers `200`. It does not roll back. `/health` does not check the
database.

## Supabase Settings

`.github/workflows/supabase-config.yml` pushes `supabase/config.toml` and the mail templates of
`supabase/templates/` to the Supabase project of an environment, with `supabase config push`.
OpenTofu creates the project and sets none of its settings
([ADR 0126](../docs/adr/0126-supabase-settings-from-config-toml.md)).

- **On a merge to `main`**, `cd.yaml` runs the push against `development`. The job runs
  `supabase config diff`, then `supabase config push --yes`. The CLI documents that a push with no
  change asks nothing and writes nothing.
- **On a pull request** that changes `config.toml`, a template, or `supabase-config.yml`, the job
  runs only `supabase config diff` against `development`. Its log shows each setting that the merge
  would change, except a secret.
- **`production`** has no push yet. It follows with the deploy path of `production`
  ([STA-1116](https://linear.app/state-machine/issue/STA-1116), accessed 2026-12-26).

The push writes the sections that `config push` can write: `[api]`, `[db.settings]`,
`[db.network_restrictions]`, `[db.ssl_enforcement]`, `[auth]` with the mail templates, and
`[storage]`. It writes only what `config.toml` declares. The shared pooler keeps the defaults of
Supabase, because `config push` cannot write `[db.pooler]`.

### Values

The job reads these values of the GitHub environment. `config.toml` reads each `SUPABASE_AUTH_*`
value with `env()`.

| Name | Kind | Meaning |
| ---- | ---- | ------- |
| `SUPABASE_ACCESS_TOKEN` | Secret | A personal access token of Supabase, of a member of the organization |
| `SUPABASE_PROJECT_REF` | Variable | The reference of the project, the output `project_ref` of [`tofu/supabase/`](tofu/supabase/README.md) |
| `SUPABASE_AUTH_SITE_URL` | Variable | The site URL, such as `https://arkadic.dev`, without a path or a trailing slash. The mails link to `<site URL>/auth/confirm`. `api` reads the company data below `<site URL>/data`, and only the pages of this site can call the routes under `/v1/account` from a browser ([`tofu/README.md`](tofu/README.md), "GitHub Environments") |
| `SUPABASE_AUTH_REDIRECT_URL` | Variable | The allowed redirect URL, such as `https://arkadic.dev/**` |
| `SUPABASE_AUTH_EMAIL_SMTP_ENABLED` | Variable | `true`, to send through `SUPABASE_AUTH_EMAIL_SMTP_*`. On the Free plan, Supabase rejects the mail templates without a custom SMTP server ([ADR 0127](../docs/adr/0127-supabase-free-plan.md), Amendment 1) |
| `SUPABASE_AUTH_EMAIL_SMTP_HOST`, `_USER`, `_ADMIN_EMAIL`, `_SENDER_NAME` | Variables | The mail server |
| `SUPABASE_AUTH_EMAIL_SMTP_PASS` | Secret | The password of the mail server |
| `SUPABASE_AUTH_EXTERNAL_GOOGLE_ENABLED`, `SUPABASE_AUTH_EXTERNAL_GITHUB_ENABLED` | Variables | `true` to offer the sign-in with the provider, or `false` |
| `SUPABASE_AUTH_EXTERNAL_GOOGLE_CLIENT_ID`, `SUPABASE_AUTH_EXTERNAL_GITHUB_CLIENT_ID` | Variables | The client ID of each OAuth app, when the provider is on |
| `SUPABASE_AUTH_EXTERNAL_GOOGLE_SECRET`, `SUPABASE_AUTH_EXTERNAL_GITHUB_SECRET` | Secrets | The client secret of each OAuth app, when the provider is on |
| `SUPABASE_AUTH_OAUTH_SERVER_ENABLED` | Variable | `true` to let AI clients sign a person in through Supabase Auth, or `false`. Without the variable, the server is off. Follow ["Switch On the OAuth Server"](#switch-on-the-oauth-server) |
| `SUPABASE_AUTH_OAUTH_SERVER_ALLOW_DYNAMIC_REGISTRATION` | Variable | `true` to let any OAuth client register itself, or `false`. Without the variable, registration is off. Set it to `true` only in step 9 of ["Switch On the OAuth Server"](#switch-on-the-oauth-server) |

- The first five values, each `SUPABASE_AUTH_EMAIL_SMTP_*` value, and both switches
  `SUPABASE_AUTH_EXTERNAL_*_ENABLED` are required. If a provider is on, its client ID and its secret
  are required too. If one of these is empty, the job fails and names it, before the CLI runs. The
  exceptions are `SUPABASE_AUTH_EMAIL_SMTP_HOST`, `_USER`, `_PASS`, `_ADMIN_EMAIL`, and
  `_SENDER_NAME`: the job does not check them.
- The job also fails if `SUPABASE_AUTH_EMAIL_SMTP_ENABLED`, a switch
  `SUPABASE_AUTH_EXTERNAL_*_ENABLED`, or a variable `SUPABASE_AUTH_OAUTH_SERVER_*` is not exactly
  `true` or `false`.
- If registration is on while the OAuth server is off, the job first pushes the settings, which closes
  the server. Then it fails.
- The CLI sends a secret only if its section is on. So the secrets of a provider that is off can
  stay empty.
- The project reports each secret only as a digest, and no log shows its value. The comparison
  lists each secret as "not compared", so it does not show a changed one. The push compares the
  digests. It sends a secret only if the digest differs, and its log then lists the name with
  `[secret]`.

To set a value, run this command on a machine with a `gh` login as an admin of the repository. Use
`gh secret set` for a secret:

```bash
gh variable set <name> --repo ironcapitaleu/arkad --env <environment> --body '<value>'
```

### OAuth Apps

An OAuth app is the registration of Arkadic at Google or GitHub. Each environment has its own app per
provider, with the callback URL `https://<project_ref>.supabase.co/auth/v1/callback`.

| App of `development` | Where a person changes it |
| -------------------- | ------------------------- |
| GitHub, `Arkadic (dev)` | [OAuth apps](https://github.com/settings/developers) (accessed 2026-12-24) of the account `ElecDashi`, which registered the app |
| Google, `Arkadic (dev)` | [Clients of the project `arkad-dev-516509`](https://console.cloud.google.com/auth/clients?project=arkad-dev-516509) (accessed 2026-12-24) |

To replace a client secret:

1. Create a second secret in the app, and set the GitHub secret of the environment.
2. Run `cd.yaml` by hand on `main`.
3. Read the log of the step "Push". If it does not list `auth.external.<provider>.secret [secret]`,
   stop. The push sent nothing, so correct the GitHub secret of the environment, and repeat from
   step 2.
4. Test the sign-in. Supabase now sends the new secret, so a wrong value fails here. If it fails,
   correct the GitHub secret of the environment, and repeat from step 2.
5. At GitHub, delete the old secret. At Google, disable it. A person can enable a disabled secret
   again ([Google](https://support.google.com/cloud/answer/15549257), accessed 2026-12-24).
6. Test the sign-in again.
7. At Google, test the sign-in once more a day later. If it works, delete the disabled secret.

### Switch On the OAuth Server

The OAuth server of Supabase Auth lets a person connect an AI client, such as Claude, with their
Arkadic account. Each environment has its own two switches, one for the server and one for the
registration of clients ([ADR 0207](../docs/adr/0207-oauth-server-only-with-supabase-auth-2-198.md)).

**`production` stays off** until [STA-1172](https://linear.app/state-machine/issue/STA-1172)
(accessed 2026-12-28) says how `/mcp` checks which server a token is for
([ADR 0208](../docs/adr/0208-mcp-accepts-supabase-oauth-tokens.md), Decision 5).

Before step 1, make sure that these conditions hold. If one does not, stop:

- The website serves the consent page at `<site URL>/oauth/consent`.
- You have a test account whose plan has API access.
- You know the address of `api`, the output `api_url` of `deploy/tofu/`.

Follow the steps in this order. Never write a token into a chat or a ticket.

1. Read the version of Supabase Auth. If it is older than v2.198.0, stop:

   ```bash
   curl -H 'apikey: <publishable key>' https://<project_ref>.supabase.co/auth/v1/health
   ```

2. Set `SUPABASE_AUTH_OAUTH_SERVER_ENABLED` to `true`, and `API_PUBLIC_URL` to the address of `api`
   ([`tofu/README.md`](tofu/README.md), "GitHub Environments").
3. Run `cd.yaml` by hand on `main`. Wait until the run ends. The log of the step "Push" must list
   `auth.oauth_server.enabled`, unless an earlier run listed it. If the line is missing, the push sent
   nothing. Correct the name of the variable, and repeat this step.
4. Read the metadata of `/mcp`. The answer must be `200`, and `resource` must be `<api address>/mcp`. If
   not, correct `API_PUBLIC_URL`, and repeat from step 3:

   ```bash
   curl -i <api address>/.well-known/oauth-protected-resource/mcp
   ```

5. Register a test client, because no client can register itself yet
   ([Supabase](https://supabase.com/docs/guides/auth/oauth-server/getting-started#register-an-oauth-client),
   accessed 2026-12-28). In the dashboard of Supabase, open "Authentication", then "OAuth Apps". Add a
   client of the type "Public", which has no secret.
6. Get an OAuth token for the test account with this client
   ([OAuth flows](https://supabase.com/docs/guides/auth/oauth-server/oauth-flows), accessed 2026-12-28).
   Then refresh the token. Run both safety tests with the new and with the refreshed token:

   | Test | Request with the token | Expected answer |
   | ---- | ---------------------- | --------------- |
   | 1 | None. Read the claims of the token | The claim `client_id` is the ID of the test client |
   | 1 | `POST /mcp` of `api`, as below | `200` with the list of tools |
   | 1 | `GET /v1/account/api-keys` of `api` | `401` with the code `invalid_credentials` |
   | 2 | `GET /user` of Supabase Auth | `200`, so the token is valid |
   | 2 | `PUT /user` of Supabase Auth, body `{"data": {}}` | `403` with the code `no_authorization` |

   ```bash
   curl -X POST <api address>/mcp -H "Authorization: Bearer $TOKEN" \
     -H 'Content-Type: application/json' -H 'Accept: application/json, text/event-stream' \
     -d '{"jsonrpc": "2.0", "id": 1, "method": "tools/list"}'
   ```

7. Delete the test client in the dashboard.
8. If one answer differed, switch the server off, as below, and stop.
9. Set `SUPABASE_AUTH_OAUTH_SERVER_ALLOW_DYNAMIC_REGISTRATION` to `true`, and run `cd.yaml` by hand on
   `main`. The log of the step "Push" must list `auth.oauth_server.allow_dynamic_registration`. From now
   on, a client such as Claude registers itself.

To switch the server off:

1. In the dashboard of Supabase, open "Authentication", then "OAuth Server", and turn the server off.
   This does not wait for a deploy.
2. Set both variables `SUPABASE_AUTH_OAUTH_SERVER_*` to `false`. Otherwise the next push turns the server
   on again.
3. Delete the variable `API_PUBLIC_URL`, so `/mcp` offers no sign-in that fails.
4. Run `cd.yaml` by hand on `main`. Wait until the run ends. The log of the step "Push" must show
   `SUPABASE_AUTH_OAUTH_SERVER_ENABLED: false`. If it shows `true`, the push turned the server on again.
   Correct the variable, and repeat from step 1.
5. Request the metadata of `/mcp`, as in step 4 above. The answer must be `404`. `/mcp` now accepts API
   keys only.

### The Comparison on a Pull Request

The comparison needs the access token, which can change and delete projects. The job runs on
`pull_request`, because GitHub blocks `pull_request_target` in public repositories by default
([docs](https://docs.github.com/en/actions/reference/security/securely-using-pull_request_target),
accessed 2026-12-23):

- GitHub runs the workflow file of the pull request. So a person who can push a branch to this
  repository can use the token. Give write access only to a person whom you trust with this token.
- GitHub gives no Actions secret to a pull request from a fork or from Dependabot, so the job skips
  both.
- The job checks out only `config.toml` and `supabase/templates/` of the pull request, as data.
- Before the CLI runs, the job checks each path in `config.toml`. It fails on a path that starts
  with `/` or `~`, holds `..`, or takes a file path from `env()`. It also fails if the checkout
  holds a link. Otherwise a template path such as `/proc/self/environ` makes the comparison print
  the environment of the job. A key that ends in `url_path` names a path of a URL, and the check
  skips it.
- GitHub masks the token in the log, also where `config.toml` names it in `env()`.

A pull request that changes `supabase-config.yml` also gets the comparison, with its own version of
the workflow.

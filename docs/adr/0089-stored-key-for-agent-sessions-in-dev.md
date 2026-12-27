# ADR 0089: Agent Sessions Reach Dev Through a Stored Key, in Dev Only

| Field | Value |
| ----- | ----- |
| Status | Accepted by the owner on 2026-12-02 ([STA-320 comment `9e7d5b88`](https://linear.app/state-machine/issue/STA-320#comment-9e7d5b88), accessed 2026-12-02). Amendment 1: accepted by the owner on 2026-12-03 ([STA-684 comment `2318de46`](https://linear.app/state-machine/issue/STA-684#comment-2318de46), accessed 2026-12-03). Amendment 2: accepted by the owner on 2026-12-03 ([STA-686 comment `cedb1fb4`](https://linear.app/state-machine/issue/STA-686#comment-cedb1fb4), accessed 2026-12-03). Amendment 3: accepted by the owner on 2026-12-03 under the label "Amendment 2" ([STA-687 comment `3f2e12a7`](https://linear.app/state-machine/issue/STA-687#comment-3f2e12a7), accessed 2026-12-03) |
| Date | 2026-12-02 |
| Deciders | The owner |
| Ticket | [STA-320](https://linear.app/state-machine/issue/STA-320), accessed 2026-12-02 |

## Context

GitHub Actions reaches GCP through Workload Identity Federation, with no stored key. Agent
sessions run in a cloud container of the environment `arkad`. They have no GitHub identity, so
federation does not reach them. To inspect buckets, run a job, or test a change against dev, a
session needs its own identity.

Facts on 2026-12-02:

- The organization of the project enforced `iam.disableServiceAccountKeyCreation`, so no key could
  be created.
- The cloud environment can hold a network secret of the kind "GCP access token". The proxy of the
  environment adds a token from that key to each request to the hosts it names. A session never
  sees the key.

## Decision

1. **The service account `arkad-dev-agent` of `arkad-dev-516509` has one key, held only as the
   network secret "GCP access token" of the cloud environment `arkad`.** Sessions give `gcloud` a
   placeholder token, and the proxy replaces it.
2. **The policy `iam.disableServiceAccountKeyCreation` is off for `arkad-dev-516509` only.** It
   stays on for every other project, prod included.
3. **`arkad-dev-agent` has `roles/storage.objectAdmin` on the raw store, the datasets, and the
   control store of dev, and no role on the state bucket of OpenTofu.** It cannot read or change
   the state, and it cannot create or delete a bucket. A wider role needs an amendment.

## Amendment 1: Agents Run and Observe the Jobs and Workflows of Dev

Date: 2026-12-03.

### Reason

On 2026-12-03 an agent session read `gs://arkad-dev-516509-raw`. But
`gcloud storage ls --project=arkad-dev-516509` and `gcloud run jobs list --region=europe-west6`
failed with HTTP 403. So an agent cannot run a job or a workflow of dev to prove its own change,
and it cannot read their state or logs. The owner chose "run and observe" for agents. Changes to
the infrastructure still go only through a pull request and the apply of CD.

### Decision

1. **Each member of `agent_members` gets six project roles, and no condition limits them.** An
   agent needs every job and every workflow of dev. A condition on a bucket name cannot hold the
   list of buckets, because the list names the project, not a bucket.

   | Role | Permissions it adds for the agent |
   | ---- | --------------------------------- |
   | `roles/run.jobsExecutorWithOverrides` | `run.jobs.run`, `run.jobs.runWithOverrides`, `run.executions.cancel` |
   | `roles/run.viewer` | `run.jobs.get`, `run.jobs.list`, `run.executions.get`, `run.executions.list`, `run.tasks.get`, `run.tasks.list`, and other reads of Cloud Run |
   | `roles/workflows.invoker` | `workflows.executions.create`, `workflows.executions.cancel`, `workflows.callbacks.send` |
   | `roles/workflows.viewer` | `workflows.workflows.get`, `workflows.workflows.list`, `workflows.executions.get`, `workflows.executions.list`, and the reads of their steps |
   | `roles/logging.viewer` | `logging.logEntries.list`, and other reads of Cloud Logging |
   | The custom role `bucketLister` | `storage.buckets.list` only |

2. **No role of an agent writes IAM, a job, a workflow, a schedule, the registry, or the state
   bucket.** Besides the reads, the roles hold these permissions: `run.jobs.run`,
   `run.jobs.runWithOverrides`, `run.executions.cancel`, `workflows.executions.create`,
   `workflows.executions.cancel`, and `workflows.callbacks.send`. Each one starts, stops, or
   continues an execution. Decision 3 of this ADR stays for the buckets.
3. **The roles follow `agent_members`.** Prod sets `agent_members = []`, so prod gets none.

### Options Considered

Read on 2026-12-03 with `gcloud iam roles describe roles/<role>`.

| Need | Chosen role | Other role | Why the other lost |
| ---- | ----------- | ---------- | ------------------ |
| Run a job with overrides, such as `transform-notes-plan` | `roles/run.jobsExecutorWithOverrides` | `roles/run.invoker`: `run.jobs.run`, `run.routes.invoke`, `run.instances.invoke` | No `run.jobs.runWithOverrides`, and it invokes services |
| List the buckets | `bucketLister`: `storage.buckets.list` | `roles/storage.bucketViewer` (stage Beta): `storage.buckets.get`, `storage.buckets.list` | It also reads the metadata of every bucket, the state bucket included |
| List the workflows | `roles/workflows.viewer` | `roles/workflows.invoker` alone | No `workflows.workflows.list` or `workflows.workflows.get` |

### Consequences

- An agent runs a job or a workflow of dev and reads its executions and logs with no step by hand.
- A leak of the key also lets the holder run the jobs and the workflows of dev and cancel their
  executions. It does not let the holder change them.
- `roles/run.viewer` reads the IAM policy of each job, and `roles/logging.viewer` reads every log
  of the project except the private logs.
- The custom role `bucketLister` exists in every project. In prod no member holds it.
- A job run outside the workflow `leased-job` skips the lease delete of the workflow. A direct
  run of `<kind>-plan` with units writes `leases/<kind>`, and no workflow deletes it. Until it
  expires or a person deletes it, the plan step of the next `leased-job` of that kind fails with
  `LeaseHeld`. A direct run of `<kind>-work` passes the lease check of its tasks only with the plan
  of the current lease. With that plan, it writes the same units as a worker step of `leased-job`
  that runs at the same time. To run a whole job kind, an agent runs `leased-job` or the workflow that calls it.
- With overrides, an agent can run `backfill` or `daily-filings` with more tasks than the job
  sets. Each task sends SEC requests with the `User-Agent` that prod also uses. So a run with many
  tasks can pass the request rate of the SEC, and the SEC can block that `User-Agent` for prod
  too. This amendment adds no guard against it.

## Amendment 2: Agents Read the Metrics of Dev

Date: 2026-12-03.

### Reason

[STA-686](https://linear.app/state-machine/issue/STA-686) (accessed 2026-12-03) asks for the
memory and CPU of each job execution in dev. Cloud Monitoring holds them as
`run.googleapis.com/container/memory/utilizations` and
`run.googleapis.com/container/cpu/utilizations`. The roles of Amendment 1 hold no permission of
Cloud Monitoring, so an agent cannot read them. On 2026-12-03 the owner chose a role for agents
over reading the metrics by hand.

### Decision

1. **Each member of `agent_members` also gets the custom role `metricReader` on the project, with
   no condition.** The role holds `monitoring.timeSeries.list` and
   `monitoring.metricDescriptors.list` only.
2. **Decisions 2 and 3 of Amendment 1 stay.** No role of an agent writes IAM, a job, a workflow, a
   schedule, the registry, or the state bucket. Prod sets `agent_members = []`.

### Options Considered

Read on 2026-12-03 with `gcloud iam roles describe roles/monitoring.viewer`: stage GA, 35
permissions, each a read or a list.

| Option | What the agent reads besides the metrics | Why it lost |
| ------ | ---------------------------------------- | ----------- |
| **Custom role `metricReader` (chosen)** | Nothing | |
| `roles/monitoring.viewer` | Notification channels with their emails and webhook URLs, alert policies, dashboards, groups, services and SLOs, snoozes, uptime checks, and the metadata of the project | It reads data that STA-686 does not need |
| No role | Nothing | The owner reads the metrics in the console after each run, and STA-686 asks the owner to run no step |

### Consequences

- An agent reads every time series of dev, such as the memory and CPU of each job execution.
- A leak of the key also lets the holder read the metrics of dev.
- The custom role `metricReader` exists in every project. In prod no member holds it.
- An agent cannot read the dashboards or the alert policies of dev. A need for them takes a new
  amendment.

## Amendment 3: Agents Query the Silver Tables of Dev in BigQuery

Date: 2026-12-03.

### Reason

[STA-687](https://linear.app/state-machine/issue/STA-687) (accessed 2026-12-03) adds a BigQuery
dataset `silver` with one external table and one view per silver dataset. Its Definition of Done
asks an agent session to run one query per view and compare the counts. The roles of Amendments 1
and 2 hold no BigQuery permission, so the query fails with HTTP 403.

### Decision

1. **Each member of `agent_members` gets `roles/bigquery.dataViewer` on the dataset `silver` and
   `roles/bigquery.jobUser` on the project.**

   | Role | Where | Permissions it adds for the agent |
   | ---- | ----- | --------------------------------- |
   | `roles/bigquery.dataViewer` | The dataset `silver` | `bigquery.datasets.get`, `bigquery.tables.get`, `bigquery.tables.getData`, `bigquery.tables.list`, and other reads of the dataset |
   | `roles/bigquery.jobUser` | The project | `bigquery.jobs.create`, so the agent runs a query |

2. **No role of an agent writes a dataset, a table, or a view.** A query job writes its result to
   a temporary table of the job, never to `silver`. An external table reads the files of the
   datasets bucket with the credentials of the caller, so Decision 3 of this ADR gives the agent
   that read.
3. **The roles follow `agent_members`.** Prod sets `agent_members = []`, so prod gets none.

### Options Considered

| Need | Chosen role | Other role | Why the other lost |
| ---- | ----------- | ---------- | ------------------ |
| Read the tables and the views of `silver` | `roles/bigquery.dataViewer` on the dataset | `roles/bigquery.dataViewer` on the project | It also reads every later dataset of the project |
| Run a query | `roles/bigquery.jobUser` on the project | `roles/bigquery.user` on the project | It also creates datasets |

### Consequences

- An agent counts and checks the silver data of dev with SQL, with no step by hand.
- Each query of an agent bills the project of dev. The free tier covers 1 TB of query bytes a
  month. This amendment adds no quota on the bytes of a query.
- A leak of the key also lets the holder read `silver` and run queries billed to dev. The holder
  could already read the same files through Decision 3.
- `roles/bigquery.jobUser` lets the agent run a query on any dataset of dev it can read. Today
  `silver` is the only one.

## Amendment 4: Agents Write the Bucket of the Benchmarks

Date: 2026-12-27. The owner decided that agents store the files in a private bucket. The agent of
[STA-1105](https://linear.app/state-machine/issue/STA-1105) (accessed 2026-12-27) chose the role.

1. **Each member of `agent_members` gets `roles/storage.objectAdmin` on the bucket `<project_id>-benchmarks`.** An agent
   session stores the answer keys and the reports there
   ([ADR 0190](0190-the-benchmark-is-a-module-of-data-quality-and-its-key-stays-private.md), Amendment 2).
2. **The role is the one of the data buckets.** `roles/storage.objectUser` also replaces and deletes objects, so it does
   not protect a key better.

A leak of the key of the account also lets the holder read, replace, and delete the answer keys and the reports, old
versions included.

## Options Considered

Compared on 2026-12-02.

| Option | A session reaches dev | Stored key |
| ------ | --------------------- | ---------- |
| **A (chosen): key in the network secret of the environment** | Yes, in every session | One, in dev, outside the container |
| B: no key | No. Changes go through pull requests only | None |
| C: a short-lived token, pasted per session | For one hour | None, but a person pastes a token each hour |
| D: as A, with an expiry set by the org policy `iam.serviceAccountKeyExpiryHours` | Yes, until the key expires | One, in dev, renewed by a person at each expiry |

- A lets a session check its own work against dev, and the key never enters the container.
- B keeps the rule of no stored key, but every check of dev waits for a person.
- C does not work for unattended sessions.
- D bounds the damage of a leak in time, but every expiry stops all sessions until a person
  creates a new key and stores it in the environment. The policy applies to every key of the
  organization, not only to this one.

## Consequences

- A leak of the key gives the roles of `arkad-dev-agent` in dev until someone deletes the key.
  `gcloud iam service-accounts keys list` shows it, and deleting it stops all sessions at once.
- The owner granted `roles/storage.admin` on the project on 2026-12-02. The owner removes it with
  `gcloud projects remove-iam-policy-binding` before the bootstrap creates the state bucket. Until
  the first apply grants the bucket roles, agent sessions have no access to dev.
- Prod has no such key. Agent sessions change prod only through pull requests and CI.
- The key does not expire by itself. A rotation by hand bounds its life instead (see "Open
  Questions").

## Open Questions

- A rotation of the key, for example every 90 days. MVP Operations decides it.

## Sources

- The output of `gcloud iam service-accounts keys create` on the owner's computer, 2026-12-02: the
  first attempt failed with the constraint `iam.disableServiceAccountKeyCreation`, the attempt
  after `gcloud resource-manager org-policies disable-enforce` succeeded.
- `gcloud org-policies describe iam.disableServiceAccountKeyCreation --project=arkad-dev-516509
  --effective`, run by the owner on 2026-12-02: `enforce: false`.
- A request from a session to `storage.googleapis.com/storage/v1/b?project=arkad-dev-516509` with
  no credential in the container, 2026-12-02: HTTP 200.
- The answer of the owner:
  [STA-320 comment `3b4300f3`](https://linear.app/state-machine/issue/STA-320#comment-3b4300f3),
  accessed 2026-12-02.
- `gcloud iam roles describe roles/<role>` for `run.invoker`, `run.viewer`,
  `run.jobsExecutorWithOverrides`, `workflows.invoker`, `workflows.viewer`, `logging.viewer`, and
  `storage.bucketViewer`, run in an agent session on 2026-12-03.
- `gcloud storage ls --project=arkad-dev-516509` and
  `gcloud run jobs list --project=arkad-dev-516509 --region=europe-west6`, run in an agent session
  on 2026-12-03: HTTP 403.
- The choice of "run and observe" by the owner:
  [STA-684 comment `977014ba`](https://linear.app/state-machine/issue/STA-684#comment-977014ba),
  accessed 2026-12-03.
- The acceptance of Amendment 1 by the owner:
  [STA-684 comment `2318de46`](https://linear.app/state-machine/issue/STA-684#comment-2318de46),
  accessed 2026-12-03.
- `gcloud iam roles describe roles/monitoring.viewer`, run in an agent session on 2026-12-03:
  stage GA, 35 permissions.
- The choice of a role for agents by the owner, and its first acceptance with
  `roles/monitoring.viewer`:
  [STA-686 comment `516db4e2`](https://linear.app/state-machine/issue/STA-686#comment-516db4e2),
  accessed 2026-12-03.
- The acceptance of Amendment 2 by the owner:
  [STA-686 comment `cedb1fb4`](https://linear.app/state-machine/issue/STA-686#comment-cedb1fb4),
  accessed 2026-12-03.
- A query of an agent session needs `bigquery.jobs.create` and `bigquery.tables.getData`, and the
  roles of Amendments 1 and 2 hold neither: the predefined roles of BigQuery
  ([BigQuery IAM roles and permissions](https://cloud.google.com/bigquery/docs/access-control), accessed 2026-12-03).
- The free tier of 1 TB of query bytes a month:
  ([BigQuery pricing](https://cloud.google.com/bigquery/pricing), accessed 2026-12-03).
- The acceptance of Amendment 3 by the owner, under the label "Amendment 2":
  [STA-687 comment `3f2e12a7`](https://linear.app/state-machine/issue/STA-687#comment-3f2e12a7),
  accessed 2026-12-03. The amendment of the metrics role took number 2 first. The new number is
  recorded in [STA-687 comment `618ccaa9`](https://linear.app/state-machine/issue/STA-687#comment-618ccaa9),
  accessed 2026-12-03.
- `gcloud iam roles describe roles/storage.objectUser`, run in an agent session on 2026-12-27: it holds
  `storage.objects.create`, `storage.objects.update`, and `storage.objects.delete`.

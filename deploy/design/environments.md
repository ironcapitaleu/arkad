# Environments and Deploy Path

This document describes the two cloud environments of Arkad, `development` and `production`, and
the path from a merge to a running job. It covers the data path from the raw store (bronze) to the
datasets (silver), the service `api`, the domains of the frontend on Cloudflare, and the Supabase
projects.

## Overview

```mermaid
flowchart LR
    subgraph gh["GitHub: ironcapitaleu/arkad"]
        main["Merge to main"]
        tag["Tag vX.Y.Z"]
    end

    subgraph dev["GCP project of development (europe-west6)"]
        dstate[("State bucket")]
        dreg[("Artifact Registry")]
        draw[("Raw store")]
        dsil[("Datasets")]
        dctl[("Control store")]
        djobs["Cloud Run jobs"]
        dapi["Cloud Run service api"]
        dwf["Workflows"]
        dsch["Cloud Scheduler"]
    end

    subgraph prod["GCP project of production (europe-west6)"]
        pstate[("State bucket")]
        preg[("Artifact Registry")]
        prest["Same resources as development"]
    end

    main -- "build and push images" --> dreg
    main -- "tofu apply, deployer account" --> djobs
    main -- "tofu apply, deployer account" --> dapi
    tag -- "copy the same digests" --> preg
    tag -- "tofu apply after approval" --> prest
    dsch --> dwf --> djobs
    djobs --> draw
    djobs --> dsil
    djobs --> dctl
```

| Environment | Git ref that deploys it | Project | Region | Data |
| ----------- | ----------------------- | ------- | ------ | ---- |
| `development` | A merge to `main` | `arkad-dev-516509` | `europe-west6` (Zürich) | Silver: every company with a 10-K, 10-Q, 10-KT, 10-QT, 20-F, or 40-F in XBRL. Gold: every company in silver with a 10-K, 10-Q, 10-KT, or 10-QT, and each foreign company with a `Revenue` or `NetIncome` in its currency ([ADR 0110](../../docs/adr/0110-gold-files-cover-every-10-k-and-10-q-filer.md)) |
| `production` | A tag `vX.Y.Z` | `arkad-prod` | `europe-west6` (Zürich) | None: no data pipeline runs there. `arkadic.com` reads the gold files of `development` ([ADR 0109](../../docs/adr/0109-gold-files-fetched-by-the-pages-build.md), Amendment 2) |

A person creates each project and links its billing once. OpenTofu manages every resource inside
the project ([ADR 0088](../../docs/adr/0088-gcp-projects-created-by-hand.md)).

## Parity

Both environments run the same code, and every value comes from the GitHub environment, as a
twelve-factor app takes its config from its environment. A new environment needs a GCP project and a GitHub environment
with its values, and no change to the code
([ADR 0090](../../docs/adr/0090-one-opentofu-root-for-every-environment.md)):

- **One root configuration per provider**: GCP in `deploy/tofu/`, Cloudflare in
  `deploy/tofu/cloudflare/`, Supabase in `deploy/tofu/supabase/` (Amendment 2 of ADR 0090). The
  root of Supabase also writes the versions of one secret of the root of GCP (Amendment 3). No folder or file exists per environment.
- **The git ref picks the GitHub environment.** CD uses the GitHub environment `development` on
  `main` and `production` on a tag.
- **The GitHub environment holds every value.** Its variables hold the settings, such as the
  environment name, the project ID, the region, the state bucket, the provider of Workload
  Identity Federation, the emails of `planner` and `deployer`, and the path of the image
  repository. Once the jobs exist, variables
  hold the user agent of the SEC requests, the job sizes, and the source
  repositories of the images too. Its secrets hold every secret. CD passes the state bucket to
  `tofu init` with `-backend-config`, and each other value as a `TF_VAR_*`.
- **The code does not branch on the environment, with one exception.** The validation of
  `api_public_url` reads the environment name
  ([ADR 0090](../../docs/adr/0090-one-opentofu-root-for-every-environment.md), Amendment 6). No other
  `if`, `count`, or map reads it, and otherwise the name only enters resource names. A value that differs between
  environments is a variable with no default. A resource that exists in one environment only
  depends on a variable that is empty in the other, such as `agent_members`.
- **The same holds in the modules and in the GitHub workflows.** A module takes each value as an
  input. A workflow of `.github/workflows/` reads each value from `vars.*` or `secrets.*` of its
  GitHub environment, and holds no project ID, bucket, or account. The Cloud Workflows of
  `deploy/workflows/` read theirs from the environment variables set at deploy time (ADR 0084).
- **One image.** Production runs the image digests that ran in development. `images` is the one
  input that does not come from the GitHub environment, because it is the output of the build, not
  a setting. See "Images".

## Layout of the Code

```text
deploy/
├── design/environments.md        this document
├── tofu/
│   ├── bootstrap.sh              one run per project, by the owner
│   ├── versions.tf, providers.tf the `gcs` backend with no bucket, filled by -backend-config, and
│   │                             `required_version` at the first OpenTofu release that accepts
│   │                             `lifecycle` in a `removed` block
│   ├── .terraform.lock.hcl       the checksums of the providers
│   ├── variables.tf              the inputs below, with their validations
│   ├── locals.tf                 the names built from the variables
│   ├── storage.tf, iam.tf, …     one file per kind of resource
│   ├── cloudflare/               the root configuration of Cloudflare, see "Domains of the Frontend"
│   ├── supabase/                 the root configuration of Supabase, see "Supabase Projects"
│   └── modules/                  a module only where a kind of resource repeats
└── workflows/                    the Cloud Workflows files (ADR 0084)
```

The root configuration takes these variables:

| Variable | Example | Meaning |
| -------- | ------- | ------- |
| `environment` | `development` | Part of each resource name. The check of `api_public_url` also reads it |
| `project_id` | `arkad-dev-516509` | The project of the environment |
| `region` | `europe-west6` | The region of every resource |
| `github_repository` | `ironcapitaleu/arkad` | The only repository that Workload Identity Federation trusts |
| `github_repository_id` | `851844471` | The numeric ID of that repository |
| `images` | `{ transform = "europe-west6-docker.pkg.dev/<project>/arkad/transform@sha256:…" }` | The full image reference of each binary, pinned by digest |
| `sec_user_agent` | `Arkad contact@…` | The user agent of the SEC requests |
| `job_sizes` | `{ transform-daily-work = { memory = "4Gi", … } }` | The memory, task timeout, parallel tasks, and retries of each job |
| `supabase_project_ref` | `abcdefghijklmnopqrst` | The reference of the Supabase project that `api` uses |
| `plan_limits` | `{"login":{…},"plans":{…}}` | The limits and the depth of each plan of `api` |
| `api_key_environment` | `test` | The environment of the API keys of `api` |
| `api_internal_docs_enabled` | `true` | Whether `api` serves the Swagger UI |
| `site_url` | `https://arkadic.dev` | The website whose company data `api` reads, and whose pages can call the routes under `/v1/account` |
| `api_public_url` | `https://api-….run.app`, or `""` | The public address of `api` in the OAuth metadata of `/mcp`. An empty value leaves the sign-in of `/mcp` off |
| `api_max_instances` | `2` | The most instances of the service `api` |
| `planner_principal_set` | `attribute.repository/ironcapitaleu/arkad` | The claim that `planner` trusts |
| `deployer_principal_set` | `attribute.ref/refs/heads/main` | The claim that `deployer` trusts |
| `agent_members` | `["serviceAccount:arkad-dev-agent@…"]`, or `[]` | The members that get `roles/storage.objectAdmin` on the three data buckets and the bucket of the benchmarks, `roles/bigquery.dataViewer` on the datasets `silver` and `gold`, and the project roles of `arkad-dev-agent` in "Identities" |
| `image_source_repositories` | `["europe-west6-docker.pkg.dev/<project>/arkad"]`, or `[]` | The repositories of other projects that `deployer` reads to copy the digests |

None of these variables has a default, and each `string` variable has a validation that rejects
an empty value. A workflow passes a missing GitHub variable as an empty string, so the validation
fails the plan with the name of the variable. An empty string is no `bool` and no `number`, so it
fails the plan too. A value that is empty on purpose is an empty list, such as `agent_members = []`.
The variable `api_public_url` is the exception: it can be empty, and the sign-in of `/mcp` is then off. It must
be empty outside `development`, because `/mcp` does not check for which server a client got its token
([STA-1172](https://linear.app/state-machine/issue/STA-1172), accessed 2026-12-28). A plan with a value
fails there.
The values of `job_sizes` start as `deploy/README.md`, "Job Kinds", lists them.

## State

Each project holds its own state bucket, `<project_id>-tofu-state`, with object versioning on
([ADR 0086](../../docs/adr/0086-opentofu-state-in-gcs.md)). The `gcs` backend locks the state
during an apply.

The backend must exist before the first `tofu init`. So `bootstrap.sh` creates it:

1. The owner logs in with `gcloud auth login`, and removes every role on the project from an
   identity that must not reach the state, such as a project-wide storage role of an agent account.
2. `deploy/tofu/bootstrap.sh <project_id> <region>` enables the APIs the configuration needs and creates the
   state bucket. The bucket has versioning on. A lifecycle rule deletes every version under
   `plans/` 7 days after it is created. The script changes nothing that exists.
3. The owner exports every value that [`README.md`](../tofu/README.md), "Variables", lists as
   `TF_VAR_*`, with `images` set to a
   public placeholder image for every binary, because the registry does not exist yet. Then the owner runs
   `tofu init -reconfigure -backend-config=bucket=<project_id>-tofu-state` and `tofu apply`
   ([`README.md`](../tofu/README.md), "First Apply"). The apply creates
   the identities, the registry, and the jobs, and fails at the service `api` ("The Service `api`").
4. In development, the first merge to `main` pushes the images and applies their references. In
   production, the first tag does the same. From then on, GitHub Actions plans and applies the root
   of GCP. A person applies this root by hand only to replace the service `api` after a new database
   password ([`supabase/README.md`](../tofu/supabase/README.md), "Database Password").

## Identities

GitHub Actions logs in through Workload Identity Federation. No GitHub secret holds a GCP key.

| Account | Used by | Roles |
| ------- | ------- | ----- |
| `planner` | No workflow. Its roles cover `tofu plan -lock=false` on a pull request | `roles/viewer` on the project, `roles/storage.objectViewer` on the state bucket, and the custom role `bucketPolicyReader`, with `storage.buckets.getIamPolicy` only, on the bucket of the gold files |
| `deployer` | `tofu plan` and `tofu apply` in each environment, the image push, and the database migrations | `roles/storage.objectAdmin` on the state bucket, the admin role of each resource kind the configuration manages (for BigQuery, `roles/bigquery.dataOwner`), `roles/iam.serviceAccountUser` on the runtime accounts, the workflow account, the scheduler account, `gold-build`, `gold-export`, and `api-runtime`, `roles/resourcemanager.projectIamAdmin`. For each entry of `image_source_repositories`, as in production, also `roles/artifactregistry.reader` on that repository, to copy the digests |
| `extract-runtime` | `backfill`, `daily-filings` | `roles/storage.objectUser` on the raw store |
| `transform-runtime` | `transform-*`, `series-*` | `roles/storage.objectViewer` on the raw store, `roles/storage.objectUser` on the datasets and the control store |
| `workflow-runtime` | Every workflow but `gold-daily` | `roles/run.jobsExecutorWithOverrides` to run the jobs and set their overrides, `gold-export` included, the custom role `jobReader`, with `run.jobs.get`, `run.executions.get`, and `run.tasks.list` only, to read the jobs, wait for each execution, and read the exit code of `daily-filings` and of `gold-export`, `roles/workflows.invoker` to start `leased-job`, `silver-daily`, and `gold-daily`, `roles/logging.logWriter`, `roles/storage.objectViewer` on the control store, the custom role `leaseDeleter`, with `storage.objects.delete` only, on `leases/` of the control store, and `roles/secretmanager.secretAccessor` on the secret `pages-deploy-hook`, so `daily-run` calls the deploy hook |
| `gold-build` | The workflow `gold-daily` and its BigQuery procedures | `roles/bigquery.dataEditor` on the dataset `gold`, `roles/bigquery.dataViewer` on the dataset `silver`, `roles/storage.objectViewer` on the datasets and on `sec/company_tickers/` of the raw store, and on the project `roles/bigquery.jobUser` to run the procedures and `roles/workflows.viewer` to list the executions of `gold-daily` and `daily-run` |
| `gold-export` | The job `gold-export` | `roles/bigquery.dataViewer` on the dataset `gold`, `roles/storage.objectAdmin` on the bucket of the gold files, and `roles/storage.objectUser` on the bucket of the benchmarks if it exists |
| `api-runtime` | The service `api` | `roles/secretmanager.secretAccessor` on the secret `api-database-url`, and no role on the project |
| `scheduler-runtime` | Cloud Scheduler | `roles/workflows.invoker` to start `daily-run` |
| `arkad-dev-agent` | Agent sessions, development only, through `agent_members` | `roles/storage.objectAdmin` on the raw store, the datasets, the control store, and the bucket of the benchmarks, and no role on the state bucket. On the project: `roles/run.jobsExecutorWithOverrides` to run the jobs and set their overrides, `roles/run.viewer` to list and read the jobs and their executions, `roles/workflows.invoker` to run the workflows, `roles/workflows.viewer` to list and read the workflows and their executions, `roles/logging.viewer` to read the logs, `roles/bigquery.jobUser` to run queries, the custom role `bucketLister`, with `storage.buckets.list` only, to list the buckets, and the custom role `metricReader`, with `monitoring.timeSeries.list` and `monitoring.metricDescriptors.list` only, to read the metrics of the project. On the BigQuery datasets `silver` and `gold`: `roles/bigquery.dataViewer` to read their tables and views ([ADR 0089](../../docs/adr/0089-stored-key-for-agent-sessions-in-dev.md)) |

Each role on a bucket, the state bucket included, is a project role with a condition that names
the bucket. A bucket binding needs `storage.buckets.getIamPolicy` to plan, and `roles/viewer` of
`planner` lacks it ([ADR 0094](../../docs/adr/0094-bucket-roles-as-conditional-project-roles.md)).
The public read of the bucket of the gold files is the one bucket binding, because a project role
cannot name `allUsers`. `planner` reads its policy with the custom role `bucketPolicyReader`
([ADR 0094](../../docs/adr/0094-bucket-roles-as-conditional-project-roles.md), Amendment 1).
The admin role of buckets that `deployer` has is `roles/storage.admin`.

The provider of Workload Identity Federation maps the claims `repository`, `ref`, and
`environment` of the GitHub token. It accepts a token only if the repository is `ironcapitaleu/arkad`
and its ID is `851844471`. A job without a GitHub environment gets an empty
`environment`. Only a `push` or a `workflow_dispatch` run gets its `ref`. Every other event gets an
empty `ref`, because a comment or a schedule on `main` also carries `refs/heads/main`
([ADR 0093](../../docs/adr/0093-ref-claim-only-for-push-and-manual-runs.md)). Each account trusts the claim that its
variable names. The configuration adds the prefix of the pool to the claim
([ADR 0092](../../docs/adr/0092-principal-sets-hold-the-attribute-only.md)):

| Account | `development` | `production` |
| ------- | ------------- | ------------ |
| `planner` | `attribute.repository/ironcapitaleu/arkad`: any run of the repository | `attribute.environment/production`: no pull request reads the production state |
| `deployer` | `attribute.ref/refs/heads/main` | `attribute.environment/production` |

- `planner` reads the state but cannot write it, so the code of a pull request cannot change the
  state or a resource. A pull request from a fork gets no token, because GitHub gives no OIDC token
  to such a run.
- In production, each job of a tag runs as `deployer`, because the plan job writes the plan to the
  state bucket. `planner` of production exists by parity and serves no job. The approvals of
  the GitHub environment `production` are the only guard there.
- The GitHub environment `production` requires an approval and allows only tags `v*` as deployment
  refs. So a workflow on another branch cannot get the claim, and a pushed tag alone cannot apply
  to production.

## Secrets and Settings

- **The GitHub environments `development` and `production`** hold the settings of "Parity", none
  of them secret. [`README.md`](../tofu/README.md), "GitHub Environments", lists the variables. `production` requires an approval.
- **Secret Manager** holds each secret that a job, a service, or a workflow reads at runtime. The
  secret `pages-deploy-hook` holds the URL of the deploy hook of the branch `dev`. OpenTofu creates it
  without a value, in `region`, with deletion protection. The secret `api-database-url` holds the
  connection string of `api` to the Supabase project of the environment. OpenTofu creates it the
  same way, and `deploy/tofu/supabase/` writes its versions.
- No configuration holds a secret value, and no state holds one. A secret enters Secret Manager by
  hand, or as a write-only value of OpenTofu, as "Supabase Projects" describes.

## Images

`cd.yaml` builds the image of each binary once, from the root `Dockerfile`, and pushes it to the
Artifact Registry of development
([ADR 0087](../../docs/adr/0087-images-in-artifact-registry.md)). A tag copies the same digests to
the registry of production, as the `deployer` of production, which can read the repository of
development. Each job pins its image by digest.

`images` comes from the build. In a twelve-factor app, the build makes the artifact, and each
release combines it with the config
([ADR 0090, Amendment 1](../../docs/adr/0090-one-opentofu-root-for-every-environment.md#amendment-1-images-come-from-the-build)):

- **On a merge,** CD checks for `<image>:<sha>` in development first. If the image exists, as on
  a re-run, CD reuses its digest. Next CD checks for `<image>:inputs-<key>`. The key of an image
  is a hash of the files its binary is built from and of the digests of the base images, which
  `python3 scripts/affected.py image-keys` prints
  ([ADR 0140](../../docs/adr/0140-reuse-images-by-a-key-of-their-inputs.md),
  [ADR 0141](../../docs/adr/0141-one-image-key-per-crate.md)). If that image exists, CD reuses
  its digest and tags it with the commit SHA. CD builds the other images with the build argument
  `BINARIES`, so the build stage compiles only their binaries. It pushes each as
  `transform:<sha>`, and then tags its digest as `transform:inputs-<key>`. Then CD passes the
  references.
- **On a tag,** CD checks for `<image>:vX.Y.Z` in production first. If the image exists, as on a
  rollback, CD reuses its digest. Otherwise CD resolves `<image>:<sha>` of the tagged commit in
  development, copies that digest to production, and tags it with the git tag, such as
  `transform:v1.4.0`. Then CD passes the references in production. If a binary has neither image,
  the copy fails.
- **On a pull request,** no image is built and no plan runs.

`registry.tf` creates the Docker repository `arkad` in `region`. The output `image_repository`
names its path, such as `europe-west6-docker.pkg.dev/<project_id>/arkad`. Each image is named after
its stage of the `Dockerfile`: `backfill`, `daily-filings`, `transform`, `series`, `gold-export`,
and `api`. The service `api` runs the image `api`, and the jobs run the others.

On a push to `main` or a manual run, `cd.yaml` runs with the GitHub environment `development` and
reads three of its variables:

| Variable | Value |
| -------- | ----- |
| `WORKLOAD_IDENTITY_PROVIDER` | The output `workload_identity_provider` |
| `DEPLOYER_EMAIL` | The output `deployer_email` |
| `IMAGE_REPOSITORY` | The output `image_repository` |

It logs in as `deployer`, builds each image that has neither tag `<sha>` nor tag `inputs-<key>`,
and pushes it. The job
summary lists the reference of each image, pinned by digest. The job builds the map `images` from
these references and passes it to the deploy job. Each build turns off provenance and
SBOM attestations, so the digest names one image manifest.

The repository of each environment has immutable tags on, so a tag such as `transform:v1.4.0`
always names the same digest. The repository `ironcapitaleu/arkad` has a tag ruleset with no bypass
actor. It blocks the update and the deletion of tags `v*`. So `<image>:vX.Y.Z` in production
always belongs to the commit of the git tag.

## Data Path from Bronze to Silver

| Resource | Name | Notes |
| -------- | ---- | ----- |
| Raw store bucket | `<project_id>-raw` | Bronze. Versioning off |
| Dataset bucket | `<project_id>-datasets` | Silver |
| Control bucket | `<project_id>-control` | Plans, done objects, and `leases/<kind>` |
| Cloud Run jobs | `backfill`, `daily-filings`, `transform-notes-plan`, `transform-notes-work`, `transform-daily-plan`, `transform-daily-work`, `series-plan`, `series-work`, `gold-export` | Sizes from `deploy/README.md`, "Job Kinds". `gold-export`: 1 CPU, 2 GiB, 30 minutes, 1 attempt |
| Workflows | `daily-run`, `leased-job`, `silver-daily`, `silver-backfill`, `gold-daily` | From `deploy/workflows/` |
| Cloud Scheduler | `daily-run`, at 07:13 UTC | Starts the workflow `daily-run`, which runs `daily-filings`, `silver-daily`, `gold-daily`, and `gold-export`, then calls the deploy hook ([ADR 0099](../../docs/adr/0099-one-trigger-starts-the-daily-run.md), [`daily_run.md`](daily_run.md)) |
| BigQuery dataset | `silver` | One external table `<dataset>_all_units` and one view `<dataset>` per silver dataset. `findings` has two external tables. The views `segments`, `income_statements`, `balance_sheets`, and `cash_flow_statements` read `standardized_facts`. The data stays in the dataset bucket |
| BigQuery dataset | `gold` | One native table per file of `deploy/tofu/bigquery/gold/`, one procedure `build_<table>` per file of `gold/sql/` but `refresh_mirror.sql`, and the procedure `refresh_mirror(mode, build_id)` ([`daily_build.md`](../../gold/design/daily_build.md), "Dataset `gold`") |
| Gold files bucket | `<project_id>-gold-files` | The releases of the gold files. Public read. A lifecycle rule deletes each object under `releases/` after 90 days |
| Benchmarks bucket | `<project_id>-benchmarks` | The answer keys and the reports of the benchmarks. Versioning on. Exists only if `agent_members` has a member. `gold-export` adds a report per release and benchmark ([ADR 0190](../../docs/adr/0190-the-benchmark-is-a-module-of-data-quality-and-its-key-stays-private.md), Amendments 2 to 4) |
| Secret | `pages-deploy-hook` | The URL of the deploy hook of the branch `dev` of the Pages project. A person sets the value once ([`README.md`](../README.md), "Store the Deploy Hook") |

Every bucket has uniform bucket-level access. Every bucket but the bucket of the gold files has no
public access. `storage.tf` creates the three data buckets in `region`, with versioning off and `force_destroy = false`. The outputs `buckets`,
`extract_runtime_email`, and `transform_runtime_email` name them and the runtime accounts.
`jobs.tf` creates the Cloud Run jobs in `region`, each from the image that the variable `images`
pins by digest ([ADR 0097](../../docs/adr/0097-image-references-as-a-module-variable.md)).
`workflows.tf` creates one workflow per file of `deploy/workflows/` in `region`, and the Cloud
Scheduler job. `gold-daily` runs as `gold-build`, and every other workflow runs as
`workflow-runtime`.

`gold.tf` creates the dataset `gold` in the location of `silver`. Each table takes its columns, its
description, and its clustering from its file in `deploy/tofu/bigquery/gold/`. Each procedure
`build_<table>` empties its table with `TRUNCATE TABLE` and inserts the rows of the `SELECT` of
`gold/sql/<table>.sql`, with the columns of the schema file in order. `templatefile` fills in
`${gold}` and `${silver}`, the full names of the two datasets. The script `refresh_mirror.sql` is
the body of the procedure `refresh_mirror(mode STRING, build_id STRING)`. So a new SQL file and its
schema file add a procedure and a table, and no file of OpenTofu changes. If the silver table of
`mirror_member_labels`, `mirror_segment_axes`, or `mirror_filing_templates` matches no file, its
procedure leaves the table empty ([`daily_build.md`](../../gold/design/daily_build.md), "Labels of
Members").

`bigquery.tf` creates the BigQuery dataset `silver` in `region`. Each external table reads every
unit of one silver dataset from the dataset bucket: the replaced units and the files of failed
attempts too. Its folder keys, such as `source` and `unit_key`, are columns. Its schema comes from
`deploy/tofu/bigquery/<dataset>.json`, which copies the schema snapshot of the dataset, because an
empty bucket holds no file to detect a schema from. A test checks that each file names the
top-level columns of the newest snapshot. It does not check the types. Another test checks that
each list column holds one field `item`.

The writer names the element of each list `item`, and BigQuery keeps that name as a field. So a
query reads a list column through `item`, as in
`SELECT file.item.path FROM silver.unit_manifests, UNNEST(files) AS file`.
[ADR 0102](../../docs/adr/0102-silver-list-columns-keep-the-item-field.md) records why the
writer keeps the name.

Each view reads only the current units, as
[`silver_layer.md`](../../sec/design/pipeline/silver_layer.md), "Replays" and "Series Deltas",
define them:

- The view `unit_manifests` returns the rows of the current units. Per unit key, it takes the
  latest `written_at`. For a series dataset, it takes the units of the newest `series_base` run
  that counts and of each later `series_delta` run that counts.
- Each other view returns the rows whose file `_FILE_NAME` is in `files` of the view
  `unit_manifests`.
- A query of a table fails while the prefix of its files holds no file. So in a new environment
  each view fails until the first write of its dataset. The view `findings` fails until both
  `findings/source=…` and `findings/unit_key=…` hold a file.
- A view does not pick one unit per filing ("Current Facts" of `silver_layer.md`). A series view
  does not keep the latest row per key, and does not drop the rows with `change` = `removed`.

The view `segments` reads the view `standardized_facts`. It holds one row per segment value and
per pair of its dimensions, with the columns `axis` and `member`, and the full `dimensions`. A
segment value is the current row of a key with dimensions: its latest `computed_at`, unless that
row has `change` = `removed` (`silver_layer.md`, "`standardized_facts`"). A value on two axes, such
as Alphabet's operating income on `BusinessSegments` and `ConsolidationItems`, gives two rows. To
find the operating income of Google Cloud, filter on `axis` = `BusinessSegments` and `member` =
`GoogleCloud`. A member can also hold values in two forms, such as `BusinessSegments` alone and
with `ConsolidationItems` = `OperatingSegments` added. The two forms often differ
([ADR 0029](../../docs/adr/0029-segment-values-keep-their-dimensions.md)). So a sum over one axis
can count a member twice. To sum one axis, pick one form per company by its `dimensions`. A
filter on `ARRAY_LENGTH(dimensions) = 1` drops each value that a company files only with two
axes, such as the operating income of Google Cloud. Members stay as the company files them, so
they do not compare across companies.

The statement views `income_statements`, `balance_sheets`, and `cash_flow_statements` read the
view `standardized_facts`. Each holds one row per entity, fiscal year, and currency, with one
column per line of the statement. They follow these rules:

- **Shape.** One view per statement, so each view has 17 to 31 columns. The years of Apple come
  from `SELECT * FROM silver.income_statements WHERE entity_id = '0000320193'`. A query of two
  statements joins them on `entity_scheme`, `entity_id`, `fiscal_year_end`, and `currency`.
- **Values.** A line holds the current value of its key without dimensions, as for `segments`. A
  line with no value reads NULL. A value keeps the sign of the filing, so an expense or a payment
  is positive (`xbrl/DESIGN.md`, "Groups"). The views hold no "other" lines: the statement output
  type of `xbrl` computes them (`xbrl/DESIGN.md`, "\"Other\" Lines").
- **Fiscal year.** A fiscal year ends on each `period_end` where `Revenue` or `NetIncome` has a
  value with `quarters` 4. The column `fiscal_year_end` holds that date. A date where a 10-Q or a
  10-QT of the entity ends and no annual report ends is no fiscal year end: some filers, such as
  utilities, report twelve months in a 10-Q. In dev, 776 of 128,193 rows had such a date (2026-12-04).
  `fiscal_year_end` labels a 52-53 week year by its exact end, such as 2025-09-27 for Apple. No
  column holds `fiscal_year` of `filings`: a year that appears only as a comparative column of a
  later report has no filing of its own.
- **Currency.** `currency` holds the unit of the `Revenue` or `NetIncome` value. Some filers report
  each value in two currencies, such as CNY and USD, so they get one row per currency. A per-share
  line reads the unit `<currency>/shares`.
- **Lines.** The local `statement_views` of `deploy/tofu/locals.tf` lists the lines of each view
  in the order of the statement. The placement of each concept in `xbrl/DESIGN.md`, "Placement of
  the Concepts", picks its view. A flow line reads `quarters` 4. A balance reads `quarters` 0 at
  the fiscal year end. `income_statements` also holds `EarningsPerShareBasic` and
  `EarningsPerShareDiluted`, of the disclosure `PerShare`. `cash_flow_statements` also holds
  `NetIncome`, the start of the step to `OperatingCashFlow`, and the balance
  `CashAndRestrictedCash`. The debt maturity ladder is in no view. A concept whose group
  `statement::groups()` does not list, such as `Deposits`, is also in no view.
- **Scope.** `scope` is not part of the key, so a period has one value of `NetChangeInCash`, one of
  `ExchangeRateEffect`, and one of `ShareRepurchases`. Each of these three lines shows that value with
  its scope in the column `<line>_scope`. NULL is the full scope. The first two can hold
  `ExcludesRestrictedCash` (`xbrl/DESIGN.md`, "Cash Flow Statement"), and `ShareRepurchases` can hold
  `CostOfTreasuryShares` ([ADR 0163](../../docs/adr/0163-treasury-cost-as-share-repurchases.md)).
- **Annual only.** The views hold fiscal years only. A quarterly view needs its own label for a
  fiscal quarter, and a rule for the fourth quarter.

The stores of a job come from its variables. Their values follow what the binaries accept:

| Variable | Jobs | Value now | Planned value |
| -------- | ---- | --------- | -------------------------------- |
| `ARKAD_STORAGE_ROOT` | `backfill`, `daily-filings`, `transform-*` | The mount path of the raw store, for example `/mnt/raw` | `gs://<project_id>-raw` |
| `ARKAD_DATASET_ROOT` | `transform-*`, `series-*` | `gs://<project_id>-datasets` | Same |
| `ARKAD_CONTROL_ROOT` | `transform-*`, `series-*` | `gs://<project_id>-control` | Same |
| `ARKAD_CONTROL_BUCKET` | The workflow `leased-job` | `<project_id>-control` | Same |
| `ARKAD_FILES_TABLE` | `gold-export` | `<project_id>.gold.files` | Same |
| `ARKAD_FILES_BUCKET` | `gold-export` | `<project_id>-gold-files` | Same |
| `ARKAD_BENCHMARKS_BUCKET` | `gold-export` | `<project_id>-benchmarks`, or unset if `agent_members` is empty | Same |
| `GOLD_BUILD_ID` | `gold-export` | The execution ID of `gold-daily`, which `daily-run` sets as a run override | Same |

A job mounts the raw store bucket as a Cloud Storage volume while `ARKAD_STORAGE_ROOT` holds a
path. A mount has no hard links, so the write-once stores cannot use one. On Cloud Run, `transform`
and `series` fail at startup if `ARKAD_DATASET_ROOT` or `ARKAD_CONTROL_ROOT` names a path
([ADR 0091](../../docs/adr/0091-store-location-scheme-picks-the-backend.md), Amendment 1).

Each store variable holds a location. The scheme picks the backend
([ADR 0091](../../docs/adr/0091-store-location-scheme-picks-the-backend.md), Amendment 1).
`ARKAD_DATASET_ROOT` and `ARKAD_CONTROL_ROOT` take a path or `gs://bucket`, with no prefix.
`ARKAD_STORAGE_ROOT` takes a path or `gs://bucket/prefix`, with an optional prefix
([ADR 0091](../../docs/adr/0091-store-location-scheme-picks-the-backend.md), Amendment 2). The
jobs keep the mount path until the planned value is set.

`sec/src/bin/shared/gcs_access.rs` defines two GCS settings. `backfill`, `daily_filings`,
`transform`, and `series` build each GCS store client and the lease client from them:

- **Base URL.** `ARKAD_GCS_STORAGE_URL` holds the base URL of a GCS emulator, such as
  `http://localhost:4443`. Unset, the base URL is `https://storage.googleapis.com`. The Cloud Run
  jobs leave it unset.
- **Access token.** A run with `ARKAD_GCS_STORAGE_URL` set sends a fixed placeholder token, because
  an emulator checks no token. Otherwise the token comes from the metadata server when
  `CLOUD_RUN_JOB` is set, and from the active `gcloud` login when it is not.

## Deploy Path

1. A pull request that changes a file of `TOFU_PATHS` in `ci.yaml` runs `tofu fmt -check`,
   `tofu validate`, and `tofu test` for each root configuration, in the job `tofu`
   ([ADR 0133](../../docs/adr/0133-test-tiers-and-a-nightly-end-to-end-run.md), Amendment 4). A red
   check blocks the merge. The job has no credentials and makes no plan against the state, so only
   step 2 stops a delete of a bucket or a registry repository. No check stops a delete of a BigQuery
   dataset or table.
2. A merge to `main` builds and pushes the images. Then, as the `deployer` of development, it runs
   `tofu plan -out=tfplan`, runs the check of step 3 on that plan, migrates the database of `api`,
   runs `tofu apply` with the plan, and calls `/health` of `api`. So a merge
   cannot delete a bucket or a registry repository. Before it plans, the plan job of `deploy-tofu.yml` compares its commit with the head of `main`. If
   the head of `main` is a newer commit, the plan job logs "skipped, `main` is at `<sha>`", ends
   with success, and sets an output that skips the migrate job and the apply job. The deploy of the
   newer merge applies both changes, or the next merge that passes does. The plan job copies the plan to
   `gs://<project_id>-tofu-state/plans/<run_id>-<run_attempt>`, and the apply job reads it from
   there. The log lists only the address and the action of each change. [`README.md`](../README.md),
   "Database Migrations" and "Roll Back `api`", describes the migrations and the check of `/health`.
3. On a tag `vX.Y.Z`, job 1, with the GitHub environment `production`, waits for approval 1. Then,
   as the `deployer` of production, it copies the digests of the tagged commit, as "Images" says.
   It runs `tofu plan -out=tfplan > /dev/null`. It fails if any change of a
   `google_storage_bucket` or a `google_artifact_registry_repository` has `delete` in its actions,
   which covers a replace. Both kinds hold data that no other place holds. To remove such a
   resource on purpose, one release drops every use of it. The next release replaces its block
   with a `removed` block with `lifecycle { destroy = false }`, so OpenTofu forgets it and deletes
   nothing. Then the owner empties it and removes it by hand in each environment. Job 1
   copies the plan to `gs://<project_id>-tofu-state/plans/<run_id>-<run_attempt>`. Its log lists only the address
   and the action of each changed resource, from `tofu show -json tfplan`. A reader of the
   repository can read the log, and the plan holds the values of the state. No workflow artifact
   holds the plan. Job 2 needs job 1, uses the same environment, and waits for approval 2.
   Approval 2 reads the list in the log of job 1, and the owner can read the full plan in the
   bucket. Then job 2 runs `tofu apply` with that plan.
4. To roll back, start the deploy workflow with `workflow_dispatch` on the ref of the last good
   tag. It applies the OpenTofu code and the images of that tag, and it deletes the resources that
   later tags added. Every bucket has `force_destroy = false`, and the check of step 3 stops a
   rollback that deletes a bucket or a registry repository. Some tags block a rollback: a tag that
   added a migration, a tag that added or forgot a bucket or a registry repository, and a tag that
   upgraded a provider. To roll
   back past such a tag, roll forward with a new tag. Each repository has the same three
   cleanup policies. A keep policy wins over the delete policy. They keep every image with a tag
   `v*`, keep the 10 most recent versions of each binary, and delete other versions after 30 days.
   Only production has tags `v*`, so production keeps every release image. These numbers are a start
   value, and the first month of pushes sets them (ADR 0087, "Open Questions"). A tag on a commit
   whose image is gone fails at the copy. If a tag run waits for an approval, reject it first, so
   the rollback can start.

Each deploy workflow builds and pushes its images outside any group. Then one job calls the
reusable workflow `deploy-tofu.yml`, which holds the plan, migrate, and apply jobs. That calling job
sets `concurrency` to one group per environment, `deploy-development` or `deploy-production`, with
`cancel-in-progress: false`. So the three jobs of one run hold one slot, and one deploy of an
environment runs at a time. A group holds one running and one waiting deploy. A newer deploy
cancels the waiting one, and applies every change. Every merge still leaves `<image>:<sha>` in development.

## The Service `api`

`api.tf` creates the Cloud Run service `api` in `region`, from the image `api` of `images`. The
output `api_url` holds its address.

- **Access.** Anyone can call the `run.app` address: `allUsers` has `roles/run.invoker`. `api`
  itself checks the login token or the API key of each call that needs one.
- **Instances.** The service scales to 0 without traffic, and to `api_max_instances` at most. The
  limit holds over all revisions, so a deploy does not double the database connections. One instance
  holds at most 10 connections, and the pooler of a `nano` project takes 200 clients. So the
  validation allows 20 instances at most ([ADR 0127](../../docs/adr/0127-supabase-free-plan.md)).
  Cloud Run can pass the limit for a short time
  ([Set maximum instances](https://docs.cloud.google.com/run/docs/configuring/max-instances),
  accessed 2026-12-26), so a value below 20 leaves room.
- **Size.** An instance has 1 CPU and 512 MiB. It gets CPU only while it starts or handles a
  request. The task of `api` that fetches the public keys of Supabase every 10 minutes also runs only
  then, so with little traffic a fetch can fail or come late. A new key still works, because a token
  with an unknown key starts a fetch inside its request. But an instance can accept a revoked key
  until a fetch succeeds or the instance stops.
- **Start.** An instance gets traffic after `GET /health` answers `200`. The probe asks each second,
  30 times at most. `api` first reads its variables and fetches the public keys of Supabase, so the
  apply fails if a value is wrong or if the project is paused. The old revision then keeps the
  traffic. `/health` does not check the database.
- **Traffic.** Each deploy sends all traffic to the latest revision, also after a person sent it to an
  older one by hand ([`README.md`](../README.md), "Roll Back `api`").

| Variable of `api` | Source |
| ----------------- | ------ |
| `PORT` | Cloud Run sets it |
| `SUPABASE_URL` | `https://<supabase_project_ref>.supabase.co` |
| `DATABASE_URL` | The latest version of the secret `api-database-url`. An instance reads it at its start |
| `PLAN_LIMITS` | `plan_limits` ([ADR 0186](../../docs/adr/0186-plan-limits-as-a-github-variable.md)) |
| `API_KEY_ENVIRONMENT` | `api_key_environment` |
| `INTERNAL_DOCS_ENABLED` | `api_internal_docs_enabled` |
| `SITE_URL` | `site_url` |
| `API_PUBLIC_URL` | `api_public_url`. If it is empty, `api` gets no such variable |

The service needs an image `api` that answers `/health`, the reference of the Supabase project, and
a version of the secret `api-database-url`. The root of Supabase gives the last two, and it needs
the secret first. So a new environment applies in this order:

1. Apply the root of GCP with 20 letters `a` as `supabase_project_ref`. It creates the secret and
   fails at the service.
2. Apply `deploy/tofu/supabase/`. It creates the project and writes the version.
3. Set `SUPABASE_PROJECT_REF` to the output `project_ref`, and apply the root of GCP again, with the
   real image `api`. It replaces the failed service. With the placeholder image of "State", the
   service fails again, until the first deploy of GitHub Actions passes the real image.

The service has no deletion protection, so step 3 can replace it. A new role can take 7 minutes or
longer to take effect
([Access change propagation](https://docs.cloud.google.com/iam/docs/access-change-propagation),
accessed 2026-12-26). If the first apply fails with a missing permission of `deployer` or
`api-runtime`, apply again.

## Domains of the Frontend

Cloudflare Pages serves the frontend. Both environments share the Pages project `arkad-frontend`,
and each environment adds its own canonical domain to it
([ADR 0107](../../docs/adr/0107-shared-pages-project-with-a-domain-per-environment.md)). The root
configuration `deploy/tofu/cloudflare/` holds the resources of an environment: the records,
the custom domain, the redirect rules, the list item, the mail records, the Turnstile widget, and
the KV namespace of the feedback reports. Its [`README.md`](../tofu/cloudflare/README.md) lists
the values.

| Environment | Canonical domain | Points to | Serves | Redirects with a 301 |
| ----------- | ---------------- | --------- | ------ | -------------------- |
| `development` | `arkadic.dev` | `dev.frontend-3l9.pages.dev` | The branch `dev` | `www.arkadic.dev` |
| `production` | `arkadic.com` | `frontend-3l9.pages.dev` | The branch `main` | `www.arkadic.com`, `arkadic.eu`, `www.arkadic.eu` |

```mermaid
flowchart LR
    eu["arkadic.eu, www.arkadic.eu, www.arkadic.com"] -- "301" --> com["arkadic.com"]
    wwwdev["www.arkadic.dev"] -- "301" --> dev["arkadic.dev"]
    pmain["frontend-3l9.pages.dev (main)"] -- "301 (Bulk Redirect)" --> com
    pdev["dev.frontend-3l9.pages.dev (dev)"] -- "301 (Bulk Redirect)" --> dev
    com -- "CNAME" --> pmain
    dev -- "CNAME" --> pdev
```

- A redirect keeps the path and the query string. A redirect host has a proxied `AAAA` record to
  `100::`, so that its requests reach the redirect rule.
- The `pages.dev` host of an environment redirects to its canonical domain with a 301, through an
  item of the Bulk Redirect list `arkad_frontend` of the account. The item leaves the subdomains alone, so the
  preview of each branch stays reachable.
- Each zone has SSL mode `strict`, and HTTPS always on.
- Resend sends the mails of Supabase Auth from `mail.<canonical domain>`
  ([ADR 0155](../../docs/adr/0155-resend-sends-the-auth-mails.md)). The zone holds the DKIM
  record, the two return paths with SPF, and the DMARC record. The mail domain has no MX record,
  so it receives no reply. The domain in Resend exists outside OpenTofu.
- The Turnstile widget of an environment allows only its canonical domain. Its site key is the
  variable `VITE_TURNSTILE_SITE_KEY` of the Pages project: under "Production" for production,
  under "Preview" for development.
- The KV namespace `arkadic-frontend-feedback-limits-<environment>` counts the feedback reports of
  each visitor ([ADR 0139](../../docs/adr/0139-feedback-limits-in-workers-kv.md)). A KV key holds
  the visitor ID and the number of its window of 1 hour or 1 day, never the IP. The visitor ID is
  an HMAC, with the secret `FEEDBACK_HASH_KEY`, of the IPv4 address or of the IPv6 `/64`. A KV key
  expires one window after it is written. The Pages project binds the namespace as `FEEDBACK_LIMITS`, and holds
  `TURNSTILE_SECRET_KEY` and `FEEDBACK_HASH_KEY`, in the same section as the site key.
- The zones, the Pages project, and the Bulk Redirect list `arkad_frontend` with its account rule
  exist outside OpenTofu. The configuration reads the zones by name.

## Supabase Projects

Each environment has one Supabase project. It holds the database of `api` and Supabase Auth. The
root configuration `deploy/tofu/supabase/` creates it. Its [`README.md`](../tofu/supabase/README.md)
lists the values.

| Environment | Project | Supabase region | Compute size |
| ----------- | ------- | --------------- | ------------ |
| `development` | `arkad-development` | `eu-central-2` (Zürich) | `nano` |
| `production` | `arkad-production` | `eu-central-2` (Zürich) | `nano` |

- **OpenTofu creates the project, and `supabase/config.toml` holds its settings.** `supabase
  config push` writes them, such as Auth and the mail templates. No OpenTofu root sets a setting of
  a project ([ADR 0126](../../docs/adr/0126-supabase-settings-from-config-toml.md)). A merge to
  `main` pushes them to `development`, as [`README.md`](../README.md), "Supabase Settings", says.
- **OpenTofu creates the database password as a write-only value.** It sets the password on the
  project and writes the connection string as a version of the secret `api-database-url`. The
  root of GCP owns the secret, and this root writes only its versions, in the same apply as the
  password ([ADR 0090](../../docs/adr/0090-one-opentofu-root-for-every-environment.md),
  Amendment 3). No state and no plan holds the password. Only `api-runtime` has a role on the secret
  itself. `deployer` reads it with `roles/secretmanager.admin`, to migrate the database.
- **Write-only values need OpenTofu 1.11.0 or later**, so this root requires that version.
- **The connection string uses the shared pooler** in transaction mode, port 6543, with
  `sslmode=require` ([ADR 0123](../../docs/adr/0123-supabase-root-certificate-compiled-into-api.md)).
- **The project URL is an output, not a secret.** Supabase signs each login token with a private
  key that stays in Supabase. `api` fetches the public keys from the project URL, so the URL is the
  only value of the signing that `api` needs. The output `supabase_url` holds it.
- **The project has `prevent_destroy`.** A plan that deletes the project fails.
- **Both projects run on the Free plan** ([ADR 0127](../../docs/adr/0127-supabase-free-plan.md)).
  Supabase pauses a Free project after a week of low database activity. A paused project answers
  no request until a person restores it in the dashboard.

## Open Points

- **The migrations in production.** Step 3 of "Deploy Path" describes two jobs and two
  approvals. `deploy-tofu.yml` has the job `migrate` between them, so with one approval per job,
  approval 2 starts the migrations and the apply needs a third one. No deploy to production exists
  yet. The ticket that adds it, [STA-680](https://linear.app/state-machine/issue/STA-680) (accessed
  2026-12-26), decides what each approval releases, and how a rollback passes the job.
- **The deploy of Supabase.** CD does not plan or apply `deploy/tofu/supabase/`. The owner applies
  it by hand, as its `README.md` says, until a workflow does.
- **The deploy of Cloudflare in production.** CD applies `deploy/tofu/cloudflare/` only in
  `development` (Amendment 4 of ADR 0090). The owner applies production by hand.
- **The roles of `deployer`.** No apply has run as `deployer` yet. The first CD apply checks the
  list above. A missing role fails the apply and names the
  permission.

# Environments and Deploy Path

This document describes the two cloud environments of Arkad, `dev` and `prod`, and the path from a
merge to a running job. It covers the data path from the raw store (bronze) to the datasets
(silver). The `api` service, Supabase, and Cloudflare follow in their own tickets and extend this
document.

## Overview

```mermaid
flowchart LR
    subgraph gh["GitHub: ironcapitaleu/arkad"]
        pr["Pull request"]
        main["Merge to main"]
        tag["Tag vX.Y.Z"]
    end

    subgraph dev["GCP project: dev (europe-west6)"]
        dstate[("State bucket")]
        dreg[("Artifact Registry")]
        draw[("Raw store")]
        dsil[("Datasets")]
        dctl[("Control store")]
        djobs["Cloud Run jobs"]
        dwf["Workflows"]
        dsch["Cloud Scheduler"]
    end

    subgraph prod["GCP project: prod (europe-west6)"]
        pstate[("State bucket")]
        preg[("Artifact Registry")]
        prest["Same resources as dev"]
    end

    pr -- "tofu plan, planner account" --> dstate
    main -- "build and push images" --> dreg
    main -- "tofu apply, deployer account" --> djobs
    tag -- "copy the same digests" --> preg
    tag -- "tofu apply after approval" --> prest
    dsch --> dwf --> djobs
    djobs --> draw
    djobs --> dsil
    djobs --> dctl
```

| Environment | Project | Region | Data |
| ----------- | ------- | ------ | ---- |
| `dev` | `arkad-dev-516509` | `europe-west6` (Zürich) | A subset of companies |
| `prod` | Not created yet | `europe-west6` (Zürich) | All S&P 500 companies |

Both environments run the same module with other values. A person creates each project and links
its billing once. OpenTofu manages every resource inside the project
([ADR 0088](../../docs/adr/0088-gcp-projects-created-by-hand.md)).

## Layout of the Code

```text
deploy/
├── design/environments.md        this document
├── tofu/
│   ├── bootstrap.sh              one run per project, by the owner
│   ├── modules/environment/      every resource of one environment
│   └── envs/
│       ├── dev/                  backend, module call, and the values of dev
│       └── prod/                 the same for prod
└── workflows/                    the Cloud Workflows files (ADR 0084)
```

The module takes these variables:

| Variable | Example | Meaning |
| -------- | ------- | ------- |
| `project_id` | `arkad-dev-516509` | The project of the environment |
| `environment` | `dev` | Part of each resource name |
| `region` | `europe-west6` | The region of every resource |
| `github_repository` | `ironcapitaleu/arkad` | The only repository that Workload Identity Federation trusts |
| `image_digests` | `{ transform = "sha256:…" }` | The digest of the image of each binary |
| `sec_user_agent` | `Arkad dev contact@…` | The user agent of the SEC requests |

The sizes of the jobs live in the module, from `deploy/README.md`, "Job Kinds". A change of a size
changes both environments.

## State

Each project holds its own state bucket, `<project_id>-tofu-state`, with object versioning on
([ADR 0086](../../docs/adr/0086-opentofu-state-in-gcs.md)). The `gcs` backend locks the state
during a plan or an apply.

The backend must exist before the first `tofu init`. So `bootstrap.sh` creates it:

1. The owner logs in with `gcloud auth login`.
2. `deploy/tofu/bootstrap.sh <project_id>` enables the APIs the module needs and creates the state
   bucket. It changes nothing that exists.
3. The owner runs the first `tofu apply` in `envs/<environment>/`. It creates the identities below.
4. From then on, GitHub Actions plans and applies. Nobody applies by hand.

## Identities

GitHub Actions logs in through Workload Identity Federation. The provider trusts only
`ironcapitaleu/arkad`. No GitHub secret holds a GCP key.

| Account | Used by | Roles |
| ------- | ------- | ----- |
| `planner` | `tofu plan` on a pull request | `roles/viewer` on the project, `roles/storage.objectUser` on the state bucket |
| `deployer` | `tofu apply` and the image push on `main` (dev) or a tag (prod) | The admin role of each resource kind the module manages, `roles/iam.serviceAccountUser` on the runtime accounts, `roles/resourcemanager.projectIamAdmin` |
| `extract-runtime` | `backfill`, `daily-filings` | `roles/storage.objectUser` on the raw store |
| `transform-runtime` | `transform-*`, `series-*` | `roles/storage.objectViewer` on the raw store, `roles/storage.objectUser` on the datasets and the control store |
| `workflow-runtime` | The three workflows | `roles/run.invoker` on the jobs, `roles/storage.objectUser` on the control store |
| `scheduler-runtime` | Cloud Scheduler | `roles/workflows.invoker` |
| `arkad-dev-agent` | Agent sessions, dev only | `roles/storage.admin` ([ADR 0089](../../docs/adr/0089-stored-key-for-agent-sessions-in-dev.md)) |

Only a run on `main` or on a tag may use `deployer`. A pull request gets `planner` only, so a
change under review cannot change a resource.

## Secrets and Settings

- **GitHub environments `dev` and `prod`** hold settings that are not secret: the project ID, the
  provider name of Workload Identity Federation, and the emails of `planner` and `deployer`. The
  environment `prod` requires an approval.
- **Secret Manager** holds each secret that a job or a service reads at runtime. The data path
  needs none today.
- The module holds no secret value. A secret enters Secret Manager by hand or from its own source,
  and the module grants the access only.

## Images

`cd.yaml` builds the image of each binary once, from the root `Dockerfile`, and pushes it to the
Artifact Registry of dev ([ADR 0087](../../docs/adr/0087-images-in-artifact-registry.md)). A tag
copies the same digests to the registry of prod. Each job pins its image by digest, so prod runs
the bytes that ran in dev.

## Data Path from Bronze to Silver

| Resource | Name in dev | Notes |
| -------- | ----------- | ----- |
| Raw store bucket | `<project_id>-raw` | Bronze. Versioning off |
| Dataset bucket | `<project_id>-datasets` | Silver |
| Control bucket | `<project_id>-control` | Plans, done objects, and `leases/<kind>` |
| Cloud Run jobs | `backfill`, `daily-filings`, `transform-notes-plan`, `transform-notes-work`, `transform-daily-plan`, `transform-daily-work`, `series-plan`, `series-work` | Sizes from `deploy/README.md`, "Job Kinds" |
| Workflows | `leased-job`, `silver-daily`, `silver-backfill` | From `deploy/workflows/` |
| Cloud Scheduler | One trigger a day | Starts the daily run |

Every bucket has uniform bucket-level access and no public access. Each job takes its stores as
locations: `ARKAD_STORAGE_ROOT`, `ARKAD_DATASET_ROOT`, and `ARKAD_CONTROL_ROOT` hold `gs://`
locations of the buckets above.

## Deploy Path

1. A pull request that touches `deploy/tofu/` runs `tofu fmt -check`, `tofu validate`, and
   `tofu plan` for dev as `planner`.
2. A merge to `main` builds and pushes the images, then runs `tofu apply` for dev as `deployer`,
   with the new digests.
3. A tag `vX.Y.Z` copies the digests of that commit to prod, then runs `tofu apply` for prod after
   the approval of the environment `prod`.
4. To roll back, apply the digests of the last good tag again.

## Open Points

- **Order of the daily run.** `daily_filings` must finish before `silver-daily` starts. Either one
  trigger starts a short workflow that runs both, or two triggers run with a margin.
- **The prod project.** It does not exist yet. Its ID enters `envs/prod/` when the owner creates
  it.
- **The roles of `deployer`.** The first apply in dev checks the list above. A missing role fails
  the apply and names the permission.

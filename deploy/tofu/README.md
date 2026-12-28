# OpenTofu

This folder holds the root configuration of OpenTofu for GCP in every environment
([ADR 0090](../../docs/adr/0090-one-opentofu-root-for-every-environment.md)). `cloudflare/` holds
the root configuration for Cloudflare, and `supabase/` the one for Supabase. No file holds a
project ID or a value of one environment. Each value comes from a variable.
[`../design/environments.md`](../design/environments.md) describes the environments, the layout,
and the state.

| File | Holds |
| ---- | ----- |
| `bootstrap.sh` | The script that prepares a project, one run per project |
| `run.sh` | The script that runs `tofu` in a root with the values of a GitHub environment, for an apply by hand |
| `versions.tf` | The OpenTofu version and the provider versions |
| `.terraform.lock.hcl` | The checksums of the providers from the OpenTofu registry |
| `providers.tf` | The `gcs` backend and the `google` provider |
| `variables.tf` | The inputs, with their validations |
| `locals.tf` | The names built from the variables |
| `workload_identity.tf` | The pool and the provider of Workload Identity Federation for GitHub Actions |
| `storage.tf` | The raw store, dataset, and control buckets, and the bucket of the benchmarks. `gold.tf` creates the bucket of the gold files |
| `registry.tf` | The Docker repository `arkad` of Artifact Registry, with immutable tags and the cleanup policies |
| `jobs.tf` | The Cloud Run jobs of the data path, as [`../README.md`](../README.md), "Cloud Run Jobs", lists them. Each job has the default deletion protection of the provider, so an apply that deletes or renames a job fails. To delete or rename a job, first apply with `deletion_protection = false` on it |
| `workflows.tf` | The workflows of [`../workflows/`](../workflows), one per file, and the Cloud Scheduler job `daily-run`, at 07:13 UTC. Each workflow has the default deletion protection of the provider, so an apply that deletes or renames a workflow fails. To delete or rename a workflow, first apply with `deletion_protection = false` on it |
| `bigquery.tf` | The BigQuery dataset `silver`, one external table `<dataset>_all_units` over every unit of each silver dataset, one view `<dataset>` over its current units, the view `segments` over the segment values of `standardized_facts`, and the views `income_statements`, `balance_sheets`, and `cash_flow_statements` over its consolidated values ([`environments.md`](../design/environments.md), "Data Path from Bronze to Silver"). The tables and the views hold no data and have no deletion protection |
| `api.tf` | The Cloud Run service `api`, its public access, and its access to the secret ([`environments.md`](../design/environments.md), "The Service `api`"). The service has no deletion protection, because it holds no data. Also the secret `api-database-url` without a value, in `region`, with deletion protection. `supabase/` writes its versions, with the connection string of `api` to the Supabase project of the environment |
| `gold.tf` | The BigQuery dataset `gold` with one table per file of `bigquery/gold/`, one procedure `build_<table>` per file of [`../../gold/sql/`](../../gold/sql) but `refresh_mirror.sql`, and the procedure `refresh_mirror(mode, build_id)`. Also the bucket `<project_id>-gold-files` with public read, the secret `pages-deploy-hook` without a value, and the dataset, bucket, and secret roles of the gold build ([`daily_build.md`](../../gold/design/daily_build.md)). The tables have no deletion protection, so a change of a schema file that replaces a table applies. A run of `gold-daily` with `full: true` writes the rows of a replaced table again. The secret has deletion protection, because a person sets its value |
| `bigquery/` | The schema of each external table, a copy of the schema snapshot `schema_v<n>.txt` of its dataset in `sec/src/lib/datasets/implementations/`, the queries of the views, the schema of each gold table in `bigquery/gold/`, and the body of a gold build procedure |
| `iam.tf` | The accounts `planner`, `deployer`, `extract-runtime`, `transform-runtime`, `workflow-runtime`, `scheduler-runtime`, `gold-build`, `gold-export`, and `api-runtime`, their project roles, the roles of `agent_members`, the custom roles `jobReader`, `leaseDeleter`, and `bucketPolicyReader`, and the claims they trust |
| `outputs.tf` | The values for the GitHub environment, the names of the data buckets and the runtime accounts, the address of the service `api`, and the `images` of the last apply |
| `tests/` | The `tofu test` files, with a mock provider. Run `tofu init -backend=false` and `tofu test`. The job `tofu` of [`ci.yaml`](../../.github/workflows/ci.yaml) runs them on a PR that changes a file they read |
| `cloudflare/` | The root configuration of Cloudflare: the domains of the frontend ([`cloudflare/README.md`](cloudflare/README.md)) |
| `supabase/` | The root configuration of Supabase: the project of the environment and the connection string of `api` ([`supabase/README.md`](supabase/README.md)) |

## Variables

| Variable | Development | Production | Meaning |
| -------- | ----------- | ---------- | ------- |
| `environment` | `development` | `production` | The name of the environment. Resource names and the check of `api_public_url` read it |
| `project_id` | `arkad-dev-516509` | `arkad-prod` | The project of the environment |
| `region` | `europe-west6` | `europe-west6` | The region of every resource |
| `github_repository` | `ironcapitaleu/arkad` | `ironcapitaleu/arkad` | The only repository whose tokens the provider accepts |
| `github_repository_id` | `851844471` | `851844471` | The numeric ID of that repository, which a new repository under the same name does not get |
| `planner_principal_set` | `attribute.repository/ironcapitaleu/arkad` | `attribute.environment/production` | The claim that `planner` trusts |
| `deployer_principal_set` | `attribute.ref/refs/heads/main` | `attribute.environment/production` | The claim that `deployer` trusts |
| `agent_members` | `["serviceAccount:<agent account email>"]` | `[]` | The members that get `roles/storage.objectAdmin` on the three data buckets and the bucket of the benchmarks, `roles/bigquery.dataViewer` on the datasets `silver` and `gold`, and the project roles of `arkad-dev-agent` in [`environments.md`](../design/environments.md), "Identities" ([ADR 0089](../../docs/adr/0089-stored-key-for-agent-sessions-in-dev.md)) |
| `sec_user_agent` | `<Company Name> <email>` | The same | The `User-Agent` of every SEC request of the extract jobs |
| `supabase_project_ref` | The output `project_ref` of [`supabase/`](supabase/README.md) | The same output | The reference of the Supabase project. `api` gets `https://<reference>.supabase.co` as `SUPABASE_URL` |
| `plan_limits` | The made-up numbers of [`.env.example`](../../.env.example), as JSON on one line | The limits that the owner sets | The limits and the depth of each plan, `PLAN_LIMITS` of `api` ([ADR 0186](../../docs/adr/0186-plan-limits-as-a-github-variable.md)) |
| `api_key_environment` | `test` | `live` | The environment of the API keys that `api` creates and accepts |
| `api_internal_docs_enabled` | `true` | `false` | Whether `api` serves the Swagger UI at `/internal/docs` |
| `site_url` | `https://arkadic.dev` | `https://arkadic.com` | The website whose company data `api` reads below `/data`. Only its pages can call the routes under `/v1/account` from a browser |
| `api_public_url` | Empty until the OAuth server of Supabase is on, then the output `api_url` | Empty until `api` checks the audience of a token, or a new decision accepts the risk ([STA-1172](https://linear.app/state-machine/issue/STA-1172), accessed 2026-12-28). A plan with a value fails | The address in the OAuth metadata of `/mcp`. An empty value leaves the sign-in of `/mcp` off ([ADR 0208](../../docs/adr/0208-mcp-accepts-supabase-oauth-tokens.md)) |
| `api_max_instances` | `2` | The number that the owner sets | The most instances of the service `api`, from 1 to 20 |
| `images` | The references of the job summary of `cd.yaml` | The same digests in the repository of production | The image of each binary, `<repository>/<image>@sha256:<digest>`, by image name ([ADR 0097](../../docs/adr/0097-image-references-as-a-module-variable.md)) |

The commands below write `<environment>`, `<project_id>`, and `<region>` for these values.

A principal set names the pool by project number, and this configuration creates the pool. So
each `*_principal_set` holds only the attribute, and the configuration adds the prefix
`principalSet://iam.googleapis.com/<pool>/`
([ADR 0092](../../docs/adr/0092-principal-sets-hold-the-attribute-only.md)).

No variable has a default. An empty value fails the plan with the name of the variable. The
one exception is `api_public_url`: an empty value passes, and the sign-in of `/mcp` is then off.

## Bootstrap

The owner runs the bootstrap once per project, after creating the project by hand
([ADR 0088](../../docs/adr/0088-gcp-projects-created-by-hand.md)). It needs `gcloud` and a login
as an owner of the project.

1. Log in to `gcloud`, and give OpenTofu the same login:

   ```bash
   gcloud auth login
   ```

   ```bash
   gcloud auth application-default login
   ```

2. Remove every role on the project from an identity that must not reach the state. In
   development, remove the storage role of the agent account
   ([ADR 0089](../../docs/adr/0089-stored-key-for-agent-sessions-in-dev.md)):

   ```bash
   gcloud projects remove-iam-policy-binding arkad-dev-516509 --member=serviceAccount:<agent account email> --role=roles/storage.admin
   ```

3. Run the script with the project ID and the region. It enables the APIs and creates the state
   bucket `<project_id>-tofu-state` ([ADR 0086](../../docs/adr/0086-opentofu-state-in-gcs.md)).

   ```bash
   deploy/tofu/bootstrap.sh <project_id> <region>
   ```

The script changes nothing that exists. If its list of APIs changes, the owner runs it again.
If the bucket exists, the script checks each setting of
the list below. If one is missing, the script fails and prints how to add it.

The bucket has these settings:

- Location in the region, uniform bucket-level access, and public access prevention.
- Object versioning on, so an old state can be restored.
- A lifecycle rule that deletes every version under `plans/` 7 days after it is created.

## First Apply

The owner applies this root by hand once per project, after the bootstrap. A project without a
Supabase project needs a second apply ([`environments.md`](../design/environments.md), "The Service
`api`"). Each apply needs OpenTofu 1.10.0 or later. From then on, GitHub Actions plans and applies
this root. A person applies it by hand only to replace the service `api` after a new database
password ([`environments.md`](../design/environments.md), "State").

Run the commands in `deploy/tofu/`.

1. Connect the configuration to the state bucket of the project. If you ran `tofu init` in this
   folder for another project, `-reconfigure` connects it to the new bucket. Never use
   `-migrate-state`, because it copies the state of one project into the bucket of another.

   ```bash
   tofu init -reconfigure -backend-config=bucket=<project_id>-tofu-state
   ```

2. Export the values of the environment from "Variables":

   ```bash
   export TF_VAR_environment=<environment> TF_VAR_project_id=<project_id> TF_VAR_region=<region>
   ```

   ```bash
   export TF_VAR_github_repository=ironcapitaleu/arkad TF_VAR_github_repository_id=851844471 TF_VAR_planner_principal_set=<planner_principal_set> TF_VAR_deployer_principal_set=<deployer_principal_set>
   ```

   ```bash
   export TF_VAR_agent_members='<agent_members>' TF_VAR_sec_user_agent='<sec_user_agent>'
   ```

   ```bash
   export TF_VAR_supabase_project_ref=<supabase_project_ref> TF_VAR_plan_limits='<plan_limits>' TF_VAR_api_key_environment=<api_key_environment> TF_VAR_api_internal_docs_enabled=<api_internal_docs_enabled> TF_VAR_site_url=<site_url> TF_VAR_api_max_instances=<api_max_instances> TF_VAR_api_public_url=<api_public_url>
   ```

   If the environment has no Supabase project yet, `supabase_project_ref` has no value. Then follow
   the order of [`environments.md`](../design/environments.md), "The Service `api`".

   Each reference of `images` must name an image that exists, or the apply fails at the first job.
   `cd.yaml` pushes the images and lists their references in its job summary.

   ```bash
   export TF_VAR_images='{"backfill":"<reference>","daily-filings":"<reference>","transform":"<reference>","series":"<reference>","gold-export":"<reference>","api":"<reference>"}'
   ```

3. Write the plan, and read it:

   ```bash
   tofu plan -out=tfplan
   ```

4. Apply the plan:

   ```bash
   tofu apply tfplan
   ```

5. Read the values for the GitHub environment: the provider of Workload Identity Federation, the
   emails of `planner` and `deployer`, and the path of the image repository. "GitHub
   Environments" lists them.

   ```bash
   tofu output
   ```

From then on, each push to `main` runs `.github/workflows/cd.yaml`. It pushes the images and calls
`.github/workflows/deploy-tofu.yml`, which plans, migrates the database of `api`, and applies, as
`deployer` with the values of "GitHub Environments".

## GitHub Environments

The GitHub environments `development` and `production` hold the values of each environment as
environment variables. No variable and no environment holds a secret. GitHub
rejects a variable name that starts with `GITHUB_`, so the names below use `REPOSITORY_*`.

| Variable | Source |
| -------- | ------ |
| `ENVIRONMENT` | `environment` of "Variables" |
| `PROJECT_ID` | `project_id` of "Variables" |
| `REGION` | `region` of "Variables" |
| `STATE_BUCKET` | `<project_id>-tofu-state` |
| `REPOSITORY_NAME` | `github_repository` of "Variables" |
| `REPOSITORY_ID` | `github_repository_id` of "Variables" |
| `PLANNER_PRINCIPAL_SET` | `planner_principal_set` of "Variables" |
| `DEPLOYER_PRINCIPAL_SET` | `deployer_principal_set` of "Variables" |
| `AGENT_MEMBERS` | `agent_members` of "Variables", as JSON |
| `SEC_USER_AGENT` | `sec_user_agent` of "Variables" |
| `SUPABASE_PROJECT_REF` | `supabase_project_ref` of "Variables" |
| `PLAN_LIMITS` | `plan_limits` of "Variables" |
| `API_KEY_ENVIRONMENT` | `api_key_environment` of "Variables" |
| `API_INTERNAL_DOCS_ENABLED` | `api_internal_docs_enabled` of "Variables" |
| `SUPABASE_AUTH_SITE_URL` | `site_url` of "Variables". The push of the Supabase settings reads it too ([`deploy/README.md`](../README.md), "Values") |
| `API_MAX_INSTANCES` | `api_max_instances` of "Variables" |
| `API_PUBLIC_URL` | `api_public_url` of "Variables". Without the variable, the sign-in of `/mcp` is off |
| `WORKLOAD_IDENTITY_PROVIDER` | `workload_identity_provider` of `tofu output` |
| `PLANNER_EMAIL` | `planner_email` of `tofu output` |
| `DEPLOYER_EMAIL` | `deployer_email` of `tofu output` |
| `IMAGE_REPOSITORY` | `image_repository` of `tofu output` |
| `SUPABASE_ORGANIZATION_ID` | `organization_id` of [`supabase/README.md`](supabase/README.md), "Variables" |
| `SUPABASE_REGION` | `supabase_region` of the same table |
| `SUPABASE_INSTANCE_SIZE` | `instance_size` of the same table |
| `SUPABASE_DATABASE_PASSWORD_VERSION` | `1` on the first apply, then the current version of the password (see [`supabase/README.md`](supabase/README.md), "Variables") |

`production` requires an approval by the owner, with no bypass for admins, and accepts only tags
`v*` as deployment refs. `development` has no protection rule, so a merge to `main` deploys
without an approval.

To set a variable, run this command on a machine with a `gh` login as an admin of the repository:

```bash
gh variable set <name> --repo ironcapitaleu/arkad --env <environment> --body '<value>'
```

## Apply by Hand

After the first apply, `run.sh` runs `tofu` with the values of a GitHub environment, so nobody
types them. It needs `gh` with a login that reads the variables of the environment, `jq`, and the
login of `gcloud` of "First Apply". Run it from the root of the repository:

```bash
deploy/tofu/run.sh <gcp|supabase> <environment> <tofu arguments>
```

- `gcp` runs in `deploy/tofu/`, and `supabase` runs in `deploy/tofu/supabase/`.
- The script exports each variable of the root as `TF_VAR_*`, and runs `tofu init -reconfigure`
  with `STATE_BUCKET` of the environment. Then it runs `tofu` with the arguments.
- For `gcp`, `images` comes from the output `images` of the state, so an apply by hand keeps the
  images of the last apply. To deploy other images, export `TF_VAR_images` first.
- If the state has no output `images`, the script stops. Then build `TF_VAR_images` from the
  images of the jobs and of the service `api` in the state, and export it. The plan must show no
  change of an image. After the apply, the state holds the output `images`, so later runs need no
  export.
- If the output `images` lacks a key that `variables.tf` requires, the plan fails. Then export
  `TF_VAR_images` with every key.
- A token never comes from GitHub. The Supabase root reads `SUPABASE_ACCESS_TOKEN` from the shell.

The next command builds `TF_VAR_images` from the jobs and the service in the state. Run it after
`run.sh` connected `deploy/tofu/` to the state of the environment. If the state has no service
`api`, the result lacks the key `api`. Then add it by hand, with the reference that "Variables"
names for the environment:

```bash
export TF_VAR_images="$(tofu -chdir=deploy/tofu show -json | jq -c '[.values.root_module.resources[] | select(.type == "google_cloud_run_v2_job" or .type == "google_cloud_run_v2_service") | .values.template[0] | (.template[0]? // .) | .containers[0].image] | unique | map({key: (split("/")[-1] | split("@")[0]), value: .}) | from_entries')"
```

For example, to plan the root of GCP in production:

```bash
deploy/tofu/run.sh gcp production plan -out=tfplan
```

## Provider Upgrade

After you add a provider or change a provider version in `versions.tf`, run this command in
`deploy/tofu/`, and commit `.terraform.lock.hcl`:

```bash
tofu providers lock -platform=darwin_arm64 -platform=linux_amd64
```

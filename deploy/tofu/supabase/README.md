# OpenTofu for Supabase

This folder holds the root configuration of OpenTofu for the Supabase project of each environment.
It follows the rules of the root configuration in [`../`](../README.md): no file holds a value of
one environment, and each value comes from a variable
([ADR 0090](../../../docs/adr/0090-one-opentofu-root-for-every-environment.md), Amendment 2).
[`../../design/environments.md`](../../design/environments.md), "Supabase Projects", describes the
projects.

| File | Holds |
| ---- | ----- |
| `versions.tf` | The OpenTofu version and the versions of the `google`, `random`, and `supabase` providers |
| `.terraform.lock.hcl` | The checksums of the providers from the OpenTofu registry |
| `providers.tf` | The `gcs` backend, under the prefix `supabase`, and the providers |
| `variables.tf` | The inputs, with their validations |
| `project.tf` | The Supabase project, its database password, and its shared pooler |
| `secrets.tf` | The version of the secret `api-database-url`, with the connection string of `api`. The root of GCP creates the secret |
| `outputs.tf` | The reference and the URL of the project |
| `tests/` | The `tofu test` files, with mock providers. Use OpenTofu 1.12 or later, because 1.11 crashes on the mock of an ephemeral resource. Run `tofu init -backend=false` and `tofu test`. The job `tofu` of [`ci.yaml`](../../../.github/workflows/ci.yaml) runs them |

The configuration sets no setting of the project, such as Auth or the network. `supabase/config.toml`
holds them, and `supabase config push` writes them
([ADR 0126](../../../docs/adr/0126-supabase-settings-from-config-toml.md)). Until the first push,
the project has the defaults of Supabase.

## Variables

The GitHub environments `development` and `production` hold the values. `../run.sh` reads them
(see "Apply").

| Variable | GitHub variable | Development | Production | Meaning |
| -------- | --------------- | ----------- | ---------- | ------- |
| `environment` | `ENVIRONMENT` | `development` | `production` | The name of the environment. Only resource names read it |
| `project_id` | `PROJECT_ID` | `arkad-dev-516509` | `arkad-prod` | The GCP project whose secret `api-database-url` takes the connection string |
| `organization_id` | `SUPABASE_ORGANIZATION_ID` | `<organization_id>` | The same | The Supabase organization of both projects |
| `supabase_region` | `SUPABASE_REGION` | `eu-central-2` | `eu-central-2` | The Supabase region of the project, Zürich |
| `instance_size` | `SUPABASE_INSTANCE_SIZE` | `nano` | `nano` | The compute size of the project. `nano` is the only size of the Free plan ([ADR 0127](../../../docs/adr/0127-supabase-free-plan.md)) |
| `database_password_version` | `SUPABASE_DATABASE_PASSWORD_VERSION` | The GitHub variable | The GitHub variable | The version of the database password, `1` on the first apply. Raise it to set a new password in this environment |

No variable has a default. An empty string fails the plan with the name of the variable, and so
does a `database_password_version` below 1.

`SUPABASE_DATABASE_PASSWORD_VERSION` holds the current version of each environment. To set a new
password, raise the GitHub variable and apply. Any other change of the value also sets a new
password.

## Token

The `supabase` provider reads a personal access token from `SUPABASE_ACCESS_TOKEN`. Create the
token in the account settings of a member who can create projects in the organization. The
`google` provider uses the login of `gcloud`, which must be able to add a version to the secret.

## Database Password

OpenTofu creates the password, and it never enters the state or a plan. The provider sends a
write-only value only when its version number changes. Both write-only values, the password of the
project and the version of the secret, take the variable `database_password_version`:

- The first apply creates the project and writes the connection string with the same password.
- To set a new password in one environment, raise its `SUPABASE_DATABASE_PASSWORD_VERSION` and
  apply. The
  apply sets the new password on the project and replaces the version of the secret. The new
  version exists before the old one goes. Each new connection of a running instance of `api` fails,
  because an instance reads the secret only at its start. The plan of the root of GCP shows no
  change. So replace the service after the apply:

  ```bash
  deploy/tofu/run.sh gcp <environment> apply -replace=google_cloud_run_v2_service.api
  ```

  `api` is down until the replace ends. Then it can answer `403` until the new public role takes
  effect, which can take 7 minutes or longer. Wait, and do not replace the service again.

- If an apply sets a password on the project but fails before it writes the secret, the password
  is lost. A plain apply then writes a secret with a new password that the project does not have.
  Raise `SUPABASE_DATABASE_PASSWORD_VERSION` of that environment and apply again.

The connection string uses the shared pooler in transaction mode, port 6543, with
`sslmode=require`, as `DATABASE_URL` of `api` expects it.

## Apply

The owner applies by hand with `../run.sh`, as "Apply by Hand" of [`../README.md`](../README.md)
says. It needs OpenTofu 1.11.0 or later. The root of GCP in [`../`](../README.md) must have
applied first, because it creates the secret `api-database-url`. Until then, the plan fails at the
secret. If Supabase paused the project, restore it in the dashboard before you apply.

1. Export the token:

   ```bash
   export SUPABASE_ACCESS_TOKEN=<token>
   ```

2. Write the plan, read it, and apply it. A new project takes a few minutes, and the apply waits
   until the project is ready:

   ```bash
   deploy/tofu/run.sh supabase <environment> plan -out=tfplan
   ```

   ```bash
   deploy/tofu/run.sh supabase <environment> apply tfplan
   ```

3. Read the reference and the URL of the project:

   ```bash
   deploy/tofu/run.sh supabase <environment> output
   ```

The project has `prevent_destroy`, so a plan that deletes the project fails. An apply resizes the
project in place after a change of `instance_size`. Supabase sets `nano` only when it creates a
project, so a resize from `nano` needs a paid plan, and a resize back to `nano` fails. The provider
cannot move a project, so an apply after a change of `supabase_region` or `organization_id` fails.

## Provider Upgrade

After you change a provider version in `versions.tf`, run this command in
`deploy/tofu/supabase/`, and commit `.terraform.lock.hcl`:

```bash
tofu providers lock -platform=darwin_arm64 -platform=linux_amd64
```

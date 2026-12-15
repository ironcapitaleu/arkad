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
| `secrets.tf` | The secret `api-database-url` in Secret Manager, with the connection string of `api` |
| `outputs.tf` | The reference and the URL of the project, and the name of the secret |
| `tests/` | The `tofu test` files, with mock providers. Run `tofu init -backend=false` and `tofu test` |

The configuration sets no setting of the project, such as Auth or the network. `supabase/config.toml`
holds them, and `supabase config push` writes them
([ADR 0126](../../../docs/adr/0126-supabase-settings-from-config-toml.md)). Until the first push,
the project has the defaults of Supabase.

## Variables

| Variable | Development | Production | Meaning |
| -------- | ----------- | ---------- | ------- |
| `environment` | `development` | `production` | The name of the environment. Only resource names read it |
| `project_id` | `arkad-dev-516509` | `arkad-prod` | The GCP project whose Secret Manager holds the connection string |
| `region` | `europe-west6` | `europe-west6` | The GCP region of the secret |
| `organization_id` | `<organization_id>` | The same | The Supabase organization of both projects |
| `supabase_region` | `eu-central-2` | `eu-central-2` | The Supabase region of the project, Zürich |
| `instance_size` | `micro` | `small` | The compute size of the project ([STA-280](https://linear.app/state-machine/issue/STA-280), accessed 2026-12-15) |

No variable has a default. An empty string fails the plan with the name of the variable.

## Token

The `supabase` provider reads a personal access token from `SUPABASE_ACCESS_TOKEN`. Create the
token in the account settings of a member who can create projects in the organization. The
`google` provider uses the login of `gcloud`.

## Database Password

OpenTofu creates the password, and it never enters the state or a plan. The provider sends a
write-only value only when its version number changes. Both write-only values, the password of the
project and the secret, take `database_password_version` of `project.tf`:

- The first apply creates the project and writes the connection string with the same password.
- To set a new password, raise `database_password_version` and apply. The apply sets the new
  password on the project and adds a new version of the secret. A client keeps the old password
  until it reads the secret again.
- If an apply creates the project but fails before it writes the secret, the password is lost.
  Raise `database_password_version` and apply again.

The connection string uses the shared pooler in transaction mode, port 6543, with
`sslmode=require`, as `DATABASE_URL` of `api` expects it.

## Apply

The owner applies by hand, with the login of `gcloud` that "First Apply" of
[`../README.md`](../README.md) uses. It needs OpenTofu 1.11.0 or later. Run the commands in
`deploy/tofu/supabase/`.

1. Connect the configuration to the state bucket of the project of the environment. The state
   sits under the prefix `supabase`, next to the state of `deploy/tofu/`:

   ```bash
   tofu init -reconfigure -backend-config=bucket=<project_id>-tofu-state
   ```

2. Export the token and the values of "Variables":

   ```bash
   export SUPABASE_ACCESS_TOKEN=<token>
   ```

   ```bash
   export TF_VAR_environment=<environment> TF_VAR_project_id=<project_id> TF_VAR_region=<region>
   ```

   ```bash
   export TF_VAR_organization_id=<organization_id> TF_VAR_supabase_region=<supabase_region> TF_VAR_instance_size=<instance_size>
   ```

3. Write the plan, read it, and apply it. A new project takes a few minutes, and the apply waits
   until the project is ready:

   ```bash
   tofu plan -out=tfplan
   ```

   ```bash
   tofu apply tfplan
   ```

4. Read the reference and the URL of the project:

   ```bash
   tofu output
   ```

The project has `prevent_destroy`, so a plan that deletes the project fails. An apply resizes the
project in place after a change of `instance_size`. The provider cannot move a project, so an apply
after a change of `supabase_region` or `organization_id` fails.

## Provider Upgrade

After you change a provider version in `versions.tf`, run this command in
`deploy/tofu/supabase/`, and commit `.terraform.lock.hcl`:

```bash
tofu providers lock -platform=darwin_arm64 -platform=linux_amd64
```

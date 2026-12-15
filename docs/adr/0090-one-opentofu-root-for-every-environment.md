# ADR 0090: One OpenTofu Root Configuration Serves Every Environment

| Field | Value |
| ----- | ----- |
| Status | Accepted by the owner on 2026-12-02 ([STA-320 comment `c59c8b17`](https://linear.app/state-machine/issue/STA-320#comment-c59c8b17), accessed 2026-12-02). The owner accepted option D and the consequence on empty values on 2026-12-02 ([STA-320 comment `fc0ea957`](https://linear.app/state-machine/issue/STA-320#comment-fc0ea957), accessed 2026-12-02). Amendment 1: Accepted by the owner on 2026-12-02 ([STA-320 comment `ba0fd12c`](https://linear.app/state-machine/issue/STA-320#comment-ba0fd12c), accessed 2026-12-02). Amendment 2: Accepted by the owner on 2026-12-04 ([STA-696 comment `4a12b850`](https://linear.app/state-machine/issue/STA-696#comment-4a12b850), accessed 2026-12-04). Amendment 3: Accepted by the owner on 2026-12-15 ([STA-323 comment `d90b9d43`](https://linear.app/state-machine/issue/STA-323#comment-d90b9d43), accessed 2026-12-15) |
| Date | 2026-12-02 |
| Deciders | The owner |
| Ticket | [STA-320](https://linear.app/state-machine/issue/STA-320), accessed 2026-12-02 |

## Context

The environments `development` and `production` must run the same resources with other values.
The hosting findings of STA-280 asked for "one infrastructure module" that "runs twice, with
variables for the name and the sizes".

The repository `ironcapitaleu/infra` deploys the frontend with Terraform. Its layout, read on
2026-12-02 at the default branch:

- One root configuration per provider, `aws/` and `cloudflare/`. No folder exists per
  environment.
- `cd.yaml` sets `TF_VAR_environment` to `production` on a tag `v*` and to `development` otherwise.
  The variable `environment` accepts only these two values.
- Each GitHub environment holds the account, the deploy role, and the state bucket. `terraform
  init` takes the bucket with `-backend-config`.

The owner asked on 2026-12-02 for the same parity in `arkad`: "everything in there is
configurable via env vars and secrets, especially also inside the modules and github workflows",
and "there is literal drop-in dev/prod parity just like the ideal 12 factor app case". The choice binds the layout of
`deploy/tofu/`, `ci.yaml`, `cd.yaml`, and every OpenTofu ticket of MVP Operations.

## Decision

1. **`deploy/tofu/` holds one root configuration for every environment.** No folder or file holds
   the values of one environment.
2. **The git ref picks the GitHub environment.** `main` deploys with the GitHub environment
   `development`, and a tag `vX.Y.Z` with `production`.
3. **Every value comes from the GitHub environment, as the config of a twelve-factor app comes from
   its environment.** Its variables hold the settings, among them the environment name, the
   project ID, the state bucket, the identities of Workload Identity Federation, the schedule, and
   the sizes of the jobs. Its secrets hold every secret. A value that can differ has no default in
   the code.
4. **No code branches on the environment.** No condition, count, or map in the configuration, its
   modules, or the GitHub workflows reads the environment name. The name only enters resource
   names. So a new environment needs a project and a GitHub environment, and no change to the
   code.

## Amendment 1: Images Come from the Build

| Field | Value |
| ----- | ----- |
| Status | Accepted by the owner on 2026-12-02 ([STA-320 comment `ba0fd12c`](https://linear.app/state-machine/issue/STA-320#comment-ba0fd12c), accessed 2026-12-02) |
| Date | 2026-12-02 |

**Reason.** The design of the deploy path showed that the variable `images`, the image reference
of each binary, cannot come from a GitHub environment. CD knows the references only after it
builds or copies the images, and a value stored in the GitHub environment would go stale with each
merge.

**Decision.** `images` is not a setting. It is the output of the build. In a twelve-factor app, the
build makes the artifact, and each release combines it with the config. CD passes it on a
merge and on a tag, and a pull request plan takes it from the outputs of the last apply. The GitHub
environment does not hold it. Every other value follows Decision 3.

**Consequences.** A person who runs OpenTofu by hand passes `images` too. CD tags each image with
the commit and with the git tag, so a tag always finds the images of its own commit.

## Amendment 2: One Root per Provider

| Field | Value |
| ----- | ----- |
| Status | Accepted by the owner on 2026-12-04 ([STA-696 comment `4a12b850`](https://linear.app/state-machine/issue/STA-696#comment-4a12b850), accessed 2026-12-04) |
| Date | 2026-12-04 |

**Reason.** [STA-696](https://linear.app/state-machine/issue/STA-696) (accessed 2026-12-04) puts
the Cloudflare side of the frontend into `arkad`: the DNS records, the custom domains of the Pages
project, the redirect rules, and the Turnstile widget. The `cloudflare` provider needs an API
token of the Cloudflare account. The root configuration of `deploy/tofu/` needs only the identity
`deployer` of GCP. `ironcapitaleu/infra` keeps one root configuration per provider, `aws/` and
`cloudflare/`.

**Decision.** `deploy/tofu/` holds one root configuration per provider. The root of GCP stays in
`deploy/tofu/`. The root of Cloudflare is `deploy/tofu/cloudflare/`. Each root follows Decisions
1 to 4: it serves every environment, and its values come from the GitHub environment. Both roots
keep their state in the state bucket of the project of the environment, under their own prefix:
`state` for GCP, `cloudflare` for Cloudflare.

**Options.** On 2026-12-04 the owner chose the second root over the `cloudflare` provider in the
root of GCP. With one root, each plan of the GCP resources needs the Cloudflare token, and an
error of the Cloudflare API fails the deploy of the jobs.

**Consequences.**

- Only a deploy of `deploy/tofu/cloudflare/` reads the Cloudflare token.
- A change to Cloudflare plans and applies apart from the jobs, with its own lock on its own
  state.
- CD does not plan or apply `deploy/tofu/cloudflare/` yet. Until a workflow does, the owner
  applies it by hand, as its `README.md` says.

## Amendment 3: A Provider Root Writes a Secret Version of the GCP Root

| Field | Value |
| ----- | ----- |
| Status | Accepted by the owner on 2026-12-15 ([STA-323 comment `d90b9d43`](https://linear.app/state-machine/issue/STA-323#comment-d90b9d43), accessed 2026-12-15) |
| Date | 2026-12-15 |

**Reason.** [STA-323](https://linear.app/state-machine/issue/STA-323) (accessed 2026-12-15) adds
the root `deploy/tofu/supabase/`. It creates the database password of the Supabase project as a
write-only value, which no state holds. The connection string of `api` holds that password, and it
must reach Secret Manager of the GCP project in the same apply. A later apply cannot read the
password again. Amendment 2 gives each provider its own root, so the GCP resources belong to
`deploy/tofu/`.

**Decision.** The root of GCP creates each secret, without a value. A provider root that creates a
credential can add versions to such a secret with the `google` provider, and it reads the secret
with a data source. It creates no other GCP resource. The grants on the secret stay in the root of
GCP.

**Options.** On 2026-12-15 the owner chose the secret in the root of GCP over the secret in
`deploy/tofu/supabase/`. With the secret in `deploy/tofu/supabase/`, the grant of `api` in the root
of GCP names a secret that another state owns, and an apply of the root of GCP before that root
fails.

**Consequences.**

- The root of GCP applies before the provider root. Until then, the plan of the provider root fails
  at the data source of the secret.
- A provider root that writes a version needs a login of GCP that can add a version to the secret.
- `deploy/tofu/supabase/` writes the versions of `api-database-url`. No other secret has a writer
  outside the root of GCP.

## Options Considered

Compared on 2026-12-02.

| Option | Code per environment | Drift between environments | Same pattern as `ironcapitaleu/infra` |
| ------ | -------------------- | -------------------------- | ------------------------------------- |
| **A (chosen): one root, every value from the GitHub environment** | None | Only through the values of the GitHub environments | Yes |
| B: one module, one root folder per environment (`envs/dev/`, `envs/prod/`) | A backend, a module call, and values per folder | Each folder can change on its own | No |
| C: OpenTofu workspaces | None | As A | No. Workspaces share one backend, and the state of both environments sits in one bucket |
| D: one root, with a committed `development.tfvars` and `production.tfvars` | One file of values per environment | Each file can change on its own, in a review of code | No |

- A leaves no file where one environment can change alone, and the team already runs it in
  `ironcapitaleu/infra`.
- B needs each change made twice, and a review can miss the second folder.
- C puts the state of production next to the state of development, which ADR 0086 rules out.
- D puts values such as the SEC contact and the account emails into the repository. It also makes
  two places hold the values, the file and the GitHub environment, because the secrets still come
  from the environment.

## Consequences

- A person who runs OpenTofu by hand sets the same `TF_VAR_*` values and passes the state bucket
  with `-backend-config`. `deploy/tofu/` documents the commands.
- A setting that differs on purpose, such as a smaller job in development, is a value in the
  GitHub environment, never a branch in the code.
- The GitHub environment `development` serves CI and CD. A workflow passes a missing GitHub
  variable as an empty string. So every `string` variable rejects an empty value, and a setting
  missing from the GitHub environment fails `tofu plan` with the name of the variable. A value
  that is empty on purpose is an empty list.
- The environment names are `development` and `production`, as in `ironcapitaleu/infra`.

## Sources

- `ironcapitaleu/infra` at its default branch, read on 2026-12-02: `.github/workflows/cd.yaml`,
  `aws/variables.tf`, `aws/providers.tf`, and `cloudflare/providers.tf`.
- The request of the owner in the chat of the design session, 2026-12-02, quoted in "Context".
- Linear document "Choosing Hosting for the API, the ETL Run, and the Database: Findings",
  section "Parity Rules", accessed 2026-12-02.
- [ADR 0086](0086-opentofu-state-in-gcs.md): one state bucket per project.

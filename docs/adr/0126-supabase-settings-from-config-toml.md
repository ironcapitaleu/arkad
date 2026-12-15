# ADR 0126: OpenTofu Creates the Supabase Projects, `config.toml` Holds Their Settings

| Field | Value |
| ----- | ----- |
| Status | Accepted by the owner on 2026-12-15 ([STA-323 comment `c3ac1ca1`](https://linear.app/state-machine/issue/STA-323#comment-c3ac1ca1), accessed 2026-12-15) |
| Date | 2026-12-15 |
| Deciders | The owner |
| Ticket | [STA-323](https://linear.app/state-machine/issue/STA-323), accessed 2026-12-15 |

## Context

Each environment has one Supabase project, which holds the database of `api` and Supabase Auth.
Two tools can write the settings of a hosted project:

- The OpenTofu provider `supabase/supabase` 1.12.1. Its resource `supabase_project` creates the
  project. Its resource `supabase_settings` writes the settings `api`, `auth`, `database`,
  `network`, `pooler`, `storage`, and `ssl_enforcement`, each as serialized JSON of the Management
  API.
- The command `supabase config push` of the Supabase CLI 3.6.0. It writes the sections `[api]`,
  `[db.settings]`, `[db.network_restrictions]`, `[db.ssl_enforcement]`, `[auth]`, and `[storage]`
  of `supabase/config.toml`. It cannot write `[db.pooler]`.

`supabase/config.toml` exists today. The local stack of `supabase start` reads it, CI starts the
local stack from it, and it holds the Auth settings and the mail templates. If both tools write
one setting, each run of one tool undoes the other.

The choice binds `deploy/tofu/supabase/`, the push of the settings from CD
([STA-586](https://linear.app/state-machine/issue/STA-586), accessed 2026-12-15), and each later
setting of a Supabase project.

## Decision

1. **OpenTofu creates the project and sets only the attributes of `supabase_project`:** the
   organization, the name, the region, the compute size, and the database password.
2. **`supabase/config.toml` holds every other setting, and `supabase config push` writes it.**
   No OpenTofu root uses `supabase_settings`.
3. **A setting that `config push` cannot write keeps the default of Supabase** until a ticket
   needs another value. The shared pooler is such a setting.

## Options Considered

Compared on 2026-12-15, from the schema of the provider 1.12.1 (`tofu providers schema -json`) and
the source of the CLI 3.6.0.

| Option | Files that hold the Auth settings | SMTP password and OAuth secrets | Out-of-band change of a hashed field shows up |
| ------ | --------------------------------- | ------------------------------- | --------------------------------------------- |
| **A (chosen): project in OpenTofu, settings in `config.toml`** | 1: `config.toml` | Read from environment variables at each push, stored nowhere | In the diff of `config push` |
| B: all in OpenTofu with `supabase_settings` | 2: `config.toml` for the local stack, JSON in OpenTofu for hosted | In plain text in the state and in the plan | No: the provider keeps the value of the state |
| C: split by section, such as network and SSL in OpenTofu, Auth in `config.toml` | 1 for Auth, 2 tools for the database | As in A | In part |

Every option uses both tools. The provider creates the project. The CLI runs the local stack and
CI from `config.toml`, and `supabase db push` applies the migrations.

- A keeps one file for the local stack and both hosted projects. A change of a setting runs on the
  local stack and in CI before it reaches a hosted project.
- B copies each setting into a second format, and CI tests only the copy in `config.toml`. The
  attribute `auth` of `supabase_settings` is not sensitive, so the state and the plan hold
  `smtp_pass` and the OAuth secrets in plain text. Its description names 36 fields, such as
  `smtp_pass` and `external_google_secret`, that the API returns as a hash. The provider keeps
  their value from the state, so a change in the dashboard does not appear in a plan.
- C splits the database settings over two tools, and a reader must check both to learn the
  settings of one project.

## Consequences

- An OpenTofu apply creates a project with the defaults of Supabase. The project takes the settings
  of `config.toml` only after the first `config push`.
- `config push` needs the reference of the project. It comes from the output `project_ref` of
  `deploy/tofu/supabase/`.
- A setting that `config.toml` cannot hold and that a ticket needs reopens this decision for that
  setting.
- This ADR does not cover the migrations. `supabase db push` applies them.

## Open Questions

- Whether a later version of the CLI writes `[db.pooler]`. If it does, the pooler moves to
  `config.toml` with the other settings.

## Sources

- Schema of `supabase/supabase` 1.12.1, read with `tofu providers schema -json` on 2026-12-15:
  the attributes of `supabase_project` and `supabase_settings`, the attribute `auth` without the
  flag `sensitive`, and the list of hashed fields in its description.
- [`push.plan.ts` of the Supabase CLI 3.6.0](https://github.com/supabase/cli/blob/v3.6.0/apps/cli/src/commands/config/push/push.plan.ts),
  accessed 2026-12-15: the resources that `config push` writes, and `db.pooler` as a section it
  cannot write.
- `supabase/config.toml` and `.github/workflows/ci.yaml` at commit `50895269`: the local stack and
  the CI job read the file.

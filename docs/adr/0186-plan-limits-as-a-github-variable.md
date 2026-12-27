# ADR 0186: The Plan Limits Come from a GitHub Variable

| Field | Value |
| ----- | ----- |
| Date | 2026-12-26 |
| Decided by | The agent of STA-326, within its task |
| Ticket | [STA-326](https://linear.app/state-machine/issue/STA-326), accessed 2026-12-26 |

## Context

The service `api` reads the limits and the depth of each plan from the environment variable
`PLAN_LIMITS` at start. [ADR 0063](0063-shape-of-plan-limits.md) sets the shape of the value and
leaves open where it lives. The Linear document "Access Control for `/v1`: Tokens, API Keys, and
Quotas (Draft)", read on 2026-12-26, proposes Secret Manager, "or another place outside the
repository".

STA-326 creates the service in OpenTofu, so it must pick the place. The production deploy
([STA-1116](https://linear.app/state-machine/issue/STA-1116), accessed 2026-12-26) follows the same
choice, because one root configuration serves both environments
([ADR 0090](0090-one-opentofu-root-for-every-environment.md)).

Facts, checked on 2026-12-26 at commit `5af19545`:

- `api` sends the daily and the per-minute limit of the account in the header `RateLimit-Policy`
  of its `/v1` responses. So each customer can read the limits of their own plan.
- `ironcapitaleu/arkad` is public, and so are its workflow logs. A log prints each `TF_VAR_*` of
  the deploy job.
- OpenTofu creates each secret without a value. Cloud Run reads the secret before an instance
  starts, and a failed read stops the start.

## Assumptions

- The limits are a setting and not a credential: a person who knows them gets no access.
- The owner accepts that the limits of production are public. The values of development are made up
  and are in `.env.example`.

## Decision

1. **The variable `PLAN_LIMITS` of the GitHub environment holds the value.** `deploy-tofu.yml`
   passes it as `TF_VAR_plan_limits`, and the service gets it as a plain environment variable.
2. **The repository still holds no real limit.** A change of a limit is a change of the GitHub
   variable and a deploy.

## Options Considered

Compared on 2026-12-26.

| Option | Steps by hand in a new environment | Who can read the value | A change of a limit |
| ------ | ---------------------------------- | ---------------------- | ------------------- |
| **A (chosen): GitHub variable** | Set the variable, as for every other setting | Anyone, in the log of the deploy | Set the variable and deploy. The plan shows a new revision |
| B: Secret Manager | The first apply creates the secret and fails at the service. A person adds a version, then applies again | Accounts with access to the secret | Add a version and start new instances. No plan shows it |
| C: GitHub secret | Set the secret, and pass the secrets to `deploy-tofu.yml` | Accounts that read the OpenTofu state or the service | As A |

- A follows ADR 0090, where the variables of the GitHub environment hold the settings.
- B protects a value that `api` sends to its customers, and it costs a failed first apply.
- C puts a value marked as secret into the OpenTofu state, which holds no secret.

## Consequences

- A deploy checks the names of the plans before it changes the service. `api` checks the full
  shape at its start. If the check of `api` fails, the apply fails.
- The limits of a plan are public as soon as a deploy runs with them, also before a launch.

## Open Questions

- If the owner wants the limits of production to stay private, this decision reopens. STA-1116
  sets those limits.

## Sources

- `insert_rate_limit_headers` in `api/src/middleware/quota/mod.rs` at commit `5af19545`.
- The log of
  ([CD run 51992401426](https://github.com/ironcapitaleu/arkad/actions/runs/51992401426), accessed
  2026-12-26), which prints the `TF_VAR_*` values.
- ([Configure secrets for services](https://docs.cloud.google.com/run/docs/configuring/services/secrets),
  accessed 2026-12-26): Cloud Run retrieves a secret before the instance starts, and a failed
  retrieval stops the start.
- Linear document "Access Control for `/v1`: Tokens, API Keys, and Quotas (Draft)", sections "Plan
  Limits" and "Open Questions", read on 2026-12-26.

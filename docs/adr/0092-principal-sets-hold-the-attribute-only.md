# ADR 0092: The Principal Set Variables Hold the Attribute Only

| Field | Value |
| ----- | ----- |
| Status | Accepted by the owner on 2026-12-03 ([STA-322 comment `4cd8f677`](https://linear.app/state-machine/issue/STA-322#comment-4cd8f677), accessed 2026-12-03) |
| Date | 2026-12-03 |
| Deciders | The owner |
| Ticket | [STA-322](https://linear.app/state-machine/issue/STA-322), accessed 2026-12-03 |

## Context

The accounts `planner` and `deployer` each trust one claim of the GitHub token. The variables
`planner_principal_set` and `deployer_principal_set` name these claims. The GitHub environment of
each environment holds their values, and CD passes them as `TF_VAR_*`
([ADR 0090](0090-one-opentofu-root-for-every-environment.md)).

GCP names a principal set by the full name of its pool, as
`principalSet://iam.googleapis.com/projects/<project_number>/locations/global/workloadIdentityPools/<pool_id>/attribute.<name>/<value>`.
The same OpenTofu root creates the pool. So the project number and the pool name are known only
after an apply, or from a lookup outside OpenTofu.

The choice binds the values in the GitHub environments, the CD workflows that pass them, and the
runbook of the first apply.

## Decision

1. **Each `*_principal_set` variable holds only the attribute part, such as
   `attribute.ref/refs/heads/main`.** The configuration builds the full principal set from the
   `name` of the pool resource and this value.
2. **A validation accepts only `attribute.<repository|ref|environment>/<value>`.** A full
   `principalSet://` URI or an empty value fails the plan with the name of the variable.

## Options Considered

Read on 2026-12-03 from the arguments of `google_iam_workload_identity_pool` in provider
`hashicorp/google` 8.12.0, and checked with `tofu test` and a mock provider on OpenTofu 1.10.7.

| Option | First apply | Value names the project number | Value changes if the pool is recreated |
| ------ | ----------- | ------------------------------ | -------------------------------------- |
| **A (chosen): the attribute only** | One apply | No | No |
| B: the full `principalSet://` URI | Two applies: the pool first, then the bindings with the URI | Yes | Yes |

- A needs one apply, and the value is the same in every project with the same claim.
- B puts a project number into a GitHub variable, and a pool recreated under another ID breaks
  the value without a plan error.

## Consequences

- The value of a variable is the same text as the claim in the "Identities" table of the design,
  for example `attribute.environment/production`.
- A principal set on a pool outside this configuration cannot be named. No account needs one
  today.
- The names `planner_principal_set` and `deployer_principal_set` stay, though each value is the
  attribute part of a principal set.

## Open Questions

- If an account must trust a combination of claims, a principal set cannot express it. That case
  needs an attribute condition or a second attribute in the mapping, and reopens this decision.

## Sources

- The `name` attribute of `google_iam_workload_identity_pool` in provider 8.12.0: "The resource
  name of the pool as
  'projects/{project_number}/locations/global/workloadIdentityPools/{workload_identity_pool_id}'."
  Read on 2026-12-03 with `tofu providers schema -json`.
- The format of a principal set
  ([IAM principal identifiers](https://docs.cloud.google.com/iam/docs/principal-identifiers),
  accessed 2026-12-03).
- [ADR 0090](0090-one-opentofu-root-for-every-environment.md): the GitHub environment holds every
  value.

# ADR 0093: The Ref Claim Counts Only for Push and Manual Runs

| Field | Value |
| ----- | ----- |
| Status | Accepted by the owner on 2026-12-03 ([STA-322 comment `1a011f76`](https://linear.app/state-machine/issue/STA-322#comment-1a011f76), accessed 2026-12-03) |
| Date | 2026-12-03 |
| Deciders | The owner |
| Ticket | [STA-322](https://linear.app/state-machine/issue/STA-322), accessed 2026-12-03 |

## Context

In development, `deployer` trusts the principal set `attribute.ref/refs/heads/main`. `deployer`
holds `roles/resourcemanager.projectIamAdmin`, so a run that acts as `deployer` can grant itself
any role in the project.

GitHub also sets `ref` to `refs/heads/main` for runs that a push did not start, such as
`issue_comment`, `schedule`, and `workflow_run`. A `pull_request_target` run gets the base branch
of the pull request, which is `main` for most pull requests. A run of such a workflow with
`id-token: write` gets a token with `ref=refs/heads/main`. An `issue_comment` run can start from a
comment of any user. On 2026-12-03, no workflow of `ironcapitaleu/arkad` granted
`id-token: write`.

The choice binds the CD workflows: each run that acts as the `deployer` of development must start
from a `push` or a `workflow_dispatch` event.

## Decision

1. **The provider maps `attribute.ref` from `assertion.ref` only if `assertion.event_name` is
   `push` or `workflow_dispatch`.** Every other event gets an empty `ref`, which no principal set
   names.
2. **The variables and the "Identities" table keep their shape.** `deployer_principal_set` of
   development stays `attribute.ref/refs/heads/main`.

## Options Considered

Read on 2026-12-03 from the code of `deploy/tofu/` at commit `fa1fe67`.

| Option | A comment or a schedule on `main` can act as `deployer` | Change to the variables | Bindings per account |
| ------ | ------------------------------------------------------- | ----------------------- | -------------------- |
| **A (chosen): map `ref` only for `push` and `workflow_dispatch`** | No | None | One |
| B: keep the mapping, and allow `id-token: write` only in the deploy workflows | Yes, if a workflow breaks the rule | None | One |
| C: map `job_workflow_ref`, and trust the deploy workflow file | No | New attribute | Two, because the image push and `deploy-tofu.yml` run in different workflows |

- A closes the gap in the provider, so no rule about workflow files must hold.
- B depends on a rule that a later change to a workflow can break, and nothing checks it today.
- C needs a second binding for `deployer`, so one variable per account no longer holds
  ([ADR 0092](0092-principal-sets-hold-the-attribute-only.md)).

## Consequences

- A CD run that deploys development must start from `push` or `workflow_dispatch`. A `workflow_run`
  or `schedule` deploy gets no token for `deployer`.
- Any workflow on `main` that runs on `push` or `workflow_dispatch` with `id-token: write` can
  still act as the `deployer` of development. A change to such a workflow needs a reviewed merge to
  `main`.
- A `pull_request` run gets an empty `ref`. `planner` of development trusts `repository`, so its
  plan is not affected.
- The decision does not cover production. There both accounts trust
  `attribute.environment/production`, and the GitHub environment `production` guards the claim.

## Open Questions

- Whether GCP accepts an empty attribute value. The first CI run that logs in as `planner` answers
  it. If GCP rejects it, the mapping needs a value that no principal set names.

## Sources

- The OIDC claims `ref`, `event_name`, and `repository_id`: "The git ref that triggered the
  workflow run", "The name of the event that triggered the workflow run"
  ([`content/actions/reference/security/oidc.md`](https://github.com/github/docs/blob/main/content/actions/reference/security/oidc.md),
  the source of the GitHub docs page "OpenID Connect reference", accessed 2026-12-03).
- `GITHUB_REF` is "Default branch" for `issue_comment`, `schedule`, and `workflow_run`, and "PR
  base branch" for `pull_request_target`
  ([`content/actions/reference/workflows-and-actions/events-that-trigger-workflows.md`](https://github.com/github/docs/blob/main/content/actions/reference/workflows-and-actions/events-that-trigger-workflows.md),
  accessed 2026-12-03).
- `gh api repos/ironcapitaleu/arkad/rules/branches/main` on 2026-12-03 lists the rule
  `pull_request` for `main`, so a change reaches `main` only through a pull request.
- `grep -rl id-token .github/workflows` at commit `fa1fe67` found no file, on 2026-12-03.

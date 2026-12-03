# ADR 0088: A Person Creates Each GCP Project, and OpenTofu Manages What Is Inside

| Field | Value |
| ----- | ----- |
| Status | Accepted by the owner on 2026-12-02 ([STA-320 comment `1aa35f2e`](https://linear.app/state-machine/issue/STA-320#comment-1aa35f2e), accessed 2026-12-02) |
| Date | 2026-12-02 |
| Deciders | The owner |
| Ticket | [STA-320](https://linear.app/state-machine/issue/STA-320), accessed 2026-12-02 |

## Context

The hosting findings of STA-280 planned for OpenTofu to create the GCP projects `arkad-dev` and
`arkad-prod`, and STA-321 asked for it. Facts on 2026-12-02:

- The owner created the dev project by hand. Its ID is `arkad-dev-516509`, because Google added a
  suffix to the name `arkad-dev`.
- To create a project and link its billing, an identity needs rights on the organization and on
  the billing account, not only on the project.

The choice binds the bootstrap, the roles of the identity that CI uses, and STA-321.

## Decision

1. **The owner creates each GCP project and links its billing once, by hand.**
2. **OpenTofu manages every resource inside a project: APIs, buckets, accounts, jobs, workflows,
   and schedules.** The module takes the project ID as a variable.

## Options Considered

Compared on 2026-12-02.

| Option | Rights of CI | Steps by hand per environment |
| ------ | ------------ | ----------------------------- |
| **A (chosen): project by hand, contents in OpenTofu** | Project level only | Create the project, link billing, run the bootstrap |
| B: OpenTofu imports and then owns the project | Organization and billing account | Import once, then none |
| C: OpenTofu creates the project | Organization and billing account | None after the bootstrap |

- A keeps the rights of CI inside one project. A mistake in CI cannot create or delete a project.
- B and C give CI rights over every project of the organization and over billing, to save two
  steps that happen twice in the life of the project.

## Consequences

- STA-321 no longer creates projects. It creates the state backend and the first resources.
- A third environment needs the same two steps by hand before its first apply.
- The project ID enters the root configuration of its environment.

## Sources

- `gcloud projects list` on the owner's computer, 2026-12-02: `arkad-dev-516509`, name
  `arkad-dev`.
- Linear document "Choosing Hosting for the API, the ETL Run, and the Database: Findings",
  section "Accounts", accessed 2026-12-02.
- The answer of the owner:
  [STA-320 comment `3b4300f3`](https://linear.app/state-machine/issue/STA-320#comment-3b4300f3),
  accessed 2026-12-02.

# ADR 0138: Group the Minor and Patch Updates of Cargo

| Field | Value |
| ----- | ----- |
| Date | 2026-12-21 |
| Decided by | The owner, in the chat |
| Ticket | [STA-863](https://linear.app/state-machine/issue/STA-863/implementation-faster-pr-lane-affected-only-tests-cache-warm-up-and), accessed 2026-12-21 |

## Context

Dependabot opens one PR per crate update of `cargo`, once a week. Each such PR changes
`Cargo.lock`. So a merge of one PR makes Dependabot rebase every other open update PR, and each
rebase runs CI again.

The routine `dependabot-review-and-merge` merges an update PR only if no bump in it is major. It
hands off a PR with a major bump as a whole, so every other bump in the same PR waits for a person.
In this ADR, a major bump changes the first number of a version at 1.0 or later, such as 1.4 to
2.0. A bump of a version below 1.0, such as 0.14 to 0.15, is a minor bump.

The choice binds `.github/dependabot.yaml` and the routine, which reads the group name and the
meaning of a major bump.

## Assumptions

- The free tier runs at most 20 jobs at once for the organization. Runner minutes cost nothing,
  because the repository is public.
- A minor bump below 1.0 rarely breaks this workspace. The owner reports that the project has
  almost never rejected an update, and CI catches a break. If 0.x minor bumps start to fail CI
  often, the decision is open again.

## Decision

1. **One Dependabot PR holds all minor and patch updates of `cargo` of a week.** The group is
   `cargo-minor-and-patch`, for version updates only.
2. **Only a major update keeps a PR of its own.** A bump below 1.0, such as 0.14 to 0.15, is not
   major, so it goes into the group, and the routine merges it.
3. **A security update keeps a PR of its own.** `applies-to: version-updates` leaves security
   updates out of the group.

## Options Considered

Measured on 2026-12-21 from the CI runs of `ironcapitaleu/arkad`, and from `git log` of `main` at
commit `9773163`.

| Option | PRs of the batches of 2026-12-09, 12-15, 12-21 | Hand-off of a whole group for a 0.x minor bump |
| ------ | ---------------------------------------------- | ---------------------------------------------- |
| **A: group minor and patch updates, 0.x minor is minor (chosen)** | 1, 1, 1 | Never |
| B: group patch updates only | 4, 2, 3 | Never |
| C: group minor and patch updates, 0.x minor is major | 1, 1, 1 | 2 of 3 batches |
| D: no group | 4, 5, 5 | Never |

- A gives the fewest PRs and rebases, and the routine merges the whole group.
- B keeps each minor update apart. It gives 2 to 4 PRs per batch, so the rebases stay.
- C blocks the patch updates behind a 0.x bump: `deadpool-postgres` 0.14.2 to 0.15.0
  (2026-12-21) and `jsonschema` 0.64.1 to 0.65.0 (2026-12-15).
- D is the state before this ADR. From 2026-11-21 to 2026-12-21, 22 update PRs of `cargo` ran CI
  79 times, 3.6 runs per PR, about 695 runner minutes. The batch of 2026-12-21 was 5 PRs and 30
  runs. Their jobs waited 131 s for a runner at p90. The jobs of other PRs waited 4 s at p90.

## Consequences

- A batch runs one PR, and its jobs wait less for a runner. The PR lane of a PR by a person does
  not get faster, because it waits 4 s at p90 already.
- The routine merges a 0.x minor bump without a hand-off. It still reads the release notes of each
  bump for breaking changes.
- The routine updates the branch of an open PR each night when `main` moved. So the grouped PR
  can still run CI more than once a week.
- A failing update in the group blocks the other updates of that week. A person can take it out
  of the group with `@dependabot ignore <crate> minor version` or `patch version`. The rule stays
  until `@dependabot unignore <crate>`, so run that once a fixed version exists.
- This ADR does not test how Dependabot classifies a 0.x bump. If Dependabot counts 0.14 to 0.15
  as major, that bump gets its own PR, and the routine merges it as a minor bump.

## Open Questions

- The saving in runs and in the wait for a runner is not yet measured after the change. Count the
  CI runs of Dependabot PRs for the month after the merge.

## Sources

- Runs of `CI` from 2026-11-21 to 2026-12-21:
  `gh api "repos/ironcapitaleu/arkad/actions/workflows/115621658/runs?created=<day>"` per day, and
  `gh api repos/ironcapitaleu/arkad/actions/runs/<id>/jobs` per run, read on 2026-12-21. The wait
  is `started_at - created_at` of a job.
- Update PRs of each batch: `git log 9773163 --format='%ad %s' --date=short` and the lines that
  start with `build(deps): Bump`, read on 2026-12-21.
- The owner, in the chat on 2026-12-21: "real major bumps only should be their own PRs - the rest
  should be grouped. it doesn't matter if its pre v1 - CI mostly passes anyways and we effectively
  never rejected an update, so group as much as possible".

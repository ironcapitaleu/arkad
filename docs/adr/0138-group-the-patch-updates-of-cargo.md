# ADR 0138: Group the Patch Updates of Cargo

| Field | Value |
| ----- | ----- |
| Date | 2026-12-21 |
| Decided by | The owner asked for grouped Dependabot updates of `cargo` in the chat. The agent of the follow-up to STA-863 chose to group the patch updates only. |
| Ticket | [STA-863](https://linear.app/state-machine/issue/STA-863/implementation-faster-pr-lane-affected-only-tests-cache-warm-up-and), accessed 2026-12-21 |

## Context

Dependabot opens one PR per crate update of `cargo`, once a week. Each such PR changes
`Cargo.lock`. So a merge of one PR makes Dependabot rebase every other open update PR, and each
rebase runs CI again.

The routine `dependabot-review-and-merge` merges an update PR only if every bump in it is a patch
or a minor update. It counts a bump of the first non-zero number of a 0.x version as major, for
example 0.14 to 0.15. Dependabot counts that bump as `minor`. The routine hands off a PR with a
major bump as a whole, so every other bump in the same PR waits for a person.

The choice binds `.github/dependabot.yaml` and the routine, which reads the group name.

## Assumptions

- The free tier runs at most 20 jobs at once for the organization. Runner minutes cost nothing,
  because the repository is public.
- Dependabot counts a semver patch bump as `patch` for 0.x and for 1.x and later. In `cargo`,
  each such bump is semver-compatible, so the routine merges it without a hand-off.
- The share of 0.x minor bumps stays near the share of 2026-12. If 0.x minor bumps become rare,
  option B no longer blocks patch updates, and the decision is open again.

## Decision

1. **One Dependabot PR holds all patch updates of `cargo` of a week.** The group is
   `cargo-patch`, for version updates only.
2. **A minor or a major update keeps a PR of its own.** So the routine hands off a 0.x minor bump
   alone, and the patch updates merge the same night.
3. **A security update keeps a PR of its own.** `applies-to: version-updates` leaves security
   updates out of the group.

## Options Considered

Measured on 2026-12-21 from the CI runs of `ironcapitaleu/arkad`, and from `git log` of `main` at
commit `9773163`.

| Option | PRs of the batches of 2026-12-09, 12-15, 12-21 | Batches where a 0.x minor bump blocks patch updates |
| ------ | ---------------------------------------------- | --------------------------------------------------- |
| **A: group patch updates (chosen)** | 4, 2, 3 | 0 of 3 |
| B: group minor and patch updates | 1, 1, 1 | 2 of 3 |
| C: no group | 4, 5, 5 | 0 of 3 |

- A cuts the PRs of a batch and the rebases between them, and no 0.x bump blocks a patch update.
- B gives one PR per batch. But `deadpool-postgres` 0.14.2 to 0.15.0 (2026-12-21) and
  `jsonschema` 0.64.1 to 0.65.0 (2026-12-15) would each have blocked the whole batch.
- C is the state before this ADR. From 2026-11-21 to 2026-12-21, 22 update PRs of `cargo` ran CI
  79 times, 3.6 runs per PR, about 695 runner minutes. The batch of 2026-12-21 was 5 PRs and 30
  runs. Their jobs waited 131 s for a runner at p90. The jobs of other PRs waited 4 s at p90.

## Consequences

- A batch runs fewer CI runs, and its jobs wait less for a runner. The PR lane of a PR by a
  person does not get faster, because it waits 4 s at p90 already.
- A minor update still gets its own PR, and still rebases the other open PRs when it merges.
- The routine updates the branch of an open PR each night when `main` moved. So the grouped PR
  can still run CI more than once a week.
- A failing patch update in the group blocks the other patch updates of that week. A person can
  take it out of the group with `@dependabot ignore <crate> patch version`. The rule stays until
  `@dependabot unignore <crate>`, so run that once a fixed version exists.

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

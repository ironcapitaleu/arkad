# ADR 0190: The Benchmark Is a Module of `assay`, and Its Key Stays Private

| Field | Value |
| ----- | ----- |
| Date | 2026-12-27 |
| Decided by | The owner chose the crate, and that nobody publishes the answer key or the scores. The agent of STA-1105 chose the rest |
| Ticket | [STA-1105](https://linear.app/state-machine/issue/STA-1105), accessed 2026-12-27 |

## Context

The benchmark compares the company files with an answer key
([`how_a_figure_is_made.md`](../design/how_a_figure_is_made.md)). Its code needs a home, and so do the key and the scores.
The benchmark scores each release, and it scores a change of the rules before the merge
([ADR 0188](0188-names-from-our-rules-sums-from-the-filing.md), decision 4).

## Assumptions

- The repository is public, as the GitHub API said on 2026-12-27. Anyone can read the bucket of the releases
  ([ADR 0180](0180-plausibility-checks-in-the-export-job.md)).
- The benchmark covers a few companies. The first key has 500 figures of 50 companies.

## Decision

1. **The benchmark is the module `benchmark` of the crate `assay`.** It stays a tool of its own next to the plausibility
   checks, and it shares only the readers of a company file. Like the checks, it does no I/O, so a job and a local run can
   call the same code.
2. **The key, the scores, and the reports never go to a public place.** The repository and the bucket of the releases are
   public. The key is attached to [STA-1104](https://linear.app/state-machine/issue/STA-1104), accessed 2026-12-27.
   Tests use made-up companies.
3. **The key says why a figure has no value.** Its column `answer` tells a figure that nobody has read yet from a line that
   the report does not have. A free text cannot decide what a score counts.
4. **A match has no tolerance.** Both amounts are equal. Only the fiscal year end can differ, by up to 7 days.

## Options Considered

| Option | Result |
| ------ | ------ |
| **A module of `assay` (chosen)** | The export job already runs `assay` on each company file, so it can score each release |
| A Python script in `scripts/` | Works for a local run. No job runs it, so a lower score needs a person to find it |
| A crate of its own | Repeats the readers of a company file |
| A plausibility check | A check knows no true value, and its report is public |

## Consequences

- `gold-export` does not run the benchmark yet. It needs a private place for the key and the scores first.
- The key has no version control. The ticket holds the file.
- A wrong entry of the key counts as our error until someone fixes the entry from the report.

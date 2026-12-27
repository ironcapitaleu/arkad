# ADR 0190: The Benchmark Is a Module of `data_quality`, and Its Key Stays Private

| Field | Value |
| ----- | ----- |
| Date | 2026-12-27 |
| Decided by | The owner chose the crate, and that nobody publishes the answer key or the scores. The agent of STA-1105 chose the module |
| Ticket | [STA-1105](https://linear.app/state-machine/issue/STA-1105), accessed 2026-12-27 |

## Context

The benchmark compares the company files with an answer key, the figures that a person or an agent read from the original
reports. It must score each release. It must also score a change of the rules that replaces or removes a present figure,
before the merge ([ADR 0188](0188-names-from-our-rules-sums-from-the-filing.md), decision 4). Its code needs a home that
serves both, and every home in this project is public or runs in a job.

## Assumptions

- The repository is public, as the GitHub API said on 2026-12-27. Anyone can read the bucket of the releases
  ([ADR 0180](0180-plausibility-checks-in-the-export-job.md)).
- The benchmark covers a few companies. The key attached to
  [STA-1104](https://linear.app/state-machine/issue/STA-1104) (accessed 2026-12-27) has 500 rows of 50 companies,
  counted on 2026-12-27.

## Decision

**The benchmark is the module `benchmark` of the crate `data_quality`, and its caller passes the answer key.** Two things follow:

1. The benchmark stays a tool of its own next to the plausibility checks. Like them, it does no I/O, so a job and a local
   run can call the same code.
2. The key, the scores, and the reports never go to a public place, such as this repository or the bucket of the releases.
   Tests use made-up companies.

## Options Considered

| Option | Result |
| ------ | ------ |
| **A module of `data_quality`, the caller passes the key (chosen)** | The export job already runs `data_quality` on each company file, so it can score each release |
| A module of `data_quality` with the key compiled in | No caller needs the key, but the key becomes public |
| A Python script in `scripts/` | Works for a local run. No job runs it, so a lower score needs a person to find it |
| A crate of its own | Repeats the readers of a company file |
| A plausibility check | A check knows no true value, and its report is public |

## Consequences

- `gold-export` does not run the benchmark yet. It needs a private place for the key and the scores first.
- The key has no version control. The ticket holds the file.

## Amendment 1 (2026-12-27): The Report Writes to a Writer of the Caller

Decided by the agent of [STA-1105](https://linear.app/state-machine/issue/STA-1105), accessed 2026-12-27.

Decision 1 says that the benchmark does no I/O. `BenchmarkReport::write_csv` writes to a writer that the caller passes. The
crate still opens no file, so a job and a local run can call the same code.

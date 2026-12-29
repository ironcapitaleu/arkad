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

## Amendment 2 (2026-12-27): A Private Bucket Holds the Key and the Reports

Decided by the owner on 2026-12-27: a private bucket in development, with one template per benchmark and one report per
run. The agent of [STA-1105](https://linear.app/state-machine/issue/STA-1105) (accessed 2026-12-27) chose the settings.

- **`storage.tf` creates the bucket `<project_id>-benchmarks`.** Public access is off. Versioning is on, because no other
  place keeps an older version of a key.
- **The bucket exists only if `agent_members` has a member.** Only agent sessions write to it, so production has none.
- **The template and the reports are separate files.** The template holds the questions and the true answers. A run adds
  a report and leaves the template unchanged.
- **Each member of `agent_members` gets `roles/storage.objectAdmin` on the bucket**
  ([ADR 0089](0089-stored-key-for-agent-sessions-in-dev.md), Amendment 4).

Consequences:

- The bucket replaces the ticket as the place of the key, so the key has versions.
- `gold-export` has no role on the bucket and still does not run the benchmark.
- As on every bucket of the project, an account with `roles/viewer` on the project, such as `planner`, can read the
  objects. In development, a workflow run of this repository can log in as `planner`, except a run of a pull request from
  a fork. No technical guard stops such a run from printing an object to its public log. So no GitHub Actions
  workflow is allowed to read this bucket.
- Once the bucket exists, CD fails if `agent_members` becomes empty, because the plan then deletes the bucket. To stop the
  agents at once, delete the key of their account. To remove their roles, first take the bucket out of the state.

## Amendment 3 (2026-12-28): `gold-export` Scores Each Release

Decided by the owner on 2026-12-28: each release gets a score automatically. The agent of
[STA-1105](https://linear.app/state-machine/issue/STA-1105) (accessed 2026-12-28) chose the points below.

1. **The job `gold-export` runs the benchmark, not a job of its own.** It parses each company file anyway, so the
   benchmark needs no second read and no new job.
2. **The job warns if any figure of the key is wrong or missing, or if no figure counts.** It compares the release with the key, not with the
   last release, so it needs no state. A comparison with the last release warns only once. This warning stays in each run
   until a person fixes the rule or updates the key.
3. **A score stops no release.** A stock split or a restated year can turn a correct figure into a `Wrong` one until a
   person updates the key. A stop then keeps the new filings of all companies from the site.
4. **The account `gold-export` gets `roles/storage.objectUser` on the bucket.** The job reads the key and writes the
   reports. A second export of the same build on the same day replaces its report, which needs the right to delete.
5. **The log line with the scores names the bucket and the folder of the report, but no company and no figure.** The report in the
   private bucket names them. Only the error of an invalid key names the row at fault.

This replaces three statements: the first point under "Consequences", and in Amendment 2, "Only agent sessions write to
it" and "`gold-export` has no role on the bucket". Only agent sessions write the keys, so production still has no
bucket.

Consequences:

- An environment without the bucket, such as production, scores no release.
- A warning in the log reaches a person only if somebody reads the log.
- The role also lets the job overwrite the key. The versions of the bucket keep each older key.

## Amendment 4 (2026-12-29): `gold-export` Also Scores Benchmark D2, but D2 Fails No Run

Decided by the agent of [STA-1201](https://linear.app/state-machine/issue/STA-1201), accessed 2026-12-29.

1. **The job scores each release against D1 and D2.** Each benchmark has its own key, its own report, and its own log events.
2. **Only a required benchmark changes the exit code, and only D1 is required.** A new benchmark first measures how good
   the data is. If it is required from the first day, each daily run can end as failed for the same reason. A new fault
   of D1 then changes nothing in the list of runs.
3. **D2 becomes required after a release passes it.** A person or an agent then changes `Benchmark::is_required`.

This narrows [ADR 0099](0099-one-trigger-starts-the-daily-run.md), Amendment 3, point 1: exit code 3 covers only a
required benchmark.

Consequences:

- If a figure that only D2 holds becomes wrong, only the log and the report of the run show it.
- If a release passes D2, only the log and the report show it. So somebody must read them before D2 can become required.

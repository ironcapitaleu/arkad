# ADR 0133: Two Test Tiers in CI, and a Nightly End-to-End Run

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project owner on 2026-12-20 ([STA-859 comment `e92d5deb`](https://linear.app/state-machine/issue/STA-859#comment-e92d5deb), accessed 2026-12-20). Amendment 1 accepted by the project owner on 2026-12-20 ([STA-859 comment `1a17e659`](https://linear.app/state-machine/issue/STA-859#comment-1a17e659), accessed 2026-12-20). Amendment 2 accepted by the project owner on 2026-12-20 ([STA-859 comment `e1a1ace9`](https://linear.app/state-machine/issue/STA-859#comment-e1a1ace9), accessed 2026-12-20) |
| Date | 2026-12-20 |
| Deciders | The project owner |
| Ticket | [STA-859](https://linear.app/state-machine/issue/STA-859), accessed 2026-12-20 |

## Context

CI runs every test on every PR. A PR waits 469 s for CI at the median and 704 s at p90, over the
30 latest green PR runs. The goal is under 180 s at p90.

In the PR run of 2026-12-19, the job `integration-tests` took 400 s for its integration tests: 191 s
to compile 61 test binaries, and about 209 s to run them one after another. Five test binaries took
141 s of the 209 s. The GCS emulator tests took 89 s, 72 s of it to compile `sec` again with other
flags. The job `migrations` started the Supabase stack on every PR, about 190 s, also on a PR that
changes no file of `supabase/`.

Terms:

- **PR lane:** the tests that run on every PR.
- **End-to-end tier:** the tests that read or decompress the fixture corpus, measure memory, or
  call a service. A test that reads one fixture file is not in it.

The choice binds `.github/workflows/ci.yaml`, `.config/nextest.toml`, the profile `e2e` of the root
`Cargo.toml`, and where each later test runs.

## Decision

1. **CI runs the tests in two tiers.** The PR lane runs on every PR that changes a file outside
   Markdown, `docs/`, and `.claude/`. The end-to-end tier runs nightly on `main`, on a PR with the
   label `full-ci`, and on a PR that changes the code under test of a service: `supabase/`, the
   GCS and Postgres code of `storage`, the Postgres adapters of `api`, `.config/nextest.toml`, or
   `ci.yaml`.
2. **The end-to-end tier runs nightly, not weekly.** The nightly run replaces the weekly run of
   `CI` on Sunday at 00:00 UTC. It also runs the PR lane, so `cargo audit` sees each new advisory
   within a day.
3. **The end-to-end tier holds these tests:** the binaries `acceptance_*`,
   `series_plan_peak_memory`, `listing_peak_memory`, `raw_to_silver`, and `silver_run`, the test of
   `fixture_set` that checks the SHA-256 of every fixture file, the 36 tests of `sec` that call the
   live SEC or another live service, and the Supabase and Postgres checks.
4. **cargo-nextest runs the tests, with one profile per tier.** The profile `ci` of the PR lane
   reports a test over 1 s and fails a test at 5 s. Doctests run with `cargo test --doc`.
5. **A red nightly run opens a GitHub issue that names the commit.** A second red run on the same
   commit opens no second issue.

## Amendment 1: A PR That Runs the End-to-End Lane Waits for It

Date: 2026-12-20. Reason: the review of
[ironcapitaleu/arkad#941](https://github.com/ironcapitaleu/arkad/pull/941) (accessed 2026-12-20)
found that `ci (ubuntu-22.04)` did not need the end-to-end jobs. A PR that changed `supabase/`
could merge with a red `migrations` job.

1. **The check `ci (ubuntu-22.04)` needs the end-to-end jobs too.** If a PR runs the end-to-end
   lane, through the label `full-ci` or a path of decision 1, a red end-to-end job blocks the
   merge. A PR that skips the lane still merges on the PR lane alone.

Consequences: a PR that runs the end-to-end lane waits for it, about 6 to 8 minutes in the runs of
that PR. The first two points of "Consequences" below hold only for a PR that skips the lane.

## Amendment 2: The End-to-End Run Takes About 13 Runner Minutes

Date: 2026-12-20. Reason: "Options Considered" gives about 25 min, an estimate from before the
first run. The CI run `50688300333` of 2026-12-20 ran every job on the last commit of
ironcapitaleu/arkad#941. Its jobs used 798 s of runner time.

1. **Options A and B each cost about 13 runner minutes per run.** The decision stays: A still finds
   a break within a day.

Consequences: the nightly run costs about 13 runner minutes a day. The sample is one PR run. The
first nightly runs on `main` will confirm it.

## Amendment 3: The PR Lane Tests the Affected Crates

Date: 2026-12-21. Decided by: the lead, for affected-only selection
([STA-863 comment `94cae52e`](https://linear.app/state-machine/issue/STA-863#comment-94cae52e),
accessed 2026-12-21), and the agent of STA-863, for
the script. Reason: most of the PR lane is compile time, and a PR that changes one crate does not
need the others.

1. **The PR lane runs on the crates that `scripts/affected.py` selects:** each crate with a changed
   file, and each crate that depends on it. A file outside every crate selects the whole workspace,
   unless it is Markdown, under `docs/`, or under `.claude/`.
   The nightly run and the label `full-ci` select the whole workspace.
   [ADR 0137](0137-affected-only-tests-from-one-python-script.md) records the choice of the script.

Consequences: a PR that changes only `api` or `gold` tests that crate alone. A break that only the
whole workspace shows reaches `main`, and the nightly run finds it within a day.

## Amendment 4: The Job `tofu` Runs on the Paths That Its Tests Read

Date: 2026-12-27. Decided by: the project owner, for a CI job that runs the deploy tests, and the
agent of [STA-1156](https://linear.app/state-machine/issue/STA-1156) (accessed 2026-12-27), for the
paths and the versions. Reason: [ironcapitaleu/arkad#1114](https://github.com/ironcapitaleu/arkad/pull/1114)
(accessed 2026-12-27) merged with a `tofu test` that failed, because no CI job ran it.

1. **The job `tofu` runs on a PR that changes a path of `TOFU_PATHS`, nightly, and on the label
   `full-ci`.** The check `ci (ubuntu-22.04)` needs it, so a red job blocks the merge.
2. **The Supabase root runs on OpenTofu 1.12.4.** On 2026-12-27, `tofu test` of 1.11.5 and 1.11.7
   crashed on its mock of an ephemeral resource. The other two roots run on the version that deploys
   them.

Consequences: if a test reads a new path outside `deploy/tofu/`, its PR must add the path to
`TOFU_PATHS`. Otherwise only the nightly run finds a break.

## Amendment 5: The Live Tests Have Their Own Profile and Their Own Job

Date: 2026-12-28. Decided by: the agent that worked on a request of the project owner, without a
ticket. The request: a PR that changes no SEC client code must merge without an answer from the
live SEC. Reason: on 2026-12-28,
[ironcapitaleu/arkad#1155](https://github.com/ironcapitaleu/arkad/pull/1155) (accessed 2026-12-28),
which changes API key names, failed the job `e2e`. Three tests of `sec_client` failed, and the log
shows `429 TooManyRequests` for two of them. The other 212 of the 215 tests passed.

1. **The profile `live` of nextest holds the tests that call the live SEC or another live service.**
   The profile `e2e` keeps the corpus tests, the memory tests, and the tests against the GCS
   emulator. The old `e2e` listed 215 tests. The new `e2e` lists 134 of them, and `live` lists the 36
   that call a live service. The other 45 are offline tests, and the PR lane runs them, also nightly.
   So the nightly run covers the same tests.
2. **The job `live` runs the profile `live` nightly, on the label `full-ci`, and on a PR that changes
   a path of `LIVE_PATHS`:** the modules of the SEC client in `sec/src/lib/shared/`, and the files of
   the live tests. The jobs `e2e` and `migrations` keep the paths of decision 1.
3. **The check `ci (ubuntu-22.04)` needs the job `live`.** If a PR runs the job, a red result blocks
   the merge. A red nightly run still opens an issue.
4. **The live tests run one at a time.** The SEC client holds its rate limit inside one process, and
   nextest starts one process per test. The job holds no other tests, so nothing else spaces out the
   requests.
5. **The job `changes` reads the label `full-ci` from the API, not from the event.** A PR that opens
   with the label starts two runs, and one cancels the other. In the first runs of the PR of this
   amendment, the run without the label survived and skipped `live`.

Consequences:

- Before this amendment, a change to the SEC client did not start the live tests. Now it does.
- A change to `ci.yaml` or `.config/nextest.toml` starts `e2e`, but not `live`. To test the job
  `live` on such a PR, add the label `full-ci`.
- `extract_filing.rs` holds two offline tests that share helpers with its live tests. A change to
  them starts `live`.
- A change to `Cargo.lock`, or to the extraction code that the live tests also run, does not start
  `live`. The nightly run finds such a break within a day.
- A 429 from the SEC can still fail the nightly run, a PR with the label `full-ci`, and a PR that
  changes the SEC client. This amendment adds no retry.

## Options Considered

How often the end-to-end tier runs. Runner time from STA-859, 2026-12-20.

| Option | A break shows within | Runner time |
| ------ | -------------------- | ----------- |
| **A (chosen): nightly on `main`** | 1 day | about 25 min a day |
| B: weekly, as the run of Sunday | 7 days | about 25 min a week |
| C: on every PR, as before | the PR | about 8 min of wait per PR |

- A finds a break within a day, when the commit that caused it is still easy to find.
- B lets up to a week of merges pile on a break.
- C keeps the wait that the goal removes.

## Consequences

- A PR waits for the PR lane only. The corpus, memory, and service tests no longer run on a PR
  unless it has the label `full-ci` or changes a path of decision 1.
- A PR that breaks an end-to-end test merges green. The nightly run finds the break the next day
  and opens an issue.
- A critical rule, such as the balance sheet identity, needs unit tests on the PR lane. The 43 unit
  tests of `xbrl/src/core/roll_up_check.rs` guard the roll-up checks.
- nextest runs each test in its own process. A test binary that computes a value once for all its
  tests computes it once per test. `raw_to_silver` runs its pipeline once per test.
- A new label on a PR starts a new run of the PR lane.
- Not covered: the two ignored tests of `sec/tests/pipeline_coverage`, the ignored test of
  `api/tests/supabase_token_verifier.rs`, and the live test of `extract_filing` for a missing
  folder. No CI run starts them.

## Open Questions

- The p90 of the PR lane after this change. The PR of STA-859 measures it. STA-861, one test binary
  per crate, cuts the compile time further.
- If the nightly run stays red for more than a few days in a row, reopen the decision and compare
  option C for the tests that broke.

## Sources

- [STA-859](https://linear.app/state-machine/issue/STA-859), accessed 2026-12-20: the CI times of
  30 green PR runs and the step times of the run of 2026-12-19.
- The step times of the CI run `50495975266` of 2026-12-19, from `gh api
  repos/ironcapitaleu/arkad/actions/runs/50495975266/jobs`, read on 2026-12-20.
- The job times of the CI run `50688300333` of 2026-12-20, from `gh api
  repos/ironcapitaleu/arkad/actions/runs/50688300333/jobs`, read on 2026-12-20.

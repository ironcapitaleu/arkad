# ADR 0137: Affected-Only Tests From One Python Script

| Field | Value |
| ----- | ----- |
| Date | 2026-12-21 |
| Decided by | The lead decided to build affected-only selection, shared by CI and the local run. The agent of STA-863 chose a Python script over an `xtask` |
| Ticket | [STA-863](https://linear.app/state-machine/issue/STA-863), accessed 2026-12-21 |

## Context

The PR lane tests the whole workspace on every PR that changes a file outside Markdown, `docs/`,
and `.claude/`. On the 35 green PR runs after ironcapitaleu/arkad#943, the longest job took 175 s
at the median and 203 s at p90. Compile time is most of it.

The lead decided on 2026-12-21 that the PR lane tests only the affected crates, and that CI and the
local run of every agent call one shared selection
([STA-863 comment `94cae52e`](https://linear.app/state-machine/issue/STA-863#comment-94cae52e),
accessed 2026-12-21). So for the same diff, both run the same crates with the same commands.

Terms:

- **Affected crates:** each crate with a changed file, and each crate that depends on one of them,
  directly or through another crate, with a normal, build, or dev dependency.
- **Selection:** the affected crates, the whole workspace, or no crate.

This narrows decision 1 of [ADR 0133](0133-test-tiers-and-a-nightly-end-to-end-run.md): the PR
lane runs the tests of the selected crates, not of the whole workspace.

The choice binds the job `changes` of `.github/workflows/ci.yaml`, the jobs `lint` and `tests`,
and the local run of `AGENTS.md`, "Fast Tests". Each later change to the selection goes through the
same script.

## Assumptions

- The runner image `ubuntu-22.04` has `python3` and a stable Rust toolchain with `cargo`. If the
  image drops either, the job `changes` must install it.
- `cargo metadata --no-deps` reads the workspace graph with any recent stable `cargo`, without the
  toolchain of `rust-toolchain.toml`. If the manifests need a newer `cargo` than the image has, the
  job `changes` fails and must install the pinned toolchain.
- The job `changes` sits on the critical path of every PR: `lint` and `tests` wait for it.

## Decision

1. **A standard-library Python script, `scripts/affected.py`, holds the selection.** It reads the
   workspace graph from `cargo metadata --format-version 1 --no-deps` and the changed files from
   git or from a list. Its unit tests in `scripts/test_affected.py` run in the job `changes`.
2. **The script also holds the commands.** `test`, `clippy`, and `doc` turn the selection into
   `--workspace` or `-p` flags and run cargo. CI passes the selection of the job `changes` with
   `--crates`. The local run selects from the files that differ from the merge base with
   `origin/main`. Only the nextest profile differs: `default` locally, `ci` in CI.
3. **A file outside every crate selects the whole workspace,** unless it is Markdown, under
   `docs/`, or under `.claude/`. A test of `sec` reads `deploy/workflows/`, so a narrower rule
   misses a crate.

## Options Considered

Measured on 2026-12-21 on the PR run `50780666696` of `CI`, read with `gh api`.

| Option | Time added to the job `changes` | Tests | Runs where |
| ------ | ------------------------------- | ----- | ---------- |
| **A: Python script (chosen)** | about 1 s for the checkout. The job took 2 s before | `unittest`, in the job `changes` | CI and local, with `python3` |
| B: Rust `xtask` crate | 8 to 9 s to install the toolchain, 6 to 12 s to restore the cache, then the compile of the `xtask` (not measured) | nextest, as every crate | CI and local, with `cargo xtask` |
| C: selection in `lint` and `tests` | none, but `changes` cannot skip the Rust jobs on its own | either | CI, with the crate list in two jobs |

- A adds about 1 s to the critical path. B adds at least 14 s. The ticket estimates the saving of
  affected-only selection at 20 to 25 s on the average PR that runs Rust.
- B gets tests that follow the Rust rules of `AGENTS.md`. A follows the same Arrange, Define, Act,
  Assert layout in `unittest`, with one assertion per test.
- C leaves the decision which jobs run in the job `changes`, and the crate list in two other jobs.

## Consequences

- A PR that changes only `api` or `gold` builds and tests that crate alone. A change to `xbrl`
  tests `xbrl`, `api`, and `sec`.
- `Cargo.lock`, the root `Cargo.toml`, `rust-toolchain.toml`, `.config/`, `.cargo/`,
  `.github/workflows/ci.yaml`, and `scripts/` select the whole workspace. So does every Dependabot
  PR for cargo, since it changes `Cargo.lock`.
- The nightly run and the label `full-ci` select the whole workspace in the job `changes`. The
  end-to-end lane still runs on the whole workspace.
- The project holds its first Python code. It uses only the standard library, so it needs no
  package install.
- `cargo fmt --check` and `cargo audit` still run on the whole workspace. They take a few seconds.
- A crate built alone with `-p` unifies fewer features than the whole workspace. A crate that uses
  a feature of a dependency without declaring it fails to build alone. The PR lane then shows it.
- A crate built alone can also pass where the workspace fails: a feature that an unselected crate
  turns on in a shared dependency is off in the build of the selection. The nightly run builds the
  whole workspace and catches it within a day. The label `full-ci` catches it before the merge.

## Open Questions

- If the job `changes` takes more than 10 s at p90, or the selection needs a library outside the
  standard library, reopen the choice of B.
- The measured saving of affected-only selection over 30 PR runs goes into the findings of
  STA-863.

## Sources

- The job timings of the PR run `50780666696` of `CI` on 2026-12-21, read with
  `gh api repos/ironcapitaleu/arkad/actions/runs/50780666696/jobs`: `changes` 2 s, the step
  `dtolnay/rust-toolchain` 8 to 9 s, the step `Swatinem/rust-cache` 6 to 12 s.
- The measured PR lane and the estimate of the saving: [STA-863](https://linear.app/state-machine/issue/STA-863),
  section "Measured on 2026-12-21", accessed 2026-12-21.
- `sec/src/bin/series/settings.rs` on `96bf2ca` reads `deploy/workflows/silver-daily.yaml` and
  `deploy/workflows/silver-backfill.yaml` with `include_str!`.
- [ADR 0133](0133-test-tiers-and-a-nightly-end-to-end-run.md): the test tiers.

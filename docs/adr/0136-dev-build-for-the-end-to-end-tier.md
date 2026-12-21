# ADR 0136: A `dev` Build for the End-to-End Tier

| Field | Value |
| ----- | ----- |
| Date | 2026-12-21 |
| Decided by | The project owner, in ([STA-864 comment `c7163bdd`](https://linear.app/state-machine/issue/STA-864#comment-c7163bdd), accessed 2026-12-21) |
| Ticket | ([STA-864](https://linear.app/state-machine/issue/STA-864), accessed 2026-12-21) |

## Context

ADR 0134 builds the end-to-end tier with the profile `e2e`: `inherits = "dev"`, `opt-level = 2`
for the workspace and every dependency. ADR 0134 measured how fast the tests run, but not what the
build costs. This ADR supersedes it.

The end-to-end tier runs nightly on `main`, and on a PR with the label `full-ci` or a path of
decision 1 of ADR 0133. The jobs `e2e` and `migrations` of `.github/workflows/ci.yaml` build it.
`Swatinem/rust-cache` restores the `target` folder of each job from a cache.

Terms:

- **Cold build:** a build with no cache. Every dependency compiles.
- **Warm build:** a build with the dependencies in the cache. Every crate of the workspace
  compiles, as after a day of merges.

The choice binds the root `Cargo.toml`, the jobs `e2e` and `migrations`, and the time of each
nightly run.

## Assumptions

- More than 29 % of the runs of the end-to-end tier build cold. No nightly run with stable cache
  keys has run yet, so no run has measured this. Each scheduled run on 2026-12-13, 2026-12-20 and
  2026-12-21 found no cache. The first two ran weekly, and GitHub evicts a cache after 7 days
  without use. The run of 2026-12-21 had new cache keys. A nightly run builds cold after a change
  to `Cargo.lock` or the toolchain, or when GitHub evicts the cache past the 10 GB limit of the
  repository.
- The CI runner has 4 vCPUs.

## Decision

1. **The end-to-end tier builds with `dev`.** The root `Cargo.toml` holds no profile `e2e`. The
   jobs `e2e` and `migrations` run `cargo nextest` without `--cargo-profile`.
2. **CI builds the tier without debug info**, through `CARGO_PROFILE_DEV_DEBUG=0` as `env` of both
   jobs, as the PR lane does.

## Options Considered

Measured on 2026-12-21 in a 4 vCPU cloud session on `main` at `1da2b13`, with no debug info. The
173 tests of the tier that need no service ran 5 times per option, with 0 failures. Each option
had 2 cold builds and 3 warm builds.

| Option | Cold build, mean / p95 | Warm build, mean / p95 | Test run, mean / p95 | Cold job | Warm job |
| ------ | ---------------------- | ---------------------- | -------------------- | -------- | -------- |
| **A (chosen): `dev`** | 136.7 s / 142.6 s | 15.6 s / 16.6 s | 135.2 s / 135.6 s | 272 s | 151 s |
| B: `opt-level = 2` for all, ADR 0134 | 471.2 s / 471.6 s | 14.0 s / 14.3 s | 40.2 s / 40.8 s | 511 s | 54 s |
| C: `opt-level = 2` for the workspace only | 410 s | 24 s | not measured as a whole | not measured | not measured |

Latency of one test over 865 runs: A has a mean of 3.07 s and a p95 of 26.7 s. B has a mean of
0.91 s and a p95 of 7.6 s. The slowest tests are those of `raw_to_silver` and
`acceptance_balance_sheet_identity`: 27 to 34 s each with A, 7.5 to 10 s with B.

- A wins a cold job by 239 s. B wins a warm job by 97 s. A wins if more than 29 % of the runs
  build cold.
- C saves 147 s of the cold build of B. It runs `acceptance_balance_sheet_identity` in 8.5 s, not
  7.6 s, and still builds cold in about 7 min.

## Consequences

- A nightly run without a cache takes about 4.5 min of build and run, not 8.5 min.
- A nightly run with a warm cache takes about 2.5 min, not 1 min.
- The end-to-end tier and the PR lane build with the same profile. A test that fails only at
  `opt-level = 2` stays hidden.
- No test of the tier runs into a timeout. The profile `e2e` of `.config/nextest.toml` sets none.

## Open Questions

- If the nightly runs find a warm cache on most days, B wins again. The step "Run
  Swatinem/rust-cache" of the job `e2e` logs "Restored from cache key" or "No cache found". If 30
  nightly runs show more than 70 % warm builds, reopen the decision.

## Sources

- The measurement of 2026-12-21: `cargo nextest run --workspace --all-features --profile e2e`,
  with and without `--cargo-profile e2e`, on `1da2b13`. [STA-859 comment
  `d8e585e8`](https://linear.app/state-machine/issue/STA-859#comment-d8e585e8), accessed
  2026-12-21, holds the numbers.
- The measurement of option C on 2026-12-21: [STA-859 comment
  `d5d84972`](https://linear.app/state-machine/issue/STA-859#comment-d5d84972), accessed
  2026-12-21.
- The logs of the scheduled CI runs `50737219279` (2026-12-21), `50571627513` (2026-12-20) and
  `49099252861` (2026-12-13), read on 2026-12-21 with `gh api`.
- [ADR 0133](0133-test-tiers-and-a-nightly-end-to-end-run.md): the test tiers.
- [ADR 0134](0134-optimized-build-of-the-end-to-end-tier.md): the decision this ADR supersedes.

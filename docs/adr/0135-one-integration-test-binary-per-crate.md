# ADR 0135: One Integration Test Binary per Crate

| Field | Value |
| ----- | ----- |
| Date | 2026-12-21 |
| Decided by | The project owner, in ([STA-861 comment `e0e15e7f`](https://linear.app/state-machine/issue/STA-861#comment-e0e15e7f), accessed 2026-12-21) |
| Ticket | ([STA-861](https://linear.app/state-machine/issue/STA-861), accessed 2026-12-21) |

## Context

Cargo builds each file in `<crate>/tests/` as its own test binary, and links each one. On `main`
at `e9ee117`, `sec`, `storage`, `xbrl` and `api` held 60 such binaries. Each binary links the crate,
its dependencies, and the test harness again.

Decision 3 of ADR 0133 lists the end-to-end tests by binary name: `acceptance_*`,
`series_plan_peak_memory`, `listing_peak_memory`, `raw_to_silver`, and `silver_run`. After this
decision, `acceptance_*`, `raw_to_silver` and `silver_run` are modules of the binary `it`. The tests
and their tiers stay the same.

The choice binds where each later integration test goes, the filters of `.config/nextest.toml`, and
the command that runs one test file.

## Assumptions

- The CI runner has 4 vCPUs, and the unit test binary of `sec` is the critical path of the build.

## Decision

1. **Each crate builds one integration test binary, `it`.** Its root is `tests/it/main.rs`. Each
   test file is a module of it, in `tests/it/<name>.rs` or `tests/it/<name>/mod.rs`.
2. **A test that sets its own `#[global_allocator]` stays its own binary in `tests/`.** A binary
   holds one global allocator, and the counting allocator of a peak-memory test would count the
   memory of every other test. Today this holds for `sec/tests/series_plan_peak_memory.rs` and
   `storage/tests/listing_peak_memory.rs`.
3. **A nextest filter selects an integration test by its module path**, such as
   `binary(=it) & test(/^silver_run::/)`.

## Options Considered

Measured on 2026-12-21 in a 4 vCPU cloud session, with `CARGO_PROFILE_DEV_DEBUG=0` as in CI, and a
warm cache of the dependencies. Each run touched the `lib.rs` and `main.rs` files of every crate,
then ran `cargo build --workspace --all-features --tests`. The CPU times come from one run with
`--timings`. The wall times come from all runs.

| Option | Test binaries in `tests/` | CPU time of the integration test targets | CPU time of all units | Wall time |
| ------ | ------------------------- | ---------------------------------------- | --------------------- | --------- |
| **A (chosen): one binary per crate** | 6 | 8.6 s | 200 s | 70 to 73 s, 3 runs |
| B: one binary per file | 60 | 38.8 s | 233 s | 67 to 70 s, 2 runs |

In CI, with a warm cache, the `Tests` step built in 53.6 s with 21 binaries at `182946c`
(2026-12-21). At `63da58d` (2026-12-20) it built in 61 s with 62 binaries.

- A spends 30 s less CPU on the integration test targets, and 32 s less in all.
- The wall time of the build does not change by more than the spread of the runs. In the local
  session, A and B lie within 3 s of each other. In CI, one run each, on different commits, gave 53.6 s for A
  and 61 s for B. The critical path is the unit test binary of `sec`, which takes 40 s and does
  not change. The integration test targets compile next to it.
- nextest starts each test in its own process with A and with B, so the run time does not change.

## Consequences

- A change to a crate links its integration tests once, not once per file.
- The modules of `it` share one process under `cargo test`. A test that changes process state, such
  as an environment variable or the current directory, can now affect another module. Under nextest
  each test still runs in its own process.
- One test file runs with `cargo test -p <crate> --test it -- <name>::`, not `--test <name>`.
- The profile `e2e` no longer runs the 116 unit tests of the binary target `daily_filings` of `sec`.
  Its old filter matched them by binary name. The PR lane still runs them. Profile `e2e` lists 211
  tests, not 327.
- STA-863, a CI that tests only the crates a PR changes, builds on this layout.
- Not covered: the two peak-memory tests stay two more binaries.

## Open Questions

- A runner with more vCPUs can make the integration test targets the critical path. Then the
  wall-time gain grows. A measurement on such a runner answers it.

## Sources

- `cargo build --workspace --all-features --tests --timings` on `e9ee117` and on `a0519aa`, run on
  2026-12-21.
- The logs of the `tests` job of the CI runs `50688300333` (`63da58d`, 2026-12-20) and
  `50698652178` (`182946c`, 2026-12-21), read on 2026-12-21 with `gh api`.
- `cargo nextest list --workspace --all-features --profile e2e --run-ignored all` on `e9ee117` and
  on `a0519aa`, run on 2026-12-20.
- [ADR 0133](0133-test-tiers-and-a-nightly-end-to-end-run.md): the test tiers and their filters.

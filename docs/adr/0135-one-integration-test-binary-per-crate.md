# ADR 0135: One Integration Test Binary per Crate

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project owner on 2026-12-21 ([STA-861 comment `e0e15e7f`](https://linear.app/state-machine/issue/STA-861#comment-e0e15e7f), accessed 2026-12-21) |
| Date | 2026-12-21 |
| Deciders | The project owner |
| Ticket | [STA-861](https://linear.app/state-machine/issue/STA-861), accessed 2026-12-21 |

## Context

Cargo builds each file in `<crate>/tests/` as its own test binary, and links each one. On `main`
at `e9ee117`, `sec`, `storage`, `xbrl` and `api` held 60 such binaries. Each binary links the crate,
its dependencies, and the test harness again.

ADR 0133 lists the end-to-end tests of the PR lane by binary name. It names `acceptance_*`,
`raw_to_silver`, `silver_run`, `series_plan_peak_memory`, and `listing_peak_memory`. After this
decision, the first three are modules of the binary `it`. The tests and their tiers stay the same.

The choice binds where each later integration test goes, the filters of `.config/nextest.toml`, and
the command that runs one test file.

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

- A spends 30 s less CPU on the integration test targets, and 32 s less in all.
- The wall time does not drop on 4 vCPUs. A is about 3 s slower, close to the spread of the runs.
  The critical path is the unit test binary of `sec`,
  which takes 40 s and does not change. The integration test targets compile next to it.
- A lists 21 binaries in the PR lane of CI, B lists 62. nextest starts each test in its own process
  in both, so the run time does not change.

## Consequences

- A change to a crate links its integration tests once, not once per file.
- The modules of `it` share one process under `cargo test`. A test that changes process state, such
  as an environment variable or the current directory, can now affect another module. Under nextest
  each test still runs in its own process.
- One test file runs with `cargo test -p <crate> --test it -- <name>::`, not `--test <name>`.
- Not covered: the two peak-memory tests stay two more binaries.

## Open Questions

- The wall time of the `Tests` step in CI with a warm cache. The next run of the PR of STA-861
  measures it. If a runner with more vCPUs makes the integration test targets the critical path,
  the gain in wall time grows.
- STA-863, a CI that tests only the crates a PR changes, builds on this layout.

## Sources

- `cargo build --workspace --all-features --tests --timings` on `e9ee117` and on the PR branch of
  STA-861, run on 2026-12-21.
- [ADR 0133](0133-test-tiers-and-a-nightly-end-to-end-run.md): the test tiers and their filters.

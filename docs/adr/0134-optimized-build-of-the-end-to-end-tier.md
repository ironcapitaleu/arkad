# ADR 0134: An Optimized Build for the End-to-End Tier Only

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project owner on 2026-12-20 ([STA-859 comment `e92d5deb`](https://linear.app/state-machine/issue/STA-859#comment-e92d5deb), accessed 2026-12-20) |
| Date | 2026-12-20 |
| Deciders | The project owner |
| Ticket | [STA-859](https://linear.app/state-machine/issue/STA-859), accessed 2026-12-20 |
| Superseded by | ADR 0136 |

## Context

The end-to-end tier holds the tests that read or decompress the fixture corpus, measure memory, or
call a service. The corpus tests are slow in a debug build: `acceptance_balance_sheet_identity`
took 50 s in the CI run of 2026-12-19. CI also links many test binaries, and the debug info makes
each link slower.

The choice binds the root `Cargo.toml`, the test jobs of `.github/workflows/ci.yaml`, and each
local build of the tests.

## Decision

1. **The root `Cargo.toml` holds a profile `e2e`: `inherits = "dev"`, `opt-level = 2`.** The
   end-to-end tier builds with it, through `cargo nextest run --cargo-profile e2e`.
2. **The PR lane and local builds keep `dev`.**
3. **CI builds its tests without debug info**, through `CARGO_PROFILE_DEV_DEBUG=0` and
   `CARGO_PROFILE_E2E_DEBUG=0` as `env` of the test jobs. `Cargo.toml` keeps the debug info, so
   people can debug locally.

## Options Considered

Measured on 2026-12-20 in a 4 vCPU cloud session, two runs each.

| Build of the tests | `acceptance_balance_sheet_identity` | `acceptance_roll_ups` |
| ------------------ | ----------------------------------- | --------------------- |
| `dev`, the baseline | 36 to 39 s | 7.1 to 7.6 s |
| B: dependencies at `opt-level = 2` | 35 to 40 s | 6.8 to 7.9 s |
| **A (chosen): dependencies and `xbrl` at `opt-level = 2`** | 7.1 s | 1.7 s |

- The time goes to the code of the workspace. B optimizes only the dependencies and gains nothing.
- C, `opt-level = 2` for the workspace in `dev`, gives the speed of A to every test, but makes every
  rebuild after a change slower. A keeps that cost out of the PR lane and the local loop.

## Consequences

- The end-to-end tests run about 5 times faster than in `dev`.
- The end-to-end tier compiles the workspace a second time, into `target/e2e`.
- A test that passes in `dev` and fails at `opt-level = 2`, or the reverse, shows only in the
  end-to-end tier.

## Open Questions

- None. If the compile time of `target/e2e` grows past the time it saves, reopen the decision.

## Sources

- [STA-859](https://linear.app/state-machine/issue/STA-859), accessed 2026-12-20: the
  `opt-level` measurements of 2026-12-20, and the step times of the CI run of 2026-12-19.

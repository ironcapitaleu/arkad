# ADR 0103: mimalloc Is the Allocator of the Static x86_64 Binaries

| Field | Value |
| ----- | ----- |
| Status | Accepted by the owner on 2026-12-04 in the session chat, recorded in the PR ([#841](https://github.com/ironcapitaleu/arkad/pull/841), accessed 2026-12-04) |
| Date | 2026-12-04 |
| Deciders | The owner |
| Ticket | [STA-686](https://linear.app/state-machine/issue/STA-686), accessed 2026-12-04 |

## Context

Each binary that runs in a container is a static musl binary
([ADR 0002](0002-static-binaries.md)). A Rust binary takes the `malloc` of its libc unless it sets
a global allocator. None of the binaries sets one, so they run on the allocator of musl.

Task 0 of execution `transform-notes-work-z829d` of `silver-backfill` hit the memory limit of 8 GiB
twice on 2026-12-03, on the unit 2021q1 (850 MB zipped). Cloud Monitoring showed the memory of the
second attempt grow from 0.79 to 0.90 of the limit in 4 minutes. A local run of the same unit with a
glibc build peaked at 3.91 GiB, and its memory stayed flat.

Measured on 2026-12-04 in a cloud container with 2 of 4 CPU (`taskset`), the transform binary of
`main` at `c09190d`, the unit 2021q1, 8,267,186 rows of `as_is_facts`:

| Build | Peak memory | Wall time | Mean CPU | Memory over the run |
| ----- | ----------- | --------- | -------- | ------------------- |
| glibc, `x86_64-unknown-linux-gnu` | 3.91 GiB | 286 s | 1.56 cores | Flat at 3.5 to 3.8 GiB |
| musl, allocator of musl | 4.70 GiB | 359 s | 1.62 cores | Grows from 3.0 to 4.6 GiB |
| musl, mimalloc 0.1.52 | 3.30 GiB | 247 s | 1.58 cores | Flat at 2.5 to 3.1 GiB |

The three builds wrote the same row counts. The run on Cloud Run is slower than the local run, so
the growth of the musl allocator runs longer there.

## Decision

1. **Each binary that runs in a container sets mimalloc as its global allocator on x86_64.**
   These are `backfill`, `daily_filings`, `series`, `taxonomy_elements`, and `transform`. The
   allocator and the dependency of `sec` on `mimalloc` 0.1 hold only under
   `cfg(target_arch = "x86_64")`. On another architecture, a binary keeps the allocator of its
   libc.
2. **The binaries stay static.** mimalloc builds from C with the zig linker of
   `cargo zigbuild`, and needs no system library at runtime.

## Options Considered

| Option | Peak memory of 2021q1 | Wall time | New packages in `Cargo.lock` | Static build |
| ------ | --------------------- | --------- | ---------------------------- | ------------ |
| **A (chosen): mimalloc** | 3.30 GiB | 247 s | 2: `mimalloc`, `libmimalloc-sys` | Yes |
| B: allocator of musl | 4.70 GiB, growing | 359 s | 0 | Yes |
| C: glibc build on `distroless/cc` | 3.91 GiB | 286 s | 0 | No |
| D: more memory per task | 4.70 GiB, growing | 359 s | 0 | Yes |

- A has the lowest peak and the shortest time, and keeps the static build.
- B is the cause of the growth.
- C breaks ADR 0002, and is still slower than A.
- D keeps the growth and the slow runs, and fewer tasks fit in the memory quota of 40 GiB.

## Consequences

- A Notes task of 2021q1 needs about 30% less memory and time. The Notes step of a backfill gets
  shorter, and more units fit in 8 GiB.
- `sec` builds C code of mimalloc. `cargo tree -i openssl-sys` finds no package.
- The libraries and the tests keep the allocator of their target. Only the binaries change.
- An image for ARM64 needs its own decision. mimalloc has a known issue with segmentation faults
  on `aarch64-unknown-linux-musl`, and some Rust projects do not use it on that target. On ARM64
  with glibc, mimalloc has no such known issue. The images of this project are `linux/amd64`
  only, and Cloud Run runs `linux/amd64` images.

## Open Questions

- The memory of a task on Cloud Run with mimalloc. The next `silver-backfill` run measures it.

## Sources

- `gcloud run jobs executions tasks list --execution=transform-notes-work-z829d` on 2026-12-04:
  task 0, "The configured memory limit was reached", retried once.
- Cloud Monitoring `run.googleapis.com/container/memory/utilizations` of `transform-notes-work`,
  2026-12-03 23:55 to 23:59 UTC: the maximum rose from 0.79 to 0.90.
- The local runs of 2026-12-04, sampled once a second from `/proc/<pid>/status` and
  `/proc/<pid>/stat`.
- [ADR 0002](0002-static-binaries.md), accepted.

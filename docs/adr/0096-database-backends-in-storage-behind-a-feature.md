# ADR 0096: A Database Backend Sits in `storage` Behind a Cargo Feature

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project lead on 2026-12-03 ([STA-565 comment `48b7ccf5`](https://linear.app/state-machine/issue/STA-565#comment-48b7ccf5), accessed 2026-12-03) |
| Date | 2026-12-03 |
| Deciders | The project lead |
| Ticket | [STA-565](https://linear.app/state-machine/issue/STA-565), accessed 2026-12-03 |

## Context

[ADR 0005](0005-storage-ports-crate.md) keeps every database driver out of `storage`. It puts the
Postgres backend in a crate `storage-postgres`, and only a composition root names that crate. Its
reason is feature unification. Cargo unifies the features of one crate across a build. So if one
binary turns on a feature of `storage`, `sec` compiles the driver, and `sec` code can name a
Postgres type.

On 2026-12-01 the project lead accepted a change to that rule for STA-653
([STA-653 comment `14975062`](https://linear.app/state-machine/issue/STA-653#comment-14975062),
accessed 2026-12-03). The adapter modules of the crate that owns a port, such as `api`, can name
the Postgres client. Only `main` and these modules name it.

[ADR 0040](0040-gcs-backend-in-storage.md) puts the GCS backend in `storage`, behind the feature
`gcs`. It keeps the rule of ADR 0005 for a database driver.
[ADR 0017](0017-resolver-ports-in-storage.md), Decision 2, applies the same rule to a resolver
adapter.

[ADR 0075](0075-ports-with-one-user-live-in-that-crate.md) leaves open where the Postgres adapter
of a port with one user lives, and names STA-565 to decide it. Decisions 3 and 4 answer it.

This ADR supersedes ADR 0005 and takes over the adapter rule of STA-653. It binds STA-579 and
STA-580, the first Postgres adapters, and the load step of
[ADR 0001](0001-mvp-database.md), Amendment 1.

Facts on `main` at commit `2a124d4f`:

- The `Dockerfile` builds the images of `sec` in one call, `cargo zigbuild -p sec`. No stage builds
  `api`. Cargo unifies features only inside one build call.
- CI runs `cargo clippy` and `cargo doc` with `--workspace --all-features`. CI compiles every
  feature of `storage` today.
- ADR 0001, Amendment 1, Decision 3: the load job of `sec` writes one silver unit into Postgres in
  one `PgTransaction`. So `sec` compiles the driver once the load step exists, in every option
  below.
- `sec` and `storage` with the feature `gcs` use 209 packages. The Postgres crates of
  [ADR 0076](0076-tokio-postgres-with-unnamed-statements.md) add 33 packages.
- Every constructor of `ReadError`, `WriteError`, and `BackendError` is public. A crate outside
  `storage` can build each storage error.

Terms:

- **Driver**: a crate that speaks the wire protocol of a database, such as `tokio-postgres`.
- **Postgres client**: the pool, the connection, the transaction, and the mapping from a Postgres
  error to a storage error. No table and no SQL of one crate is part of it.
- **Composition root**: the `main` of a binary, where the concrete backends are built and passed in.

## Decision

1. **A backend with a database driver sits in `storage`, behind a Cargo feature that names the
   database.** No crate such as `storage-postgres` exists. Without the feature, `storage` compiles
   no driver.
2. **The Postgres client sits in `storage::implementations::repository::postgres`, behind the
   feature `postgres`.** The feature adds the crates of ADR 0076.
3. **A Postgres adapter sits in the crate that owns its port**, with its SQL
   ([ADR 0075](0075-ports-with-one-user-live-in-that-crate.md)). That crate turns on `postgres`.
4. **Only a composition root and the adapter modules of a crate name the module `postgres`.** Every
   other module takes a type that implements the port, and never a type of the module.
5. **This ADR replaces each statement of an accepted ADR that follows from ADR 0005.** The module
   `postgres` takes the place of the crate `storage-postgres` in ADR 0001, Amendment 1, Decision 3,
   and in ADR 0076. Decision 1 takes the place of the "crate of its own" for a driver in ADR 0017,
   Decision 2, and in the Consequences of ADR 0040.

## Amendment 1: One Build Call Compiles `api`, `sec`, and `gold`

Date: 2026-12-24. Decided by: the agent of
[STA-325](https://linear.app/state-machine/issue/STA-325), accessed 2026-12-24. The agent kept the
build rule that a person set on the ticket on 2026-11-03: compile `api` "in the same call as the
other binaries" ([STA-325 comment `1176e223`](https://linear.app/state-machine/issue/STA-325#comment-1176e223),
accessed 2026-12-24). Reason: `api` gets an image, and "Open Questions" leaves the build call to
that ticket.

1. **The call does not stay separate.** One call compiles each shared library once for all images
   ([ADR 0141](0141-one-image-key-per-crate.md), Amendment 3). Two calls compile a library twice if
   its features differ.
2. **Each build of a `sec` or `gold` image compiles the Postgres driver.** On 2026-12-24 the feature
   `postgres` adds 32 packages to the build of `sec` and `gold`. These are the packages of
   `cargo tree -e normal --prefix none -p storage --features gcs,postgres` that the same command
   with `-p sec -p gold --features tracing-logging` does not list, for the target
   `x86_64-unknown-linux-musl`. The 33 packages of "Context" are the count of 2026-12-03, with the
   versions of that day.

Consequences: `sec` and `gold` name no item of the module `postgres`, so Decision 4 holds. The
option table says that the images of `sec` do not compile the driver. That no longer holds.

## Options Considered

Compared on 2026-12-03, on `main` at commit `2a124d4f`. The package counts come from
`cargo tree -e normal --prefix none` in a measurement crate.

| Option | The images of `sec` compile the driver before the load step | `sec` code can name a Postgres type | Crates |
| ------ | ------------------------------------------------------------ | ----------------------------------- | ------ |
| **A (chosen):** a module in `storage` behind the feature `postgres` | No, while no build call builds `sec` with the feature | Yes, if the feature is on in the build | No change |
| B: a crate `storage-postgres`, by ADR 0005 and the rule of STA-653 | No | No, until `sec` depends on the crate | One more |
| C: a module in `storage` without a feature | Yes, 33 more packages | Yes | No change |

- A follows ADR 0040. `storage` holds the ports, the errors, and every backend, so a reader finds
  all backends in one crate.
- A and B build the same images today. The `Dockerfile` builds `sec` alone, and `api` compiles the
  driver for its adapters in both options.
- The compile check of B lasts only until the load step of `sec` depends on the client.
- C adds 33 packages to every build of `sec`, with no user before the load step.

## Consequences

- `storage` gets the feature `postgres`. A crate with a Postgres adapter, such as `api`, depends on
  `storage` with this feature.
- No compiler check keeps a Postgres type out of a module of `sec` that is not an adapter. A review
  checks Decision 4.
- If one build call builds `sec` and a crate that turns on `postgres`, every `sec` binary of that
  call compiles the 33 packages.
- With the feature `postgres` on, `cargo tree -i openssl-sys` must still find no package.
- A further database, such as Neo4j behind the graph port of ADR 0001, gets a feature of its own in
  `storage`.

## Open Questions

- If the `Dockerfile` builds `api` and `sec` in one call, the images of `sec` compile the driver.
  The ticket that adds the image of `api` decides whether the call stays separate.

## Sources

- [ADR 0005](0005-storage-ports-crate.md), superseded by this ADR: the rule of feature unification
  and the crate `storage-postgres`.
- [ADR 0040](0040-gcs-backend-in-storage.md), accepted: the GCS backend behind the feature `gcs`.
- [ADR 0017](0017-resolver-ports-in-storage.md), accepted: Decision 2, an adapter with a driver in
  its own crate.
- [ADR 0001](0001-mvp-database.md), Amendment 1, accepted: the load of a silver unit into Postgres.
- [ADR 0075](0075-ports-with-one-user-live-in-that-crate.md), accepted: a port with one user lives
  in that crate.
- [ADR 0076](0076-tokio-postgres-with-unnamed-statements.md), accepted: `tokio-postgres` 0.7.18,
  `deadpool-postgres` 0.14.2, and `tokio-postgres-rustls` 0.14.0.
- [STA-653 comment `14975062`](https://linear.app/state-machine/issue/STA-653#comment-14975062),
  accessed 2026-12-03: the acceptance of the adapter rule on 2026-12-01.
- `Dockerfile` and `.github/workflows/ci.yaml` on `main` at commit `2a124d4f`, read on 2026-12-03.
- `storage/src/error/` on `main` at commit `2a124d4f`, read on 2026-12-03: the public constructors.
- `cargo tree -e normal --prefix none | sort -u` on 2026-12-03, in a crate that depends on `sec` and
  on `storage` with `gcs` at commit `2a124d4f`: 209 packages. The same crate with the three Postgres
  crates added: 242 packages. Each count leaves out the measurement crate.
- [Cargo Book, "Features", "Feature unification"](https://doc.rust-lang.org/cargo/reference/features.html#feature-unification),
  accessed 2026-12-03.

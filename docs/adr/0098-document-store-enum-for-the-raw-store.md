# ADR 0098: One Store Type for the Raw Store, an Enum of Both Backends

| Field | Value |
| ----- | ----- |
| Status | Accepted by the owner on 2026-12-03 ([STA-671 comment `b9d41ab7`](https://linear.app/state-machine/issue/STA-671#comment-b9d41ab7), accessed 2026-12-03) |
| Date | 2026-12-03 |
| Deciders | The owner |
| Ticket | [STA-671](https://linear.app/state-machine/issue/STA-671), accessed 2026-12-03 |

## Context

[ADR 0091](0091-store-location-scheme-picks-the-backend.md) says that the scheme of a store
location picks the backend. The raw store has two backends with the same traits and the same
layout: `FilesystemRepository` and `GcsDocumentRepository`.

The library of `sec` names `FilesystemRepository` as the type of each raw store. It does so in its
writer aliases, in the readers that it builds from the root of a writer, and in the raw store
listing of `transform`. So a binary cannot hand a GCS repository to the library, and the raw store
cannot take a `gs://` location.

A state machine holds its raw repository in its state context. The bound `RawRepository` of `sec`
asks for `Debug`, `Display`, `Clone`, `Eq`, `Ord`, `Hash`, `Unpin`, and `Serialize`.

The decision binds the library of `sec`, its binaries, and each later backend of the raw store.

## Decision

1. **`storage` holds the enum `DocumentStore<A, D>`, with one variant per backend.** The variants
   are `Filesystem` and `Gcs`. Each method of the storage traits calls the method of the
   repository in the variant. Only the feature `gcs` compiles the enum.
2. **The library of `sec` names `DocumentStore` as the type of each raw store.** The binary that
   builds a store picks the variant from the location. The library does not branch on the
   backend.
3. **A reader comes from `DocumentStore::reader`.** It returns a `Read` store on the same backend
   and at the same location. No code in `sec` builds a reader from a root.

## Options Considered

Counted on 2026-12-03 on `main` at commit `39d250f`.

| Option | New public type parameters in `sec` | Readers made from a writer | Code in `sec` that branches on the backend |
| ------ | ----------------------------------- | -------------------------- | ------------------------------------------ |
| **A (chosen): an enum in `storage`** | 0 | 1 method, `reader` | None |
| B: `sec` generic over each store type | 1 per store type of each builder | 1 new trait to make a reader | None |
| C: keep the filesystem, mount the bucket on Cloud Run | 0 | as now | None |

`sec/src/lib` names `FilesystemRepository` 301 times in 51 files
(`grep -rn FilesystemRepository sec/src/lib`). 4 places in 2 files build a reader from the root of
a writer. The raw store listing of `transform` builds its readers from a root path.

- A changes the aliases, the 4 reader places, and the listing, which then takes a store in place of
  a root. It adds no type parameter. A new backend adds a variant in one place.
- B puts a type parameter on each builder and repository set of `sec`, and needs a trait for
  "a reader at the same location".
- C keeps the code, but a binary still does not accept `gs://`, which STA-671 asks for.

The owner chose A on 2026-12-03 ([STA-671 comment `b9d41ab7`](https://linear.app/state-machine/issue/STA-671#comment-b9d41ab7), accessed 2026-12-03).

## Consequences

- Each call goes through one `match`. A test can still give a state machine a fake repository,
  because the state machines stay generic over `RawRepository`.
- `sec` turns on the feature `gcs` of `storage`. It already does so for the lease store.
- A filesystem store sorts before a GCS store. Two stores of one backend compare as their
  repositories do.
- The enum does not cover the write-once stores and the lease stores. `sec` keeps its own enums of
  those.

## Open Questions

- A third backend of the raw store reopens the decision, if a variant per backend no longer fits.

## Sources

- The count above: `grep -rn FilesystemRepository sec/src/lib | wc -l` and
  `grep -rl FilesystemRepository sec/src/lib | wc -l` at commit `39d250f`, run on 2026-12-03.
- The bound `RawRepository`: `sec/src/lib/shared/raw_repository/traits/raw_repository.rs` at
  commit `39d250f`.
- The choice of the owner: the two answers of 2026-12-03, quoted in
  [STA-671 comment `b9d41ab7`](https://linear.app/state-machine/issue/STA-671#comment-b9d41ab7),
  accessed 2026-12-03.

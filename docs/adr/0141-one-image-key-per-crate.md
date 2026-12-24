# ADR 0141: One Image Key per Crate

| Field | Value |
| ----- | ----- |
| Date | 2026-12-21 |
| Decided by | The owner chose to build only the images of the changed crates, and that build time never trades runtime performance. The agent of STA-869 chose the key and the build arguments |
| Ticket | [STA-869](https://linear.app/state-machine/issue/STA-869), accessed 2026-12-21 |

## Context

[ADR 0140](0140-reuse-images-by-a-key-of-their-inputs.md) gives CD one key for all images. A
change to `gold/` builds the 4 images of `sec` too, and a change to `sec/` builds `gold-export`.
Over the last 60 merges to `main`, 48 built all images. The build compiles 6 binaries, among them
`taxonomy_elements`, which no image of CD holds.

Cold release builds on a machine with 4 cores and 16 GB, the size of the CD runner, on
2026-12-21:

| Binaries | Time | Dependencies done at | Longest link with fat LTO |
| -------- | ---- | -------------------- | ------------------------- |
| All 6, as CD built them | 415 s | 130 s | `transform`, 145 s |
| The 5 of the images, without `taxonomy_elements` | 336 s | | |
| `gold-export` | 169 s | 91 s | 77 s |
| The 4 of the `sec` images | 281 s | | |
| The 5 of `sec` | 290 s | 158 s | `transform`, 132 s |
| `transform` | 306 s | 164 s | 133 s |

The choice binds the job `images` of `.github/workflows/cd.yaml`, the build stage of the
`Dockerfile`, and the command `image-keys` of `scripts/affected.py`.

Terms:

- **Key of an image:** the SHA-256 of the files its binary is built from and of the digests of
  the base images. The files are those of the package of the binary and of its workspace
  dependencies, except `tests/`, `benches/`, `examples/`, `design/`, and Markdown, plus the
  manifest of each other crate and the root files of ADR 0140.
- **Stale image:** an image whose key the registry does not hold.

## Assumptions

- The release profile keeps `lto = "fat"` and `codegen-units = 1`. The owner decided on
  2026-12-21 that CD never gives up runtime performance for build time. So the link of each binary
  stays in every build, and a `sec` image takes about 300 s.
- No code outside tests includes a file from `tests/`, `benches/`, `examples/`, `design/`, or a
  Markdown file. On 2026-12-21, only tests of `sec` include files outside their crate, from
  `deploy/workflows/`.
- One `cargo` call with `-p sec -p gold` and any set of `--bin` flags resolves the same features
  and compiles only the crates of those binaries. `cargo check` with `--bin gold-export` compiled
  `storage` and `gold` alone.

## Decision

1. **Each image has its own key.** All images of one package share a key, because they share the
   package and its dependencies. A change to `gold/` keeps the keys of the images of `sec`.
2. **The key leaves out tests, benchmarks, examples, design documents, and Markdown** of the crate
   folders. A change to a test reuses every image.
3. **CD builds the stale images with one set of binaries.** The build argument `BINARIES` of the
   `Dockerfile` names the binaries of the stale images. So the build stage runs once, compiles the
   crates those binaries need, and compiles no binary without an image, such as
   `taxonomy_elements`. The default of `BINARIES` compiles every binary, for a local build and
   for `container_ci.yaml`.

## Amendment 1: The Key Leaves Out Dev-Dependencies

Date: 2026-12-22. Decided by: the agent of
[STA-906](https://linear.app/state-machine/issue/STA-906), accessed 2026-12-22. Reason: the key
counts every workspace dependency. `gold` will get `xbrl` as a dev-dependency for one test. With
that key, each change to `xbrl` then builds a new `gold-export`, in about 170 s, although the
binary holds no code of `xbrl`.

1. **The files of a key are those of the package of the binary and of its normal and build
   dependencies in the workspace.** `cargo build` compiles no dev-dependency, and the resolver
   version 2 of the workspace adds no feature of a dev-dependency to such a build.
2. **The selection of the tests still follows dev-dependencies,** because a change to one can break
   the tests of the dependent crate.

Consequences: a change to `xbrl` tests `gold` and builds no `gold-export`. The manifest of each
other crate stays in the key, so a change to `xbrl/Cargo.toml` still builds every image. On
2026-12-22 no crate has a workspace crate only as a dev-dependency, so no key changes.

## Amendment 2: A Change to `xbrl` Builds `gold-export`

Date: 2026-12-24. Decided by: the agent of
[STA-961](https://linear.app/state-machine/issue/STA-961), accessed 2026-12-24. Reason: `gold` depends
on `xbrl` as a normal dependency, because `gold-export` writes the statement layouts
([ADR 0154](0154-gold-publishes-the-lines-of-a-template.md), Amendment 1).

The rule of Amendment 1 stays. Its consequence for `xbrl` does not hold, and neither does the one in
"Consequences". A change to the code of `xbrl` builds the 4 `sec` images and `gold-export`, in about
336 s. The 4 `sec` images alone take 281 s.

## Amendment 3: The Shared Call Compiles `api`

Date: 2026-12-24. Decided by: the agent of
[STA-325](https://linear.app/state-machine/issue/STA-325), accessed 2026-12-24. Reason: `api` gets an
image, the first one outside `sec` and `gold`.

1. **The call selects `-p sec -p gold -p api` for any set of binaries.** A feature that `api` turns
   on in a shared library also reaches the binaries of `sec` and `gold`. On 2026-12-24, 14 of their
   256 runtime libraries gain a feature, and none loses one (`cargo tree -e normal` for the musl
   target, with and without `-p api`).
   [ADR 0096](0096-database-backends-in-storage-behind-a-feature.md), Amendment 1, records the
   effect of the feature `postgres`.
2. **A new image needs five edits:** its stage in the `Dockerfile`, its binary in the default of
   `BINARIES`, its name in `cd.yaml`, its key in `deploy/tofu/variables.tf`, and the same key in the
   map `images` of each file in `deploy/tofu/tests/`. Without the key in `variables.tf`, the images
   build, and the deploy fails. A new package also needs its `-p` flag.
3. **A change to the code of `xbrl` builds all 6 images of CD,** because `api` depends on `xbrl`.
   The 336 s of Amendment 2 and of "Consequences" cover 5 binaries. With `api` and
   `taxonomy_elements`, the 7 binaries took 383 s on the runner of Container CI on 2026-12-24
   ([run 51628192389](https://github.com/ironcapitaleu/arkad/actions/runs/51628192389), accessed
   2026-12-24). That runner is not the machine of the 336 s.

The item on a new image in "Consequences" does not hold.

## Options Considered

Counted on 2026-12-21 over the last 60 merges to `main`, up to `5ce211d`, by the key of each
merge against the key of its parent. The times are the cold builds above.

| Option | No build | `gold-export` only | 4 `sec` images | All | Build time per merge |
| ------ | -------- | ------------------ | -------------- | --- | -------------------- |
| ADR 0140: one key | 12 | – | – | 48 | about 330 s |
| **A (chosen): a key per package, without tests** | 17 | 9 | 16 | 18 | about 200 s |
| B: a key per binary | 17 | 9 | 15 | 18, and 1 with one binary | about 200 s |
| C: as A, with only the locked packages of each image | about 18 | 9 | 16 | about 17 | about 195 s |

- A saves about 130 s per merge on the test machine, and about 100 s on the CD runner, whose
  build takes 328 s against 415 s here. About 25 s of the 130 s comes from the build without
  `taxonomy_elements`, which saves 79 s on each merge that builds all images.
- B needs a key per folder of `sec/src/bin/`, and `sec/src/bin/shared/` feeds several binaries. It
  adds 1 merge in 60.
- C needs the dependency tree of each image from `cargo tree`. It adds about 1 merge in 60.

## Consequences

- A merge that changes only `gold/` builds `gold-export` alone, in about 170 s against 415 s.
- A merge that changes only `sec`, `xbrl`, or `state_maschine` builds the 4 images of `sec`, in
  about 280 s.
- A merge that changes only tests, design documents, or Markdown builds no image.
- A change to a shared input, such as `storage/`, `Cargo.lock`, or the `Dockerfile`, builds all
  images, in about 336 s against 415 s, because `taxonomy_elements` no longer compiles.
- A new image needs only a stage in the `Dockerfile` that copies its binary from `build`, and its
  name in the list of `cd.yaml`.
- If code outside tests starts to include a file from a folder the key leaves out, CD can reuse
  an image built without the change.

## Open Questions

- How much does a cache of the dependencies save? It holds about 130 s of each build. GitHub's
  cache of Actions costs nothing for this public repository. It needs a measurement on a pull
  request.

## Sources

- The cold builds: `cargo build --release --locked --timings` with an empty target folder per
  build, on 2026-12-21, at `5ce211d`.
- The count of the options: the keys of the last 60 merges from `git ls-tree -r <commit>`,
  computed on 2026-12-21.
- [ADR 0140](0140-reuse-images-by-a-key-of-their-inputs.md).

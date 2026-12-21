# ADR 0140: Reuse Images by a Key of Their Inputs

| Field | Value |
| ----- | ----- |
| Date | 2026-12-21 |
| Decided by | The owner chose to reuse unchanged images. The agent of STA-866 chose the key and its inputs |
| Ticket | [STA-866](https://linear.app/state-machine/issue/STA-866), accessed 2026-12-21 |

## Context

CD builds the 5 images `backfill`, `daily-filings`, `transform`, `series`, and `gold-export` on
each merge to `main`. It tags each image with the commit SHA, so every merge builds again, even a
merge that changes no Rust code. On 26 green CD runs, the build step took 422 s at the median and
520 s at most, out of 555 s for the median run. The build is a release build with fat LTO and one
codegen unit, with no cache.

The choice binds the job `images` of `.github/workflows/cd.yaml`, the tags in the registry of
`development`, and the copy of digests to production of STA-680, which reads `<binary>:<sha>`.

Terms:

- **Image inputs:** the files that the images are built from. These are the folders of the
  packages that the `Dockerfile` builds with `-p` and of their workspace dependencies, the
  manifest of every other workspace crate, `.cargo/`, `.dockerignore`, `.github/workflows/cd.yaml`,
  `Cargo.lock`, `Cargo.toml`, `Dockerfile`, and `rust-toolchain.toml`.
- **Key:** the SHA-256 of one line per image input: its path and its git object ID in the commit.
  `python3 scripts/affected.py image-key` prints it.

## Assumptions

- Two commits with the same image inputs build the same binaries, except for `SEC_GIT_COMMIT`.
- No code of a built crate outside its tests reads a file outside the image inputs. Today the
  tests of `sec` read `deploy/workflows/`, and no binary does.
- The registry keeps an image that CD reuses. A keep policy holds the 10 most recent versions of
  each image, and a delete policy removes versions older than 30 days.
- `docker buildx imagetools create --prefer-index=false` with one source pushes the bytes of the
  source manifest, so the new tag names the same digest. CD checks the digest after each such tag.

## Decision

1. **CD looks up `<binary>:inputs-<key>` before it builds.** If the tag exists, CD reuses its
   digest and tags that digest with `<binary>:<sha>`. Otherwise CD builds the image and pushes
   both tags. A re-run of a commit reuses `<binary>:<sha>` first.
2. **The script derives the image inputs from the `Dockerfile` and `cargo metadata`.** A new
   package or dependency of the build changes the inputs without an edit to the script.
3. **One image build of `development` runs at a time.** Two runs with one key would both build,
   and the second push of the immutable tag `inputs-<key>` would fail. So the second run waits
   and reuses the images.
4. **On reuse, `SEC_GIT_COMMIT` names the commit that built the image.** That commit has the same
   image inputs as the deployed commit, so it names the same code.

## Options Considered

Counted on 2026-12-21 over the last 60 merges to `main`, up to `f2b14a8`, by a comparison of the
key of each merge with the key of its parent.

| Option | Merges that skip the build | Risk of a stale image |
| ------ | -------------------------- | --------------------- |
| **A (chosen): key of the image inputs** | 12 of 60 | A file outside the inputs that a binary reads |
| B: key of the whole build context, which `.dockerignore` filters | 4 of 60 | None |
| C: compare each merge with the last build | 12 of 60 | None, but CD has to find the last build |

- A skips the build on 20 % of merges, so CD saves about 85 s per merge on average. 3 more merges
  would skip without `cd.yaml` in the inputs, but `cd.yaml` holds the flags of the build.
- B covers `api/`, `deploy/`, `scripts/`, and the Markdown files at the root, which feed no
  binary. So it rarely skips.
- C needs the commit of the last build, which a failed or cancelled run makes unclear. A key needs
  no history.

## Consequences

- A merge that changes no image input finishes CD without the build step, about 420 s sooner.
- A merge that changes an image input builds as before, plus the key step of a few seconds.
- Each commit still has `<binary>:<sha>`, so STA-680 can copy the digests of a tagged commit.
- Image builds of different commits no longer run in parallel. A newer run cancels a waiting run.
  The deploy of the newest commit applies every change, as the deploy job already does.
- If a binary starts to read a file outside the image inputs, CD can reuse an image built without
  that file. The script then needs the file in `IMAGE_ROOT_PATHS`.
- If CD reuses an image older than 30 days that is not among the 10 most recent versions, the
  cleanup policy can delete it while a job uses its digest. This needs all image inputs to return
  to a state older than 10 builds.

## Open Questions

- Does a layer cache of the build, such as cargo-chef, cut the 420 s of a merge that changes an
  image input? It needs a measurement. A cache in GCP adds a cost, which needs the owner's
  approval.

## Sources

- The durations of the job `images` of the 26 green CD runs before 2026-12-21:
  `gh api repos/ironcapitaleu/arkad/actions/workflows/cd.yaml/runs`, accessed 2026-12-21.
- The count of the options: the keys of the last 60 merges from `git rev-parse <commit>:<path>`,
  computed on 2026-12-21.
- The carbon copy of one source: `util/imagetools/create.go` of `docker/buildx`
  ([create.go](https://github.com/docker/buildx/blob/v0.39.0/util/imagetools/create.go), accessed
  2026-12-21).
- The cleanup policies: `deploy/tofu/registry.tf` at `f2b14a8`.

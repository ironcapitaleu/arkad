# ADR 0091: One Location per Store, and the Scheme Picks the Backend

| Field | Value |
| ----- | ----- |
| Status | Accepted by the owner on 2026-12-02 ([STA-669 comment `3d214cb7`](https://linear.app/state-machine/issue/STA-669#comment-3d214cb7) and, for the wording of Decision 3, [STA-669 comment `75fe33e5`](https://linear.app/state-machine/issue/STA-669#comment-75fe33e5), both accessed 2026-12-02). Amendment 1: Accepted by the owner on 2026-12-02 ([STA-670 comment `8201b904`](https://linear.app/state-machine/issue/STA-670#comment-8201b904), accessed 2026-12-02). Amendment 2: Accepted by the owner on 2026-12-03 ([STA-671 comment `37b45514`](https://linear.app/state-machine/issue/STA-671#comment-37b45514), accessed 2026-12-03) |
| Date | 2026-12-02 |
| Deciders | The owner |
| Ticket | [STA-669](https://linear.app/state-machine/issue/STA-669), accessed 2026-12-02 |

## Context

The write-once stores of the datasets and the control store make each blob visible with a hard
link, so the second writer of a key fails. A Cloud Storage FUSE mount has no hard links. So on
Cloud Run these stores must write through the GCS JSON API, where an upload with
`ifGenerationMatch=0` gives the same guarantee. Both backends implement the same storage traits.

On 2026-12-02 the owner decided that one binary accepts every backend, and only its config differs.
The same binary runs on a local disk, against GCS from a laptop, against a GCS emulator, and on
Cloud Run.

The decision binds every binary that opens a store, the Cloud Run jobs that set the store
variables, and the OpenTofu root that sets their values. A store variable is one of
`ARKAD_STORAGE_ROOT`, `ARKAD_DATASET_ROOT`, and `ARKAD_CONTROL_ROOT`.

## Decision

1. **Each store variable holds one location: a path, or `gs://bucket/prefix`.** The prefix is
   optional. A trailing `/` is dropped.
2. **The scheme of the location picks the backend.** `gs://` means the GCS backend. A value with no
   scheme is a path, and means the filesystem backend. No other variable picks a backend.
3. **A value that is not a path and not a valid `gs://` location fails at startup.** These values
   fail: `gs://` with no bucket, a bucket name with a character other than `a-z`, `0-9`, `.`, `_`,
   and `-`, a prefix with an empty segment such as `a//b`, any other scheme such as `s3://`, and a
   near miss such as `GS://`, `gs:/`, or `gs//`. So none of these typos turns a GCS store into a
   local directory.

## Amendment 1: A Write-Once Store Takes a Bucket With No Prefix

| Field | Value |
| ----- | ----- |
| Status | Accepted by the owner on 2026-12-02 ([STA-670 comment `8201b904`](https://linear.app/state-machine/issue/STA-670#comment-8201b904), accessed 2026-12-02) |
| Date | 2026-12-02 |
| Ticket | [STA-670](https://linear.app/state-machine/issue/STA-670), accessed 2026-12-02 |

**Reason.** `GcsClient` names each object by the key of its blob, at the root of the bucket. It
has no prefix. The workflow `leased-job` reads the lease as `leases/<kind>` at the root of the
bucket of `ARKAD_CONTROL_BUCKET`. So a prefix in `ARKAD_CONTROL_ROOT` puts the lease where the
workflow cannot read it. A path on Cloud Run is a bucket mount, which has no hard links, so a
write-once store fails there.

**Decision.**

1. `ARKAD_DATASET_ROOT` and `ARKAD_CONTROL_ROOT` take a path or `gs://bucket`. A `gs://` value
   with a prefix fails at startup with `UnsupportedPrefix`.
2. When `CLOUD_RUN_JOB` is set, a path in either variable fails at startup with
   `MissingGcsLocation`. An unset or empty variable names its default path, so it fails too.
3. `ARKAD_STORAGE_ROOT` takes a path only. A `gs://` value fails at startup with
   `UnsupportedRawStoreLocation`, because the raw store has no GCS backend.

**Consequences.**

- The jobs `<kind>-plan` and `<kind>-work` of `transform` and `series` must hold `gs://` values
  for the datasets and the control store before an image with this rule runs on Cloud Run.
- The consequence "the current jobs need no change" no longer holds for those two variables.
- A prefix needs a prefix in `GcsClient`, and a matching path for the lease in `leased-job`.
- The rule does not cover binaries other than `transform` and `series`.

## Amendment 2: The Raw Store Takes a Bucket and a Prefix

| Field | Value |
| ----- | ----- |
| Status | Accepted by the owner on 2026-12-03 ([STA-671 comment `37b45514`](https://linear.app/state-machine/issue/STA-671#comment-37b45514), accessed 2026-12-03) |
| Date | 2026-12-03 |
| Ticket | [STA-671](https://linear.app/state-machine/issue/STA-671), accessed 2026-12-03 |

**Reason.** The raw store has a GCS backend, `GcsDocumentRepository`. It names each object by a
prefix and the key of its document. So item 3 of Amendment 1 no longer holds. The raw store keeps
no lease, so no workflow reads an object at the root of its bucket.

**Decision.**

1. `ARKAD_STORAGE_ROOT` takes a path or `gs://bucket/prefix`. The prefix is optional. A `gs://`
   value builds the GCS backend of the raw store, under the prefix.
2. The binaries `backfill`, `daily_filings`, and `transform` read the raw store this way.
3. On Cloud Run, a path in `ARKAD_STORAGE_ROOT` still builds the filesystem backend, on the bucket
   mount. The raw store makes no hard links, so a mount works.

Items 1 and 2 of Amendment 1 stay as they are.

**Consequences.**

- `UnsupportedRawStoreLocation` no longer exists. A `gs://` value in `ARKAD_STORAGE_ROOT` starts
  the run.
- A job can move its raw store from the mount to `gs://<bucket>/<prefix>` by a change of the
  variable alone. The layout is the same on both backends.
- The amendment does not cover `extraction` and `stream_etl`. They run on no job, and take a path
  only.

## Options Considered

Compared on 2026-12-02.

| Option | Variables per store | A wrong mix is possible | Code branches on the environment |
| ------ | ------------------- | ----------------------- | -------------------------------- |
| **A (chosen): one location, the scheme picks** | 1 | No. A mistyped scheme fails at startup | No |
| B: a root path and a bucket per store, as `ARKAD_CONTROL_BUCKET` | 2 | Yes: both set, or a bucket without a prefix | No |
| C: one backend switch for all stores, plus a root per store | 1 per store, plus 1 | Yes: a `gs` switch with a path root | No |
| D: one binary per backend, picked at build time | 1 | No | Yes, through the image |

- A names the store in one value, which a person can copy into `gcloud storage ls`. Each store
  picks its backend alone, so the raw store can stay on a mount while silver moves to GCS.
- B doubles the variables, and needs a rule for each mix of the two.
- C moves every store at once, so the raw store and silver cannot move apart.
- D breaks the decision of the owner: one binary for every backend.

## Consequences

- A store variable that holds a path keeps its meaning, so a local run and the current jobs need no
  change.
- A `gs://` location runs against GCS, or against an emulator such as `fake-gcs-server`. The
  emulator answers 412 to a second upload with `ifGenerationMatch=0`, so a run against it checks
  that the first writer wins.
- The decision does not cover the access token or the base URL of the GCS client. Neither picks a
  backend.
- A path that contains `://`, or starts with `gs:` or `gs/` in any letter case, cannot name a local
  store.
- `ARKAD_CONTROL_BUCKET` names the bucket of the lease for the workflow `leased-job`.

## Open Questions

- When does the raw store move to `gs://`? Its GCS backend answers it.
- The decision reopens if a store needs a backend other than the filesystem and GCS.

## Sources

- The owner's decision of 2026-12-02 and the FUSE limit on hard links, quoted in
  [STA-669](https://linear.app/state-machine/issue/STA-669), accessed 2026-12-02.
- `fakestorage/preconditions.go`, `ConditionsMet`, and `fakestorage/json_response.go`,
  `errToJsonResponse`, of `fsouza/fake-gcs-server` at commit `3c29d20`
  ([fake-gcs-server](https://github.com/fsouza/fake-gcs-server/tree/3c29d20789f6475f65d2554ad6898c4afd7124bb),
  accessed 2026-12-02): a generation condition that does not match the generation of the
  existing object returns `PreConditionFailed`, which maps to HTTP 412. `simpleUpload`,
  `multipartUpload`, and the resumable upload pass the conditions.

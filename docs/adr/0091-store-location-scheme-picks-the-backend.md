# ADR 0091: One Location per Store, and the Scheme Picks the Backend

| Field | Value |
| ----- | ----- |
| Status | Proposed. The owner confirms |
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
   optional. `gs://` with no bucket fails at startup.
2. **The scheme of the location picks the backend.** `gs://` means the GCS backend. Any other value
   is a path, and means the filesystem backend. No other variable picks a backend.

## Options Considered

Compared on 2026-12-02.

| Option | Variables per store | A wrong mix is possible | Code branches on the environment |
| ------ | ------------------- | ----------------------- | -------------------------------- |
| **A (chosen): one location, the scheme picks** | 1 | No | No |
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
- The decision does not cover other schemes, such as `s3://` or `file://`. A value with such a
  prefix is a path.
- `ARKAD_CONTROL_BUCKET` still names the bucket of the lease for the workflow `leased-job`.

## Open Questions

- The raw store moves to `gs://` when its GCS backend exists. Each binary reads the location of a
  store only once the code of that binary builds the store from it.

## Sources

- The owner's decision of 2026-12-02 and the FUSE limit on hard links, quoted in
  [STA-669](https://linear.app/state-machine/issue/STA-669), accessed 2026-12-02.
- `fakestorage/preconditions.go`, `ConditionsMet`, and `fakestorage/json_response.go`,
  `errToJsonResponse`, of `fsouza/fake-gcs-server` at commit `3c29d20`
  ([fake-gcs-server](https://github.com/fsouza/fake-gcs-server/tree/3c29d20789f6475f65d2554ad6898c4afd7124bb),
  accessed 2026-12-02): a generation condition that does not match the generation of the
  existing object returns `PreConditionFailed`, which maps to HTTP 412. `simpleUpload`,
  `multipartUpload`, and the resumable upload pass the conditions.

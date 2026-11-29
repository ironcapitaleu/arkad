# ADR 0066: The Unit Key of a Release Unit

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project owner on 2026-11-29 ([STA-484 comment `86b2bb29`](https://linear.app/state-machine/issue/STA-484#comment-86b2bb29), accessed 2026-11-29) |
| Date | 2026-11-29 |
| Deciders | The project owner |
| Ticket | [STA-484](https://linear.app/state-machine/issue/STA-484), accessed 2026-11-29 |

## Context

The dataset `taxonomy_elements` has one unit per taxonomy release, with the unit kind `release`.
A release ID has the form `<family>/<year>`, for example `us-gaap/2026`.

The silver writer puts each part of a unit at
`<dataset>/unit_key=<unit_key>/<digest16>-v<version>/<execution_id>-<attempt>/part-<n>.parquet`.
So the unit key is one folder name. `write_part` rejects a unit key that holds `/` with
`InvalidUnitKey`, because a `/` adds a folder level and breaks the path. A first write of the
`us-gaap/2026` unit with the release ID as the key failed with
`InvalidUnitKey { unit_key: "us-gaap/2026" }` (run on 2026-11-29, commit `2c5969e`).

The choice binds every release unit that a job writes, and every reader that finds the unit of a
release in `unit_manifests` by its key, such as the gold load.

## Decision

1. **The unit key of a release unit is the release ID with each `/` replaced by `-`.** The unit of
   `us-gaap/2026` has the key `us-gaap-2026`. `sec::datasets::release_unit_key` computes it, and a
   reader maps a release ID to the key with the same function.
2. **The rule of `write_part` stays.** A unit key holds no `/`.

## Options Considered

| Option | Change to the writer | Key in `unit_manifests` | Folder name |
| ------ | -------------------- | ----------------------- | ----------- |
| **A (chosen)** | None | `us-gaap-2026` | `unit_key=us-gaap-2026` |
| B. Percent-encode the folder name | `write_part` encodes, and its guard test changes | `us-gaap/2026` | `unit_key=us-gaap%2F2026` |

- A changes no shared code. Each folder name stays readable as it is.
- B keeps the release ID as the key, but changes the path rule of every dataset for one dataset.
  A reader of the files by path must decode each folder name.

## Consequences

- The `release_id` column holds `us-gaap/2026`, and the key holds `us-gaap-2026`. A reader that
  joins the two uses `release_unit_key`.
- A family name holds no `-` today (`us-gaap`, `srt`, `dei`, `ifrs-full`). A family with `-`
  maps to a key that a reader cannot split back on the first `-`. No reader splits the key, so the
  mapping is one way.
- A change of the rule moves each release unit to a new key and a new folder. The old units stay
  current under their old key until a person removes them.

## Open Questions

- If the GCS backend or a table format needs another encoding of the folder names, the decision
  opens again.

## Sources

- `sec/src/lib/datasets/part_writer/mod.rs` at commit `2c5969e`: the check `unit_key.contains('/')`
  and `InvalidUnitKey`.
- The failed write of 2026-11-29, as named in "Context".

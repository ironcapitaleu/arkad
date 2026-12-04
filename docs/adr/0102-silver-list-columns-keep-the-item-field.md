# ADR 0102: Silver List Columns Keep the Field `item`

| Field | Value |
| ----- | ----- |
| Status | Accepted by the owner on 2026-12-04 ([STA-687 comment `009b0071`](https://linear.app/state-machine/issue/STA-687#comment-009b0071), accessed 2026-12-04) |
| Date | 2026-12-04 |
| Deciders | The owner of the repository |
| Ticket | [STA-687](https://linear.app/state-machine/issue/STA-687) (accessed 2026-12-04) |

## Context

The silver writer builds each list column with `Field::new_list_field`, so arrow-rs names the
element of the list `item`. The schema snapshots show it, as in
`files: list<item: struct<path: utf8, …>>`.

BigQuery reads the Parquet files of silver through the external tables of `deploy/tofu/bigquery.tf`.
With list inference on, BigQuery keeps the name `item` as a field of each element. A query then
reads `file.item.path`, not `file.path`. A schema without the level `item` reads every value in the
list as NULL.

The shape binds every reader of silver in BigQuery: the views of `deploy/tofu/`, the queries of
agents, and later consumers. A change of the writer changes the stored files, so a reversal costs
a new schema version and a rewrite of silver.

## Decision

1. **The writer keeps the name `item` for the element of a list.** The schema files of
   `deploy/tofu/bigquery/` hold, for each list column, a `RECORD` with one field `item`.
2. **A query reads a list column through `item`.** An example is
   `SELECT file.item.path FROM silver.unit_manifests, UNNEST(files) AS file`.

## Options Considered

Measured on 2026-12-04 in dev, on the files of the STA-686 runs, as `arkad-dev-agent`.

| Option | Change to the stored files | Query shape | Checked in dev |
| ------ | -------------------------- | ----------- | -------------- |
| **A (chosen): keep `item`** | None | `file.item.path` | Yes: 106,453 `filings` rows in the manifests of the current units, 106,453 through the view filter |
| B: the writer names the element `element` | New schema version, rewrite of silver | `file.path`, if BigQuery drops the level | No: a test needs a write to the bucket |
| C: the views rebuild each list without `item` | None | `file.path` in the views, `file.item.path` in the tables | No |

- A works on the files that exist today, and needs no rewrite.
- B rests on a guess: the Parquet format names the element `element`, but no query has shown that
  BigQuery then drops the level. It also needs a schema version and a rewrite of every unit.
- C adds an expression per list column to each view, and the external tables keep `item`. A reader
  then meets two shapes for one column.

## Consequences

- Every query of a list column names `item`.
- The test `should_hold_one_field_named_item_for_every_list_column` of
  `deploy/tofu/tests/bigquery.tftest.hcl` fails if a list column of a schema file lacks the field.
- A new list column in a schema snapshot needs the same field in its schema file.

## Open Questions

- If a later schema version renames the element, this decision reopens. A query in dev then shows
  whether BigQuery drops the level for `element`.

## Sources

- `sec/src/lib/datasets/implementations/unit_manifest_row/mod.rs` and `schema_v1.txt` at commit
  `47803c3d`: the writer and the list shape.
- `bq query` in dev on 2026-12-04: `TO_JSON_STRING(files)` of `unit_manifests_all_units` with the
  schema without `item` returned `[{"path":null,"bytes":null,"crc32c":null,"row_count":null}]`.
- `bq query` in dev on 2026-12-04 with temporary external tables and the schema with `item`: 106,453
  rows, as in the table above.
- ([Parquet logical types, "Lists"](https://github.com/apache/parquet-format/blob/master/LogicalTypes.md#lists), accessed 2026-12-04)

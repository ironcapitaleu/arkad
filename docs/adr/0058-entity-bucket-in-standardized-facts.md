# ADR 0058: An `entity_bucket` Column in `standardized_facts`

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project owner on 2026-11-28 ([STA-555 comment `d2d49743`](https://linear.app/state-machine/issue/STA-555#comment-d2d49743), accessed 2026-11-28) |
| Date | 2026-11-28 |
| Deciders | The project owner |
| Ticket | [STA-555](https://linear.app/state-machine/issue/STA-555), accessed 2026-11-28 |

## Context

A series task owns a set of entity buckets. `entity_bucket` is `xxh3_64` over the entity, modulo
64. The state `ReadSeriesInputs` reads the candidates and the current series rows of the entities
of its buckets.

`candidates` has an `entity_bucket` column, and each bucket starts a new row group. The reader
filter `RowFilter::EntityBuckets` skips each row group whose minimum and maximum `entity_bucket`
hold no bucket of the task. The filter reads the column `entity_bucket`, so it works only on a
dataset that has the column.

The column list of `standardized_facts` in the design had no `entity_bucket` and no row group key.
So each task would read every series part whole and drop the rows of the other entities.

The schema of a stored dataset changes only with a new `SCHEMA_VERSION`, and a reader keeps the
schema of every stored version. So a column added later costs a second schema version.

## Decision

1. **`standardized_facts` has an `entity_bucket` column of type `uint8`.** It sits after
   `computed_at`, before the run columns, as in `candidates`.
2. **`entity_bucket` is the row group key of a `standardized_facts` part.** A part sorts by the
   bucket, then by the row key, and starts a new row group at each change of the bucket.
3. **The row type computes the bucket from the entity.** `StandardizedFactRow` holds no bucket
   field. A read rejects a row whose bucket differs from the bucket of its entity.

## Options Considered

Not measured. The size of the series output is the estimate of the design, about 0.3 GB for a
base.

| Option | Read of one task of a base run | Schema |
| ------ | ------------------------------ | ------ |
| **A (chosen): `entity_bucket` column, row group key** | The row groups of its buckets, about 1/64 of the parts with 64 tasks | One more column. The reader filter works as it does for `candidates` |
| B: no row group key, sort by entity | Every part whole, about 0.3 GB per task and about 19 GB over 64 tasks (estimate) | The design columns. A later change needs schema version 2 |

- A reuses the filter and the row group rule of `candidates`, so the reader needs no new code.
- B reads every series row once per task. A later move to A costs a second schema version.

## Consequences

- `ReadSeriesInputs` can read the current series rows with `RowFilter::EntityBuckets`.
- Each row holds one more byte before compression. All rows of a row group hold one bucket, so
  Parquet encodes the column as one run per row group.
- The bucket enters the byte form of the row, so `content_digest` covers it, as for `candidates`.
- `taxonomy_elements` and `findings` keep no bucket. The bucket of `findings` stays an open point
  of the design.

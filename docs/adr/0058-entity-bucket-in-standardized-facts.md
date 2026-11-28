# ADR 0058: An `entity_bucket` Column in `standardized_facts`

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project owner on 2026-11-28 ([STA-555 comment `d2d49743`](https://linear.app/state-machine/issue/STA-555#comment-d2d49743), accessed 2026-11-28), and confirmed with the consequence on stored format on 2026-11-28 ([STA-555 comment `b7d37610`](https://linear.app/state-machine/issue/STA-555#comment-b7d37610), accessed 2026-11-28) |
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

Not measured. No series output exists yet, so the size of a base and the time of a read are
unknown. The table compares what each task of a base run of `n` tasks reads.

| Option | Read of one task of a base run | Schema |
| ------ | ------------------------------ | ------ |
| **A (chosen): `entity_bucket` column, row group key** | The footer of every part, then only the row groups of its buckets: about `1/n` of the rows | One more column. The reader filter works as it does for `candidates` |
| B: no row group key, sort by entity | Every part whole: all rows, so a base run reads the series output `n` times | The design columns. A later change needs schema version 2 |

- A reuses the filter and the row group rule of `candidates`, so the reader needs no new code.
- B reads every series row once per task. A later move to A costs a second schema version.

## Consequences

- `ReadSeriesInputs` can read the current series rows with `RowFilter::EntityBuckets`.
- Each row holds one more byte before compression. All rows of a row group hold one bucket, so
  Parquet encodes the column as one run per row group.
- The bucket enters the byte form of the row, so `content_digest` covers it, as for `candidates`.
- The hash and the count of `entity_bucket` become part of the stored format of
  `standardized_facts`. The dataset keeps every series run. A read of any schema version rejects a
  row whose bucket differs from the bucket of its entity, and the reader filter picks row groups by
  the stored bucket. So a change of the hash or of the count of 64 needs a rewrite of every stored
  part.
- `taxonomy_elements` keeps no bucket.

## Open Questions

- The size of the series output and the time of a series read. The first base run measures both.
- Whether `findings` gets an `entity_bucket` column too. The project owner decides.

## Sources

- `RowFilter::EntityBuckets` in `sec/src/lib/datasets/unit_reader/row_filter.rs` at commit
  `564b18c`: it skips a row group by the minimum and maximum of the column `entity_bucket`.
- `entity_bucket` and `ENTITY_BUCKET_COUNT` in `sec/src/lib/shared/entity_bucket/mod.rs` at commit
  `564b18c`: `xxh3_64` with seed 0 over the entity, modulo 64.
- `CandidateRow` in `sec/src/lib/datasets/implementations/candidate_row/mod.rs` at commit
  `564b18c`: the `entity_bucket` column and the row group key of `candidates`.

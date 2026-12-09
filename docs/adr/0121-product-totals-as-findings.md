# ADR 0121: Silver Stores Product Totals as Findings

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project lead on 2026-12-09 ([STA-823 comment `7b060a9f`](https://linear.app/state-machine/issue/STA-823#comment-7b060a9f), accessed 2026-12-09) |
| Date | 2026-12-09 |
| Deciders | The project lead |
| Ticket | [STA-823](https://linear.app/state-machine/issue/STA-823), accessed 2026-12-09 |

## Context

[ADR 0120](0120-product-totals-by-their-values.md) gives the rule that marks a product value of a
filing as a total or a part. Gold shows the product values without the totals (STA-824), so
silver must store the mark, and gold must read it without naming a product member.

**Product value**: a `Revenue` or other standard concept value with exactly one member on an axis
of kind `Product`, such as `ProductOrService` = `IPhone`.

**Product total**: a product value that the rule of ADR 0120 marks as a total.

The rule needs every candidate of one filing. The series step reads the `candidates` of each filing
of an entity before it standardizes the entity. It can then run the rule with no replay of the
transform.

## Decision

1. **The series step writes one `ProductTotal` row of `findings` per product total.** The row holds
   the entity, the standard concept, the period, the unit, the dimensions, and the filing of the
   value. A part gets no row.
2. **The state `StandardizeSeries` runs the rule** on the candidates of each entity, after
   `standardize_series`. It takes the registry from the context of the series task: the `us-gaap`
   plug-in and its segment axes.
3. **`TRANSFORM_VERSION` goes to 4,** because the series step writes other rows for the same
   input. So the next series run is a base run, and it writes the `ProductTotal` rows of every
   entity.

## Options Considered

Checked on 2026-12-09 on commit `468c204e` of `main`.

| Option | Schema change | Delta logic | Gold reads |
| ------ | ------------- | ----------- | ---------- |
| **A (chosen): a finding kind `ProductTotal`** | None: `findings` already holds the kind, entity, concepts, periods, unit, dimensions, and filing | The existing compare of `findings` | The open `ProductTotal` rows |
| B: a column `product_level` of `standardized_facts` | Schema version 2 of `standardized_facts` | The existing compare of `standardized_facts` | The column |
| C: a new dataset `product_levels` | A new dataset, row type, OpenTofu table, and view | New code | The new view |

- A needs no schema change and no new compare. A finding is a fact about the data that a step
  reports without failing the run, and a product total is such a fact.
- B is the first schema change of `standardized_facts`: its only schema file is
  `schema_v1.txt`. The reader must accept the units of version 1, and the external table of
  BigQuery must read Parquet files without the column. The BigQuery documentation does not settle
  this for an external table with a fixed schema.
- C repeats what `findings` already does.

## Consequences

- The next series run after the deploy is a base run of 64 tasks. Any change of
  `TRANSFORM_VERSION` gives one.
- A `ProductTotal` row follows the rules of a series finding: it opens with a `new` row and closes
  with a `resolved` row. A reader takes the open rows.
- Gold joins the open `ProductTotal` rows to the product values on the entity, the concept, the
  period, the unit, the dimensions, and the filing. A standardized value of another filing than the
  row keeps its place.
- A group of more than 16 members gets no row, as ADR 0120 says, so gold shows all its members.
- The decision does not cover how gold shows the values. STA-824 decides it.

## Open Questions

- How many `ProductTotal` rows the base run writes, how often a part matches a set by chance, and
  how many groups have more than 16 members. The base run after the deploy gives the counts. A
  query of `findings` counts the rows. A rate that hides real products reopens ADR 0120.

## Sources

- `sec/src/lib/datasets/implementations/finding_row/schema_v1.txt` and
  `sec/src/lib/datasets/implementations/standardized_fact_row/schema_v1.txt` at commit `468c204e`
  ([sec/src/lib/datasets/implementations](https://github.com/ironcapitaleu/arkad/tree/468c204e/sec/src/lib/datasets/implementations),
  accessed 2026-12-09): the columns of both datasets, and the one schema version of each.
- `sec/src/lib/shared/transform_version/mod.rs` at commit `468c204e`: `TRANSFORM_VERSION` 3, and
  the rule that a change of the rows of a fixed input adds 1.
- [Specify default column values](https://cloud.google.com/bigquery/docs/default-values) and
  [REST Resource: tables](https://cloud.google.com/bigquery/docs/reference/rest/v2/tables), both
  accessed 2026-12-09: the BigQuery pages that leave open how an external Parquet table reads a
  file without a column of its schema.
- The choice of the project lead of 2026-12-09, a form answer in the session of
  [STA-823](https://linear.app/state-machine/issue/STA-823), accessed 2026-12-09.

# ADR 0101: Unit and Dimensions in the Key of a Finding

| Field | Value |
| ----- | ----- |
| Status | Accepted by the owner on 2026-12-03 ([STA-660 comment `7c23f6cf`](https://linear.app/state-machine/issue/STA-660#comment-7c23f6cf), accessed 2026-12-03). Amendment 1 accepted by the owner on 2026-12-04 in the session chat, recorded in the PR ([#842](https://github.com/ironcapitaleu/arkad/pull/842), accessed 2026-12-04) |
| Date | 2026-12-03 |
| Deciders | The owner |
| Ticket | [STA-660](https://linear.app/state-machine/issue/STA-660), accessed 2026-12-03 |

## Context

A row of the dataset `findings` has a key: `kind`, the entity, `concepts`, `periods`, `filing_id`,
and `subject`. The series step compares the new rows of a run with the current rows by this key.
`compare_series` fails the task with `DuplicateRowKey` if two new rows share a key.

Most kinds of finding are about values, and a value has a unit and dimensions. `Gap`, `Overlap`,
`Restatement`, and the check findings, such as `RollUpMismatch`, carry both. `Conflict` and
`SuspiciousPeriod` carry the value key of a fact, which holds both too. The key of a finding holds
neither. So two findings of one kind, concept, and period that differ only in unit or dimensions
share a key. Examples: a `Gap` of `Assets` for the whole entity and one for a segment, or a `Gap`
of `Revenue` in USD and one in CNY.

The first base series run in development hit this case. Execution `series-work-hq6nx` of
`silver-backfill` ran 64 tasks, and 29 failed with `DuplicateRowKey` on `Gap`, `RollUpMismatch`,
and `Conflict` rows.

The choice binds the schema of `findings`, its digest, and the BigQuery table of `findings`.

## Decision

1. **`findings` has two more columns, `unit` and `dimensions`.** `unit` is `utf8` and nullable.
   `dimensions` is `list<struct<axis: utf8, member: utf8>>`, the type of `dimensions` in
   `standardized_facts`. They follow `periods`.
2. **Both columns are part of the key of a finding.** The key is `kind`, the entity, `concepts`,
   `periods`, `unit`, `dimensions`, `filing_id`, and `subject`. A null `unit` matches a null `unit`.
3. **Each kind whose finding has values sets both columns from its values.** These are `Conflict`,
   `Gap`, `Overlap`, `Restatement`, `SuspiciousPeriod`, `RollUpMismatch`, `NegativeOther`,
   `MixedStarts`, `MixedScopes`, `RollForwardMismatch`, and `SumMismatch`. The other kinds have a
   null `unit` and empty `dimensions`.

## Amendment 1: The Name of the Check in the Key of a Check Finding

Date: 2026-12-04. Ticket: [STA-686](https://linear.app/state-machine/issue/STA-686), accessed
2026-12-04.

### Reason

Execution `series-work-tmcj4` of `silver-backfill` on 2026-12-04 failed all 64 tasks with
`DuplicateRowKey`, each on `MixedStarts` rows. For example, two rows of entity `0000712771`, period end 2020-06-30, 1 quarter, `USD`, and no
dimensions had the concepts `NetIncome` and `ShareBasedCompensation`. The groups
`operating-cash-flow` and `net-change-in-cash` both count these two concepts, so each flags
`MixedStarts`. The two rows differ only in `reason`, the name of the group.

### Decision

1. **The key of a check finding also holds `reason`.** The kinds are `RollUpMismatch`,
   `NegativeOther`, `MixedStarts`, `MixedScopes`, `RollForwardMismatch`, and `SumMismatch`. Their
   `reason` is the name of the check, and it never changes for one finding.
2. **The key of every other kind holds no `reason`.** A new `reason` of such a finding, such as
   `FiscalYearChange` for a `Gap`, is a `changed` row of the same key.

### Consequences

- The schema of `findings` and the digest of a row stay the same. Only the key changes.
- The key is computed from the columns at read time, so the rows of earlier runs need no rewrite.

## Options Considered

| Option | Two findings that differ only in unit or dimensions | A query by unit or segment | Change |
| ------ | --------------------------------------------------- | -------------------------- | ------ |
| **A (chosen): two new columns** | Two rows | A plain column, the same as in `standardized_facts` | Schema, key, digest, BigQuery table |
| B: unit and dimensions as text in `subject` | Two rows | Parses the text of `subject` | Key text only |
| C: keep one row per key | One row. The other findings are lost | Not possible | `compare_series` only |

- A keeps one meaning per column and matches the columns of `standardized_facts`.
- B gives `subject` a second meaning for the series kinds, and a reader must parse it.
- C drops findings that a check of gold needs, such as a gap of a segment.

## Consequences

- The schema of `findings` keeps version 1, because no release exists yet
  ([ADR 0033](0033-byte-form-of-content-digest.md), Amendment 2). A `findings` file written before
  this change does not read with the new schema. Delete such files in development before the next
  series run.
- Each row with a unit or dimensions gets other digest bytes.
- The BigQuery table of `findings` lists the two columns.
- `MissingRequired` and `MissingReport` stay without a unit: `MissingRequired` is about a value
  without dimensions in any unit, and `MissingReport` is about a report.

## Open Questions

- None.

## Sources

- `gcloud logging read` for execution `series-work-hq6nx` of job `series-work` in
  `arkad-dev-516509`, 2026-12-03: `[FailedSeriesCompare] … Caused by: [DuplicateRowKey] Two new
  rows have the row key '…'` with the kinds `Gap`, `RollUpMismatch`, and `Conflict`.
- `gcloud workflows executions describe b7639881-9f04-4a87-8b11-92b6d8e7ede0 --workflow
  silver-backfill` on 2026-12-03: "Total of 29 tasks failed" of 64.
- The choice of the owner in the session of 2026-12-03: "New columns".
- [ADR 0033](0033-byte-form-of-content-digest.md), accepted, Amendment 2.
- `gcloud logging read` for execution `series-work-tmcj4` of job `series-work` in
  `arkad-dev-516509`, 2026-12-04: 128 `[DuplicateRowKey]` errors, each on a `MixedStarts` row key.

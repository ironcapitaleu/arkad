# ADR 0131: Round a Value With More Than 10 Digits After the Point

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project owner on 2026-12-17 ([STA-756 comment `cde285fb`](https://linear.app/state-machine/issue/STA-756#comment-cde285fb), accessed 2026-12-17) |
| Date | 2026-12-17 |
| Deciders | The project owner |
| Ticket | [STA-756](https://linear.app/state-machine/issue/STA-756), accessed 2026-12-17 |

## Context

Every decimal column of silver is `decimal128(38, 10)`: 10 digits after the point, and 28 before
it. Examples are `value_numeric` of `as_is_facts` and `value` of `candidates`. An instance can tag
a value with more digits after the point, for example `0.0833333333333333` or `4.081632653E-7`.

The row build checks the Arrow form of each dataset of a filing. A value that does not fit its
column fails the build with `UnexpectedColumnValue`. The filing machine then rejects the filing,
and the unit writes no row of it (ADR 0042, decision 1 and 2). So one ratio or one per-share value
removes every fact of a 10-Q or a 10-K.

A Notes file rounds each value to 4 digits after the point, so only the instance path meets such a
value. The choice binds the row build of the transform, the rows of `as_is_facts` and
`candidates`, and the readers of `findings`.

## Decision

1. **The row build rounds a numeric value with more than 10 digits after the point to 10 digits.**
   It rounds half to even. The fact and its filing stay. Silver stores the rounded value. A value
   whose digits after the 10th are all zeros is not rounded, because it fits the column.
2. **Each rounded as-is fact gives one `findings` row of the kind `RoundedValue`, with
   `step = filing`.** The row names the filing, the as-is concept, the period, the unit, and the
   dimensions of the value key. `subject` holds the filed value. Two copies of one value key with
   one filed value give one row.
3. **The row build also rounds the value of a candidate.** A candidate takes its value from an
   as-is fact, so the `RoundedValue` row of that fact names the rounding. A candidate gives no
   row of its own.
4. **A value with more than 28 digits before the point still fails the filing.** Rounding cannot
   make it fit.

## Options Considered

Measured on 2026-12-04 in the v3 daily run of dev ([STA-688](https://linear.app/state-machine/issue/STA-688), accessed 2026-12-17).

| Option | Filing stays | Value in silver | Schema change |
| ------ | ------------ | --------------- | ------------- |
| **A (chosen): round to 10 digits, add a finding** | Yes | Rounded, at most 0.5 × 10^-10 off | None |
| B: drop the value as an `UnmappedRow` finding | Yes | Missing | None |
| C: widen the scale | Yes | Exact up to the new scale | Every decimal column and every BigQuery schema |

- In that run, 9 of 5,107 instance filings failed on this rule. Each lost every row.
- A keeps the value. The lost digits lie below the 10th place, and no statement line uses them.
- B removes a value that a reader can use, for example a ratio of the cover page.
- C changes every dataset and every BigQuery table. A wider scale also leaves fewer digits before
  the point in 38 digits. A longer value can still come.

## Consequences

- An instance filing with such a value writes all its rows to `as_is_facts`, `candidates`, and the
  other datasets.
- The stored value differs from the filed value below the 10th place. The `RoundedValue` row holds
  the filed value.
- A filing written before this change and rejected for this rule reaches silver only after its
  unit runs again.
- A reversal costs a rewrite of the units with rounded values.
- Not covered: a value with more than 28 digits before the point. It still rejects the filing.

## Open Questions

- None. If a measured value ever needs more than 10 digits after the point, reopen the decision
  and compare option C.

## Sources

- ADR 0042, "A Rejected Filing Leaves Its Unit, and Too Many Fail the Unit", accepted on
  2026-11-27.
- `sec/src/lib/datasets/constants.rs` at commit `a3d51dd`: `DECIMAL_PRECISION` 38,
  `DECIMAL_SCALE` 10.
- [STA-756](https://linear.app/state-machine/issue/STA-756), accessed 2026-12-17: the 9 rejected
  filings of 2026-12-04, and the 4 digits after the point of `num.tsv`.

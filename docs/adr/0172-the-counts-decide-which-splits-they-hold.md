# ADR 0172: The Counts Decide Which Splits They Hold

| Field | Value |
| ----- | ----- |
| Date | 2026-12-25 |
| Decided by | The agent of STA-970 |
| Ticket | [STA-970](https://linear.app/state-machine/issue/STA-970), accessed 2026-12-25 |

## Context

`gold.shares` holds one count of shares outstanding per company and date, on the basis of the latest split.
`gold.split_events` holds one row per split, with the first filing that shows the new shares as far as gold can tell.
The query multiplied a count with each split whose filing came later. Two facts break this:

- A company can file counts that hold a split before the filing that shows it. Transit Pro Tech filed
  20,418,500 shares for 2025-06-30, and gold showed 408,370,000.
- A filing after a split can give the count from before it again. DSS filed 7,066,772 shares for
  2023-12-31 five times, then 140,264,240 three times. Gold showed 140,264,240.

This ADR binds `shares`, and each later table that adjusts a count of shares for splits.

## Assumptions

- A split changes the count of shares by its ratio. If the counts of neighboring dates do not change, they have
  the same basis.
- After a split, a company restates the average shares of the periods that it shows again (ADR 0148).
- A company rarely sells or cancels shares by the ratio of its split at the time of the split.

## Decision

1. **A count holds a later split if the counts lead to the split without a change.** Gold starts at the newest total
   of the filing of the split and goes back date by date. It stops at the first change of a quarter of the split or
   more, on a log scale. The counts after it get no factor.
2. **The average shares decide first.** If the average of one of these dates is restated by the ratio, the counts do
   not hold the split. The last change can be a restated total, with a next total that follows the total from
   before the split. Then the counts do not hold the split either. One exception: the first filing since the split
   that gives an average of one of these dates repeats it.
3. **A count does not hold an older split if it repeats a total from before it.** Either an earlier filing from before the
   split has the same total, or a filing since the split has the total times the ratio. The count gets the factor only if
   this brings it closer to the last count before it that repeats no such total.
4. **The rule changes no split event.** `split_events` and the per-share values stay as they are.

## Options Considered

Measured on 2026-12-25 on the gold build `dc8c6b34`, for the 2,907 companies with a split. A jump is a change
between two balance sheet dates up to 400 days apart, within 10% of a split ratio of the company on a log scale. A
jump that gold makes is one where the filed totals change by less than a quarter of it.

| Option | Jumps | Jumps that gold makes | Companies with such a jump |
| ------ | ----- | --------------------- | -------------------------- |
| Filing date alone | 512 | 130 | 106 |
| **Decision (chosen)** | 410 | 61 | 55 |
| Decision, but a restated total also says that the counts do not hold the split | 421 | 78 | 68 |
| Move the split to the filing where the newest total changes | 470 | 102 | 84 |

- The decision changes 386 dates of 162 companies. It adds 81 dates that gold dropped before, and drops 14.
- The changes between the dates get smaller for 68 companies and larger for 8, by 0.25 or more on a log scale.
- The option with the restated totals keeps wrong counts for Ryder and Omnicell. A company often restates an old
  total in the same filing in which gold sees the split, although the counts between them hold the split.
- To move the split changes the per-share values too. The average shares of a filing can hold the
  split when its counts do not, as for Curis on 2018-08-02.
- A search for the smoothest series over all splits was not built. It chooses values without a reason that a reader can check.

| Company | Date | Before | After |
| ------- | ---- | ------ | ----- |
| Transit Pro Tech | 2025-06-30 | 408,370,000 | 20,418,500 |
| Exceed World | 2017-03-31 | 400,000,000 | 20,000,000 |
| DSS | 2023-12-31 | 140,264,240 | 7,013,212 |
| Ryder | 2014-09-30 | 530,395,950 | 53,039,595 |
| Omnicell | 2016-09-30 | 24,340,667 | 36,511,000 |
| Howmet | 2014-12-31 | 1,216,663,661 | 405,554,554 |
| Intuitive Surgical | 2014-12-31 | No value | 329,400,000 |

## Consequences

- `shares` reads the average shares too. The query reads 0.30 GB instead of 0.17 GB.
- 61 jumps that gold makes stay. Some come from splits that never happened, and some from dates that are no balance
  sheet date. The rule does not find these.
- The changes get larger for 8 companies. For AI Era Corp., only some counts of a series get the factor.
- The first count of a company has no count before it, so part 3 does not change it.
- The per-share values keep the filing date alone. An average that holds a split before its filing still gets the factor.

## Open Questions

- Does a reader see which counts are uncertain? A flag per count in gold and on the company page answers it.

## Sources

- The filed totals and average shares: `gold.mirror_share_totals`, `gold.mirror_average_shares`, and
  `gold.split_events` in dev, build `dc8c6b34`, read on 2026-12-25.
- The restatement of the average shares: [ADR 0148](0148-weighted-average-shares-show-a-split.md).

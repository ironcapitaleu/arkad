# ADR 0136: Share Classes Within 1% of the Total

| Field | Value |
| ----- | ----- |
| Date | 2026-12-21 |
| Decided by | The project lead, in the chat of the STA-848 session. ironcapitaleu/arkad#954 ([PR](https://github.com/ironcapitaleu/arkad/pull/954), accessed 2026-12-21) quotes the question and the answer |
| Ticket | [STA-848](https://linear.app/state-machine/issue/STA-848), accessed 2026-12-21 |

## Context

`gold.shares` gives one total of shares outstanding per company and date, from the latest filing
that reports the date. It also gives the count of each class of stock at the date. A filing often
repeats the total of an earlier date without its classes, as Meta does in each 10-Q. So the
classes of a date come from the latest filing that counts classes at the date, which can be an
earlier filing than the filing of the total.

The two filings can give different totals. A later filing can restate a total by a small amount.
Gold must then choose: show the classes as filed, scale them to the total, or show no classes.
The company file and the Share Classes card of the frontend show the result.

## Assumptions

- A restatement of a total by less than 1% is a correction of the count, not a change in the
  classes. The one restatement measured, Meta at 2018-09-30, is 0.035%. If many restatements fall
  between 0.1% and 1%, the classes of many dates differ from their total in a chart, and the size
  of the tolerance is open again.
- The frontend draws the classes as filed and does not require them to add up to the total.

## Decision

1. **The classes of a date count if the total of their filing, after splits, is within 1% of the
   total of the date.** At a difference of 1% or more, the date has no classes.
2. **The counts stay as filed.** Gold does not scale them to the total. So the classes of a date
   can add up to less than 1% more or less than the total.

## Options Considered

Measured on 2026-12-21 on the gold tables in dev, with `shares.sql` of
ironcapitaleu/arkad#954 ([PR](https://github.com/ironcapitaleu/arkad/pull/954), accessed
2026-12-21), for Meta (CIK 0001326801).

| Option | Meta dates with classes | Counts as filed | Classes add up to the total |
| ------ | ----------------------- | --------------- | --------------------------- |
| **A (chosen): keep within 1%** | 51 of 51 | Yes | Within 1% |
| B: keep on an equal total only | 50 of 51 | Yes | Yes |
| C: scale the classes to the total | 51 of 51 | No | Yes |

- A shows every date of Meta and keeps the filed counts.
- B drops 2018-09-30, where a later filing restates the total from 2873M to 2874M (0.035%).
- C gives counts that no filing reports.

## Consequences

- A chart of the classes can differ from the total by up to 1%. At Meta 2018-09-30 the classes
  add up to 2873M and the total is 2874M.
- If the latest filing with classes is off by 1% or more, the date shows no classes, even if an
  older filing has classes that match the total.

## Sources

- The Meta rows of `gold.mirror_share_totals` in dev for 2018-09-30, read on 2026-12-21:
  filing `0001326801-18-000067` gives 2873000000 with two classes, filing
  `0001326801-19-000069` gives 2874000000 without classes.
- The question in the chat on 2026-12-21: "Is this gap fixable?" The answer to the options, on the
  same day: "Allow a small difference (recommended) ... Go with this".

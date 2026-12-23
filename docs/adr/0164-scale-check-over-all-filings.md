# ADR 0164: The Scale Check Compares a Share Count With All Filings

| Field | Value |
| ----- | ----- |
| Date | 2026-12-23 |
| Decided by | The agent of STA-992 |
| Ticket | [STA-992](https://linear.app/state-machine/issue/STA-992), accessed 2026-12-23 |

## Context

A company can file a share count in a wrong scale, such as in thousands. Gold drops a count that is
500 or more times smaller or larger than the median of the dates within a year. The median ran over
the latest filing for each date.

Zillow Group filed three 10-Qs in 2019 and 2020 with each count 1,000 times too large. One of them is
the latest filing for three dates in a row, so the median was wrong too. Gold showed 190,115,148,000 shares for
2017-12-31. The company has 190,115,148.

The check runs in `shares.sql` and in `split_events.sql`. Both must use one rule.

## Assumptions

- Most filings of a company give a count in the right scale. If most of them do not, the check drops
  the correct counts.

## Decision

1. **The median runs over the counts of all filings for the dates within a year.** A date that three
   filings give counts three times.
2. **The rest stays.** The limit is 500, and an even number of counts gives the mean of the two middle
   values. The check of each class in `split_events.sql` follows the same rule.

## Options Considered

Measured on 2026-12-23 on `gold.mirror_share_totals` and `gold.mirror_average_shares` in dev. A jump is
a change of more than 300 times between two dates in a row.

| Option | Companies with a jump | Jumps | Dates with a count | Zillow Group |
| ------ | --------------------- | ----- | ------------------ | ------------ |
| Latest filing per date | 728 | 1,139 | 321,138 | wrong |
| **A (chosen): all filings** | 693 | 1,071 | 321,087 | right |
| B: all filings, the lower middle value | 712 | 1,102 | 321,056 | right |
| C: latest filing per date, the lower middle value | 773 | 1,197 | 321,108 | right |
| D: the average shares that the company files | 611 | 996 | 317,377 | right |
| E: the counts and the average shares of all filings | 609 | 954 | 319,779 | right |

- Options B and C drop the first real count of a new company that had 100 or 1,000 shares before.
- Options D and E have fewer jumps, but they drop correct counts. Many companies file the average in
  thousands next to a correct count. Option E drops or replaces the count of 1,311 dates of 293
  companies that is about 1,000 times larger than its median.

### Cover Page Counts

The cover page of a filing gives the share count near the filing date. It is a second source for the
scale. This test covers the 4,603 dates on which the rules of the table above differ or drop a count,
and which have a cover page count up to 200 days later. A count is right if it lies within a factor of
30 of the cover page count.

| Option | Right | Wrong | No count |
| ------ | ----- | ----- | -------- |
| Latest filing per date | 3,492 | 837 | 274 |
| **A (chosen)** | 3,630 | 648 | 325 |
| C | 3,370 | 893 | 340 |
| D | 667 | 316 | 3,620 |
| E, with the mean of the two middle values | 2,904 | 301 | 1,398 |

Option A corrects 300 dates and loses 162 correct ones. It drops 75 more wrong counts.

## Consequences

- Zillow Group shows the right count for 2017-12-31 and 2018-03-31. It shows none for 2018-06-30 and
  2018-09-30, because each filing for these dates has the wrong scale.
- The rule loses correct counts too. The table "Cover Page Counts" holds the numbers. A date is lost if
  most filings near it have a wrong scale, or if they come from before large reverse splits.
- In a test of `split_events` on the same data, 6 splits are new and 5 are gone. 5 more move to
  another date. Of the 5, the splits of QDM International (10 for 1) and REAC Group (1 for 10) look
  real. The one of Elbit Vision Systems (100 for 1) is wrong. The ones of Mind Solutions and iPower are
  not clear.
- 693 companies still show a jump. Some are real, such as a new company. Others have a wrong scale in
  most filings.

## Open Questions

- The cover page count can be the reference of the check. Silver does not hold it.
  [STA-993](https://linear.app/state-machine/issue/STA-993), accessed 2026-12-23, covers this option.
- The net income divided by the earnings per share gives the scale of the average shares. This can make
  the average a safe reference. No one has measured it.

## Sources

- Zillow Group, CIK 1617640, filings `0001617640-19-000023`, `0001617640-19-000038`, and
  `0001617640-20-000054`.
- `gold.mirror_share_totals`, `gold.mirror_average_shares`, and `gold.mirror_filings` in dev, on
  2026-12-23.
- The cover page counts: `dei:EntityCommonStockSharesOutstanding` in the file `companyfacts.zip` of the
  SEC ([EDGAR Application Programming Interfaces](https://www.sec.gov/search-filings/edgar-application-programming-interfaces),
  accessed 2026-12-23).

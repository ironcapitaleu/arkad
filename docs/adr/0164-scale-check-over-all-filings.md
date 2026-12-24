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

Zillow Group filed three 10-Qs in 2019 and 2020 with each count 1,000 times too large. For
each of three dates in a row, one of them is the latest filing, so the median was wrong too. Gold
showed 190,115,148,000 shares for 2017-12-31. The company has 190,115,148.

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
a change of more than 300 times between two dates in a row. Option E takes the lower middle value here.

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
scale. This test covers the 4,648 dates on which the rules of the table above differ or drop a count,
and which have a cover page count up to 200 days later. A count is right if it lies within a factor of
30 of the cover page count.

| Option | Right | Wrong | No count |
| ------ | ----- | ----- | -------- |
| Latest filing per date | 3,528 | 841 | 279 |
| **A (chosen)** | 3,666 | 652 | 330 |
| B | 3,591 | 685 | 372 |
| C | 3,406 | 897 | 345 |
| D | 703 | 320 | 3,625 |
| E, with the mean of the two middle values | 2,940 | 305 | 1,403 |

Option A corrects 300 dates and loses 162 correct ones. It drops 75 more wrong counts.

### Counts That Gold Shows

This test runs `shares.sql` with the old and the new rule, each with its own splits. 721 dates of 212
companies change by more than 2%. 631 of them have a cover page count up to 200 days later. Here a count
is right if it lies within a factor of 5 of the cover page count, after the later splits.

| Rule | Right | Wrong | No count |
| ---- | ----- | ----- | -------- |
| Latest filing per date | 305 | 230 | 96 |
| **A (chosen)** | 440 | 66 | 125 |

The rule corrects 237 dates and loses 102 right counts: 79 have no count now, and 23 are wrong. The wrong
ones include dates of large companies:

| Company | Date | Gold shows | Filed later | Counts within a year: wrong, right |
| ------- | ---- | ---------- | ----------- | ---------------------------------- |
| Public Service Enterprise Group | 2019-12-31 | 504 | 504,000,000 | 3, 1 |
| Casey's | 2022-04-30 | 37,111,667,000 | 37,111,667 | 30, 24 |
| Roper Technologies | 2014-12-31 | 100,126 | 100,126,000 | 8, 4 |
| Roper Technologies | 2015-12-31 | 100,870 | 100,900,000 | 5, 3 |

The four dates have one cause. Most counts near the date have a wrong scale, and only later filings
correct it. The old rule read the latest filing for each date, so it kept the right count. For Public
Service Enterprise Group, the old rule had one right and one wrong count. The right one stayed because it
is the larger one.

## Consequences

- Zillow Group shows the right count for 2017-12-31 and 2018-03-31. It shows none for 2018-06-30 and
  2018-09-30, because each filing for these dates has the wrong scale.
- The rule loses correct counts too, and it replaces some of them with wrong ones. "Cover Page Counts" and
  "Counts That Gold Shows" hold the numbers. The check can drop the right count of a date in four cases:
  - Most counts near the date have a wrong scale.
  - Half of the counts near the date are too large.
  - Most counts near the date come from before large reverse splits.
  - The company has a real jump of 500 times or more, such as a new company that had 1,000 shares before.
- In a test of `split_events` on the same data, 7 splits are new and 5 are gone. 5 more move to
  another date. The tables below compare them with the filed counts.
- 693 companies still show a jump. Some are real, such as a new company. Others have a wrong scale in
  most filings.

### New and Lost Splits

| New split | CIK | Ratio | Result |
| --------- | --- | ----- | ------ |
| Tenax Therapeutics | 34956 | 1 for 80 | Looks real |
| Creative Media & Community Trust | 908311 | 1 for 25 | Looks real |
| American Rebel Holdings | 1648087 | 1 for 20 | Looks real |
| CDT Equity | 1896212 | 1 for 8 | Looks real |
| Bollinger Innovations | 1499961 | 1 for 100 | Looks real. Its date is 2025-01-24 |
| Cloudweb | 1619227 | 1 for 100 | Not clear. The cover page keeps the old count |
| Phunware | 1665300 | 20 for 1 | Wrong |

| Lost split | CIK | Ratio | Result |
| ---------- | --- | ----- | ------ |
| QDM International | 1094032 | 10 for 1 | Looks real |
| REAC Group | 1520528 | 1 for 10 | Looks real |
| iPower | 1830072 | 1 for 72 | Looks real |
| Mind Solutions | 1136711 | 1 for 9 | Not clear |
| Elbit Vision Systems | 1011664 | 100 for 1 | Wrong |

| Moved split | CIK | Ratio | Old date | New date |
| ----------- | --- | ----- | -------- | -------- |
| AgEagle Aerial Systems | 8504 | 1 for 50 | 2025-03-31 | 2024-11-19 |
| INVO Fertility | 1417926 | 1 for 40 | 2026-08-14 | 2026-06-02 |
| Bollinger Innovations | 1499961 | 1 for 100 | 2024-08-12 | 2024-01-17 |
| Aptevo Therapeutics | 1671584 | 1 for 18 | 2026-08-14 | 2026-03-26 |
| Stratum Holdings | 1879403 | 1 for 99 | 2026-08-21 | 2026-06-04 |

For four of the five, the balance sheet in the filing of the new date has the new count.

The new date is right for the earnings per share of AgEagle, but not for its share counts. Its 10-Q of
2024-11-19 gives the average shares and the earnings per share after the split. Its balance sheet has the
counts from before the split, and gold does not adjust them. With the old rule, gold showed the right
counts for two dates. With the new rule, it shows these counts, which are 50 times too large:

- 2024-09-30: 17,320,462 shares. This 10-Q is the only filing for the date.
- 2023-12-31: 7,026,297 shares. The check drops the later count of the 10-K of 2025-03-31, 140,521,
  because the splits of 1 for 20 and 1 for 50 put it far below the older counts.

Phunware shows a cost of the rule. Its 10-Q of 2024-05-13 is the second filing after a split of 1 for 50,
and it gives old counts 1,000 times too large. The two factors give a gap of only 20, so the check
accepts the counts. Gold then finds a split of 20 for 1, with three effects:

- Each share count that was filed before this 10-Q is 20 times too large.
- Each value of earnings per share that was filed before it is 20 times too small.
- The company file lists the false split.

Gold shows none of the wrong counts of this 10-Q, because a later filing gives each of these dates again.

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

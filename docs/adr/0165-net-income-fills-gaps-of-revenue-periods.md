# ADR 0165: Net Income Fills the Gaps Between Revenue Periods

| Field | Value |
| ----- | ----- |
| Date | 2026-12-24 |
| Decided by | The agent of STA-998 |
| Ticket | [STA-998](https://linear.app/state-machine/issue/STA-998), accessed 2026-12-24 |

## Context

`statement_periods` holds the period ends of a company: the columns of its statements. The `Revenue`
values set them. `NetIncome` added a period end only after the latest `Revenue` period end. So a period
with a net income and no revenue, between two periods with revenue, had no column.

A **gap** is such a place between two `Revenue` period ends of one company and one block. The gold build
of 2026-12-24 lost 65 quarter columns of 17 companies, because
[ADR 0161](0161-a-weaker-value-gives-way-to-a-filed-total.md) leaves some fourth quarters without a
revenue. 64 of them lie in a gap. Older gaps hid 7,670 more quarter columns.

`NetIncome` can also have a wrong period end, such as 2020-12-30 next to 2020-12-31. Such an end must not
become a column.

## Assumptions

- The shortest quarter spans 12 weeks, 84 days. If a company reports shorter quarters, the rule hides
  them in a gap.
- `NetIncome` exists for almost every period. A period without `Revenue` and without `NetIncome` gets no
  column.

## Decision

1. **A `NetIncome` period end in a gap is a period end of the block.** This holds for quarters and for
   years.
2. **It must lie at least 75 days from the nearest `Revenue` period end on both sides.**
3. **If two such ends lie less than 75 days apart, neither counts.** The query does not decide
   which one is right.
4. **The rule after the latest `Revenue` period end stays**, with its limit of 400 days.

## Amendment 1: Net Income Also Adds Periods Outside the Revenue

Date: 2026-12-27. Decided by: the agent of STA-1140, on the request of the owner
([STA-1140](https://linear.app/state-machine/issue/STA-1140), accessed 2026-12-27).

**Reason.** Decision 4 makes the periods of a company depend on one revenue. If a rule finds the first revenue
of a company, each earlier period leaves the company file. On 2026-12-26, 23 periods of 7 companies left it
with 738 values, such as the two newest quarters of Southwest Gas. L3Harris missed its fiscal year 2025.

**Decision.** This extends decision 4 and answers the open question with yes.

1. A `NetIncome` period end before the first or after the latest `Revenue` period end is a period end of the
   block. Decisions 2 and 3 apply to it.
2. Its `NetIncome` value must span at least 75 days. The value of a new shell company can span less.
3. Decision 4 stays next to this rule, so no existing period is lost.
4. The latest quarter of the screener is the latest one that a `Revenue` value sets. The column `has_revenue`
   of `statement_periods` marks it. So a late `Revenue` still does not empty the TTM values.
   If no `Revenue` sets a quarter, or the latest one lies more than 400 days before the newest quarter, the newest
   quarter counts.
5. A quarter needs no report of its own. A comparative value of a later report is enough. Seaport Entertainment
   has four such quarters. A year still needs an annual report within 7 days of its end.

**Options.** Without item 4 of this amendment, the screener loses 26 values and moves 111 companies to another latest quarter.
A screener that skips each derived `Revenue` moves CECO Environmental back by two quarters.

**Consequences.** Measured on 2026-12-27, with the old and the new SQL, on the gold tables of the build
`0971f019-98d6-4c28-be9b-6398074bd4bd`:

| Rows | Gained | Lost | Changed |
| ---- | ------ | ---- | ------- |
| Quarters | 14,379, of 2,294 companies | 0 | 0 |
| Years | 2,411, of 1,082 companies | 0 | 0 |
| Values of the statement lines | 461,311 | 0 | 0 |
| `net_income_ttm` of the screener | 80 | 0 | 0 |
| `free_cash_flow_ttm` of the screener | 58 | 0 | 0 |
| `free_cash_flow_margin_ttm` of the screener | 2 | 0 | 0 |
| Segment values | 336 | 0 | 0 |
| Share counts | 5 | 0 | 0 |

- The share of the U.S. Government in the revenue of L3Harris moves from the date of the report, 2025-12-31, to
  the end of the fiscal year, 2026-01-02.
- 161 of the added quarters get a `Revenue` that gold derives from year-to-date values. 9 of them are negative.
  STA-952 is the ticket for negative quarters.
- 80 of the added quarters are longer than 100 days, up to 137 days. A
  `Revenue` of such a period sets a quarter too, so this rule has no upper limit.
- 21 added periods have no value, because their net income is not in the currency of the company.

## Amendment 2: A Foreign Company Shows Its Latest Fiscal Year

Date: 2026-12-28. Decided by: the agent of STA-1185
([STA-1185](https://linear.app/state-machine/issue/STA-1185), accessed 2026-12-28).

**Reason.** A company that files only 20-F or 40-F has no quarter in gold. Item 4 of Amendment 1 ends the screener
with a quarter, so such a company had no TTM value and no balance.

**Decision.** This adds an exception to item 4 of Amendment 1.

1. For a company whose latest filing is a 20-F, a 40-F, or an amendment of one, the screener ends with the latest
   fiscal year. `latest_quarter_end` then holds the year end. The column keeps its name.
2. The year must be the one of the latest report. A company that changes to IFRS keeps old years only.
3. A quarter after the year wins over it.
4. Only a year of 350 to 380 days gives TTM values. The growth follows
   [ADR 0214](0214-revenue-growth-of-periods-of-one-length.md).

**Options.**

| Option | Result |
| ------ | ------ |
| **A (chosen): the form of the latest filing decides** | A 10-K filer without quarters keeps `null`, so a gap in our data stays visible |
| B: each company without quarters gets its year | The year hides a gap of a 10-K filer |
| C: a new column for the year end | The contract and the frontend change, and each reader checks two dates |

**Consequences.**

- A reader of `latest_quarter_end` cannot assume a quarter end.
- A share count dated more than 100 days before the year end stays out of the entry, as for a quarter.

**Open question.** How many companies get values, and how many have a short year or an old one. No one measured it. The
first build with this rule answers it.

## Amendment 3: Year-to-Date Values Add a Quarter

Date: 2026-12-29. Decided by: the agent of STA-850
([STA-850](https://linear.app/state-machine/issue/STA-850), accessed 2026-12-29).

**Reason.** A quarter counted only with a `Revenue` or `NetIncome` value of one quarter. A 10-KT reports its last quarter
only as a part of the transition period. So Starz Entertainment had no column for the quarter that ends on 2025-12-31, and no
TTM value. The same holds for the fourth quarter after a merger or a bankruptcy, such as those of Skydance and Wolfspeed.

**Decision.**

1. Two year-to-date values of `NetIncome` add a quarterly period end. They have the same start, and the earlier value is one
   quarter shorter. Two starts 1 to 4 days apart, which
   [ADR 0192](0192-year-to-date-values-with-starts-a-few-days-apart.md) accepts for a line, add no end.
2. The later value ends 75 to 100 days after the earlier one. This is the first limit of a full quarter in
   [ADR 0160](0160-fourth-quarter-of-one-basis.md), Amendment 6. A quarter of 101 to 119 days adds no end.
3. The end lies at least 75 days from each quarter end of the other rules. If two such ends lie less than 75 days apart,
   neither counts. If an end has a one-quarter `NetIncome` that the other rules
   drop, the year-to-date values do not add it.
4. `has_revenue` is false for such an end, also if a `Revenue` exists there. So the end does not become the latest quarter of
   a company with revenue, unless its latest quarter with revenue ended more than 400 days before. With `has_revenue` true,
   the screener shows an older quarter for NaturalShrimp.
5. If such an end is one of the four quarters, the twelve months from the year and the year to date come before the sum. A
   filed quarter can differ from the year to date after a correction, as for Vroom and RemSleep.
   [ADR 0160](0160-fourth-quarter-of-one-basis.md), Amendment 8, names this exception.

**Options.** Measured on 2026-12-29 on the gold tables in dev. No option removes a period end or changes a line of an existing one.

| Option | Quarters added | Existing TTM values that change |
| ------ | -------------- | ------------------------------- |
| **A (chosen)** | 1,290 | 1, of a shell company whose last filing is of 2022 |
| B: `Revenue` pairs too, with `has_revenue`, and the sum always first | 1,320 | 11, and one company shows an older quarter |

The count of option B is without the condition on one-quarter values. Without it, option A adds 1,343.

The one changed value of option A is the net income of Gobi Acquisition Corp. Its sum counted the quarter of June 2021
twice, because two filings give two ends, one day apart.

**Consequences.**

- Among the companies with a filing in 2026, 49 get `free_cash_flow_ttm`, 68 get `net_income_ttm`, and 10 get `revenue_ttm`.
- 13 companies without a quarterly revenue show a later quarter, such as Barings BDC with 2026-09-30.
  None of them loses a TTM value, and no other company does.
- 82 of the added ends have no `NetIncome` line, for example because the two values are of two kinds. Their columns hold the
  other lines.
- `build_shares` reads the period ends too. No count of shares changes, and none is new.
- The added ends get metrics, such as 177 values of `revenue_growth`. No existing metric changes.
- The last part of a transition period is often no full quarter. An example is Ferguson Enterprises, whose period of five
  months has only 61 days after its first quarter. Such a company still has no TTM value.

## Amendment 4: A 10-K Filer Without the Last Quarter Shows Its Latest Fiscal Year

Date: 2027-01-01. Decided by: the agent of STA-850
([STA-850](https://linear.app/state-machine/issue/STA-850), accessed 2027-01-01).

**Reason.** Amendment 2 keeps `null` for a 10-K filer without quarters, so that a gap in our data stays visible. But such a company
often has no quarter to show. Vision Marine Technologies (CIK 0001813783) filed its first 10-K in November 2026, after years of 20-F.
The last 10-Q of VisitIQ (CIK 0001470129) in gold is of January 2013. SL Green Operating Partnership (CIK 0001492869) and Madison Gas & Electric (CIK 0000061339) share their reports with
their parent companies. Gold has only years of the first one, and the latest quarter of the second one is of 2015. All of them have a complete fiscal year.

**Decision.** This changes item 1 of Amendment 2.

1. A company whose latest report is a 10-K or a 10-K/A also ends with its latest fiscal year, if no quarter ends with that year or
   later.
2. If a quarter ends with the year, the quarter counts, as before. So no company changes if a `Revenue` value sets that quarter.
3. If no `Revenue` value sets that quarter, but one sets the year, the year counts, also if gold derives a `Revenue` for the
   quarter. Item 4 of Amendment 1 otherwise picks an earlier quarter. This holds if the earlier quarter ends at most 400 days before.
4. The latest report is the filing with the latest period of report, not the one filed last. This also holds for a 20-F or a 40-F. So
   a late amendment of an older report does not take the year away.
5. Items 2 and 4 of Amendment 2 hold for these companies too.

**Options.**

| Option | Result |
| ------ | ------ |
| **A (chosen): the year counts if no quarter ends with it or later** | The screener shows the values of the latest report |
| B: the year counts only if the company has no quarter at all | Madison Gas & Electric keeps its balances of 2015 |
| C: as Amendment 2 | A complete year of a 10-K filer stays hidden |

**Consequences.** Measured on the gold tables in dev on 2027-01-01:

- 61 companies get another entry, and 25 of them gain `free_cash_flow_ttm`. Ten of the 61 have a filing in 2026. Item 3 gives 12 of
  the 61, and item 4 gives one, LUB Liquidating Trust (CIK 0000016099).
- FuboTV (CIK 0001484769) changed its fiscal year and has no fourth quarter of 2026. Its entry moves from 2026-06-30 to the year
  that ends on 2026-09-30.
- An entry can lose a TTM value, if the year is no full one or has no such line. JMB 245 Park Avenue Associates
  (CIK 0000747159) loses each TTM value, because its last year ends in November 2017 and is no full one. LUB Liquidating Trust loses
  its net income and its free cash flow. Three other companies lose one TTM value. The last filing of each of the five is of 2022
  or earlier.
- A missing last quarter of a 10-K filer no longer shows as `null` in the screener. The company file still shows the gap.

## Amendment 5: Net Revenue Sets the Periods of a Broker-Dealer

Date: 2027-01-02. Decided by the agent of
[STA-880](https://linear.app/state-machine/issue/STA-880), accessed 2027-01-02. Reason:
[ADR 0151](0151-statement-lines-per-template.md), Amendment 8, makes `NetRevenue` the revenue of a broker-dealer.

For a broker-dealer, `NetRevenue` takes the place of `Revenue` in each decision and amendment of this ADR. This covers the
period ends, the distance of a `NetIncome` period end, `has_revenue`, and the latest quarter of the screener.

## Options Considered

Measured on 2026-12-24 on the silver values of the full replay (`base-2026-12-24T003538.132Z`), for
quarters:

| Option | Quarters added | Companies |
| ------ | -------------- | --------- |
| **A (chosen)** | 7,734 | 1,532 |
| B: every end in a gap | 8,267 | 1,707 |
| C: A without decision 3 | 7,817 | 1,534 |
| D: every `NetIncome` period end | 60,185 | 5,868 |

- **The limit of 75 days** separates two groups. The ends of option B lie 1 to 62 days from the nearest
  `Revenue` period end (450 ends), or 80 days and more (7,817 ends). No end lies between 63 and 79 days.
- **Option C** adds pairs such as 2021-12-30 and 2021-12-31, or a calendar quarter next to a fiscal
  quarter that ends one month later.
- **Option D** also adds 42,819 quarters before the first revenue of a company, and it ends the wait for
  a late `Revenue` of the newest quarter.

For years, option A adds 742 columns of 360 companies.

### Effect on the Segments

`segments.sql` takes its fiscal years from the annual period ends. The part of the query that picks the
values ran on DuckDB with the old and the new period ends. The labels and the templates stayed out,
so the effect on the columns `name`, `name_source`, and `template` of existing rows is not measured.

| Rows gained | Rows lost | Rows with another `member`, `parent_member`, or value |
| ----------- | --------- | ----------------------------------------------------- |
| 148, of 37 companies | 0 | 0 |

### Effect on the Screener

The old and the new `statement_periods.sql` ran on DuckDB on the same values, followed by
`statement_lines.sql` and `screener.sql`. The old file gave all 375,178 period ends of the release of
build `61d78260-1957-489c-9d75-18238935ef92`.

| Column | Values gained | Lost | Changed |
| ------ | ------------- | ---- | ------- |
| `net_income_ttm` | 531 | 0 | 0 |
| `free_cash_flow_ttm` | 112 | 0 | 0 |
| `revenue_ttm` | 103 | 0 | 0 |
| `net_margin_ttm` | 79 | 0 | 0 |
| `revenue_growth_ttm` | 73 | 0 | 0 |
| `operating_margin_ttm` | 70 | 0 | 0 |
| `gross_margin_ttm` | 44 | 0 | 0 |
| `pretax_margin_ttm` | 37 | 0 | 0 |
| `research_development_share_ttm` | 26 | 0 | 0 |
| `free_cash_flow_margin_ttm` | 16 | 0 | 0 |

No other column of the screener changes.

A TTM value needs four quarters in a row. A missing column broke the row, so companies such as Marathon
Petroleum had no TTM net income.

## Consequences

- No period end is lost. 64 of the 65 columns of the ticket are back. The other one is the quarter of
  On Deck Capital that ends on 2019-12-31. It lies after the latest `Revenue` period end and within the
  limit of 400 days, so decision 4 leaves it out.
- 926 of the added periods also get a `Revenue`: gold derives it from year-to-date values, and needs the
  column to do so. 840 of them are zero, from year-to-date values that do not grow.
- 26 of them are negative, all of them quarters. Each one gives a margin with a negative divisor. 4 of
  the 103 gained `revenue_ttm` values contain such a quarter, and one of the four is negative itself.
  So the company with the CIK 0001691906 gets margins with a negative TTM revenue.
  STA-952 is the ticket for negative quarters.
- One line of one existing column changes: `OperatingExpenses` of FaZe Holdings at 2022-06-30, from
  13,064,000 to 136,250 USD. Gold now subtracts two year-to-date values, and both are from the
  filings of the shell company before the merger.
- Four added quarters of two companies have no line, because their net income there is not in the
  currency of the company.
- A wrong `NetIncome` period end can hide a real one within 75 days. This leaves out 83
  period ends, the wrong ones included.

## Open Questions

- Do the quarters before the first `Revenue` of a company belong on its page? No ticket asks for it.

## Sources

- The silver values of the replay `base-2026-12-24T003538.132Z` in dev, read on 2026-12-24. No one
  committed the scripts.
- The gold release of build `61d78260-1957-489c-9d75-18238935ef92`, read on 2026-12-24: the 375,178 period
  ends.
- The gold releases of the builds `cfec6a72-fabb-47f6-bb13-7a584cd4bb3f` (2026-12-23) and
  `fae0a591-f0b3-4d85-8fa7-b4df648f5a07` (2026-12-24), read on 2026-12-24: the comparison that gives the
  65 lost columns.
- The filings of FaZe Holdings behind the line of 2022-06-30: `0001213900-22-027224` and
  `0001213900-22-047561`.

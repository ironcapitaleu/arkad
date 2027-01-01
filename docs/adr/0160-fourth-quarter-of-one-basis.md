# ADR 0160: The Fourth Quarter Comes From a Year and Nine Months of One Basis

| Field | Value |
| ----- | ----- |
| Date | 2026-12-23 |
| Decided by | The agent of STA-944 |
| Ticket | [STA-944](https://linear.app/state-machine/issue/STA-944), accessed 2026-12-23: wrong fourth quarters after a restated year |

## Context

No filing reports the fourth quarter. The rule `core/period/q4-from-fy` subtracts the first nine
months from the fiscal year. Version 1 took the newest value of each.

A later 10-K can restate the year alone, for example after the company sells a business. The nine
months then keep the old basis. A **basis** is the set of businesses and accounting rules that a
value covers. Example: the revenue of Dollar Tree for the year to 2023-01-28.

| Value | Filing | Amount |
| ----- | ------ | ------ |
| Nine months | `0000935703-22-000073`, `0000935703-23-000063` | 20,611.0M |
| Year, first filed | `0000935703-23-000016` | 28,331.7M |
| Year, restated | `0000935703-25-000015` | 15,411.5M |

Version 1 gives a fourth quarter of −5,199.5M. The first filed pair gives 7,720.7M.

## Assumptions

- The nine months that a company never restates have the basis of the first 10-K of that year. This
  is false if the first 10-K already leaves out a business that its 10-Qs include. See
  "Consequences".
- The random sample of 500 active companies stands for all companies that the screener shows.

## Decision

1. **If a later 10-K changed the year and the nine months did not change, the rule takes the year as
   originally filed.** In every other case it takes the newest year. Version 2 of the rule does this.
2. **The original year is the newest value from a filing that reports no later year.** So a
   10-K/A that corrects the first 10-K counts, and the next 10-K does not. If every filing with the
   year also reports a later year, the newest year counts.
3. **The nine months changed if their newest value disagrees with the newest value known at the
   filing of the original year.** If no filing reported them by then, their basis is unknown, and the
   newest year counts.
4. **If the original year has another scope than the nine months, the newest year counts.** The
   fourth quarter can then mix two bases, as in version 1.
5. **The TTM of the screener takes the newest year less the newest nine months for a derived fourth
   quarter.** This holds for a rule `core/period/` and for a rule `core/roll-up/`. So the values stay
   as they are with version 1. One exception: a roll-up can give a fourth quarter that is not
   the year less the nine months. This happens if its members are filed quarters, or if a member that
   counts as zero if absent has a value for the year only. The TTM then follows the year.

## Amendment 1: A Year and Nine Months of One Kind

- **Date:** 2026-12-23
- **Reason:** a filed total can stay in the series next to a narrow part or a line total of another
  period ([ADR 0161](0161-a-weaker-value-gives-way-to-a-filed-total.md)). Their difference is no
  quarter.
- **Decision:** the rule also needs a year and nine months of one kind, as decision 7 of ADR 0161 says.
  If no filing gives such a pair, it derives no fourth quarter. Gold compares the kinds too, so it does
  not subtract the two values itself.
- **Consequence:** decision 5 does not hold for two values of two kinds. The TTM is then
  `null`, because its quarters can be of two kinds.

## Amendment 2: `build_statement_lines` Computes the Value for the TTM

- **Date:** 2026-12-24
- **Decided by:** the agent of STA-999
- **Reason:** `build_screener` read the facts only for decision 5, and billed 4.12 GB of its cap of 5 GB
  ([ADR 0108](0108-gold-build-runs-one-sql-procedure-per-table.md), Amendment 3).
- **Decision:** `build_statement_lines` computes the newest year less the newest nine months, in the
  column `trailing_value` of `statement_lines`. The TTM sums that column. Decision 5 stays as it is.
- **Consequence:** `build_screener` does not read `mirror_standardized_facts`. The item about it in
  "Consequences" does not hold.

## Amendment 3: The Year to Date Gives a Missing TTM

- **Date:** 2026-12-27
- **Decided by:** the agent of STA-850. The owner approved the change.
- **Reason:** in the gold release of 2026-12-27, 248 active companies have a free cash flow for the latest fiscal
  year and none for the TTM. For most of them, one of the last four quarters is missing or has no value.
- **Decision:**
  1. If the four quarters give no sum, the TTM is the latest year, plus the year to date, less the same months of
     that year. At the end of a fiscal year, it is the year.
  2. The year fits its longest part, such as its nine months, and the same months that the formula subtracts, by the rule
     of Amendment 1. Two confirmed values also
     fit ([ADR 0177](0177-capital-expenditures-from-the-filed-sums.md), Amendment 1). A year that does not fit gives
     no TTM, also at its own end. It can be lower than its own nine months. A year that is lower than any shorter value of
     another kind gives no TTM either.
  3. The sum of the four quarters stays the first choice, so no present TTM value changes.
  4. The first and the last of the four quarter ends lie 250 to 290 days apart, not 260 to 290. Three quarters of
     twelve weeks span 252 days, for example at PepsiCo and Domino's Pizza.
- **Evidence:** a random sample of 150 active industrial companies with a TTM free cash flow, on the SEC company
  facts of 2026-12-27. The formula gives an operating cash flow for 144 of them. For 143, it equals the
  sum of the four quarters. For Primo Brands, it gives 828.4M, and the four quarters give 826.7M. The sample holds
  none of the 248 companies, because each company of it has four quarters. No one has compared a value of the 248 with a filing.
- **Consequence:** the open question "Which TTM is right for every quarter?" stays open for a restated year. The formula can mix
  two bases there, as the sum of the four quarters can. The TTM stays `null` for a year and nine months of two
  kinds, as Amendment 1 says.
- **Consequence:** `build_statement_lines` writes the values as rows of the block `trailing`, because it already reads
  each fact (Amendment 2). A gross profit that gold derives has no such row.

## Amendment 4: The Same Months End on the Same Day of the Fiscal Calendar

- **Date:** 2026-12-27
- **Decided by:** the agent of [STA-1155](https://linear.app/state-machine/issue/STA-1155) (accessed 2026-12-27). The owner
  approved a fix of the random choice.
- **Reason:** several values can cover the same months of the year before, with ends a few days apart. The sort order did
  not name them, so BigQuery took one at random.
- **Decision:** these keys decide, in this order:
  1. The value ends on the same day of the fiscal calendar. For a month end, that is a month end, or the same weekday 52
     weeks earlier. For any other end, it is the same weekday 52 or 53 weeks earlier.
  2. The value comes from the newest filing. An older value can be that of a shell company before a merger.
  3. The value has the latest end.
- **Why not the value nearest to 365 days:** in a 52-53 week year, the right ends can lie 371 days apart. A value that
  ends at the month end is then nearer, but it can be wrong. At Holley, it is the value of a shell company. At Perrigo,
  it is an older value.
- **Why not the newest filing alone:** a later annual report can give a part of the months, up to an IPO, or a value with a
  mistyped end or without its thousands.
- **Evidence:** the gold tables of 2026-12-27. In 570 cases at 133 companies, more than one value covers the months. In 135
  of them, at 54 companies, the values differ. In 68 of the 135, the nearest value is also the newest, and the rule takes it.
  The agent read the other 67, without the filings. The rule takes the plausible value in each.
- **Limits:** for a month end, a value 53 weeks earlier does not fit, also if the year has 53 weeks. A period that ends at the
  same date inside a month does not fit either. None of the 135 cases is of these two kinds.
- **Consequence:** 74 of 1,684,486 values of the block `trailing` change. One figure of the screener changes:
  `net_income_ttm` of CIK 0001412068, from 81,293 to -53,116 USD.

## Amendment 5: Capital Expenditures of Other Filed Lines Do Not Fit

- **Date:** 2026-12-27
- **Decided by:** the agent of [STA-1162](https://linear.app/state-machine/issue/STA-1162) (accessed 2026-12-27)
- **Reason:** two confirmed values always fit (Amendment 3, decision 2). But a filer can change its lines between two
  reports. The year 2025 of Ventas has the line "Capital expenditures" and counts 364 million USD (0000740260-26-000006).
  The report for June 2026 calls the line "Other capital expenditures", so the real estate next to it counts too, by
  [ADR 0177](0177-capital-expenditures-from-the-filed-sums.md), Amendment 4. The six months of 2025 are then 1,220 million
  (0000740260-26-000024). The TTM mixed both and was below zero.
- **Decision:**
  1. If the same months exceed the year, and the two values come from different filed elements, the year to date
     gives no TTM of the capital expenditures.
  2. Months below the year give no TTM either if they come from exactly the elements of the longest part, such as the nine
     months, and that part exceeds the year in this way. Other months still count. The three months of Ventas have
     the line "Capital expenditures", as the year does, but another element: `PaymentsToAcquireOtherProductiveAssets`
     (0000740260-26-000018).
  3. Months below the year also give no TTM if they exceed the longest part and come from other elements than that part.
  4. A derived quarter has no `trailing_value` if its earlier value exceeds the later one, and the two come from different
     elements. Such a quarter can be the second, the third, or the fourth. This limits decision 2
     of [ADR 0201](0201-no-derived-capital-expenditures-below-zero.md).
  5. An older value of the same months does not take the place of a value that does not fit.
  6. The year itself stays the TTM at its own end.
- **Why not every pair of different elements:** a filer can rename a line and count the same payments. Only a part above a
  longer part or above its year shows that the two values differ.
- **Why not the same elements:** a refund can lower the year. Regions Financial has 155 million USD in 2025 and 200 million in
  its nine months, from one element.
- **Evidence:** the gold release of 2026-12-27. The nine months exceed the latest year at 146 active companies. At 38, the
  elements differ. With the second and the third quarters, and the quarters after that year, 62 companies have a derived
  quarter whose earlier value exceeds the later one with other elements. 55 of them have a quarter after that year and a
  free cash flow for the TTM.
- **Limits:** if each part is at most as large as every longer part and the year, a mix does not show. For months below
  the year, the test reads only the longest part. So a mix can pass in three cases:
  - The longest part exceeds the year, and a line was zero in the first months. The elements then differ from those of
    the longest part.
  - Only a shorter part exceeds the year.
  - The months exceed a longer part, but not the longest one. The quarter then has no `trailing_value`, but the year and
    its months still give the TTM.

  The test also does not compare the year to date with the same months of the year before. If a filer renames its line
  and gets a refund, the TTM is lost.
- **Consequence:** the 55 companies lose the TTM, unless the year and its months fit. No one has measured how many keep one.
  No replay is needed.

## Amendment 6: Only a Full Quarter Counts in the Sum

- **Date:** 2026-12-28
- **Decided by:** the agent of STA-850
- **Reason:** silver rounds a period to whole quarters, so 47 to 137 days are one quarter. The sum of four quarters did not check
  the days. QVC Group left bankruptcy on 2026-08-06, and its latest period starts on 2026-08-07 (0001254699-26-000034). Its
  TTM missed the days from 2026-07-01 to 2026-08-06.
- **Decision:** a period has a `trailing_value` only if it is a full quarter. With both end dates counted, it has 75 to 100
  days, or it has 101 to 119 days and one of the three quarters before it, or of the three after it, has 75 to 88
  days. If the four quarters give no sum, Amendment 3 decides. This limits decision 3 of that amendment, which kept each present TTM.
- **Why not one limit of 119 days:** the first period of a new company can have 101 to 119 days too. Its TTM then holds about 13
  months. Only a company with quarters of 12 weeks also has a quarter of 16 or 17 weeks. In a year of 53 weeks, a quarter of 13
  weeks can lie between the two, so the nearest quarter alone does not decide.
- **Why not the days of all four quarters:** the screener then needs the days of each line, a new column of `statement_lines`.
- **Evidence:** the gold data of 2026-12-28. A TTM figure changes at 57 companies, 36 of them active. Five active companies
  get another value, and for four of them the filed year and year to date confirm it: PEDEVCO, Crestline Lending Solutions,
  Exousia Bio, and My Size. The net income of the fifth, Black Rock Coffee Bar, also agrees. The other 31 lose a sum that did
  not cover twelve months. Most of them are funds and blank-check companies in their first year.
- **Limits:** a quarter that starts late still counts if it has at least 75 days, so the sum misses up to 17 days for a quarter of 92
  days, and up to 44 days for one of 17 weeks. No active company has a latest TTM with a quarter that starts
  more than 7 days late.

## Amendment 7: `build_screener` Reads the Facts for the Length of a Year

- **Date:** 2026-12-28
- **Decided by:** the agent of [STA-1185](https://linear.app/state-machine/issue/STA-1185) (accessed 2026-12-28)
- **Reason:** the fiscal year of a foreign company gives its TTM only if the year has 350 to 380 days
  ([ADR 0165](0165-net-income-fills-gaps-of-revenue-periods.md), Amendment 2). Only the fact holds the start of the year.
- **Decision:** `build_screener` reads `mirror_standardized_facts` for this length. The consequence of Amendment 2 no
  longer holds. Its decision stays: `build_statement_lines` computes the values of the TTM.
- **Consequence:** the step bills at most 0.77 GB more
  ([ADR 0108](0108-gold-build-runs-one-sql-procedure-per-table.md), Amendment 12).

## Amendment 8: The Year to Date Comes First With a Quarter That Only It Gives

- **Date:** 2026-12-29
- **Decided by:** the agent of [STA-850](https://linear.app/state-machine/issue/STA-850) (accessed 2026-12-29)
- **Reason:** two year-to-date values can now give a quarter end that no value of one quarter gives
  ([ADR 0165](0165-net-income-fills-gaps-of-revenue-periods.md), Amendment 3). The four quarters then give a sum where only
  the formula of Amendment 3 gave a TTM value.
- **Decision:** this adds an exception to Amendment 3, decision 3. If one of the four quarter ends is such an end, the value
  of the formula comes before the sum. If the formula gives no value, the sum counts.
- **Consequence:** a present TTM value of the formula stays.

## Amendment 9: A 10-KT Gives the Year That Ends With a Transition Period

- **Date:** 2026-12-29
- **Decided by:** the agent of [STA-850](https://linear.app/state-machine/issue/STA-850) (accessed 2026-12-29). The owner
  approved the change.
- **Reason:** the formula of Amendment 3 needs a year that ends right before the year to date. After a transition period, often
  no filing has such a year. So [ADR 0165](0165-net-income-fills-gaps-of-revenue-periods.md), Amendment 3, says that a company
  such as Ferguson Enterprises has no TTM value. That consequence no longer holds.
- **Decision:**
  1. The year that ends with a transition period is the fiscal year before it, plus the transition period, less the same
     months one year earlier. The formula of Amendment 3 then uses it like a filed year, with one stricter check. No
     shorter value of another kind that starts within 4 days of it can exceed it, unless both are confirmed. This also
     holds if the same months start on its first day.
  2. All three values come from one 10-KT. They have one kind, or are confirmed. For capital expenditures, they count
     the same filed lines.
  3. This year fills only a gap. A filed year and the sum of four quarters come first. A filed year of the formula
     also comes first if its values do not fit. The TTM then stays `null`.
- **Options:** measured on 2026-12-29 on the gold tables in dev.
  - **Values of several filings.** The free cash flow of Starz Entertainment moves from 22.5M to 409.6M. Its older reports
    hold the months of a business that it no longer owns.
  - **The new year next to the filed ones, without decision 3.** The net income of three companies moves, such as that of
    Americrew from -2.27M to -2.03M.
  - **Chosen.** No present value changes.
- **Consequence:** 64 values are new. Among the companies with a filing in 2026, Ferguson Enterprises, Lifecore Biomedical, and Zeo
  ScientifiX get `revenue_ttm`. These three and KEEMO Fashion get `net_income_ttm`. Nexscient gets two margins.
- **Consequence:** no company gets a `free_cash_flow_ttm`. The 10-KT of Ferguson Enterprises (0002011641-26-000006) and that of
  Lifecore (0001005286-26-000009) report no cash flow for the same months one year earlier.

## Options Considered

Measured on 2026-12-23 on the SEC company facts of a random sample of 500 active companies. The
table counts the derived quarters where only the year changed. "Near" means at most 1.6 times away
from the median of the neighbouring quarters. "Lost" counts the quarters that are near with version
1 and not with the option.

Revenue is the first of these US GAAP concepts that a filing reports for the period:
`RevenueFromContractWithCustomerExcludingAssessedTax`, `Revenues`, `SalesRevenueNet`.

| Concept | Quarters | Near, version 1 | Near, decisions 1 to 3 | Lost |
| ------- | -------- | --------------- | ---------------------- | ---- |
| Revenue | 182 | 102 | 151 | 3 |
| Cost of revenue | 202 | 118 | 177 | 4 |
| Selling, general, and administrative | 218 | 156 | 193 | 6 |
| Operating income | 138 | 59 | 80 | 3 |
| Depreciation and amortization | 241 | 142 | 203 | 6 |
| Operating cash flow | 212 | 96 | 97 | 7 |
| Share-based compensation | 144 | 88 | 109 | 3 |

- **The very first value of the year:** 153 revenue quarters are near, and 5 are lost. It keeps an
  error that a 10-K/A corrects. If the first 10-K has a scale error, the quarter is negative.
- **The newest year known at the last report of the nine months:** 150 revenue quarters are near with
  decision 3, and 6 are lost.
- **The original year also if the nine months came later:** 45 of 68 such quarters are near, against
  43 with the newest year. The data does not decide it, so the rule does not guess.
- **Always the first filed pair:** it breaks quarters that are right with version 1. If only the nine
  months changed, 21 of 46 revenue quarters are near, against 37 with the newest pair.
- **No fourth quarter if the two bases differ:** gold then subtracts the same two values itself.

Decision 5 rests on the revenue growth of the same sample, with the filings known on 11 dates from
2024-05-31 to 2026-11-30. The table counts the pairs of a company and a date where decision 1 moves
the growth by more than 1 point. "Right" means within 10 points of the growth that the newest filing
and the last annual report give for the same months.

| Latest quarter | Pairs | Right with version 1 | Right if the TTM adds the new quarter | Right with the annual value at a year end |
| -------------- | ----- | -------------------- | ------------------------------------- | ----------------------------------------- |
| Fourth | 11 | 11 | 4 | 11 |
| First | 18 | 12 | 6 | 6 |
| Second | 18 | 11 | 6 | 6 |
| Third | 27 | 10 | 12 | 12 |
| All | 74 | 44 | 28 | 35 |

In version 1, the errors of the latest and of the prior TTM often cancel. A right fourth quarter
removes only one of the two errors.

## Consequences

- The four quarters of a restated year can differ in total from the year.
- A quarter that comes from the original year does not carry `restated`, unless the nine months do.
  The year still carries it, and chronology still reports it.
- The TTM values of the screener can still mix two bases, as with version 1. The sum of the four
  quarters on a company page can differ from the TTM of the screener.
- If the first 10-K of a year already leaves out a sold business, its nine months keep the old basis.
  The year never changes, so the fourth quarter stays wrong until a 10-Q of the next year restates
  the nine months.
  [STA-978](https://linear.app/state-machine/issue/STA-978), accessed 2026-12-23, covers this case.
- A year and nine months that both changed, but in two different ways, still give a wrong quarter.
- The step `build_screener` also reads `mirror_standardized_facts`, so it bills more bytes per day.
- `TRANSFORM_VERSION` goes up by 1, so the next series run computes every company again. It reads the
  stored candidates, so the fix needs no replay of the filings.

## Open Questions

- Which TTM is right for every quarter? The last year, plus the year to date, less the year to date
  of the prior year, takes each pair of values from one filing. No one has measured it.

## Sources

- The amounts and the sample: the company facts of `https://data.sec.gov/api/xbrl/companyfacts/`,
  read by 2026-12-23.
- [STA-944](https://linear.app/state-machine/issue/STA-944), accessed 2026-12-23: the first
  measurement of the revenue.

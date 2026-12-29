# ADR 0183: The Calculation of the Filer Proves a Revenue Part

| Field | Value |
| ----- | ----- |
| Date | 2026-12-26 |
| Decided by | The agent of STA-1113 |
| Ticket | [STA-1113](https://linear.app/state-machine/issue/STA-1113), accessed 2026-12-26 |

## Context

Many filers report their total revenue as `RevenueFromContractWithCustomerExcludingAssessedTax`. This element is a
**part** of `Revenue`. The **part rule** takes a part only if the filing reports no other part with a value in the same
period.

Since the first quarter of 2026, Fiserv and Intercontinental Exchange also report `RevenueNotFromContractWithCustomer`.
In both filings, this value is a detail inside the total, not an addition to it. The part rule cannot tell the two
cases apart, so it gives no value. Gold shows a period only if it has a revenue, so the whole period is missing.

| Filing | Contract revenue on the income statement | Other revenue in a note |
| ------ | ---------------------------------------: | ----------------------: |
| Fiserv, 0000798354-26-000018, first quarter of 2026 | 5,027 million USD | 324 million USD |
| Intercontinental Exchange, 0001571949-26-000015, third quarter of 2026 | 3,630 million USD | 38 and 28 million USD, for two segments |

The calculation linkbase of the filer says which lines add up to which total. Silver reads it since
[ADR 0176](0176-investing-sums-from-the-linkbase-of-the-filer.md).

## Assumptions

- A filer that has a second revenue outside the part adds it on the way to the operating income. A filing that
  leaves it out, and whose lines still add up, shows that this is false.
- The filings of 2026 stand for the filings of other years.

## Decision

1. **A part counts as the whole revenue if the calculation linkbase proves it.** One role must hold a chain of sums
   from the part to the operating income. In each sum, the part or the sum below is the only line that adds, and the
   lines give the filed value of the sum.
2. **The rule only fills a gap.** A period with any candidate of the revenue keeps it, so a filed total goes first.
3. **The rule has its own ID, `us-gaap/proven-part/revenue@2`.** A reader can tell the value from an unblocked part.
   The value counts as a filed total when gold compares filings and derives a fourth quarter.
   A derived fourth quarter names the plain part rule, because its filed element does not show the proof.
4. **The chain ends at the operating income.** The rule covers no other concept than the revenue.
5. **The Notes reader keeps each group of `cal.tsv` in which the operating income is a sum.** It also keeps the groups
   with a cash flow total. A daily filing gives its whole linkbase.

## Options Considered

Measured on 2026-12-26 over the Notes files of 2026-02, 04, 05, 07, 08, and 10, on periods that the part rule leaves
without a revenue: 1,240 periods of 209 companies. A query models each option. The code of option A gives 109
companies, the 107 of the query and two more.

| Option | Companies with a value | Fiserv | Intercontinental Exchange |
| ------ | ---------------------: | ------ | ------------------------- |
| **A (chosen): the linkbase, up to the operating income** | 107 | yes | yes |
| B: the linkbase, up to any income | 111 | yes | yes |
| C: the values alone, part less costs is the operating income | about 118, over five of the six files | yes | no |
| D: option C with one cost element of the filer as the difference | not counted | yes | yes |
| E: no other part blocks the contract revenue | 209 | yes | yes |

- Option B adds four companies and trusts more totals.
- Option C misses a filer that shows a net revenue between the two lines.
- Option D is unsafe: any value of the filer that fits by chance proves the part.
- Option E takes a part as the total for a filer that really has a second revenue.

**Check of option A.** 100 periods of 23 companies have a proven part, another part, and a filed `Revenues`. In 82
periods, the two values are equal. The other 18 belong to four companies. The income statement of each of the four
labels the proven part as its revenue, for example "Total Operating Revenues" for Otter Tail in
0001466593-26-000015.

**Labels.** Of the 107 companies, 106 show the proven part as a line of the income statement, such as "Total revenue",
"Revenue", or "Net sales".

## Consequences

- In the measured files, 52 companies get a revenue for 198 quarters or years that the release of 2026-12-26 lacks.
  For 179 other quarters or years, the release has the same value from another filing.
- For four quarters or years, the release has another value from another filing. Two of them are too low: 2024 of
  TETRA Technologies with 563 of 599 million USD (0000844965-26-000015), and 2024 of Clean Energy Fuels with 104 of 416
  million USD (0001104659-26-019215).
- The other 102 of the 209 companies get no value from this rule. Their linkbase does not prove the part, or the filing
  has no operating income. An empty value is better than a wrong one.
- Almost no filing before the third quarter of 2013 has a linkbase in the store, so the rule gives nothing there.
- One bad row of `cal.tsv` empties the sums of the whole filing. So a bad row in a group of the operating income also
  removes the filed sum of the capital expenditures. ADR 0041 accepts the same for a daily filing.
- For `2024q1`, the reader keeps 226,937 rows of `cal.tsv` in place of 165,316.
- Stored units get the values only after a full replay.

## Open Questions

- A filer can net a second revenue inside a cost line, or report it as a negative cost. The part then passes the
  test, because the rule looks for a second revenue only in lines with a weight above zero. No case is known.
- An addition that a filer leaves out of its linkbase, and that the rounding hides, passes the test. No case is known.
  A wrong value of this rule reopens the decision.

## Sources

- The Notes files `2026_02`, `2026_04`, `2026_05`, `2026_07`, `2026_08`, and `2026_10` of the SEC, with their files
  `cal.tsv` and `pre.tsv`, read on 2026-12-26.
- The filings that this ADR names by accession number.
- The release of the gold files of 2026-12-26.

## Amendment 1 (2026-12-26): The Pretax Income

Decided by the agent of [STA-1107](https://linear.app/state-machine/issue/STA-1107), accessed 2026-12-26.

A calculation can also prove a part of `PretaxIncome`, with its own test and its own rule ID
([ADR 0185](0185-the-tax-line-proves-a-pretax-income-part.md)). Decision 4 holds for the revenue.

## Amendment 2 (2026-12-26): The Limit "Only Fills a Gap" Ends Later

Decided by the owner. [ADR 0188](0188-names-from-our-rules-sums-from-the-filing.md) lets a proven total replace a value that
the linkbase shows to be only a part. The limit "only fills a gap" of decision 2 holds for the revenue until the step
of ADR 0188 for this figure merges. After that, a proven part still never
replaces a filed total. A proven total can, if the linkbase shows that the filed line is only a part.

## Amendment 3 (2026-12-27): Gains, and the Revenue of a Regulated Utility

Decided by the agent of [#1097](https://github.com/ironcapitaleu/arkad/pull/1097), accessed 2026-12-27. It widens
decision 1 in two places. The other decisions stay.

**Reason.** Gold hides the newest periods of two active companies, because they have no revenue there:

- **Air T.** The 10-K for fiscal year 2026 reports a revenue of 327.1 million USD (0000353184-26-000054). Its
  calculation also adds a gain of 7.0 million USD on the sale of an aircraft, after the operating expenses. Decision 1
  accepts no other line that adds, so the proof fails.
- **Southwest Gas.** Since the sale of its other business, the company reports its whole revenue as
  `RegulatedOperatingRevenue`: 358.2 million USD for the second quarter of 2026 (0001692115-26-000112). No list held
  this element.

**Decision.**

1. **A gain after the costs does not stop the proof.** The name of the line must hold the word `Gain` and not the word
   `Revenue`. The line must stand in the sum of the operating income, after a cost line with a value other than zero,
   in the order of the linkbase. The name of the line only decides that it is no revenue. The value still comes from
   an element of the parts. A gain inside a revenue total of the filer stops the proof, because the filer counts it as
   revenue. Neither this limit nor the word `Revenue` removes a period of the table below.
2. **`RegulatedOperatingRevenue` counts only with the proof.** The part rule never picks it, because a utility with
   other businesses reports it for one of them.

**Options.** Measured on 2026-12-27 on the Notes files `2017q3`, `2020q1`, `2025_11`, `2026_02`, and `2026_05` to
`2026_08`. A script models each option:

| Option for the other line | Periods that it adds | Companies | Equal to the filed total of the same filing |
| ------------------------- | -------------------: | --------: | ------------------------------------------- |
| **A gain after the costs (chosen)** | 880 | 202 | 52 of 68 |
| Any line after the costs | 2,224 | 370 | 138 of 165 |

- The second option also accepts license revenue and royalties that a filer shows after its costs, as Carter's,
  Columbia Sportswear, and Oxford Industries do. The value then leaves out revenue. So it lost, although it adds more
  periods and has a higher share of equal values.
- The contract revenue proof of decision 1 gives 1,567 equal values of 1,845.
- In 16 of the 68 periods, the value of the chosen option differs from the filed total. In each of them, the proven part
  leads to the operating income within the rounding, and the filed total is not the revenue of the income statement:

  | Company | Periods | Example | Filed total, in million USD | Proven part, in million USD |
  | ------- | ------: | ------- | --------------------------: | --------------------------: |
  | Republic Services | 10 | 2019, 0001060391-20-000016 | 12,193.0 | 10,299.4 |
  | Cooper-Standard | 2 | 2019, 0001320461-20-000009 | 0 | 3,108.4 |
  | EnerSys | 2 | Quarter that ends on 2018-12-30, 0001289308-20-000010 | 46.4 | 680.0 |
  | Perma-Fix | 2 | 2019, 0001493152-20-004463 | 60.0 | 73.5 |

  The filed total of Republic Services holds 1,893.6 million USD of revenue between its own units.

  In all 16 periods, the filed total still goes first. This decision does not change those values.
- `RegulatedOperatingRevenue` passes the proof in 57 periods of 8 companies. In 22 quarters or years of them, the
  release of 2026-12-27 has no revenue. Among these companies are ONE Gas and York Water.

**Comparison for decision 4 of ADR 0188.** A local script applied the rule to the 8 files above and to `2025_12`,
`2026_01`, `2026_03`, `2026_04`, `2026_09`, and `2026_10`. It compared each result with the release of 2026-12-27:

- **Benchmark.** Of the 50 companies of the answer key, only Celanese and Dole have such periods. Each of their
  quarters and years equals the value of the release. No score falls, and no correct figure changes.
- **All companies.** One present figure changes: the revenue of Paramount Skydance for the first quarter of 2025 goes
  from 0 to 7,192 million USD (0002041610-26-000026). In every other case with a different value, the release does not
  use the filing, or a newer filing or another rule goes first.

The comparison does not cover the other files from before December 2025.

**Consequences.**

- A filer that gives a second revenue a name with `Gain`, after its costs, gets a revenue that is too low. No case is
  known.
- A linkbase can name the costs before the revenue. A gain that the filer shows among its revenue then stands after a
  cost, and the revenue is too low. No case is known, but only 17 of the 169 periods below have a filed total to compare. A test
  that reads only the costs after the revenue removes 169 of the 880 periods, and 26 companies lose every period. In 13
  of the 17 periods, the filed total equals the proven part. The other 4 belong to EnerSys and Perma-Fix, where the
  proven part is right. So a cost before the revenue also counts.
- A contract revenue part still goes first. NiSource has 5,347.8 million USD for 2023 from that part, and its
  regulated revenue is 5,505.4 million USD (0001111711-26-000027). The revenue step of [ADR
  0188](0188-names-from-our-rules-sums-from-the-filing.md) covers this case.
- `TRANSFORM_VERSION` goes to 48. Stored units get the values only after a replay of their filings.

## Amendment 4 (2026-12-27): A Proven Part Can Replace a Filed Total

Decided by the owner. The limit "only fills a gap" ends for a filed revenue that no income of the calculation uses.
[ADR 0188](0188-names-from-our-rules-sums-from-the-filing.md), Amendment 1, holds the rule and its measurement. The
proof of a part stays as it is.

## Amendment 5 (2026-12-29): Other Operating Income

Decided by the agent of [STA-1185](https://linear.app/state-machine/issue/STA-1185), accessed 2026-12-29. It widens
decision 1 of Amendment 3. The other decisions stay.

**Reason.** Autohome reports a revenue of 6,452 million CNY for 2025 as contract revenue. The same filing reports 326 million CNY,
the revenue from related parties, as `Revenues` (0001193125-26-155932). Its calculation adds other operating income
of 202 million CNY after the costs. The proof accepts only a gain there, so it fails, and the 326 million stay.

**Decision.** Other operating income after the costs does not stop the proof. The name of the line must start with
`OtherOperatingIncomeExpense` and must not hold the word `Revenue`. The conditions for a gain in Amendment 3 hold for
its place and its order. The element `OtherOperatingIncome` does not count, because the calculation tree of US GAAP adds it to
`Revenues`.

**Options.** Measured on 2026-12-29 on the Notes files `2026_01` to `2026_06`. A script models each option, and counts only
the periods that the proof does not already cover. The release is the one of the gold build `0f79e0e3` of 2026-12-29.

| Option | Periods | Companies | Quarters and years empty in the release that get a value |
| ------ | ------: | --------: | -------------------------------------------------------: |
| **A (chosen): other operating income after the costs** | 416 | 95 | 14 |
| B: option A, and also `OtherOperatingIncome` | 431 | 100 | None that option A does not fill |
| C: the chain can also end at the filed gross profit | 912 | 203 | None that option A does not fill |

- Option B lost, because the element can hold a second revenue. The value is then too low.
- Option C lost, because it does not see a revenue below the gross profit. Dollar Tree reports
  19,411.8 million USD as `Revenues` for its fiscal year 2025, and 19,395.7 million USD of it as net sales
  (0000935703-26-000025). Its gross profit holds only the net sales.
- For 94 of the 95 companies of option A, the proven part is a line of the income statement, such as "Net sales" or "Total
  revenues". The other company is Select Medical (0001320414-26-000007). Its proven part has the label "Total revenue" outside the
  income statement, and equals the release. No label of the other operating income names a royalty, a license, a rent, or a revenue.
- A filed total with another value exists in 6 periods of two companies, and the proven part replaces each one:

  | Company | Period | Filed total | Proven part | Filing |
  | ------- | ------ | ----------: | ----------: | ------ |
  | Autohome | 2025, in million CNY | 325.6 | 6,452.0 | 0001193125-26-155932 |
  | Autohome | 2025, in million USD | 46.6 | 922.6 | 0001193125-26-155932 |
  | Autohome | 2024, in million CNY | 306.0 | 7,039.6 | 0001193125-26-155932 |
  | Autohome | 2023, in million CNY | 134.4 | 7,184.1 | 0001193125-26-155932 |
  | Lands' End | First quarter of 2026, in million USD | 205.1 | 238.9 | 0001193125-26-263736 |
  | Lands' End | First quarter of 2025, in million USD | 227.8 | 261.2 | 0001193125-26-263736 |

**Comparison for decision 4 of [ADR 0188](0188-names-from-our-rules-sums-from-the-filing.md).** The script compared each of the
416 periods with the release:

| Result | Periods | Companies |
| ------ | ------: | --------: |
| Equal to the release | 348 | 90 |
| Empty in the release | 14 | 5 |
| Another value in the release | 6 | 3 |
| The release does not have the period | 9 | 7 |
| A translation into another currency, which the release does not show | 5 | 5 |
| Neither a quarter nor a year | 34 | 13 |

- **The 6 other values.** Three are the years of Autohome, and two are the quarters of Lands' End. The sixth is 2023 of
  NPK International. It goes from 749.6 to 207.6 million USD, the figure that its newer reports give after the sale of a
  business (0000071829-26-000009).
- **Benchmark.** The comparison read each revenue in the answer key with the API `companyfacts` of the SEC. For Autohome, the
  proven part equals the key, and the filed total does not. Devon Energy and Graphic Packaging also have two values, and the key
  has the filed total. Each newest report with a period of the key uses the filed total in its calculation, so the total stays:
  0001193125-26-056485 and 0001193125-26-451216 for Devon Energy, 0001408075-26-000009 and 0001408075-26-000052 for Graphic
  Packaging. No score falls, and no figure that equals the key changes.
- **Older periods.** The calculations of these two companies before 2026 were not read, so the comparison does not cover the
  periods that only those reports have.
- **Fourth quarters.** For the quarter of Lands' End to 2026-01-30, the release subtracts two different revenues: 574.7 million
  USD. The right value is 462.4 million. This change gives it only if a report with the nine months also proves the part. In both
  such reports (0001193125-25-312757 and 0001193125-26-486951), the operating income adds up with the contract revenue and not with
  the filed total. Their calculations did not go through the rule. The quarter to 2025-01-31 was not checked.

**Consequences.**

- Ormat Technologies (0001296445-26-000006), ARKO (0001193125-26-071464), ARKO Petroleum (0001193125-26-215664),
  Cedar Realty Trust (0000761648-26-000008), and NPK International (0000071829-26-000009) get a revenue for quarters or
  years that the release lacks.
- The rule of a filed zero ([ADR 0196](0196-a-filed-revenue-of-zero-gives-way.md)) uses the same test. No filing of the six
  files has a zero that this amendment changes.
- A filer can report a second revenue after its costs under a name that starts with `OtherOperatingIncomeExpense`, such as an
  own element that also holds royalties. Its revenue is then too low. No case is known.
- `TRANSFORM_VERSION` goes to 79. Stored units get the values only after a full replay.

The program of the measurement is not committed.

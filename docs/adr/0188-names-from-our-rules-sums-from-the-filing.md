# ADR 0188: Names from Our Rules, Sums from the Filing

| Field | Value |
| ----- | ----- |
| Date | 2026-12-26 |
| Decided by | The owner. The agent of STA-1107 decided that the change in cash still only fills a gap, that the cash gets its own test, and that a filed total of the cash goes first |
| Ticket | [STA-1105](https://linear.app/state-machine/issue/STA-1105), [STA-1107](https://linear.app/state-machine/issue/STA-1107), and [STA-1109](https://linear.app/state-machine/issue/STA-1109), accessed 2026-12-26 |

## Context

Our rules do two jobs. They say which element means which figure, and they say how lines add up. The calculation linkbase
of a filing already states the second part for its own company.

Most rules use the linkbase only to fill a gap. If a synonym rule finds a value, the linkbase does not check it, except
for the capital expenditures. So a part can count as the total. The 10-K of NiSource (0001111711-26-000027) reports 6,522.8 million USD
of revenue from customers, and we show it as the revenue of 2025. Its linkbase adds 119.4 million of other revenue, which
gives 6,642.2.

## Assumptions

- The linkbase of a filer describes its own statements.
- Almost every filing of 2026 has one: 17,013 of 17,044 reports in the Notes files. Almost no filing before the third
  quarter of 2013 has one in the store ([ADR 0183](0183-a-calculation-proves-a-revenue-part.md)).
- The answer key is correct. If a correct change fails because of a wrong entry, the entry is fixed first, from the report.

## Decision

1. **Synonym rules find the line. The filing decides if the line is the total or a part.** The calculation linkbase decides
   first. The tests of [ADR 0177](0177-capital-expenditures-from-the-filed-sums.md),
   [ADR 0182](0182-a-cash-flow-total-from-its-two-filed-parts.md),
   [ADR 0183](0183-a-calculation-proves-a-revenue-part.md),
   [ADR 0185](0185-the-tax-line-proves-a-pretax-income-part.md), and
   [ADR 0187](0187-the-cash-line-of-the-balance-sheet.md) stay as they are. The limit "only fills a gap" of ADR 0183,
   ADR 0185, and ADR 0187 ends for a figure when its step of decision 5 merges. The step for a cash flow also ends the
   limit of ADR 0182 to filings without a total, but only for the linkbase. The change in cash still only fills a gap.
2. **If the linkbase shows that the line is a part, the proven total counts.** A line is a part only if a sum above it is
   the same figure. If no sum above it is the figure, the line is not a part, and its value stays. The tests of decision 1
   say if the value is proven. The rule covers a filed total too, which is the value of an alias. If the sum is the figure
   but the filing does not prove its amount, the figure stays empty. A proven part never replaces a filed total.

   For the cash, the total is not a sum. It is the cash line of the balance sheet that ADR 0187 proves. This line can hold
   restricted cash, so it never replaces a filed total of the cash. It can replace only a narrow part or a line total. The
   step for the cash adds a test that says when such a value is only a part of this line.
3. **If nothing decides, the value stays and counts as not proven.** The provenance says if the value is proven.
4. **The benchmark and the checks come first.** A change that replaces or removes a present figure merges only after a
   run gives its scores. This covers proofs and synonym rules. It also covers a value that fills a gap in one filing but
   replaces the figure from another filing. A change that only adds figures can merge without a run. A change that lowers
   a score, or changes a correct figure, does not merge.
5. **One figure at a time, revenue first.** Each step compares the old and the new values of all companies. The tests of
   ADR 0183 and ADR 0185 prove only that a part is the whole. So the steps for the revenue and the pretax income each add
   a test that says which sum above the line is the figure, and what happens if two sums fit.

## Options Considered

| Option | Result |
| ------ | ------ |
| **Synonyms name the line, the linkbase decides on the total (chosen)** | Finds the total of NiSource, and keeps a value where the linkbase is silent |
| Linkbase only as a fallback for gaps | Never corrects a value that is only a part |
| Linkbase for everything | It names no meaning, so it cannot say which sum is the revenue. It holds no division, so most earnings per share are lost |
| Change all figures in one step | One error reaches every company, and no comparison shows its cause |

**Measurement.** On 2026-12-26, a local program looked up 452 yearly figures of 50 large companies, read from their 10-Ks,
in the linkbases of these companies. The linkbase holds the amount of 395 of the 405 figures other than earnings per
share, and of 11 of the 47 earnings per share. The count says that the linkbase holds the amount, not that a rule picks it. The
program was not committed.

## Consequences

- The steps of decision 5 wait until the benchmark runs on a change. The capital expenditures keep their rule.
- Until then, a local comparison of the benchmark companies with the answer key is the run for every other change that
  decision 4 covers. The PR says that no score falls and that no correct figure changes.
- The repository does not hold the answer key. [STA-1104](https://linear.app/state-machine/issue/STA-1104), accessed
  2026-12-26, holds it. A change whose author cannot read it waits.
- The decision does not cover the values of segments, because the linkbase rules skip them.
- NiSource keeps the wrong revenue until the revenue step merges.
- A value without a proof becomes visible. Values from filings without a linkbase are such values.

## Amendment 1 (2026-12-27): A Proven Part Replaces a Stray Total

Decided by the owner. This amendment replaces the sentence "A proven part never replaces a filed total" of decision 2, for the
revenue only. It adds no test for a sum above the line, so the revenue step of decision 5 stays open.

**The case.** A **stray total** is an amount that a filer reports as `Revenues`, but that its income statement does not use.
The 10-K of Burlington Northern Santa Fe for 2025 (0000934612-26-000004) reports `Revenues` of 105 million USD outside the
income statement. Its linkbase subtracts the expenses of 15,366 million from a contract revenue of 23,421 million. The result
is the operating income of 8,055 million. We show 105 million.

**Decision.** A revenue part replaces the filed total of its period if all of these hold:

1. The calculation proves the part, as [ADR 0183](0183-a-calculation-proves-a-revenue-part.md) says.
2. The two values differ by more than the rounding.
3. The calculation uses no filed total of the period. It uses a total if one of these holds:
   - The total passes the same test, with a chain that ends at the operating income or at the pretax income.
   - Sums add the total to one of these incomes, directly or through subtotals. They can add other lines, and they can
     fail to add up. A total of zero does not count. A chain through the proven part does not count, because the total is
     then one line of the part. A sum with another income as a line does not count, because a side amount can stand there.

Only the standard elements of our lists count. The rule names no company. If the calculation proves no part, the filed
total stays.

**Options.** Measured on 2026-12-27 on the Notes files `2017q3`, `2020q1`, and `2025_11` to `2026_10`. A script models each
option:

| Option | Filed totals that it replaces | Why it won or lost |
| ------ | ----------------------------: | ------------------ |
| Replace each total that differs from a proven part | 380 | In 89 of them, the calculation also proves the total. Boston Beer and Molson Coors report the revenue with and without excise taxes |
| Test the total only against the operating income | 291 | Apache subtracts all its costs from the total to get its pretax income, so its total is the revenue |
| **Test the total against both incomes (chosen)** | 288 | Keeps the totals of Apache. The second test of point 3 changes no period of the measurement. 10 of the 288 differ only by the rounding, so point 2 keeps their total, and the rule replaces 278 |
| A list of the companies with a wrong total | None measured | A new filer with the same error stays wrong |

**Comparison for decision 4.** The script compared each result with the release of 2026-12-27 and with the file `pre.tsv`:

- **Benchmark.** None of the 50 companies of the answer key has such a period. No score falls.
- **Income statement.** In all 288 periods of 68 companies, the income statement of the filing shows the proven part. In
  282 of them, it does not show the filed total. In the other 6, the total is one line of the revenue. United States Steel
  shows 11,506 million USD of net sales, and 12,937 million with the sales to related parties (0001163302-20-000012).
- **Release.** Of the 288 periods, 167 hold the stray total in the release. They belong to 52 companies. 139 of them differ from the proven part by
  more than 1%. Some examples, in million USD:

| Company | Period | Filing | Filed total | Proven part |
| ------- | ------ | ------ | ----------: | ----------: |
| Burlington Northern Santa Fe | Year 2025 | 0000934612-26-000004 | 105.0 | 23,421.0 |
| Cooper-Standard | Year 2019 | 0001320461-20-000009 | 0.0 | 3,108.4 |
| Republic Services | First quarter of 2026 | 0001060391-26-000212 | 4,699.0 | 4,113.0 |
| Verra Mobility | First quarter of 2026 | 0001193125-26-209227 | 27.3 | 223.6 |
| Gaia | Year 2025 | 0001193125-26-096522 | 4.5 | 99.0 |

- **Transform.** The `transform` job ran on the 14 files on a local disk. It replaces 278 periods of 64 companies, and each has the
  proven part. The 3 periods of Apache and the 10 periods with a rounding difference keep the filed total.
- **Fourth quarters.** In 17 fourth quarters, one input is a proven part and the other is a filed total. This change
  replaces an input of 9 of them. The right value takes both inputs from the element of the part. In million USD:

| Company | Fourth quarter to | Release | With this change | Right |
| ------- | ----------------- | ------: | ---------------: | ----: |
| ESG | 2024-12-31 | 14.3 | 5.6 | 5.6 |
| Fatpipe | 2025-03-31 | 9.8 | 3.8 | 3.8 |
| Fatpipe | 2026-03-31 | 13.6 | 7.2 | 7.2 |
| Global Technologies | 2025-06-30 | -1.5 | 0.6 | 0.6 |
| I-ON Digital | 2025-12-31 | 0.1 | 0.1 | 0.1 |
| ESG | 2025-12-31 | 2.9 | 1.6 | 2.0 |
| Nortech Systems | 2025-12-31 | -75.8 | -75.8 | 30.3 |
| Lands' End | 2025-01-31 | 381.9 | 590.3 | 441.7 |
| Lands' End | 2026-01-30 | 402.3 | 574.7 | 462.4 |

Four quarters become right, one stays right, and no right quarter gets a wrong value. The last four stay wrong, and
the two of Lands' End get worse. The reason is that the other filing of the pair proves no part. ADR 0185 blocks each pair of
two kinds for the pretax income. This amendment has no block for the revenue, because a block of these 9 pairs also
removes the 5 right quarters. The agent that built the change made this choice, not the owner.

The comparison does not cover the other files from before November 2025. The script was not committed.

**Consequences.**

- The rule of a replaced value is `us-gaap/proven-part/revenue@2`. The value of a filed total keeps its rule.
- A stray total in a filing without a proven part stays.
- `TRANSFORM_VERSION` goes to 53. Stored units keep the stray totals until a replay of their filings.
- The replay must run before the next annual reports. Otherwise, a fourth quarter can subtract a stray total of a stored
  quarterly report from a proven year. After the replay, this can still happen if the quarterly report proves no part, as for
  Lands' End.

## Amendment 2 (2026-12-27): A Proven Part Replaces a Smaller Part

Decided by the agent of [STA-1109](https://linear.app/state-machine/issue/STA-1109), accessed 2026-12-27. This is the revenue step
of decision 5 for the case of two parts. It adds the test for a sum above the line.

**Decision.** A revenue that the part rule took gives way to another part of our lists if all of these hold:

1. The calculation proves the other part, as [ADR 0183](0183-a-calculation-proves-a-revenue-part.md) says.
2. One sum of the filing adds the first part to it with the weight 1, and the lines give its value.
3. No line of this sum with a value has a weight below zero.

The rule tests only the first proven part in the order of the lists. If this part fails point 2 or 3, the value stays.
The rule names no company.

**Options.** Measured on 2026-12-27 on 8 Notes files of 2026. A script looked for each sum that adds the revenue of the part
rule to other lines and leads to the operating income:

| Option for the sum | Values | Companies | Why it won or lost |
| ------------------ | -----: | --------: | ------------------ |
| **A part of our lists (chosen)** | 13 | NiSource | Each value is the "Total Operating Revenues" of the income statement |
| Any element, also one of the filer | 21 | NiSource, Marathon Petroleum, and Brand Engagement Network | Marathon adds 230 million USD of income from equity method investments and 103 million of other income (0001510295-26-000042). Brand Engagement Network adds to its gross profit |

**Comparison for decision 4.** The transform rules ran before and after on the Notes files `2017q3`, `2020q1`, `2025_11`,
`2025_12`, `2026_02` to `2026_08`, and `2026_10`:

- Only the 13 values of NiSource change. For 2025, the revenue goes from 6,522.8 to 6,642.2 million USD
  (0001111711-26-000027).
- **Benchmark.** NiSource is the only one of the 50 companies that changes. No score falls, and no correct figure changes.

**Consequences.**

- The rule of a replaced value is `us-gaap/proven-part/revenue@2`.
- Another line of the sum can have a negative value. The proven part can then be lower than the smaller part. No measured
  value shows this case.
- The replay must run before the next annual reports. Otherwise, a fourth quarter can subtract the contract revenue of a
  stored quarterly report from a proven year. After the replay, this can still happen if the quarterly report proves no part.
- The 10-K of NiSource also files its yearly contract revenue with the dates of the fourth quarter. The revenue of that quarter
  stays wrong, because no proof covers the period.
- The gross margin and other ratios of these periods use the higher revenue.
- Silver keeps each segment value. The check of [ADR 0116](0116-segment-revenue-from-a-part-needs-the-whole.md) runs before
  this rule, so it compares a checked part with the smaller part. A segment can then keep a value that is only a part. No
  measured value shows this case.
- Gold compares the sum of the segments with the revenue of the company
  ([ADR 0170](0170-leave-out-a-segment-that-contains-others.md)). A yearly segment can then appear or disappear in the
  published file. No run measured this effect.
- A filer can put taxes that it collects for a state into a proven part. The revenue then includes these taxes. No measured value shows this case.
- `TRANSFORM_VERSION` goes to 58. The stored values change only after a full replay.

## Amendment 3 (2026-12-27): The Change in Cash Can Replace a Cash Flow Total

Decided by the agent of STA-1104. This amendment replaces the sentence "The change in cash still only fills a gap" of
decision 1. [ADR 0182](0182-a-cash-flow-total-from-its-two-filed-parts.md), Amendment 2, holds the conditions and the
reason.

## Amendment 4 (2026-12-28): The Effect of Exchange Rates That a Note Repeats

Decided by the agent of STA-1108. It applies decision 1 to one more figure, the effect of exchange rates on cash.

**Reason.** Restaurant Brands International Limited Partnership reports an effect of 16 million USD in its cash flow
statement for 2025 (0001618755-26-000009). A note repeats the 16 million with the element for disposal groups. The part rule
takes the first element only if the filing does not report the second one, so the filing gave no effect. The change in cash
then missed 16 million USD, and could not prove that the operating cash flow of 1,714 million leaves out -100 million of
discontinued operations.

**Decision.** The effect of the statement is the whole effect if all of these conditions hold:

1. A sum of the filer adds it to the filed change in cash with the weight 1, and the lines give the change in cash.
2. No sum of the filer adds the effect on disposal groups with a value. No line with a value in the sum of condition 1 has
   that effect in the sums below it. There, the effect can lack a value.
3. No other line of the sum with a value is or includes an effect of exchange rates by its name. The text `ExchangeRate` in
   the name says so, except in `ExcludingExchangeRateEffect`.

The rule only fills a gap. Its ID is `us-gaap/proven-part/exchange-rate-effect@1`.

**Options.** Measured on 2026-12-28 on the Notes files `2019q1`, `2020q1`, `2022q1`, `2024q1`, `2026_02` to `2026_08`, and
`2026_10`.

| Option | Result |
| ------ | ------ |
| **A (chosen): the sum of the filer decides** | 10 companies get 29 values for the effect in 16 filings. The three cash flows of Restaurant Brands change. No value goes away |
| B: always add both effects | Counts the 16 million USD of Restaurant Brands twice |
| C: always take the effect of the statement | Leaves out the second effect of filers that add both, such as Plains All American Pipeline, Smithfield Foods, and Pursuit Attractions and Hospitality |
| D: two equal amounts are one amount | Two different effects can be equal by chance. It also misses Fortune Brands Innovations, whose note holds a different amount (0000950170-24-021148) |

**Consequences.**

- The operating cash flow of Restaurant Brands is 1,614 million USD, the investing cash flow is -324 million, and the
  financing cash flow is -1,411 million.
- A filer can leave the effect on disposal groups out of its linkbase and hide it in a line without the text
  `ExchangeRate` in its name, such as `NetCashProvidedByUsedInDiscontinuedOperations`. The value then lacks this effect. No measured value shows this case.
- `TRANSFORM_VERSION` goes to 70. The stored values change only after a full replay.
- A replay must run before the next annual reports. Otherwise a fourth quarter can subtract the uncorrected cash flow of a
  stored quarterly report from a corrected year. After the replay, this can still happen if the quarterly report proves
  nothing. The number of such quarters is not measured.

## Sources

- The Notes files that Amendment 4 names, and one filing of each of the 10 companies, read on 2026-12-28. The program and the
  script were not committed.
- The Notes files that Amendment 2 names, read on 2026-12-27. The program and the script were not committed.
- The Notes files `2017q3`, `2020q1`, and `2025_11` to `2026_10` of the SEC with their files `cal.tsv` and `pre.tsv`, and the
  filings that Amendment 1 names, read on 2026-12-27.
- The Notes files `2026_02` to `2026_08` and `2026_10` of the SEC with their file `cal.tsv`, read on 2026-12-26.
- The 10-K 0001111711-26-000027 of NiSource.

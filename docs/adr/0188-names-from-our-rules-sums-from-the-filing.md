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

## Sources

- The Notes files `2026_02` to `2026_08` and `2026_10` of the SEC with their file `cal.tsv`, read on 2026-12-26.
- The 10-K 0001111711-26-000027 of NiSource.

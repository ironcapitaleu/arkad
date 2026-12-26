# ADR 0188: Names from Our Rules, Sums from the Filing

| Field | Value |
| ----- | ----- |
| Date | 2026-12-26 |
| Decided by | The owner |
| Ticket | [STA-1105](https://linear.app/state-machine/issue/STA-1105) and [STA-1109](https://linear.app/state-machine/issue/STA-1109), accessed 2026-12-26 |

## Context

Our rules do two jobs. They say which element means which figure, and they say how lines add up. The calculation linkbase
of a filing already states the second part for its own company.

Most rules use the linkbase only to fill a gap. If a synonym rule finds a value, nothing checks it, except for the capital
expenditures. So a part can count as the total. The 10-K of NiSource (0001111711-26-000027) reports 6,522.8 million USD
of revenue from customers, and we show it as the revenue of 2025. Its linkbase adds 119.4 million of other revenue, which
gives 6,642.2.

## Assumptions

- The linkbase of a filer describes its own statements.
- Almost every filing has one. In the Notes files of 2026, 17,013 of 17,044 reports do.

## Decision

1. **Synonym rules find the line. The filing decides if the line is the total or a part.** The calculation linkbase decides
   first. The proofs of [ADR 0182](0182-a-cash-flow-total-from-its-two-filed-parts.md),
   [ADR 0183](0183-a-calculation-proves-a-revenue-part.md), and
   [ADR 0185](0185-the-tax-line-proves-a-pretax-income-part.md) stay as they are.
2. **If the line is a part, the proven total counts.** Without a proven total, the figure stays empty.
3. **If nothing decides, the value stays and counts as not proven.** The provenance says which of the two it is.
4. **The benchmark and the checks come first.** The rules change only after a run gives the scores of a change before its
   merge. A change that lowers a score, or changes a correct figure, does not merge.
5. **One figure at a time, revenue first.** Each step compares the old and the new values of all companies.

## Options Considered

| Option | Result |
| ------ | ------ |
| **Synonyms name the line, the linkbase decides on the total (chosen)** | Finds the total of NiSource, and keeps a value where the linkbase is silent |
| Linkbase only as a fallback for gaps | Never corrects a value that is only a part |
| Linkbase for everything | It names no meaning, so it cannot say which sum is the revenue. It holds no division, so most earnings per share are lost |
| Change all figures in one step | One error reaches every company, and no comparison shows its cause |

**Measurement.** For the figures of large companies that we compared with their 10-Ks, the linkbase of the company holds
the correct value of 98% of the figures other than earnings per share. For earnings per share, it is 23%.

## Consequences

- [`how_a_figure_is_made.md`](../design/how_a_figure_is_made.md) describes the approach on one page.
- Until the benchmark runs on a change, new proofs only fill gaps, as today.
- A value without a proof becomes visible. Many small filers can have such values.

## Sources

- The Notes files of the SEC of 2026 with their file `cal.tsv`, read on 2026-12-26.
- The 10-K 0001111711-26-000027 of NiSource.

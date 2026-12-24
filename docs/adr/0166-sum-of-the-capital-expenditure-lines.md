# ADR 0166: The Capital Expenditures Are the Sum of the Filed Lines

| Field | Value |
| ----- | ----- |
| Date | 2026-12-24 |
| Decided by | The agent of STA-1004 |
| Ticket | [STA-1004](https://linear.app/state-machine/issue/STA-1004), accessed 2026-12-24 |

## Context

The free cash flow is the operating cash flow less `CapitalExpenditures`. Few filers report the total,
`PaymentsToAcquireProductiveAssets`. For the others, the part rule took
`PaymentsToAcquirePropertyPlantAndEquipment`, but only if the filing reported no other part of the total.

So a small line removed the whole value. Snowflake reports 101.6 million USD of property and equipment
for the fiscal year to January 2026, and 3.1 million of intangible assets. It got no capital
expenditures and no free cash flow. The software that a company develops, `PaymentsToDevelopSoftware`,
did not count and did not block. So the value of 46.3 million for the year before leaves out 29.4 million.

A **kind** is as in [ADR 0161](0161-a-weaker-value-gives-way-to-a-filed-total.md): a filed total, or a
value that is weaker by its rule. A fourth quarter needs a year and nine months of one kind.

## Assumptions

- A filer that shows two lines next to each other in the cash flow statement does not count one inside
  the other.
- The frames of 2025 stand for the other years.

## Decision

1. **If a filing does not report the total, `CapitalExpenditures` is the sum of the lines that it reports.**
   The lines are property and equipment, intangible assets, the three software elements, equipment on
   lease, mineral rights, and other productive assets.
2. **Property and equipment must have a value.** Without it, there is no value.
3. **The sum also covers a filing with property and equipment alone.** The concept has no part, so its
   confidence there is `Computed`, not `Synonym`.
4. **`PaymentsForSoftware` replaces the software that a company develops and the software that it buys.**
5. **Crypto assets do not count and do not block.** Filers buy them as an investment.
6. **`PaymentsForDelayedTaxExemptExchange` still blocks.**

## Options Considered

Measured on 2026-12-24 on the SEC frames for the calendar year 2025.

| Option | Filers that change | Fourth quarter |
| ------ | ------------------ | -------------- |
| **Sum for every filing without a total (chosen)** | 618 get a value, 163 get a higher one | One kind, except if the total comes or goes |
| Part for one line, sum for more lines | The same | Two kinds for about a quarter of the 618, so no value |
| Property and equipment alone, with no blocking line | 618 get a value that is too low | One kind |
| The part rule as it was | 0 | One kind |

- **The lines do not overlap.** A random sample holds 254 pairs of property and equipment and another line in
  one filing. In 239 pairs, both have the same parent in the calculation linkbase of the filer. In 13
  pairs, the other line is in no sum. In 2, it is below the financing cash flow. In no pair is it below property and
  equipment.
- **Two kinds.** Of the 618 filers, 397 also report property and equipment for the first calendar
  quarter of 2025. 102 of them report no other line there.
- **A switch between the total and the lines is rare.** 15 of about 2,790 filers use the total for the year
  and the lines for the first quarter, or the reverse.
- **Property and equipment is needed.** A sample holds 91 pairs of a filer and an intangible or software
  line, where the frames hold neither the total nor property and equipment. In 34 pairs, the filing shows
  another line for property or equipment next to it, some with an element of the filer. The other
  line alone is then too low.
- **Software.** 6 filings report `PaymentsForSoftware` and one of its parts. None shows the two next to
  each other in a sum, and the amounts of 2 pairs agree within 1%.

## Consequences

- Snowflake gets 104.7 million USD for the fiscal year to January 2026, so its free cash flow is 1,117.2
  million.
- The free cash flow of a company that develops software falls by that software.
- About 13 of 254 pairs name a line that is only in a note. If property and equipment holds that amount, the
  sum counts it twice.
- In 2 of the 254 pairs, the filer puts the other line into the financing cash flow. The sum still
  counts it.
- If only the year reports a second line, the fourth quarter holds that line for the whole year, so it is
  too high. The sum of the four quarters equals the year.
- If a filer reports the total for the year and only the lines for the nine months, the fourth quarter has no
  value.
- A newer sum below an older filed total gives way to it, as ADR 0161 says.
- A segment gets the sum of its own lines, so the segments can add up to less than the company.
- The stored values change only through a full replay. Until then, a new filing has the kind of a line
  total, and the stored filings of the same year have the kind of a filed total. So silver and gold
  derive no quarter from the two, and the trailing free cash flow of the filer is `null`. The replay must
  follow the merge.

## Open Questions

- Some filers report property and equipment only with an element of their own, or with
  `PaymentsForCapitalImprovements` or `PaymentsToAcquireMachineryAndEquipment`. They still get no value.
  [STA-850](https://linear.app/state-machine/issue/STA-850) (accessed 2026-12-24) measures these gaps.

## Sources

- The frames `https://data.sec.gov/api/xbrl/frames/us-gaap/<element>/USD/CY2025.json` and `CY2025Q1.json`,
  read on 2026-12-24, and the calculation linkbases of the sampled filings. The scripts were not committed.
- The company facts of Snowflake, CIK 1640147, read on 2026-12-24.
- `xbrl/src/us_gaap/mappings.rs` at `67361af`: the part rule before this decision.

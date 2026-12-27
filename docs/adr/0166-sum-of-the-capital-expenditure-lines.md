# ADR 0166: The Capital Expenditures Are the Sum of the Filed Lines

| Field | Value |
| ----- | ----- |
| Date | 2026-12-24 |
| Decided by | The project owner chose decision 5 in the chat. The agent of STA-1004 made the other decisions |
| Ticket | [STA-1004](https://linear.app/state-machine/issue/STA-1004), accessed 2026-12-24 |

## Context

The free cash flow is the operating cash flow less `CapitalExpenditures`. Few filers report the total,
`PaymentsToAcquireProductiveAssets`. For the others, the part rule took
`PaymentsToAcquirePropertyPlantAndEquipment`, but only if the filing reported no other part of the total.

So a small line removed the whole value. Snowflake reports 101.6 million USD of property and equipment
for the fiscal year to January 2026, and 3.1 million of purchased intangible assets. It got no capital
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
   The lines are property and equipment, the three software elements, equipment on lease, mineral rights,
   and other productive assets.
2. **Property and equipment must have a value.** Without it, there is no value.
3. **The sum also covers a filing with property and equipment alone.** The concept has no part, so its
   confidence there is `Computed`, not `Synonym`.
4. **`PaymentsForSoftware` replaces the software that a company develops and the software that it buys.**
5. **Purchases of intangible assets do not count and do not block.** The element holds licenses and drug
   rights, but also crypto assets and whole businesses. Crypto assets under their own element do not
   count either, because filers buy them as an investment.
6. **`PaymentsForDelayedTaxExemptExchange` still blocks.**

## Amendment 1: Without Property and Equipment, Its Parts Can Give the Value

Date: 2026-12-25. Decided by the agent of
[STA-1043](https://linear.app/state-machine/issue/STA-1043), accessed 2026-12-25. Reason: 101 active companies
report elements below property and equipment and not the line itself, and got no free cash flow.

1. **Decision 2 holds for this sum only.** If it gives no value, the parts total of
   [ADR 0173](0173-capital-expenditures-from-the-parts-of-property-and-equipment.md) can give one.
2. **Software alone still gives no value.**

Consequence: ADR 0173 holds the measurement and the limits.

## Amendment 2: Without a Value, the Filed Sums of the Filer Can Give It

Date: 2026-12-25. Decided by the agent of
[STA-850](https://linear.app/state-machine/issue/STA-850), accessed 2026-12-25. Decision 2 leaves a filing without property and equipment empty. This now holds for the
rules of this ADR and of ADR 0173 only. If none of them gives a value, the filed sums of the filer can give one, or
the value 0 ([ADR 0177](0177-capital-expenditures-from-the-filed-sums.md)).
Decision 6 still blocks the sum of this ADR, but not the filed sum: `PaymentsForDelayedTaxExemptExchange` is there a
line with an unclear name, so it stops the zero only.

## Amendment 3: The Filed Sum Also Replaces or Confirms This Sum

Date: 2026-12-26. Decided by the agent of
[STA-850](https://linear.app/state-machine/issue/STA-850), accessed 2026-12-26. Amendment 2 let the filed sum give a value only if no
other rule gives one. Now the filed sum decides first. It replaces a sum of this ADR that differs from it, and confirms one that
is equal. Amendment 1 of [ADR 0177](0177-capital-expenditures-from-the-filed-sums.md) holds the reason and the measurement.

## Options Considered

Measured on 2026-12-24 on the SEC frames for the calendar year 2025.

Of 3,520 filers with property and equipment and no total, 618 had no value.

| Option | Filers that change | Fourth quarter |
| ------ | ------------------ | -------------- |
| **Sum without intangible assets (chosen)** | 618 get a value, 163 get a higher one | One kind, except if the total comes or goes |
| Sum with intangible assets | The same filers. Of 455 with intangible assets, 77 lose more than 10% of a positive free cash flow, and for 19 of them it falls to zero or below | One kind, except if the total comes or goes |
| Part for one line, sum for more lines | The same as the chosen option | Two kinds for about one in seven of the 367 filers with more lines, so no value |
| Property and equipment alone, with no blocking line | 618 get a value. It leaves out the software | One kind |
| The part rule as it was | 0 | One kind |

- **Intangible assets.** Synopsys reports the purchase of a business of 16,681 million USD as intangible
  assets in its 10-K for fiscal year 2025. With it, the free cash flow of 1,349 million becomes -15,332
  million. Snowflake defines its free cash flow as the operating cash flow less property and equipment and
  capitalized software. T-Mobile US subtracts property and equipment, but no spectrum licenses.
  Comcast also subtracts its intangible assets. Its own free cash flow for 2025 is 19,235 million, and
  ours is 21,893 million. The cost of the decision: 2,658 million of Comcast and 2,568 million of T-Mobile
  US do not count.
- **The lines do not overlap.** A random sample holds 209 pairs of property and equipment and another line in
  one filing. In 196 pairs, both have the same parent in the calculation linkbase of the filer. In 11
  pairs, the other line is in no sum. In 2, it is below the financing cash flow. In no pair is it below
  property and equipment.
- **Two kinds.** Of the 367 filers with more lines, 274 also report property and equipment for the first
  calendar quarter of 2025. 39 of them report no other line there.
- **A switch between the total and the lines is rare.** 15 of about 2,790 filers use the total for the year
  and the lines for the first quarter, or the reverse.
- **Property and equipment is needed.** A sample holds 61 pairs of a filer and a software line, where the
  frames hold neither the total nor property and equipment. In 21 pairs, the filing shows another line for
  property or equipment next to it, some with an element of the filer. The software alone is then too low.
- **Software.** 6 filings report `PaymentsForSoftware` and one of its parts. None shows the two next to
  each other in a sum, and the amounts of 2 pairs agree within 1%.

## Consequences

- Snowflake gets 101.6 million USD for the fiscal year to January 2026, so its free cash flow is 1,120.3
  million.
- A filed total can hold intangible assets, and the sum does not. So the values of two companies can
  differ in what they cover.
- If a filer reports its software as intangible assets, the sum leaves that software out, and the free
  cash flow is too high. Comcast is such a filer: its 10-K relates cash paid for intangible assets to
  software development.
- The free cash flow of a company that develops software falls by that software.
- 11 of the 209 pairs name a line that is only in a note. If property and equipment holds that amount, the
  sum counts it twice.
- In 2 of the 209 pairs, the filer puts the other line into the financing cash flow. The sum still
  counts it.
- If only the year reports a second line, the fourth quarter holds that line for the whole year. It is
  too high if the filer paid a part of it in an earlier quarter. The sum of the four quarters equals the year.
- If a filer reports the total for the year and only the lines for the nine months, the fourth quarter has no
  value.
- A newer sum below an older filed total gives way to it, as ADR 0161 says.
- A segment gets the sum of its own lines, so the segments can add up to less than the company.
- The stored values change only through a full replay. Until then, a new filing without
  the total has the kind of a line total. The stored filings of the same year have the kind of a filed
  total. So silver and gold
  derive no quarter from the two, and the trailing free cash flow of the filer is `null`. The replay must
  follow the merge.

## Open Questions

- Some filers report property and equipment only with an element of their own, or with
  `PaymentsForCapitalImprovements` or `PaymentsToAcquireMachineryAndEquipment`. They still get no value.
  [STA-850](https://linear.app/state-machine/issue/STA-850) (accessed 2026-12-24) measures these gaps.

## Sources

- The frames `https://data.sec.gov/api/xbrl/frames/us-gaap/<element>/USD/CY2025.json` and `CY2025Q1.json`,
  read on 2026-12-24, and the calculation linkbases of the sampled filings. The scripts were not committed.
- The company facts of Snowflake, CIK 1640147, and of Synopsys, CIK 883241, read on 2026-12-24.
- The 10-K of Comcast, CIK 1166691, and of T-Mobile US, CIK 1283699, for the fiscal year 2025, read on
  2026-12-24.
- The earnings release of Comcast of 2026-01-29, exhibit 99.1 of its 8-K, read on 2026-12-24: its
  definition of the free cash flow.
- The earnings release of Snowflake of 2026-02-25, exhibit 99.1 of its 8-K, read on 2026-12-24: its
  definition of the free cash flow.
- `xbrl/src/us_gaap/mappings.rs` at `67361af`: the part rule before this decision.

# ADR 0172: The Capital Expenditures Can Come From the Parts of Property and Equipment

| Field | Value |
| ----- | ----- |
| Date | 2026-12-25 |
| Decided by | The agent of STA-1043 |
| Ticket | [STA-1043](https://linear.app/state-machine/issue/STA-1043), accessed 2026-12-25 |

## Context

`CapitalExpenditures` is the filed total, or the sum of the filed lines with
`PaymentsToAcquirePropertyPlantAndEquipment` as the needed line
([ADR 0166](0166-sum-of-the-capital-expenditure-lines.md)). Of 6,139 active companies, 3,131 have a
trailing free cash flow. 2,319 have the operating cash flow and lack only the capital expenditures.

336 of these 2,319 report an element below property and equipment in the calculation tree, in all or some of the
needed periods. Corning reports 1,282 million USD for 2025 as `PaymentsForCapitalImprovements`, and nothing
else for property and equipment (0000024741-26-000124).

A **part** in this ADR is an element below property and equipment in the calculation tree. A **kind** is as
in [ADR 0161](0161-a-weaker-value-gives-way-to-a-filed-total.md).

## Assumptions

- If a filer reports one amount once as property and equipment and once as a part, the part is its whole
  property and equipment. Such a filer does the same in other periods.
- The company facts of the SEC hold every standard element of a filing without dimensions. They hold no
  element of the filer.

## Decision

1. **If a filing reports neither the total nor property and equipment for the company in any period,
   `CapitalExpenditures` is the sum of its parts and of the other lines.** At least one of five parts must have a value: other
   property and equipment, machinery and equipment, capital improvements, furniture and fixtures, and construction in
   process. The other lines are those of ADR 0166.
2. **Another purchase next to a part blocks the sum.** These are aircraft, oil and gas properties, mines,
   timberlands, water systems, land, buildings, real estate, a delayed exchange, and the net of the payments and the
   proceeds. The parts are then not the whole.
3. **The rule has a kind of its own, `parts-total`.** It is weaker than every other kind. A newer parts total
   gives way to an equal or higher line total, narrow part, or filed total of an older filing.
4. **A derived quarter needs two parts totals, or none.** The difference of property and equipment and a sum
   of parts is no quarter.

## Options Considered

Measured on 2026-12-25 on the company facts of the 6,139 active companies, with the site data of
2026-12-24. The model of the present rule gives the same trailing capital expenditures as the site for 6,053 of them.
Each row changes the chosen rules only in the point that it names.

| Option | Companies that get a free cash flow | Of the 1,000 largest | Present quarters that lose their value | Present quarters that get lower |
| ------ | --- | --- | --- | --- |
| **Five parts, with the blocking lines (chosen)** | 101 | 19 | 47 | 4 |
| A newer parts total replaces an equal value | 101 | 20 | 169 | 12 |
| A quarter from a parts total and a line total | 111 | 21 | 17 | 15 |
| Property and equipment stops the sum only in its own period | 103 | 19 | 48 | 14 |
| Only other property and equipment, and machinery and equipment | 45 | 9 | 14 | 3 |
| Real estate does not block | 147 | 23 | 66 | 5 |
| Land, buildings, and aircraft count as parts | 117 | 23 | 62 | 4 |
| Every child counts, and only the net blocks | 297 | 42 | 170 | 15 |

- **The five parts stand for the whole.** 298 filers report one period once under property and equipment
  or the total, and once under the parts alone. For 206, the two amounts agree within 1%, and for 219
  within 10%. For 46 the sum is too low, and for 33 it is too high. Examples that agree, each with the
  filing that names the part or the line again:

  | Filer | Period end | Million USD | Accession number |
  | ----- | ---------- | ----------- | ---------------- |
  | Corning | 2020-09-30 | 986 | 0001437749-21-024640 |
  | Eli Lilly | 2022-06-30 | 736 | 0000059478-23-000221 |
  | Arthur J. Gallagher | 2016-12-31 | 217 | 0001193125-18-038261 |
  | Ventas | 2019-09-30 | 888 | 0000740260-20-000163 |
  | Penn Entertainment | 2022-12-31 | 263 | 0000921738-25-000008 |
  | Ralph Lauren | 2024-03-30 | 164 | 0001628280-26-037074 |

- **A quarter from two kinds** gives 353 more quarters, and 66 of them are below zero. Of the other 6,106
  new quarters, 156 are. So the pairs of two kinds are often wrong.
- **An equal value keeps its kind.** If a filer changes its element, the newer filing repeats the older
  periods under the part. The older kind can still pair with the other periods of that year. The cost is Caterpillar
  Financial Services. Its nine months of 2025 stay a line total, and its year is a parts total, so it gets
  no trailing value.
- **Property and equipment in any period stops the sum.** A 10-Q can report property and equipment only for
  the year to date, and a part in a note for the quarter. The part then replaces a correct derived quarter.
- **No block by real estate** gives more values, but a company that buys whole buildings then gets only its
  small equipment. Real estate needs a decision of its own.
- **Land and aircraft** mix with lines of airlines. They need a decision of their own.
- **Every part with no blocking line** reads one part of several. An oil producer that reports its wells
  with its own element then gets only its office equipment.
- **A kind of its own.** With the kind `total`, 68 stored values fall below an older value of the same
  period. With `parts-total`, none does.

## Consequences

- No company loses its trailing value in the model. 6,106 quarters get a value, and 72 of the present
  quarters change, 4 of them to a lower value. Of the 4, 2 belong to one company, whose newer filing gives
  a higher amount for nine months and for the year. The other 2 are filed quarters in place of a derived
  quarter, or of a quarter with another start.
- 47 present quarters lose their value, because the two periods that they need are now of two kinds. Silver
  looks for an older pair of one kind, but only for a fourth quarter. A second or third quarter stays
  without a value.
- A segment that reports property and equipment or the total stops the sum only if its value is higher. The
  company facts hold no value with dimensions, so the model does not test this. 101 is an upper limit.
- Corning, Eli Lilly, and Electronic Arts are among the companies that can get a free cash flow.
- If a filer reports another purchase with its own element, the sum is too low, and the free cash flow is
  too high. Norwegian Cruise Line reports its ships with its own element. It is not one of
  the 101 companies. The 46 low filers of the measurement show the size
  of this risk.
- The confidence is `Computed`, and the rule ID names the kind, so a reader can tell such a value.
- The stored values change only through a full replay.

## Open Questions

- The company facts hold no element of the filer. The calculation linkbase of each filing shows whether
  another purchase stands next to a part. If more than one in ten of the companies of a part
  have one, remove the part.
- `PaymentsToAcquireOtherProductiveAssets` alone, oil and gas, aircraft, and real estate still give no
  value. [STA-850](https://linear.app/state-machine/issue/STA-850) (accessed 2026-12-25) counts them.

## Sources

- `https://data.sec.gov/api/xbrl/companyfacts/CIK<cik>.json` of the 6,139 active companies, read on
  2026-12-25. The scripts were not committed.
- The calculation tree of US GAAP 2026 in `xbrl` at `9be6341`.
- The screener and company files of the site with `as_of` 2026-12-24, read on 2026-12-25.

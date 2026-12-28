# ADR 0173: The Capital Expenditures Can Come From the Parts of Property and Equipment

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
   proceeds. The parts are then not the whole. An element of the filer also blocks, in
   any period of the filing. Its name starts with `Payment` or contains `Procurement`, and it names property,
   equipment, fixed assets, capital expenditures, a leasehold, software, tools, satellites, or a services
   agreement.
3. **The rule has a kind of its own, `parts-total`.** It is weaker than every other kind. A newer parts total
   gives way to an equal or higher line total, narrow part, or filed total of an older filing.
4. **A derived quarter needs two parts totals, or none.** The difference of property and equipment and a sum
   of parts is no quarter.

## Amendment 1: The Filed Sums Replace a Blocked Sum, and Two Kinds Can Give a Quarter

Date: 2026-12-25. Decided by the agent of
[STA-850](https://linear.app/state-machine/issue/STA-850), accessed 2026-12-25.

- Decision 2 still blocks the sum of the parts. If the lines of the filer give its filed total, the filed sum then counts
  the parts and the blocking purchase together ([ADR 0177](0177-capital-expenditures-from-the-filed-sums.md)).
- Decision 4 gets one exception. Nine months with the kind `none-reported` fit a year of every kind, because the
  value 0 changes nothing in the difference.

## Amendment 2: Two Confirmed Values Give a Quarter

Date: 2026-12-26. Decided by the agent of
[STA-850](https://linear.app/state-machine/issue/STA-850), accessed 2026-12-26. Decision 4 gets a second exception. If the
filed sums confirm the year and the nine months, the two give a quarter, whatever their kinds. Amendment 1 of
[ADR 0177](0177-capital-expenditures-from-the-filed-sums.md) holds the reason and the measurement.

## Amendment 3: Two Zeros Fit, Whatever Their Kinds

Date: 2026-12-27. Decided by the agent of [STA-850](https://linear.app/state-machine/issue/STA-850), accessed 2026-12-27.
Decision 4 gets a third exception. If both values are 0, and each shorter value with the same start is also 0, they fit.
This holds for a quarter and for the twelve months from the year to date.

**Reason.** A filer that buys no property can leave the line out of the year and show it with a 0 in the quarters. The year then
has the kind `none-reported`, and the nine months have the kind of a filed total. Amendment 1 covers only the zero of the
shorter period. HG Holdings, Picard Medical, and Olema Oncology have no trailing free cash flow for this reason. Each kind can miss
an amount, but here both values say that there is none. A narrow part of 0 can still miss an amount. The annual line already shows
this 0, so the quarter adds no new error. The one exception is the pretax income of the kinds `alias` and `proven-part`. Two
such values never fit.

**Measured** on 2026-12-27 in the gold tables of the companies without a trailing free cash flow: 80 of them have a year
of 0 without a value for the twelve months at its end. In 48 of the 80, every known quarter of that year is 0.

The old and the new SQL on the same rows of all companies: 67 companies get a trailing free cash flow, and none loses one. No
value changes. The quarters get 607 new values, all of them 0, also for lines such as the dividends paid. The scripts were not
committed. In 65 of the 67, no shorter value inside the newest year of 0 is above 0. AmeriCann and Yubo International
have such a value. Their figures come from other values, because that year of 0 fits no value of another kind.

**Limit.** If the year is 0 and its months are above 0, the two values still do not fit. The filing of the year then does not
show the purchase.

## Options Considered

Measured on 2026-12-25 on the company facts of the 6,139 active companies, with the site data of
2026-12-24. The model of the present rule gives the same trailing capital expenditures as the site for 6,053 of them.
Each row changes the chosen rules only in the point that it names. The model does not see an element of the
filer. The block by such an element takes 9 companies from the first row, 3 of them among the 1,000 largest.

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
- **The elements of the filers decide the limits of the parts.** The latest annual filings of the 101
  companies show another purchase of property or equipment, with a value other than zero, for these:

  | Part | Companies | With such an own element | Not blocked by the words |
  | ---- | --------- | ------------------------ | ------------------------ |
  | Other property and equipment | 30 | 5 | 0 |
  | Machinery and equipment | 20 | 3 | 0 |
  | Construction in process | 3 | 1 | 0 |
  | Capital improvements | 52 | 1 | 1: Cantor Fitzgerald Income Trust (0001193125-26-120239) |

  The limit was one in ten, set before the check. The first two parts are above it. To remove them also
  removes Eli Lilly and Electronic Arts, which have no such element. The block stops only the companies that
  have one. After it, each part is below the limit. Juniata Valley Financial (0001104659-26-034395) also has an own total of
  0.05 million USD, whose content is not clear. It is not in the table. The block also stops Advent
  Technologies, whose own element has a value only in 2023.
- **Words, not a list of elements.** Each filer names its own element, so a list holds only the filers of
  today. More words, such as real estate, also match notes and investments.
- **An own element in any period blocks**, for the reason that holds for property and equipment. This costs
  1 company, Advent Technologies.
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
  company facts hold no value with dimensions, so the model does not test this. So 92 is an upper limit.
- Corning, Eli Lilly, and Electronic Arts are among the companies that can get a free cash flow.
- 92 companies can get a free cash flow, 16 of them among the 1,000 largest. Mattel (0001628280-26-010716),
  Uniti (0001628280-26-013196), EquipmentShare (0001628280-26-019656), Globalstar (0001366868-26-000012), and
  BlackSky (0001753539-26-000032) are among the 9 that stay without one.
- One of the 92 gets a value that is too low: Cantor Fitzgerald Income Trust, by 0.7 million USD. Its own
  element for real estate does not match the words.
- The words come from the filings of the same 101 companies. In other filings, the share of missed own
  elements can be higher.
- If the own element of a filer has another name, the sum is too low, and the free cash flow is too high.
  The 46 low filers of the measurement show the size of this risk.
- The confidence is `Computed`, and the rule ID names the kind, so a reader can tell such a value.
- The stored values change only through a full replay.

## Open Questions

- `PaymentsToAcquireOtherProductiveAssets` alone, oil and gas, aircraft, and real estate still give no
  value. [STA-850](https://linear.app/state-machine/issue/STA-850) (accessed 2026-12-25) counts them.

## Sources

- `https://data.sec.gov/api/xbrl/companyfacts/CIK<cik>.json` of the 6,139 active companies, read on
  2026-12-25. The scripts were not committed.
- The calculation linkbase and the facts of the latest annual filing of each of the 101 companies, read
  from `https://www.sec.gov/Archives/edgar/data/` on 2026-12-25.
- The calculation tree of US GAAP 2026 in `xbrl` at `9be6341`.
- The screener and company files of the site with `as_of` 2026-12-24, read on 2026-12-25.

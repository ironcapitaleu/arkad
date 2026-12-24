# ADR 0170: Gold Leaves Out a Segment That Contains Other Segments

| Field | Value |
| ----- | ----- |
| Date | 2026-12-24 |
| Decided by | The agent of STA-1019. The project owner asked for the right segments of Berkshire Hathaway |
| Ticket | [STA-1019](https://linear.app/state-machine/issue/STA-1019), accessed 2026-12-24 |

## Context

Some companies file a total, a group, or a region on the same axis as its members. Gold counted each member as
one segment. For 2025, the segments of Berkshire Hathaway added up to 475,656 million USD, and its revenue
was 371,444 million. In the release of 2026-12-24, the business segments of 602 companies exceeded the revenue
of their latest year by more than 5 %.

The silver tables hold no link from a member to the member that contains it. The names do not tell it either:
`InsuranceCorporateAndOther` contains `BerkshireHathawayInsuranceGroup`, and `CorporateSegment` contains nothing.

## Assumptions

- The values of one filing have one rounding unit: a million, a thousand, or one.
- A company files few entries per axis. In the release, 223 of the years with an excess on the axes `business`
  and `geographic` have more than 12.

## Decision

1. **The numbers prove that an entry contains others.** An entry goes only if its revenue equals a sum of other
   entries, or if the rest gives the revenue of the company. The rule names no company and no member.
2. **An excess without such a proof stays.** Segments that sell to each other exceed the revenue of the company.
   CVS Health and Humana are examples.
3. **On the axis `business` the inner entries stay, and on the other axes the outer entry stays.** The inner business
   entries are the segments that the company reports. The outer regions add up to the revenue.

`gold/DESIGN.md`, "`segments`", step 6, holds the limits of the rule.

## Options Considered

| Option | Effect |
| ------ | ------ |
| **A proof from the numbers (chosen)** | In the release, 5,973 values go in the three axes. The business excess stays in 363 companies |
| Drop members by name, such as `Total…` | Misses Berkshire Hathaway, Ford, and FedEx. Drops real segments with such a name |
| Read the pair `OperatingSegments` of `ConsolidationItems` | Many filings tag no segment with it |
| Read the definition linkbase of the filing | Silver does not store it. The change needs a run over all filings |

## Consequences

- A total that nets the sales between its parts stays, because it does not equal their sum. `TotalOptum` of
  UnitedHealth Group is one.
- `build_segments` reads `statement_lines`, so it must run after `build_statement_lines`.
- The members of a year can differ from the members of the year before it, because each year needs its own proof.

## Sources

- The counts: the company files of the release of 2026-12-24, build `fae0a591`.

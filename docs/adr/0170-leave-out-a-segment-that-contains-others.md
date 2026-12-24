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
- A company files few entries per axis. In the release, 360 of the 10,699 years with an excess have more than 12.

## Decision

1. **The numbers prove that an entry contains others.** An entry goes only if its revenue equals other entries, or
   if the rest gives the revenue of the company. It must also explain the excess. The rule names no company and no member.
2. **An excess without such a proof stays.** Segments that sell to each other exceed the revenue of the company.
   CVS Health and Humana are examples.
3. **On the axis `business` the inner entries stay, and on the other axes the outer entry stays.** The inner business
   entries are the segments that the company reports. The outer regions add up to the revenue.

`gold/DESIGN.md`, "`segments`", step 6, holds the limits of the rule.

## Options Considered

| Option | Effect |
| ------ | ------ |
| **A proof from the numbers (chosen)** | In the release, 5,606 values go in the three axes. The business excess stays in 367 companies |
| The same proof, but an entry must equal two or more others, as in [ADR 0120](0120-product-totals-by-their-values.md) | The business excess stays in 417 companies. A company often files a segment and its only part, and each counts. In 1,488 years the two proofs differ. Only the chosen one leaves the revenue of the company (within 0.1 %) in 947 of them, and only the other one in 0 |
| A mark in the `xbrl` crate, as `mark_product_levels` of ADR 0120 | The crate sees one filing. The proof needs the revenue that the file shows for the year, and the members after steps 3 to 5 of `gold/DESIGN.md`. A new mark also needs a paid run over all of silver |
| Drop members by name, such as `Total…` | Misses Berkshire Hathaway, Ford, and FedEx. Drops real segments with such a name |
| Read the pair `OperatingSegments` of `ConsolidationItems` | Many filings tag no segment with it |
| Read the definition linkbase of the filing | Silver does not store it. The change needs a run over all filings |

## Consequences

- A chance match can still take out a real segment. As a test, each value of the 10,699 years moved by a random
  amount of up to 5 %, so no value contains another. The proof by equal values then matched in 76 years, against
  4,346 years with the filed values. The moved values keep the rounding unit of the filing. The test does not
  cover a chance match next to a real total, because it moves the total too.
- [ADR 0113](0113-gold-reads-standardized-values-from-silver.md), Amendment 1, places the rule in gold.
- A total that nets the sales between its parts stays, because it does not equal their sum. `TotalOptum` of
  UnitedHealth Group is one.
- `build_segments` reads the unit of each fact, about 0.12 GB per daily build. The bounds of
  [ADR 0108](0108-gold-build-runs-one-sql-procedure-per-table.md) hold. A month of 31 days with one full run
  passes the free tier by about 39.7 GB, and its Amendment 6 allows 40 GB. So a new column, or the
  growth of the facts, opens that decision again.
- The members of a year can differ from the members of the year before it, because each year needs its own proof.

## Sources

- The counts: the company files of the release of 2026-12-24, build `fae0a591`.

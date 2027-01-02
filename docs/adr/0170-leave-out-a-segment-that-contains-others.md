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

## Amendment 1: The Manifest of a Release Counts the Companies With an Excess

Date: 2026-12-25. Decided by the agent of STA-1019
([STA-1019](https://linear.app/state-machine/issue/STA-1019), accessed 2026-12-25).

### Reason

A segment that counts twice breaks no schema, so no check of the export sees it. An excess without a proof
stays (Decision 2), so a check that stops the release never passes.

### Decision

The export job counts, per segment axis, the companies whose segments exceed their revenue by more than 5 %.
It writes the count into the manifest of the release and into `latest.json`.

- **The export job, not the SQL of gold.** The job already reads each company file, so the count bills no
  query. It covers the values that the site shows.
- **5 %, not the 1 % of the rule.** The rule starts early and then asks for a proof. The count has no proof, so
  a small difference, such as sales between segments, stays out of it.
- **Negative entries count.** An elimination lowers the sum, as it does for a reader who adds the segments.
  "Context" adds only positive entries, so it names 602 business companies, and this count gives 570. The
  counts in "Options Considered" also add only positive entries, but they apply after the rule.

### Consequence

A higher count than in the last release can point to a regression. New companies and new sales between
segments also raise it. The count reads one year per axis, so it misses an excess in an older year. No job
compares two manifests.

On the release of 2026-12-24, before the rule of this ADR,
the counts are 570 for `business`, 576 for `geographic`, and 455 for `product`.

## Amendment 2: The Count of the Manifest Skips a Broker-Dealer

Date: 2027-01-02. Decided by the agent of
[STA-880](https://linear.app/state-machine/issue/STA-880), accessed 2027-01-02. Reason:
[ADR 0151](0151-statement-lines-per-template.md), Amendment 8, makes `NetRevenue` the revenue of a broker-dealer.

The count of Amendment 1 compares with the `Revenue` of the company file, and the file of a broker-dealer has none. So the
count skips it. `NetRevenue` is no base, because the segments keep `Revenue`. The rule of this ADR reads silver, so it
still covers a broker-dealer.

Consequence: an excess of a broker-dealer does not raise the count.

## Options Considered

| Option | Effect |
| ------ | ------ |
| **A proof from the numbers (chosen)** | In the release, 5,607 values go in the three axes. The business excess stays in 367 companies |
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

# ADR 0196: A Filed Revenue of Zero Gives Way to the Revenue That the Calculation Uses

| Field | Value |
| ----- | ----- |
| Date | 2026-12-27 |
| Decided by | The agent that fixed the fourth quarters of Cooper-Standard and Dominion Energy South Carolina. The owner asked for the fix of the fourth quarters |
| Ticket | None |

## Context

`Revenues` is the first concept of the alias list of `Revenue`. Some filers report it as zero next to the revenue of their
income statement. The alias rule takes the first concept that the filing reports, so it takes the zero. Two examples:

| Company | Period | Filing | `Revenues` | Revenue of the income statement |
| ------- | ------ | ------ | ---------: | ------------------------------: |
| Eaton | Year 2015 | 0001551182-16-000041 | 0 | 20,855 million USD, `SalesRevenueNet` |
| Flowserve | Year 2025 | 0000030625-26-000003 | 0 | 4,729 million USD, `RevenueFromContractWithCustomerExcludingAssessedTax` |

The zero also reaches the fourth quarter, because the rule `core/period/q4-from-fy` subtracts the nine months from the year.
Eaton had −15,798 million USD for the fourth quarter of 2015.

A zero can also be right. Logiq shows a revenue of zero for 2022 in its income statement. A note holds 25.7 million USD of the
business that it sold (0001575872-24-000488).

## Assumptions

- The calculation linkbase of a filing shows which line the income statement uses. A filing whose calculation holds a
  revenue that the income statement does not show would disprove this.
- The calculation holds each revenue line that has a value. A filing whose calculation leaves out a line of its income statement
  would disprove this. The new value is then too low.
- An element of the filer next to `SalesRevenueNet`, or next to the gross profit, is no revenue. A filing that adds its own
  revenue element there would disprove this. The new value is then too low.

## Decision

1. **A filed revenue of zero gives way to the only revenue line that the calculation adds to a result.** The result is the
   gross profit, the operating income, or the pretax income.
   The line is a concept of the alias list or a part.
2. **One line of a larger revenue does not count.** Core Laboratories adds `SalesRevenueGoodsNet` to `SalesRevenueNet`, so the
   goods alone are not its revenue. If a role of the linkbase adds two revenues with a value to a result, the zero stays.
   The other parts of the part rule, such as `OperatingLeaseLeaseIncome`, count as a revenue here.
3. **A part must also be the only addition on the way**, as in [ADR 0183](0183-a-calculation-proves-a-revenue-part.md). The same
   holds for `RegulatedAndUnregulatedOperatingRevenue`, because some filers report it for one line only. The sums do not have to
   add up, because a filing often has no value for each line of an older period.
4. **Each role of the linkbase must agree.** A table of a note can add a line to its own gross profit. If the income statement
   adds the element of the zero, or another revenue, the zero stays. The zero also stays without a calculation linkbase, for a
   value below zero, and for a conflict.
5. **The value keeps the ID of the alias rule or of the part rule.** Its inputs name the element, so a reader sees which line
   gave it.

The rule holds for durations without dimensions, and only for `Revenue`.

## Options Considered

The release of the gold build `2388641f-a6df-4f3f-a888-286633e74e6e` of 2026-12-27 has 68 values of 27 companies with a
filed zero next to another revenue element above zero. The table compares the options on these values. The presentation and
calculation linkbases of the 58 filings, read on 2026-12-27, show the result. The programs of the measurement are not
committed.

| Option | Result |
| ------ | ------ |
| **The line that the calculation uses (chosen)** | Can replace 59 of the 68. The income statement shows the element of each one. The zero stays for the 6 values that are only in a note, and for 3 values that the calculation adds to no result |
| The first revenue element above zero | Wrong for 6 of the 68, because the income statement does not show the new value. An example is the note of Logiq |
| The rule of a proven part (ADR 0183) | Leaves the zeros of Eaton and Flowserve, because it needs sums that add up, and it reads no concept of the alias list |
| Leave the fourth quarter empty if its two inputs have different elements | Also empties about 50 correct quarters, such as the one of Pfizer for 2021. The year stays zero |

## Consequences

- The benchmark was compared before the merge ([ADR 0188](0188-names-from-our-rules-sums-from-the-filing.md), decision 4). No
  score falls, and no correct figure changes.
- A bank that reports `Revenues` of zero, such as Commerce Bancshares, keeps the zero.
- A fourth quarter still mixes two elements if a filing reports a part as `Revenues`, with a value above zero. Lands' End and
  Verra Mobility are such companies.
- `TRANSFORM_VERSION` goes to 60. Stored units get the values only after a full replay.

## Open Questions

- Which rule gives a bank its revenue if it reports `Revenues` of zero?

## Sources

- The filings named above, in the Notes files of the SEC.
- The files of the gold release named in "Options Considered".

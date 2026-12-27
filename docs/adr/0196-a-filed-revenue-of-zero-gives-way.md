# ADR 0196: A Filed Revenue of Zero Gives Way to a Revenue Above Zero

| Field | Value |
| ----- | ----- |
| Date | 2026-12-27 |
| Decided by | The agent that fixed the fourth quarters of Cooper-Standard and Dominion Energy South Carolina. The owner asked for the fix of the fourth quarters |
| Ticket | None |

## Context

`Revenues` is the first concept of the alias list of `Revenue`. Some filers report it as zero next to the revenue of their
income statement. Our rule took the first concept that the filing reports, so it took the zero. Two examples:

| Company | Period | Filing | `Revenues` | Revenue of the income statement |
| ------- | ------ | ------ | ---------: | ------------------------------: |
| Eaton | Year 2015 | 0001551182-16-000041 | 0 | 20,855 million USD, `SalesRevenueNet` |
| Flowserve | Year 2025 | 0000030625-26-000003 | 0 | 4,729 million USD, `RevenueFromContractWithCustomerExcludingAssessedTax` |

The zero also reaches the fourth quarter, because the rule `core/period/q4-from-fy` subtracts the nine months from the year.
Eaton had −15,798 million USD for the fourth quarter of 2015.

A **revenue element** is a concept of the alias list of `Revenue`, or one of its parts.

## Assumptions

- A revenue element is not below zero for a whole company. So a total of zero cannot hold a line above zero.
- A company without revenue can still earn interest. So interest income is no proof of a revenue.

## Decision

1. **If the filed revenue is zero, the first revenue element above zero of the same filing and period wins.** The order is the
   alias list, then the parts. A part counts only if no other part blocks it. This also holds if the zero stands on a part.
2. **Without such a value, the zero stays.** The interest income and the other lines of a line total never replace it.
3. **The rule holds for values without dimensions.** A segment keeps its zero.
4. **Only `Revenue` has the rule.** A definition turns it on with `is_zero_replaced`.

## Options Considered

Measured on 2026-12-27 on the release of the gold build `2388641f-a6df-4f3f-a888-286633e74e6e`, with 15,312 companies.

| Option | Result |
| ------ | ------ |
| **The first revenue element above zero (chosen)** | Replaces 68 filed zeros of 27 companies, and the year behind 23 fourth quarters |
| Also accept the interest income | Replaces 775 more zeros. Most belong to companies without revenue, such as Tango Therapeutics |
| The same rule for every concept | `CapitalExpenditures`: 203 zeros. The next element is a wider scope, such as intangible assets. `NetIncome` can be zero next to the income of the parent |
| Leave the fourth quarter empty if its two inputs have different elements | Also empties about 50 correct quarters, such as the one of Pfizer for 2021. The year stays zero |

## Consequences

- The years of Eaton, Alaska Air, SCANA, Flowserve, Cooper-Standard, and Tupperware get their revenue.
- Alaska Air is a company of the benchmark. Its revenue of 2014 and 2015 was zero, and becomes 5,368 and 5,598 million USD. No
  other company of the benchmark changes, so no score falls.
- A bank that reports `Revenues` of zero, such as Commerce Bancshares, keeps the zero.
- A fourth quarter still mixes two elements if a filing reports a part as `Revenues`, with a value above zero. Lands' End and
  Verra Mobility are such companies.
- `TRANSFORM_VERSION` goes to 57. Stored units get the values only after a full replay.

## Open Questions

- Which rule gives a bank its revenue if it reports `Revenues` of zero?

## Sources

- The filings in the tables above, in the Notes files of the SEC.
- The files of the gold release named in "Options Considered".

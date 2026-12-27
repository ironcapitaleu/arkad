# ADR 0198: No Derived Capital Expenditures Below Zero

| Field | Value |
| ----- | ----- |
| Date | 2026-12-27 |
| Decided by | The owner decided that a figure without a meaning is not shown. The agent of STA-850 decided the test and the scope |
| Ticket | [STA-850](https://linear.app/state-machine/issue/STA-850), accessed 2026-12-27 |

## Context

Many filers report their capital expenditures only from the start of the fiscal year. Gold and silver then derive a quarter as
the difference of two values. If the filer changes the basis between the two filings, the difference is no quarter.
Honeywell reports 416 million USD for the six months of 2025 and 375 million for the nine months. So the company page
shows capital expenditures of -41 million for the third quarter, and a free cash flow that is too high.

In the release of 2026-12-27, 4,461 of 204,142 derived quarters are below zero (2.2%). Of the filed quarters, 239 of
84,915 are (0.3%).

## Assumptions

- Capital expenditures are a payment. A refund can make a quarter negative, but the filed quarters show that this is rare.
- The product shows no figure if the figure has no meaning.

## Decision

1. **A derived quarter of `CapitalExpenditures` below zero has no value.** This covers the quarters that gold derives and the
   fourth quarters that silver derives.
2. **The difference still counts in the trailing twelve months.** The quarters of a year add up to the year. The
   difference takes back what the quarters before it hold too much. If the twelve months start inside that year, the sum can
   still mix two bases.
3. **A filed quarter below zero keeps its value.** The filer reports it.

## Options Considered

| Option | Result |
| ------ | ------ |
| **No value, but the difference counts in the twelve months (chosen)** | No quarter below zero is derived, and no TTM value changes |
| Leave the difference out of the twelve months too | The TTM value is lost where the values of a year and of the year to date do not give one |
| Compare the two filings for a change of basis | The later filing often holds no six months of the same year, so nothing shows the change |
| The same rule for `ShareRepurchases` and `DividendsPaid` | They have the same defect. But the metric `shareholder_returns` counts a missing line as 0, so it needs its own decision |

## Consequences

- The free cash flow of such a quarter is empty too.
- A small refund that only the difference shows is lost.
- If the basis changes, but the difference stays above zero, the quarter still shows a wrong value. The quarters before
  and after an empty one can also be too high or too low.
- The next gold build shows the change. It needs no replay.

## Sources

- The gold release of 2026-12-27. The script that counted the quarters was not committed.

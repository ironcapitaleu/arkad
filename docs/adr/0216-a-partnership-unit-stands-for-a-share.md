# ADR 0216: A Limited Partnership Unit Stands for a Share

| Field | Value |
| ----- | ----- |
| Date | 2026-12-29 |
| Decided by | The agent of STA-1142 |
| Ticket | [STA-1142](https://linear.app/state-machine/issue/STA-1142), accessed 2026-12-29 |

## Context

A public partnership has units in place of shares. It files its net income per limited partnership unit with elements of their
own, such as `NetIncomeLossNetOfTaxPerOutstandingLimitedPartnershipUnitDiluted`. Our rules read only the elements for shares,
so these companies had no earnings per share. Enterprise Products, Energy Transfer, and MPLX are examples (0001061219-26-000006,
0001276187-26-000013, 0001552000-26-000009).

Gold finds a split from the average number of shares ([ADR 0148](0148-weighted-average-shares-show-a-split.md)). A partnership
also files this number with elements of its own.

## Assumptions

- An investor holds and trades limited partnership units as others hold shares. A filing that gives both an amount per
  share and another amount per unit for the same owners would show this to be false.

## Decision

1. **The net income per limited partnership unit is the earnings per share.** An amount for limited and general partners together
   also counts. An element for shares goes first.
2. **An amount for the general partner alone does not count.** No investor can buy that part.
3. **The average number of units is the average number of shares,** by the same order. So gold finds a split of the units and
   puts older amounts on the same basis.
4. **We compute no amount.** The net income divided by the units is another figure, because the general partner and the preferred
   units take a part of the income first.
5. **The elements of 2013 and before do not count,** such as `NetIncomeLossPerOutstandingLimitedPartnershipUnit`. Filers report them
   in units such as `USD` or `USD/unit`, and the standard concept needs `USD/shares`.

## Options Considered

Measured on 2026-12-29 on the SEC frames of the calendar years 2012 to 2025, against the release of the gold build `0f79e0e3`. The
script is not committed.

| Option | Result |
| ------ | ------ |
| **A (chosen):** the elements for units after the elements for shares | 207 companies get 1,582 values for years: 642 diluted and 940 basic. 40 of the companies with a diluted value are active |
| B: the net income divided by the units | Differs from the filed amount in 642 of the 1,355 values with a net income and a number of units, by more than 3% and 0.02 USD |
| C: no value | The gap stays |

- Of the 642 values that differ, the filed amount is the lower one in 537, as the first claims on the income suggest.
- 32 values of the release differ from an amount per unit of the same year, at 12 companies. In most of them the filing also reports an element for
  shares, or a later split explains it. The exception is System1 for 2021: 3.30 USD in the release, 1.61 per unit in a newer
  filing (0001805833-23-000078).
- In the Notes files `2026_02` and `2026_08`, no filing reports a different amount per share next to an amount per unit.

## Consequences

- The site shows the income per unit as earnings per share.
- A commodity fund gets the change of its net assets per unit, because it files this change with the same element.
- A partnership that reports the amount only per class of units, such as Plains All American, still has no value
  (0001070423-26-000014).
- A year before 2011 stays empty, because only the older elements give it.
- `TRANSFORM_VERSION` goes to 81. Stored units get the values only after a full replay.

## Sources

- The frames `https://data.sec.gov/api/xbrl/frames/us-gaap/<element>/USD-per-shares/CY<year>.json`, read on 2026-12-29
- The files `2026_02_notes.zip` and `2026_08_notes.zip` of the SEC, read on 2026-12-29 in our raw copy
- The filings that this ADR names by accession number

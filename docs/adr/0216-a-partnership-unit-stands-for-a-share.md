# ADR 0216: A Limited Partnership Unit Stands for a Share

| Field | Value |
| ----- | ----- |
| Date | 2026-12-29 |
| Decided by | The agent of STA-1142 |
| Ticket | [STA-1142](https://linear.app/state-machine/issue/STA-1142), accessed 2026-12-29 |

## Context

A public partnership has units in place of shares. It files its net income per limited partnership unit with elements of its
own, such as `NetIncomeLossNetOfTaxPerOutstandingLimitedPartnershipUnitDiluted`. Our rules read only the elements for shares,
so these companies had no earnings per share. Enterprise Products, Energy Transfer, and MPLX are examples (0001061219-26-000006,
0001276187-26-000013, 0001552000-26-000009).

Gold finds a split from the average number of shares ([ADR 0148](0148-weighted-average-shares-show-a-split.md)). A partnership
also files this number with elements of its own.

## Assumptions

- An investor holds and trades limited partnership units as others hold shares. A filing that gives an amount per
  share and another amount per unit for the same owners shows that this is false.

## Decision

1. **The net income per limited partnership unit is the earnings per share.** An amount for limited and general partners together
   also counts. An element for shares goes first.
2. **An amount for the general partner alone does not count.** No investor can buy that part.
3. **The average number of units is the average number of shares,** by the same order. So gold finds a split of the units and
   puts older amounts on the same basis.
4. **We compute no amount.** The net income divided by the units is another figure, because the general partner and the preferred
   units take a part of the income first.
5. **The elements of 2013 and before do not count,** such as `NetIncomeLossPerOutstandingLimitedPartnershipUnit`. Filers report them
   in units such as `USD` or `USD/unit`. Silver keeps such a unit, but gold reads earnings per share only in `USD/shares`.
6. **The other rules for earnings per share read the elements too.** One amount counts as basic and diluted if its label names both
   ([ADR 0215](0215-one-amount-for-basic-and-diluted-earnings-per-share.md)). If the filing gives the amount only per class on the
   axis `ClassOfStock`, the rule of [ADR 0204](0204-earnings-per-share-of-a-share-class.md) applies, with the classes that it names.
7. **The newest filing counts, also if it moves from shares to units.** An amount per unit for the whole company has no scope, so it
   replaces an older amount per share. A scope changes one known value, so it is not worth a new variant. An amount from the class
   rule of decision 6 keeps the scope `PerShareClass`, so it gives way to an older amount for the whole company.

## Options Considered

Measured on 2026-12-29 on the SEC frames of the calendar years 2012 to 2025, against the release of the gold build `0f79e0e3`. The
script is not committed.

| Option | Result |
| ------ | ------ |
| **A (chosen):** the elements for units after the elements for shares | 207 companies get 1,582 values for years: 642 diluted and 940 basic. 40 of the companies with a diluted value are active |
| B: the net income divided by the units | Differs from the filed amount in 642 of the 1,355 values with a net income and a number of units, by more than 3% and 0.02 USD |
| C: no value | The gap stays |

- Of the 642 values that differ, the filed amount is the lower one in 537, as the first claims on the income suggest.
- 32 values of the release differ from an amount per unit of the same year, at 12 companies. At 11 of them the filing also
  reports an element for shares, or a later split explains the difference. The other one is System1 for 2021. Its value goes from
  3.30 USD to the 1.61 per unit that its newer filing reports (0001805833-23-000078), by decision 7. The revenue of 688 million USD
  for 2021 comes from the same filing, so the two figures belong together.
- The pipeline ran on the Notes files `2026_02` and `2026_08` before and after the change. 40 companies get 673 values, for
  earnings per share and average shares. No value changes and none goes away. The class rule gives 11 of them, all for Hess
  Midstream. Decision 6 gives the diluted amount of four companies, such as Star Group (0001193125-26-037609) and Hess Midstream
  (0001193125-26-338055). The program was not committed.
- In the same two files, no filing reports a different amount per share next to an amount per unit.

## Consequences

- The site shows the income per unit as earnings per share.
- A commodity fund gets the change of its net assets per unit, because it files this change with the same element.
- A partnership that reports the amount only on another axis still has no value. Examples are the axis for partners, as for Plains
  All American (0001070423-26-000014), and `CapitalUnitsByClass`.
- A year before 2011 stays empty, because only the older elements give it.
- `TRANSFORM_VERSION` goes to 81. Stored units get the values only after a full replay.

## Sources

- The frames `https://data.sec.gov/api/xbrl/frames/us-gaap/<element>/USD-per-shares/CY<year>.json`, read on 2026-12-29
- The files `2026_02_notes.zip` and `2026_08_notes.zip` of the SEC, read on 2026-12-29 in our raw copy
- The filings that this ADR names by accession number

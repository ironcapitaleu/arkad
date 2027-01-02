# ADR 0223: The Income Proves an Amount per Share in Cents

| Field | Value |
| ----- | ----- |
| Date | 2027-01-02 |
| Decided by | The agent of STA-1185 |
| Ticket | [STA-1185](https://linear.app/state-machine/issue/STA-1185), accessed 2027-01-02 |

## Context

Some filers print their earnings per share in cents. They report the printed number with the unit dollars per share. So the amount is 100
times too high. Wise (CIK 0002099039) reports 48.92 USD per share for the year to March 2026 (0001193125-26-282911). Its net income is
498.7 million USD, and its average number of shares is 1,019.5 million. So it earned 0.4892 USD per share.

The same filing holds the income and the number of shares. Together they give the true amount.

## Assumptions

- If one hundredth of the amount fits the income and the shares, the amount is in cents. This can be false after a reverse split of 1 for
  100, if the filer restates the amount per share but not the number of shares. No filing of the six months does this.
- The filings of January to June 2026 stand for the filings of other months.

## Decision

1. **Earnings per share are divided by 100 if the filing proves that they are in cents.** One hundredth of the amount, times the
   average number of shares, must give an income of the same period and currency. The net income of the parent and the income
   available to common shareholders count.
2. **The amount itself, times the shares, must give no such income.** Then the filer uses the unit that it names.
3. **The gap is at most the rounding of the income plus half a cent per share, and the filed amount is at least 1.** Some filers round
   to whole cents. Half a cent per share proves nothing about less than one cent. The basic amount needs the
   basic shares, and the diluted one needs the diluted ones. A conflict on one of these lines stops the rule for the period.
4. **Each filed amount decides for itself, and one filed amount has one scale.** If the basic and the diluted amount come from the same
   fact, the proof for one of them holds for both. If the test of one of them fails or meets a conflict, both stay as
   filed. A sum of two parts ([ADR 0222](0222-earnings-per-share-from-two-proven-parts.md)) stays as it is, because the income already
   proves it. No decision holds for the whole filing.
5. **The value has its own rule,** `us-gaap/cents/earnings-per-share-basic@1` or the same for the diluted amount. Only silver shows the
   rule. The company file has no provenance for earnings per share, so its reader does not see the conversion.

## Options Considered

Measured on 2027-01-02 on the Notes files `2026_01` to `2026_06`:

| Option | Result |
| ------ | ------ |
| **A (chosen): the income and the shares decide** | Changes 44 amounts in 9 filings of 7 companies |
| B: as A, without decision 2 | Also changes two correct amounts of PAVmed (CIK 0001624326), a loss of 4.42 USD per share. They divide the loss available to common shareholders. One hundredth fits the net income, which leaves out the preferred dividends, by chance (0001437749-26-017121) |
| C: as A, without the minimum of 1 | Also changes 75 amounts of less than 1, such as a loss of 0.05 USD per share |
| D: a label of the filer that names cents | Finds 14 of the 44 amounts, those of Wise and Cuprina. Canaan names cents only in the heading above the two lines |
| E: one decision for the whole filing | Also divides the correct amounts of National Research for 2023 and 2024, such as 1.26 USD per share. The same filing reports 2025 in cents (0001437749-26-007002) |
| F: no rule | Shows a profit of 48.92 USD per share for Wise |

All 44 amounts were read one by one. In each one, the filed amount is 100 times the income per share.

## Consequences

- The companies are Wise, Canaan, Cuprina, Fenbo, Ultralife, Magnolia Bancorp, and National Research.
- These amounts stay as filed: an amount below 1, a period without the average shares or the income, a period
  with a conflict on one of them, and an amount of a class of shares.
  The 9 filings hold no such amount in cents. Their other earnings per share are four correct amounts of National Research and two zeros
  of Magnolia Bancorp.
- The comparison read the earnings per share of each benchmark company. No score falls, and no correct figure changes.
- `TRANSFORM_VERSION` goes to 99. Stored units get the values only after a full replay.

## Sources

- SEC Financial Statement and Notes data, `2026_01` to `2026_06`, read on 2027-01-02.

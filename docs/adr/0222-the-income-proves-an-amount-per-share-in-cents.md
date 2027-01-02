# ADR 0222: The Income Proves an Amount per Share in Cents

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
   to whole cents. Half a cent per share proves nothing about less than one cent. Each amount decides for itself: the basic one needs the
   basic shares, and the diluted one needs the diluted ones.
4. **The value has its own rule,** `us-gaap/cents/earnings-per-share-basic@1` or the same for the diluted amount. The reader of a company
   file sees that the amount is not the filed one.

## Options Considered

Measured on 2027-01-02 on the Notes files `2026_01` to `2026_06`:

| Option | Result |
| ------ | ------ |
| **A (chosen): the income and the shares decide** | Changes 41 amounts in 9 filings of 7 companies |
| B: as A, without decision 2 | Also changes two right amounts of PAVmed (CIK 0001624326), a loss of 4.42 USD per share. They divide the loss available to common shareholders. One hundredth fits the net income, which leaves out the preferred dividends, by chance (0001437749-26-017121) |
| C: as A, without the minimum of 1 | Also changes 75 amounts of less than 1, such as a loss of 0.05 USD per share |
| D: a label of the filer that names cents | Finds 14 of the 41 amounts, those of Wise and Cuprina. Canaan names cents only in the heading above the two lines |
| E: no rule | Shows a profit of 48.92 USD per share for Wise |

All 41 amounts were read one by one. In each one, the filed amount is 100 times the income per share.

## Consequences

- The companies are Wise, Canaan, Cuprina, Fenbo, Ultralife, Magnolia Bancorp, and National Research.
- A converted value has no provenance in the company file, because the filed fact is not equal to it.
- The comparison read the earnings per share of each benchmark company. No score falls, and no correct figure changes.
- `TRANSFORM_VERSION` goes to 98. Stored units get the values only after a full replay.

## Sources

- SEC Financial Statement and Notes data, `2026_01` to `2026_06`, read on 2027-01-02.

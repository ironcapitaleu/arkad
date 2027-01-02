# ADR 0222: The Earnings per Share From Two Parts That the Income Proves

| Field | Value |
| ----- | ----- |
| Date | 2027-01-02 |
| Decided by | The agent of STA-850 |
| Ticket | [STA-850](https://linear.app/state-machine/issue/STA-850), accessed 2027-01-02 |

## Context

Some companies report their earnings per share only in two parts: one for the continuing and one for the discontinued
operations. For 2025, agilon health (CIK 0001831097) reports −0.98 USD and 0.03 USD in the 10-K 0001628280-26-011655, and no total.
[ADR 0191](0191-earnings-per-share-of-continuing-operations.md) takes the part of the continuing operations only if no
other part exists. So these companies had no value.

The sum of the two parts is not always the whole. Some filers give the whole amount the element of the continuing operations. The sum
then counts the discontinued operations twice. Others file a part with the wrong sign.

## Assumptions

- A filer divides the income by the average number of shares that it reports. A filer that adds interest to the income for the
  diluted amount passes only if it reports that income as `NetIncomeLossAvailableToCommonStockholdersDiluted`.
- The two parts use the same number of shares.

## Decision

1. **The sum of the two parts is the earnings per share if the filing reports no total and two tests hold.** The sum times the
   average number of shares gives the income of the whole. The discontinued part times the same number gives the income of the
   discontinued operations. Both tests allow the rounding of the values.
2. **The continuing part alone must not be nearer to the income than the sum.** For a discontinued part of one cent, the rounding
   can hide that the continuing part already is the whole. The sum is then wrong by one cent.
3. **The income after preferred dividends goes first.** The net income counts only if the filing does not report the income after
   preferred dividends for the period. Only the diluted rule reads the diluted income.
4. **The rounding of an amount per share is at most one cent.** Some filers state a far larger one. With it, the test accepts every
   amount. If the filer calls an amount exact, its last digit gives the rounding.
5. **A filed total always stays.** The rule also runs before the rule of the share classes
   ([ADR 0204](0204-earnings-per-share-of-a-share-class.md)), because the sum stands for the whole company.

The rules are `us-gaap/proven-sum/earnings-per-share-basic@1` and `us-gaap/proven-sum/earnings-per-share-diluted@1`.

## Options Considered

Measured on 2027-01-02 on the Notes files of the SEC for 2026-02 and 2026-08. "With a total" counts the periods in which the filing
reports both parts and a total, and the tests accept the sum.

| Option | With a total | Equal to the total | One cent off | More than one cent off | New values |
| ------ | ------------ | ------------------ | ------------ | ---------------------- | ---------- |
| **A (chosen)** | 2,626 | 2,473 | 146 | 7 | 96 |
| B: without decision 2 | 2,664 | 2,501 | 156 | 7 | 102 |
| C: the net income also counts next to the income after preferred dividends | 2,662 | 2,489 | 148 | 25 | 97 |
| D: no rounding for an amount that the filer calls exact | 2,254 | 2,141 | 106 | 7 | 56 |
| E: no value | 0 | 0 | 0 | 0 | 0 |

- The filer rounds each part and the total on its own. So a right sum can differ from the total by one cent. This can explain
  the 146 sums of option A. A part that still counts twice looks the same, but then the total equals the continuing part. That holds for
  one of the 146: Restaurant Brands (0001618756-26-000045). Its sum is nearer to the income than its total.
- In option B, 10 of the 156 sums count the discontinued operations twice. Decision 2 rejects them. It also rejects 28 sums that
  equal the total, and 6 of the 102 new values. An empty value is better than a wrong one.
- The seven sums with a larger difference belong to Hut 8 (0001104659-26-019392) and Trulieve (0001754195-26-000019). Both gave the
  amount of the continuing operations the element of the total. In these periods, the sum agrees with the net income.
- Option C accepts 18 more sums that differ from the total by more than one cent, such as the one of Forum Markets
  (0001213900-26-090100).
- Without any test, the sum differs from the total by more than one cent in 38 other periods, such as those of Beeline
  (0001493152-26-038338).

## Consequences

- The transform gives 96 new values in the two files: 52 basic and 44 diluted ones of 17 companies. No other earnings per share
  change.
- By the counts of option A, about 6 of 100 new values can be one cent off the total in the report of the company.
- A filing that reports both parts, but no number of shares or no income of the discontinued operations, still has no value.
- `TRANSFORM_VERSION` goes to 98. The values reach silver only with a full replay.

## Sources

- The counts of the options: a temporary program that read `num.tsv` of `2026_02_notes.zip` and `2026_08_notes.zip` on 2027-01-02.
- The new values: the transform of `main` and of this change on the same two files, compared on 2027-01-02.

# ADR 0152: The Income Groups of a Bank Are Closed and Derive a Missing Line

| Field | Value |
| ----- | ----- |
| Date | 2026-12-23 |
| Decided by | The agent of STA-845 |
| Ticket | [STA-845](https://linear.app/state-machine/issue/STA-845), accessed 2026-12-23 |

## Context

[ADR 0056](0056-revenue-of-banks-utilities-and-producers.md) defines the revenue of a bank: net
interest income plus noninterest income, before the provision for credit losses. If a bank files no
total, silver adds the two lines. On 2026-12-23, 6 of 707 banks with a fiscal year have no `Revenue` in
gold. Five lack one of the two lines under its usual element, and MDB Capital lacks both:

| Company | 10-K | Cause |
| ------- | ---- | ----- |
| Banner | `0000946673-26-000009` | Tags its noninterest income as `OperatingIncomeLoss` |
| BancPlus | `0001193125-26-098059` | Tags its noninterest income as `NoninterestIncomeOtherOperatingIncome` |
| Central Plains Bancshares | `0001193125-26-275962` | Tags its net interest income with its own concept |
| Metro Bancorp | `0001085706-15-000013` | Tags its noninterest income with its own concept |
| Franklin Financial | `0001144204-14-074001` | Tags its noninterest income with its own concept |
| MDB Capital | `0001493152-26-013924` | Is a broker-dealer, not a bank. Tags its revenue as `OperatingIncomeLoss` |

In this ADR, a **closed group** is a sum whose members are complete. If exactly one member has no
value, the rule `core/roll-up/<group>@1` derives it. The choice binds the `xbrl` crate, silver, and the
bank metrics of gold.

## Assumptions

- The income statement of a bank has no line between revenue and pretax income other than the
  provision and noninterest expense. In the 10-Ks of fiscal year 2025, net interest income after the
  provision, plus noninterest income, less noninterest expense equals pretax income in 286 of 289
  filings.

## Decision

1. **The bank template has three closed groups:**
   - `net-interest-income`: operating interest income less operating interest expense.
   - `bank-revenue`: `Revenue` is `NetInterestIncome` plus `NoninterestIncome`.
   - `bank-pretax-income`: `PretaxIncome` is `Revenue` less the provision and `NoninterestExpense`.
2. **The groups run in the order above, and a failed check stops the neighbors.** A closed group of a template derives nothing if a member of it
   is also a member of another closed group of the template that fails its check.
3. **A missing provision is the difference of two filed lines:** net interest income before and
   after the provision.
4. **A filed `Revenue` stays, even if `bank-revenue` fails.** A finding names the failure.
5. **The insurer template has no closed group.** Its totals leave out lines that filers show apart.

## Options Considered

Measured on 2026-12-23, on 331 10-Ks of banks for fiscal year 2025 and 107 of insurers:

| Option | The 5 banks | Risk |
| ------ | ----------- | ---- |
| **A (chosen): closed groups with the stop of decision 2** | Filled | A filed value, removed and derived again, comes back wrong in 14 of 281 cases for noninterest income, 2 of 306 for net interest income, and 14 of 273 for pretax income |
| B: closed groups without the stop, `bank-revenue` first | Filled | A wrong `Revenues` spreads: two derived values of ACNB are wrong |
| C: more aliases, such as `OperatingIncomeLoss` for noninterest income | Banner and BancPlus filled | Wrong for others. 184 of 331 banks use the element of BancPlus for one line of the total |
| D: the elements of each filer by hand | Filled | A list to maintain per company |

- `net-interest-income` holds in 295 of 295 filings with every member, `bank-revenue` in 292 of 313, and
  `bank-pretax-income` in 260 of 295.
- For insurers, revenue less total expenses equals pretax income in 77 of 87 filings. A closed group
  derives a wrong value for the other 10.

## Consequences

- Five of the six banks get `Revenue`: Banner 660.7, BancPlus 338.9, Central Plains 21.3, Metro
  127.5, and Franklin 47.3 million USD.
- MDB Capital stays without `Revenue`. It has the bank template because it tags a deposit that it
  paid as `Deposits`.
- 35 filings fail `bank-pretax-income` and get a finding. In 21 of them, `Revenue` is not
  net revenue, such as Zions with 662 against 3,385 million USD.
- The bank metrics of gold use net interest income plus noninterest income, not `Revenue`.

## Open Questions

- Must net interest income plus noninterest income replace a filed `Revenues` that fails
  `bank-revenue`? That changes the order of ADR 0056, which prefers the filed total. The findings
  of silver will show how many companies and quarters it touches.
- The rule `us-gaap/template/deposits@1` of ADR 0142 can ask for more than one tagged `Deposits`, so
  MDB Capital gets another template.

## Sources

- Notes files `2014q4_notes.zip`, `2015q1_notes.zip`, `2026_02_notes.zip`, `2026_03_notes.zip`, and
  `2026_06_notes.zip` in the raw bucket of `development`, read on 2026-12-23: every filed value.
- Gold release of 2026-12-23 in `development`: the six companies without `Revenue`.

# ADR 0151: A Statement Names Most of Its Totals, for Every Template

| Field | Value |
| ----- | ----- |
| Date | 2026-12-23 |
| Decided by | The project lead asked on 2026-12-23 for three meaningful statements for every company, independent of its sector. The agent of STA-845 chose the measure, the target, and the lines |
| Ticket | [STA-845](https://linear.app/state-machine/issue/STA-845), accessed 2026-12-23 |

## Context

The standard concepts name the lines of an industrial company. A bank shows `Assets` and one
unnamed rest, because its loans and securities have no concept. The lead's words of 2026-12-23
were: "the income statement, balance sheet, and cashflow statement should be meaningful for banks /
insurers (but really also all other companies, independent of the sector!!)"

In this ADR:

- A **template** is the industry of a filing: `industrial`, `bank`, `insurer`, `broker_dealer`, or
  `real_estate` ([ADR 0142](0142-industry-template-per-filing.md)).
- The **other share** is the part of a total that no named line holds.
- A **layout** is the ordered list of the lines of a statement.

The choice binds the `xbrl` crate, silver, the gold files, the frontend, and STA-880, which fixes the
broker-dealer and real estate.

## Assumptions

- The 10-Ks of fiscal year 2025 show how companies tag their statements. A new taxonomy release that
  replaces common elements makes this false.
- A company reports a cash flow line once, not as a total and its parts. The measurements below show
  that this holds for most filings, not for all.

## Decision

1. **The other share measures a statement.** For each template, the median other share of `Assets`,
   `Liabilities`, `InvestingCashFlow`, and `FinancingCashFlow` must be at most 25%.
2. **Lines that are common in every industry join the tree of every company.** These are leases,
   accrued liabilities, deferred revenue, deferred taxes, acquisitions, investments bought and sold,
   debt issued and repaid, and stock issued. Lines of one industry belong to its template.
3. **Four cash flow lines are sums of the lines that a filing reports:** investments bought,
   investments sold, debt issued, and debt repaid. The sum needs one line, not all. A total of all
   investments bought or sold wins over the sum. Proceeds from available-for-sale
   securities replace their two parts. The confidence of a sum is `Computed`.
4. **A step of a template from `Revenue` to `PretaxIncome` replaces gross profit and operating income
   in the layout.** The groups of these subtotals still check and derive.

## Options Considered

Measured on 2026-12-23, on the 10-Ks of the Notes data sets of February, March, and June 2026
(industrial and real estate: February only). The median other share before and after:

| Template | 10-Ks | `Assets` | `Liabilities` | `InvestingCashFlow` | `FinancingCashFlow` |
| -------- | ----- | -------- | ------------- | ------------------- | ------------------- |
| `bank` | 331 | 94%, 5% | 100%, 6% | 29%, 10% | 55%, 10% |
| `insurer` | 107 | 96%, 13% | 100%, 19% | 13%, 4% | 23%, 6% |
| `industrial` | 1,539 | 23%, 18% | 69%, 33% | 24%, 8% | 25%, 12% |
| `real_estate` | 119 | 96%, 95% | 100%, 100% | 100%, 100% | 16%, 7% |

The lines add up to more than the total in these filings: 5 of 331 banks and 2 of 1,530 industrial
companies for `Assets`, and 1 of 331 banks, 3 of 107 insurers, and 17 of 1,253 industrial companies for
`Liabilities`. An overlap decreases the other share, so the shares are too low by an amount that this
ADR does not measure.

Which lines a company shows:

| Option | Bank and insurer | Other companies |
| ------ | ---------------- | --------------- |
| **A (chosen): lines of each template and common lines** | Named | Named, up to the shares above |
| B: only the lines that the bank and insurer metrics need | `Investments`, claims, and cash flow lines stay unnamed | No change |
| C: the lines as each filing presents them | Named | Named, but two companies do not compare |

- B fills the metrics, and it leaves the statements as the lead found them.
- C gives up the standard concepts, which let a user compare companies.

How a cash flow line with several elements gets its value:

| Option | Better for debt repaid | Better for debt issued | Better for investments bought | Better for available-for-sale proceeds |
| ------ | ---------------------- | ---------------------- | ----------------------------- | -------------------------------------- |
| **A (chosen for debt): sum of the filed lines** | 103 filings | 56 | 9 | 12 |
| B (chosen for the other two): the upper line wins | 27 | 30 | 7 | 26 |
| C: a sum that needs every line | No filing reports all elements | | | |

- An option is better if it leaves a smaller unnamed rest in the cash flow total. The counts cover the
  filings that report an upper line and one more line.
- For investments bought, the counts are close. The calculation tree makes the upper line the total, so
  it wins.

## Consequences

- Silver gets rows of 47 more standard concepts: 13 common, 16 of banks, and 18 of insurers. Every
  filing resolves them, so `transform_version` increases and a full replay follows.
- In 27 filings, the sum of debt repaid counts an amount twice, and in 30, the sum of debt issued.
- If a 10-K and its 10-Qs report different lines, a fourth quarter of a sum mixes two sets of lines.
- The liabilities of industrial companies miss the target at 33%. Real estate misses it for three
  totals.
- The company page of a bank shows no operating income.
- [ADR 0154](0154-gold-publishes-the-lines-of-a-template.md) says how gold publishes the lines.

## Open Questions

- STA-880 fixes the lines of the broker-dealer and real estate, against the target of decision 1.
- STA-855 decides which debt figures the products show. A line for debt without a current part can
  close most of the gap of industrial liabilities.

## Sources

- Notes files `2026_02_notes.zip`, `2026_03_notes.zip`, and `2026_06_notes.zip` in the raw bucket of
  `development`, read on 2026-12-23: every count.
- Gold release of 2026-12-23 in `development`: the template of each company.
- US GAAP 2026 calculation trees in `xbrl/taxonomy/us-gaap/2026/stm/`.

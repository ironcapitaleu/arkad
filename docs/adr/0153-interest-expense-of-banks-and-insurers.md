# ADR 0153: The Interest Expense of Banks and Insurers

| Field | Value |
| ----- | ----- |
| Date | 2026-12-23 |
| Decided by | The project lead chose the two elements in the ticket. The agent of STA-844 chose the other parts |
| Ticket | [STA-844](https://linear.app/state-machine/issue/STA-844), accessed 2026-12-23 |

## Context

Many banks and insurers do not report the element `InterestExpense`. A bank reports
`InterestExpenseOperating`, and some insurers report `InterestExpenseDebt`. So `InterestExpense` was
empty for 595 of 940 banks and 122 of 217 insurers in gold on 2026-12-23.

The 2026 calculation tree has no arc from `InterestExpense` to its parts, so the tree alone does not
name the other parts. `InterestExpenseDebt` sits below `InterestExpenseNonoperating` in the tree.

An **other part** is an element that, if the filing reports it, shows that a part is not the whole.

## Assumptions

- A filing that reports `InterestExpenseDebt` next to `InterestExpenseOperating` means it as a
  detail of the operating interest. A filing where the two add up would show this to be false.
- A filing that reports `InterestExpenseDebt` alone has no other interest expense, or reports it
  only with an element of its own.

## Decision

1. **`InterestExpenseOperating` and `InterestExpenseDebt` are parts of `InterestExpense`.** They
   follow `InterestExpenseNonoperating`, in this order.
2. **`InterestExpenseNonoperating` and `InterestExpenseOperating` block each other, and both block
   `InterestExpenseDebt`.**
3. **`InterestExpenseDebt` blocks no part.**
4. **The bank lines below `InterestExpenseOperating` block the other two parts only.** These are the
   interest on deposits, trading liabilities, trust preferred securities, and beneficial interests.
5. **`InterestExpenseDebt` has seven more other parts.** Two are its siblings in the tree:
   `InterestExpenseCustomerDeposits` and `DebtRelatedCommitmentFeesAndDebtIssuanceCosts`. One is the
   total above it: `InterestAndDebtExpense`. Four lie outside its branch: `InterestExpenseOther`,
   `InterestExpenseSubordinatedNotesAndDebentures`, `InterestExpenseJuniorSubordinatedDebentures`,
   and `InterestExpenseCapitalSecurities`. The last two change no value of the measurement below.
6. **`FinanceLeaseInterestExpense`, the last sibling, does not block.** Filers disclose it in the
   lease note, whatever line holds it.
7. **`InterestExpenseDebt` gives a segment value only if the filing shows that it is the whole for
   the company.** This is the check of
   [ADR 0116](0116-segment-revenue-from-a-part-needs-the-whole.md), Amendment 1.

## Amendment 1: A Lower Part Gives Way to the Total

- **Date:** 2026-12-23
- **Reason:** [ADR 0161](0161-a-weaker-value-gives-way-to-a-filed-total.md) decides
  which value counts if a newer filing reports only a part.
- **Decision:** `InterestExpenseDebt` is a narrow part. The mapping stays as it is.
- **Consequence:** for a value without dimensions, a newer `InterestExpenseDebt` replaces the total of
  an older filing only if it is as high as the total or higher. A total of the year and
  `InterestExpenseDebt` of the nine months give no fourth quarter together. So the consequence "the
  fourth quarter is too high" no longer holds.

## Options Considered

Measured on 2026-12-23 on the as-is facts of the 10-K and 10-Q filings in the Notes files of
February and March 2026: 4,964 filings, 458 of them of banks and insurers. One value is one filing
and one length of the period. "Right" is within 0.5% of the `InterestExpense` that the filing also
reports. "New" is a value where the filing reports no `InterestExpense`.

| Option | Right | Wrong | New, banks and insurers | New, others |
| ------ | ----- | ----- | ----------------------- | ----------- |
| **`InterestExpenseOperating` (chosen)** | 19 | 2 | 364 | 204 |
| `InterestExpenseOperating`, also blocked by `InterestExpenseDebt` | 15 | 2 | 337 | 147 |
| **`InterestExpenseDebt`, all other parts (chosen)** | 24 | 44 | 16 | 184 |
| `InterestExpenseDebt`, other parts of the tree only | 25 | 64 | 21 | 216 |
| `InterestExpenseDebt`, no other part | 26 | 84 | 29 | 410 |
| `InterestExpenseDebt`, not mapped | 0 | 0 | 0 | 0 |
| `InterestExpenseDebt`, for banks and insurers only | 3 | 1 | 16 | 0 |

- In the same filing, the alias `InterestExpense` wins over a wrong value of this table. A newer
  filing that reports only the part still replaces the total of an older filing.
- "Right" and "Wrong" count only filings with a total. A filer whose
  whole interest is on debt has no reason to tag a total next to it. So the share of wrong new
  values can be lower than in the table. No measurement shows how much lower.
- The project lead chose to map `InterestExpenseDebt`, so "not mapped" is not open.
- "For banks and insurers only" is the more exact rule. But every filing resolves every
  concept, whatever its template ([ADR 0142](0142-industry-template-per-filing.md), decision 2).
- A block by `InterestExpenseDebt` stops no wrong value, and it takes 84 new values and 4 right values
  away.
- `InterestAndDebtExpense`, `InterestExpenseOther`, and
  `InterestExpenseSubordinatedNotesAndDebentures` stop 20 wrong values and cost 1 right value.

## Consequences

- JPMorgan Chase gets 97,898 million USD, Bank of America 78,470, and Progressive 278 for fiscal
  year 2025.
- **MetLife stays empty.** It reports 724 million USD as `InterestExpenseDebt`, and 312 more as
  `InterestExpenseSubordinatedNotesAndDebentures`. Its total is 1,061, as `InterestAndDebtExpense`.
  The 724 are a part, not the total.
- `InterestExpenseDebt` is the weakest part: where a filing also reports a total, it misses the
  total more often than it meets it. A new value from it can be too low, and it carries the
  confidence `Synonym`.
- The fourth quarter is the year minus nine months. If the annual report gives the total and the
  quarterly reports give only `InterestExpenseDebt`, the fourth quarter is too high.
- The part rule changes, so its ID is `us-gaap/part/interest-expense@2`.
- `InterestExpenseOperating` is often already part of `Revenue` or `OperatingIncome`. The group
  `pretax-income` subtracts it again, so its other line is too high by that amount.
  [ADR 0151](0151-statement-lines-per-template.md) replaces the step for banks and insurers only.
- Lenders outside the bank and insurer templates, such as business development companies, get values
  too.

## Open Questions

- `InterestAndDebtExpense` as an alias would fill MetLife. In the tree it also holds gains and losses
  on the repayment of debt, so it is wider than `InterestExpense`. A later ticket can decide it.
- A filer that reports interest on debt next to interest under its own element gets the interest on
  debt alone. No rule can see the second line.

## Sources

- The facts of the table: `as_is_facts` of `source=notes`, unit keys `2026_02` and `2026_03`,
  transform version 11, in the silver bucket of `arkad-dev-516509`. The template of each filing:
  `filing_templates` of the same units. The script was not committed.
- The values of the four companies: the same units, filings `0001628280-26-008131`,
  `0000070858-26-000157`, `0001099219-26-000013`, and `0000080661-26-000086`.
- `xbrl/src/us_gaap/taxonomy.rs` at `2156181`: the 2026 calculation arcs.
- The count of empty values: STA-844, "Context".

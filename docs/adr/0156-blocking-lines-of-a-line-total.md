# ADR 0156: A Blocking Line Stops a Line Total

| Field | Value |
| ----- | ----- |
| Date | 2026-12-23 |
| Decided by | The project lead chose the lines in the ticket. The agent of STA-844 chose the blocking lines |
| Ticket | [STA-844](https://linear.app/state-machine/issue/STA-844), accessed 2026-12-23 |

## Context

Many filers report the lines of a total and no total. Bank of America reports
`CashAndDueFromBanks` and `InterestBearingDepositsInBanks`. So gold had no `CashAndEquivalents` for
504 of 940 banks and 53 of 217 insurers on 2026-12-23.

A **line total** adds such lines. [ADR 0056](0056-revenue-of-banks-utilities-and-producers.md) added
the first one, for `Revenue`. It has no check for a third line. A **blocking line** is an element that
belongs to the total but is not in the sum. If a filing reports one, the sum is too low.

## Assumptions

- A filer that reports `FederalFundsSold` next to its cash counts them as cash. The tables below
  hold 7 sums and 3 values of the part where this is false.
- A filer reports a third line with a US GAAP element. No rule sees a line under an element of the
  filer.

## Decision

1. **A line total can name blocking lines. If the filing reports one of them in the period, the total
   gets no value.** A blocking line blocks as an other part blocks a part, so a value of zero does not
   block.
2. **`CashAndEquivalents`** is `CashAndDueFromBanks` plus `InterestBearingDepositsInBanks`. The
   blocking lines are `CashEquivalentsAtCarryingValue` with each element below it, and `FederalFundsSold`.
3. **`CashAndDueFromBanks` alone is a part.** The deposits, the blocking lines of the sum, and two wider
   totals block it: `CashCashEquivalentsAndFederalFundsSold` and
   `CashCashEquivalentsAndShortTermInvestments`. A bank that reports a wider total holds more cash,
   often under an element of its own. The wider totals do not block the sum. There,
   `CashCashEquivalentsAndFederalFundsSold` would stop 22 values that agree with the statement of
   cash flows and 7 that differ. `CashCashEquivalentsAndShortTermInvestments` would stop one of
   each.
4. **`FederalFundsSold` also blocks the part `Cash`.** It stops 1 of 404 values, and that value is
   too low.
5. **`Revenue` keeps its line total without blocking lines.** The measurement covers cash only.

## Amendment 1: Dividends and Intangible Assets

| Field | Value |
| ----- | ----- |
| Date | 2026-12-23 |
| Decided by | The project lead chose the lines in [STA-844](https://linear.app/state-machine/issue/STA-844), accessed 2026-12-23. The agent of STA-844 chose the blocking lines |

MetLife reports the dividends of common and of preferred stock and no total. JPMorgan Chase does the
same for its two kinds of intangible assets.

1. **`DividendsPaid`** is `PaymentsOfDividendsCommonStock` plus
   `PaymentsOfDividendsPreferredStockAndPreferenceStock`. The blocking lines are
   `PaymentsOfDividendsMinorityInterest` and `PaymentsOfCapitalDistribution`.
2. **`PaymentsOfOrdinaryDividends` is the first part of `DividendsPaid`.** Only
   `PaymentsOfCapitalDistribution` blocks it.
3. **`PaymentsOfOrdinaryDividends` blocks neither the common dividends nor the sum**, although it
   holds both lines. Consolidated Edison, RLI, Radian, Corebridge, Community Financial System, and
   First Bancorp report it only for a subsidiary or for the parent. A block would remove their
   common dividends, such as 1,166 million USD of Consolidated Edison.
4. **`IntangibleAssets`** is `FiniteLivedIntangibleAssetsNet` plus
   `IndefiniteLivedIntangibleAssetsExcludingGoodwill`. The blocking line is
   `IntangibleAssetFiniteLivedAndCapitalizedCostSoftwareToBeSoldLeasedOrMarketedAfterAccumulatedAmortization`,
   which holds the finite-lived line and software. No filing of the measurement reports it.
   `CapitalizedComputerSoftwareNet` does not block, as in the part rule. The blocking line does not
   block the part `FiniteLivedIntangibleAssetsNet`. A filing with that subtotal and without an
   indefinite-lived line gets a value that leaves the software out.

Measured on the filings of the next section. A sum counts only if each line is other than zero:

| Rule | Right | Wrong | New, banks and insurers | New, others |
| ---- | ----- | ----- | ----------------------- | ----------- |
| `PaymentsOfOrdinaryDividends` | 3 | 1 | 14 | 57 |
| Dividend sum | 0 | 2 | 58 | 55 |
| Intangible sum | 201 | 26 | 5 | 39 |

- **No filing loses a value.** In 8 filings, `PaymentsOfOrdinaryDividends` replaces the common
  dividends. The value changes by more than 0.5% in 3 of them, all funds that let shareholders
  reinvest their dividends in new shares. The new value is right for two and wrong for one:

  | Fund | Old, million USD | New, million USD | Cash paid is |
  | ---- | ---------------- | ---------------- | ------------ |
  | Main Street Capital | 378.0 | 339.3 | The new value. The old one less 37.9 of new shares is 340.1 |
  | MSC Income Fund | 67.6 | 51.6 | The new value. The financing cash flow of 62.6 adds up only with it |
  | Star Mountain Lower Middle-Market Capital | 12.3 | 23.3 | The old value. The new one holds 10.9 of new shares |

  The part stays first. By definition it holds all ordinary dividends, and it is right for two of the
  three funds. After the replay, gold shows the wrong value for Star Mountain.
  A new value of this part can also hold reinvested dividends. No rule sees that.

- **`PaymentsOfOrdinaryDividends`:** the wrong value is Noble, 317.6 million USD against a filed total
  of 320.4.
- **Dividend sum against a filed total:** only two filings report both lines and a total, and both
  differ. The total of Community Bancorp equals its common dividends alone. The total of Cottonwood
  Communities is 21.6 million USD, and its lines add up to 25.1.
- **Dividend sum against the declared dividends:** the check adds `DividendsCommonStockCash` and
  `DividendsPreferredStockCash`, or `DividendsCommonStock` and `DividendsPreferredStock` if a filing
  lacks them. 93 of the 113 new sums have both. 50 agree within 0.5%, 34 more within 10%, and 9
  differ by more. One of the 9, Associated Banc-Corp, reports the declared dividends as negative
  numbers. Its payments are positive. Declared and paid dividends differ in timing, so a difference
  does not prove an error.
- **Intangible sum:** 5 of the 26 wrong sums are too low. None of the 5 filings reports
  `CapitalizedComputerSoftwareNet`. As a blocking line, that element would stop 20 right sums, 3 that
  are too high, and 2 new ones.
- **A wrong intangible sum does not always come from the lines.** The lines of PepsiCo add up to
  15,066 million USD, and its filed total is 500. A filed total wins over the sum, so none of the 26
  sums reaches gold.

The part rule changes, so its ID is `us-gaap/part/dividends-paid@2`.

For fiscal year 2025, Bank of America gets dividends of 9,563 million USD, MetLife gets 1,703, and
JPMorgan Chase gets intangible assets of 2,600.

## Amendment 2: The Closing Cash Decides

| Field | Value |
| ----- | ----- |
| Date | 2026-12-29 |
| Decided by | The agent of STA-1203 |
| Ticket | [STA-1203](https://linear.app/state-machine/issue/STA-1203), accessed 2026-12-29 |

**Context.** Banks do not agree on which lines are cash. At the end of June 2025, M&T Bank reports cash and due from banks of
2,128 million USD and deposits in banks of 19,297 million (0000036270-25-000011). Its cash flow statement ends with 2,128
million, so its deposits are no cash. We show the sum, 21,425 million. Union Bankshares also counts its federal funds
sold, and we show no cash (0000706863-26-000073).

**Decision.**

1. **The closing cash of the cash flow statement is `CashAndEquivalents` if the lines of the bank prove it.**
   `CashAndDueFromBanks`, alone or with some of the other lines, must equal it. The other lines are the deposits in banks, the
   federal funds sold, and the resell agreements.
2. **The amounts must be equal without a tolerance.** The closing cash can hold restricted cash from another line. An exact
   sum shows that it does not.
3. **It fills a gap, or replaces a narrow part or a line total.** It never replaces a filed total. If nothing is proven,
   each value stays as it is.
4. **The rule has its own ID, `us-gaap/closing-balance/cash-and-equivalents@1`, and its value has no scope.** So it counts as a
   filed total. A narrow part or a line total of a newer filing always gives way to it, also if it is higher. No filing of the
   measurement has this case.

This replaces the consequence below that the cash of a bank can be larger than its closing cash, for each bank with a proof.

**Options.** Measured on 2026-12-29 with a script on the Notes files `2025q1` to `2026_10`. The table counts the dates on which a
filing reports `CashAndDueFromBanks` and no filed total:

| Option | Result |
| ------ | ------ |
| **A (chosen): an exact sum of the lines** | 812 dates of 74 companies get a value. 232 dates of 20 companies change. 1,118 dates of 102 companies keep an equal value |
| B: the closing cash without a proof | Also covers 507 dates that no lines prove. There, it can hold restricted cash |
| C: never add the deposits | Loses the right sum of banks such as Bank of America and Truist |

On no date did two different sets of lines equal the closing cash.

**Consequences.**

- The cash of M&T Bank for this date goes from 21,425 to 2,128 million USD. Northern Trust goes from 6,622 to 4,677 for the end of
  2024 (0000073124-25-000235).
- A bank whose closing cash holds another line, such as restricted cash, keeps its value or its gap.
- The benchmark D2 has 4 figures that the rule changes or fills, and each new value equals the answer key. D1 has none. This
  comes from the script, not from a run of the benchmark.
- The deposits in banks stay below the cash in the layout. If the closing cash leaves them out, the row "Other cash" is negative.
  The rule adds 33 such banks to 5 with a filed total. Each new filing of such a bank shows this from the first daily run after
  the deploy. Its older dates keep the sum until a full replay, and a date that both filings report gets `restated`. We accept
  this in `development`. STA-1210 moves the deposits, and must come before the 10-K filings of early 2027 and before a full replay.
- `mirror_filed_amounts` gets the second element of the closing cash. Units from before this change get it only from a run of the
  gold build in the mode `full`.
- `TRANSFORM_VERSION` goes to 86. Stored units get the values only after a full replay.
- The script was not committed. A replay of the same amounts through `add_closing_balances` gave the same result as the script on
  each date.

## Amendment 3: Deposits Outside the Cash

| Field | Value |
| ----- | ----- |
| Date | 2027-01-01 |
| Decided by | The agent of STA-1210 |
| Ticket | [STA-1210](https://linear.app/state-machine/issue/STA-1210), accessed 2027-01-01 |

**Context.** The cash of M&T Bank at the end of June 2025 is 2,128 million USD and leaves out its deposits in banks of 19,297
million (0000036270-25-000011). The layout shows the deposits below the cash, so the row "Other cash" is −19,297 million. Banks
such as Bank of America count their deposits as cash. So the place of the line depends on the filing.

**Decision.**

1. **A new standard concept, `DepositsOutsideCash`, is a line of `Assets` in the bank template.** It has the same label as
   `InterestBearingDepositsInBanks`. For one date, a filing gives one of the two.
2. **The filing must prove that the deposits are outside.** `CashAndDueFromBanks`, alone or with the federal funds sold and the
   resell agreements, equals `CashAndEquivalents` exactly. No such sum with the deposits equals it. Deposits of zero stay below
   the cash.
3. **It also counts for a filed total.** The cash of the Bank of New York Mellon is one and leaves its deposits out
   (0001390777-25-000118).
4. **Across filings, the cash that stands decides.** For one date, both concepts are one series, so the newest filing gives the amount.
   The deposits are outside only if the cash of the series agrees with the cash of a filing with the proof. If a newer filing counts
   the deposits as cash, they go back below it. With both lines, the assets would count the deposits twice.
   M&T Bank shows the case. For the end of 2024, its older filings have a cash of 1,909 million USD without the deposits
   (0000036270-25-000024). A newer one has 20,782 with them (0000036270-26-000010). It is the only such date of the 258 dates with a proof
   (here, a date counts once per company).
5. **The rule ID is `us-gaap/outside-line/deposits-outside-cash@1`.** The value and its filed fact stay the same.

**Options.** Measured on 2027-01-01 on the Notes files `2025q1` to `2026_10`, on the dates with both lines. In the measurement, the cash is
the filed total or the proven closing cash. A date counts once per filing:

| Option | Result |
| ------ | ------ |
| **A (chosen): each filing decides, with an exact proof** | The deposits of 444 dates of 35 companies move. 428 of these dates have a negative row without the change. The row stays negative on 24 dates of 4 companies |
| B: the deposits are always a line of `Assets` | Counts them twice for each bank that holds them in its cash |
| C: no row for a negative rest | The deposits still show as a part of a smaller amount, and "Other assets" stays too high |
| D: move the deposits if the rest is negative, without a proof | Also moves the 24 dates of option A that stay. Goldman Sachs counts almost all of its deposits as cash: 169,577 million USD of cash next to 6,880 and 162,700 (0000886982-25-001411) |

**Check.** The function `move_outside_lines` ran on the amounts of these dates, 2,175 different sets. It gave the same result as the script
on each one. Neither program was committed.

**Consequences.**

- "Other assets" of these banks gets lower by the deposits, because the deposits are now a line of their own.
- Goldman Sachs, UMB Financial, First Business Financial Services, and Discover keep a negative row for these 24 dates. Their cash
  holds almost all of the deposits, so another place would be wrong.
- `TRANSFORM_VERSION` goes to 88. A stored unit keeps the deposits below the cash until a full replay.

## Options Considered

Measured on 2026-12-23 on the as-is facts of the 10-K and 10-Q filings in the Notes files of
February and March 2026: 4,964 filings, 458 of them of banks and insurers. "Right" is within 0.5% of
the filed total. "New" is a value where the filing reports no total.

| Option | Right | Wrong | New, banks and insurers | New, others |
| ------ | ----- | ----- | ----------------------- | ----------- |
| **Cash sum, with `FederalFundsSold` as a blocking line (chosen)** | 95 | 6 | 88 | 0 |
| Cash sum, cash equivalents only | 95 | 13 | 118 | 11 |

`FederalFundsSold` is not below cash in the 2026 calculation tree, so a second check decides it. This
table compares each new value with the cash in the statement of cash flows of the same filing. The
values of the part are not in the sums, because the deposits block the part.

| Value | Blocking lines or other parts | Equal | Different |
| ----- | -------------------------- | ----- | --------- |
| **Sum** | **With `FederalFundsSold` (chosen)** | 59 | 29 |
| Sum | Cash equivalents only | 66 | 63 |
| **Part `CashAndDueFromBanks`** | **With `FederalFundsSold` and the wider totals (chosen)** | 13 | 3 |
| Part `CashAndDueFromBanks` | With `FederalFundsSold` | 14 | 8 |
| Part `CashAndDueFromBanks` | Cash equivalents only | 17 | 17 |

- `FederalFundsSold` stops 34 sums that differ and 7 that agree. A total that is too low is worse
  than no value, so it blocks.
- A tree rule that adds every child of a total (Tier 4) would need a value for each child. A bank
  reports no `CashEquivalentsAtCarryingValue`, so that rule gives no value here.

## Consequences

- For fiscal year 2025, Bank of America gets cash of 231,845 million USD, and JPMorgan Chase gets
  343,338.
- **`CashAndEquivalents` can be larger than `CashAndRestrictedCash`.** Some banks, such as State
  Street and Northern Trust, leave interest-bearing deposits out of the cash of their statement of
  cash flows. The balance sheet line then follows the US GAAP tree, and the cash flow line follows
  the filer.
- **`CashAndDueFromBanks` alone is a weak part.** Next to a filed total, it misses in 10 of 11
  values, because the total holds more cash. The project lead asked for the part, and 13 of its 16
  new values agree with the statement of cash flows. The other 3 can be far too low: Cathay General
  Bancorp shows 146 million USD in place of 1,424. It reports its deposits under an element of its
  own, which no rule sees.
- The part rule changes, so its ID is `us-gaap/part/cash-and-equivalents@2`.
- A bank before 2018 gets a balance for the check of the change in cash
  ([ADR 0052](0052-change-in-cash-against-two-balances.md), Amendment 1).

## Open Questions

- A check of `CashAndEquivalents` against `CashAndRestrictedCash` would find the sums that are too
  low or too high. No rule compares the two.

## Sources

- The facts of the tables: `as_is_facts` of `source=notes`, unit keys `2026_02` and `2026_03`,
  transform version 11, in the silver bucket of `arkad-dev-516509`. The template of each filing:
  `filing_templates` of the same units. The script was not committed.
- The values of the two companies: the same units, filings `0001628280-26-008131` and
  `0000070858-26-000157`.
- The dividends of MetLife: the same units, filing `0001099219-26-000013`.
- The dividends of the three funds: the same units, filings `0001396440-26-000016` (Main Street
  Capital), `0001535778-26-000026` (MSC Income Fund), and `0001140361-26-012276` (Star Mountain).
- The count of empty values: STA-844, "Context".
- `xbrl/src/us_gaap/taxonomy.rs` at `2156181`: the 2026 calculation arcs.

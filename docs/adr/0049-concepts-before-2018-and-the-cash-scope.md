# ADR 0049: Concepts Before 2018 and the Scope of Cash

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project owner on 2026-11-27 ([STA-541 comment `d7207dfe`](https://linear.app/state-machine/issue/STA-541#comment-d7207dfe), accessed 2026-11-27). [Amendment 1](#amendment-1-the-one-line-total-of-discontinued-operations) of 2026-11-27: accepted by the project owner on 2026-11-27 ([STA-611 comment `55ba1894`](https://linear.app/state-machine/issue/STA-611#comment-55ba1894), accessed 2026-11-27). [Amendment 2](#amendment-2-other-parts-per-part) of 2026-11-28: accepted by the project owner on 2026-11-28 ([STA-610 comment `295563ed`](https://linear.app/state-machine/issue/STA-610#comment-295563ed), accessed 2026-11-28), confirmed with one list for `ExchangeRateEffect` ([STA-610 comment `50ed6d43`](https://linear.app/state-machine/issue/STA-610#comment-50ed6d43), accessed 2026-11-28). Decision 2 superseded by [ADR 0056](0056-revenue-of-banks-utilities-and-producers.md). [Amendment 3](#amendment-3-the-placement-in-the-releases-2014-and-2017) of 2026-11-28: accepted by the project owner on 2026-11-28 ([STA-619 comment `b118ce56`](https://linear.app/state-machine/issue/STA-619#comment-b118ce56), accessed 2026-11-28). [Amendment 4](#amendment-4-the-siblings-of-the-goods-and-services-lines) of 2026-11-29: accepted by the project owner on 2026-11-29 ([STA-626 comment `f1e4c4eb`](https://linear.app/state-machine/issue/STA-626#comment-f1e4c4eb), accessed 2026-11-29), confirmed with the consequence on a sibling as a subset ([STA-626 comment `701daec9`](https://linear.app/state-machine/issue/STA-626#comment-701daec9), accessed 2026-11-29). |
| Date | 2026-11-27 |
| Deciders | The project owner |
| Ticket | [STA-541](https://linear.app/state-machine/issue/STA-541), accessed 2026-11-27 |

## Context

The backfill reads 10-Ks from fiscal year 2009. Two standards changed the concepts that filers use
from 2018:

- ASC 606 replaced the revenue concepts. The concepts `SalesRevenueNet`, `SalesRevenueGoodsNet`,
  and `SalesRevenueServicesNet` are not in the 2026 release.
- ASU 2016-18 moved restricted cash into the cash of the cash flow statement. Before it, the
  statement reconciled cash and cash equivalents only. The concepts
  `CashAndCashEquivalentsPeriodIncreaseDecrease`, `CashPeriodIncreaseDecrease`, and
  `EffectOfExchangeRateOnCashAndCashEquivalents` measure that narrower cash. They are not in the
  2026 release.

The alias lists hold `SalesRevenueNet` only. The MVP Decision Spike resolved 90 to 92% of S&P 500
10-Ks before 2018 with the older concepts, and 72 to 80% without them.

In this document, **scope** means which balance a cash value measures. A value of
`NetChangeInCash` with the full scope is the change in cash, cash equivalents, and restricted cash.
A value with the narrow scope leaves out restricted cash.

The acceptance test A1 (`xbrl/tests/acceptance_roll_ups.rs`) lists the 11 roll-ups of the spike
for each fixture 10-K. On `main` at `e398432`, 68 lines are `open`. The fixture set holds 34
10-Ks before 2018: one per company for fiscal year 2013 (Amazon 2014), and Supermicro 2017.

The decision binds the alias lists and part rules of `us_gaap`, the `StandardizedFact` type, the
silver table `standardized_facts`, the closed group `net-change-in-cash`, and the design of the
check of `NetChangeInCash` against two balances.

## Decision

1. **`SalesRevenueGoodsNet` and `SalesRevenueServicesNet` become parts of `Revenue`.** Each is an
   other part of the other, so a filing that reports both gets no value from them. The alias
   `SalesRevenueNet` covers that filing. The values carry no scope: both concepts measure revenue.
2. **`RevenuesNetOfInterestExpense` gets no mapping.** In the 2026 calculation tree it is
   `Revenues` minus `InterestExpenseOperating`, a different amount. The industry revenue design
   decides it.
3. **The three `…ContinuingOperations` totals become parts of the cash flow totals.** The
   `CashProvidedByUsedIn…ActivitiesDiscontinuedOperations` flows are their other parts, as the
   2026 calculation tree places them. `NetCashProvidedByUsedInContinuingOperations` gets no
   mapping.
4. **The concepts of the narrow cash map with a scope on the value.**
   `CashAndCashEquivalentsPeriodIncreaseDecrease` and `CashPeriodIncreaseDecrease` join the alias
   list of `NetChangeInCash`. `EffectOfExchangeRateOnCashAndCashEquivalents` joins the alias list
   of `ExchangeRateEffect`. `EffectOfExchangeRateOnCashAndCashEquivalentsContinuingOperations`
   becomes a part of `ExchangeRateEffect`, with the other part
   `EffectOfExchangeRateOnCashAndCashEquivalentsDiscontinuedOperations`. Each value from these concepts carries the scope
   `ExcludesRestrictedCash`.
5. **The scope is a field of `StandardizedFact`.** `scope: Option<Scope>`, where `Scope` is a
   `#[non_exhaustive]` enum with one variant, `ExcludesRestrictedCash`. `None` means the full scope
   of the standard concept. Silver `standardized_facts` gets a nullable `scope` column.
6. **A closed group derives and checks only values of one scope.** Only `NetChangeInCash` and
   `ExchangeRateEffect` carry a scope. The three cash flow totals carry none, and they count with
   either scope (see "Consequences"). A value derived from `net-change-in-cash` takes the scope of
   the members that carry one. If `NetChangeInCash` and `ExchangeRateEffect` differ in scope, the
   group gets no check, derives nothing, and reports a `MixedScopes` finding.
7. **A new standard concept, `CashAndRestrictedCash`, holds cash at the end of the period.** It is
   a top line of the cash flow statement with instant values. Its alias is
   `CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsIncludingDisposalGroupAndDiscontinuedOperations`.
   Its part is `CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents`, with the other
   part `CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalentsDisposalGroupIncludingDiscontinuedOperations`.
   A period before ASU 2016-18 gets no value. The balance sheet line stays in
   `CashAndEquivalents`.
8. **Banks get no new rule for `CashAndEquivalents`.** `CashAndDueFromBanks` and `DueFromBanks` get
   no mapping. After ASU 2016-18, `CashAndRestrictedCash` holds the cash of a bank.
9. **No rule derives `NetChangeInCash` from two balances.** The difference of two balances is the
   input of a check only. The check belongs to a separate design.

## Amendment 1: The One-Line Total of Discontinued Operations

> **Proposed and accepted by the project owner on 2026-11-27.** It adds a blocker to the part rules of decision 3. It keeps the
> parts and the other parts.

### Why

A filer can report the discontinued operations of all activities as one line,
`NetCashProvidedByUsedInDiscontinuedOperations`. In the 2026 calculation tree
(`StatementOfCashFlowsIndirectDepositBasedOperations`), that line is the parent of the three
`CashProvidedByUsedIn…ActivitiesDiscontinuedOperations` flows. If a filing reports the line and no
flow, no other part blocks the part. Each cash flow total then gets only the value of continuing
operations.

The line cannot simply join the other parts. Of the 107 fixture filings, only Air Products 2013
and 2025 report it (Notes rows, read on 2026-11-27):

| Filing | Fiscal year | Line | Operating flow | Investing flow | Financing flow |
| ------ | ----------- | ---- | -------------- | -------------- | -------------- |
| `0001193125-13-453925` | 2013 | 13.1 | 14.3 | −1.2 | 0 |
| `0000002969-25-000055` | 2025 | 0 | 0 | 0 | 0 |

Values in million USD. As an other part, the line would block the financing cash flow of Air
Products 2013, 115.4 million USD. That value is the full total, because the financing flow of
discontinued operations is 0.

### Decision

1. **A part rule can name totals of other parts.** A total blocks the part only if the filing
   reports none of the other parts in the period, in any dimension, with any value, zero included.
   A total of zero does not block, as an other part of zero does not.
2. **The three cash flow part rules name `NetCashProvidedByUsedInDiscontinuedOperations` as their
   total of other parts.** A filer that reports the flow of an activity reports the line as the
   sum of the flows, so the flow decides for that activity.

### Options Considered

| Option | A1 lines filled by decision 3 | A filing with the line and no flow |
| ------ | ----------------------------- | ---------------------------------- |
| **A. Total of other parts (chosen)** | 22 | Blocked |
| B. The line as an other part | 21. Air Products 2013 financing stays open | Blocked |
| C. No change | 22 | Continuing operations only, as `Synonym` |

Measured on 2026-11-27 on the branch of decision 3, at `fc75706`, with A1
(`xbrl/tests/acceptance_roll_ups.rs`).

### Consequences of the Amendment

- A1 and A2 do not change. Air Products 2013 reports a flow for each activity, and Air Products
  2025 reports the line as 0.
- `PartAliases` gains the field `other_part_totals`. The other part rules name none.
- A filing that reports the line and the flows of only some activities gets no part for the other
  activities, even if the reported flows sum to the line. Those values stay open.
- Not covered: a filer that reports discontinued operations with an extension concept of its own.
  No part rule sees that concept.

## Amendment 2: Other Parts per Part

> **Proposed and accepted by the project owner on 2026-11-28.** It narrows the other parts of the
> contract revenue parts of decision 1. It keeps the parts and decisions 2 to 9.

### Why

A part definition holds one list of other parts for all its parts. Decision 1 puts
`SalesRevenueGoodsNet` and `SalesRevenueServicesNet` in that list for `Revenue`, so each also
blocks the two `RevenueFromContractWithCustomer…` parts. The contract revenue concepts are in no
list. A filing that reports `RevenueFromContractWithCustomerExcludingAssessedTax` = 100 and
`SalesRevenueGoodsNet` = 60, with no total, gets 60 as `Revenue`. The value is too low, and no
finding shows it.

### Decision

1. **A part can have its own other parts.** They block that part only, next to the other parts of
   all parts. A part never blocks itself.
2. **`SalesRevenueGoodsNet` and `SalesRevenueServicesNet` are each an own other part of the
   other.** They leave the list of all parts. So they no longer block the contract revenue parts,
   and the filing above gets the contract revenue part, 100, as `Revenue`.

### Options Considered

| Option | The filing above | A1 to A4 lines that change |
| ------ | ---------------- | -------------------------- |
| **A. Contract revenue part (chosen)** | 100, `Synonym` | 0 |
| B. No `Revenue`: each contract revenue part and each line block the other | open | 0 |
| C. No change | 60, `Synonym` | 0 |

Measured on 2026-11-28 on `main` at `2f8872d` with the code of decision 1 of this amendment, and
with each option in `mappings.rs`. A1 (`xbrl/tests/acceptance_roll_ups.rs`), A2
(`xbrl/tests/acceptance_open_roll_ups.rs`), A3, and A4 pass unchanged for each option. No fixture
file in `xbrl/src/tests/fixtures/data/` holds a `RevenueFromContractWithCustomer…` concept and
`SalesRevenueGoodsNet` or `SalesRevenueServicesNet`, so no fixture tells the options apart.

Option A wins on the meaning of the concepts. `RevenueFromContractWithCustomer…` is the total of
revenue from contracts. A goods or services line next to it in the same period is a split of that
total, as in a note that splits revenue by product. So the contract revenue part is at least the
goods line, and it is nearer to `Revenue`. Option B gives no value where A gives a value with
`Synonym`. Option C keeps the low value.

### Consequences of the Amendment

- A1 to A4 do not change.
- `PartAliases` gains the field `own_other_parts`. A part definition names them with
  `with_own_other_parts`. The other part rules name none.
- `ExchangeRateEffect` keeps one list for its two parts. A split by era changes no line of A1 to
  A4. But a filing that reports the part after 2018 next to the effect on discontinued operations
  before 2018 then gets the part without the discontinued operations. With one list, it gets no
  value.
- A filer that reports contract revenue that leaves out a goods line gets the contract revenue
  part as `Revenue`, too low, with `Synonym`. No fixture 10-K shows such a filer.
- Not covered: goods next to a third line, such as `OtherSalesRevenueNet`. The open question on the
  siblings of the two concepts stays.

## Amendment 3: The Placement in the Releases 2014 and 2017

> **Proposed and accepted by the project owner on 2026-11-28.** It answers open questions 1 and 3. It changes no decision and no
> amendment.

### Why

Open questions 1 and 3 waited for the calculation trees of the releases before 2018. The trees of
2014 and 2017 now answer them.

### Decision

1. **The placement of decisions 1 and 4 holds in 2014 and 2017.** In the role `StatementOfIncome`,
   `SalesRevenueGoodsNet` and `SalesRevenueServicesNet` sum to `SalesRevenueNet` with weight 1.0.
   In the role `StatementOfCashFlowsIndirect`, `EffectOfExchangeRateOnCashAndCashEquivalents` sums
   to `CashAndCashEquivalentsPeriodIncreaseDecrease` with weight 1.0, and
   `EffectOfExchangeRateOnCashAndCashEquivalentsContinuingOperations` and
   `…DiscontinuedOperations` sum to `EffectOfExchangeRateOnCashAndCashEquivalents` with weight 1.0.
   Open question 1 is answered, and decisions 1 and 4 stay.
2. **The name `EffectOfExchangeRateOnCashAndCashEquivalentsDiscontinuedOperations` is confirmed.**
   The calculation trees of 2014 and 2017 name it, and the US GAAP schemas define it up to 2024.
   Open question 3 is answered.

### Consequences of the Amendment

- No code changes. The alias lists and part rules stay as decisions 1 and 4 set them.
- The check covers the two roles named above, in two releases. A placement in another role or
  release is not checked.
- Open question 2 stays open.

### Sources of the Amendment

- ([us-gaap-stm-soi-cal-2014-01-31.xml](https://xbrl.fasb.org/us-gaap/2014/stm/us-gaap-stm-soi-cal-2014-01-31.xml),
  accessed 2026-11-28) and
  ([us-gaap-stm-soi-cal-2017-01-31.xml](https://xbrl.fasb.org/us-gaap/2017/stm/us-gaap-stm-soi-cal-2017-01-31.xml),
  accessed 2026-11-28): the arcs of `SalesRevenueNet`.
- ([us-gaap-stm-scf-indir-cal-2014-01-31.xml](https://xbrl.fasb.org/us-gaap/2014/stm/us-gaap-stm-scf-indir-cal-2014-01-31.xml),
  accessed 2026-11-28) and
  ([us-gaap-stm-scf-indir-cal-2017-01-31.xml](https://xbrl.fasb.org/us-gaap/2017/stm/us-gaap-stm-scf-indir-cal-2017-01-31.xml),
  accessed 2026-11-28): the arcs of the exchange rate effect.
- The element schemas of 2011 to 2025, for example
  ([us-gaap-2024.xsd](https://xbrl.fasb.org/us-gaap/2024/elts/us-gaap-2024.xsd), accessed
  2026-11-28): the releases that define the discontinued operations concept.

## Amendment 4: The Siblings of the Goods and Services Lines

> **Proposed and accepted by the project owner on 2026-11-29.** It answers open question 2 and
> widens decision 2 of Amendment 2. It keeps the parts and decisions 1 to 9.

### Why

Amendment 2 makes `SalesRevenueGoodsNet` and `SalesRevenueServicesNet` each an own other part of
the other, and no other concept. A filing that reports `SalesRevenueGoodsNet` = 6,000 and
`OtherSalesRevenueNet` = 400, with no total, gets 6,000 as `Revenue`. The value is too low, and no
finding shows it. The same holds for a goods or services line next to `UtilityRevenue` or
`OilAndGasRevenue`: the goods line blocks the utility line, but the utility line does not block the
goods line.

### Decision

1. **The own other parts of the goods and services lines are their siblings, and the siblings of
   `SalesRevenueNet`, in the role `StatementOfIncome` of the trees of 2011 to 2017.** In 2017,
   `SalesRevenueNet` has 34 children in that role. The siblings of `SalesRevenueNet` are its
   siblings below `Revenues`. The two lines share one list, because a part never blocks itself.
2. **The rule that leaves siblings out is the rule of the utility and oil and gas parts.** Left
   out, because filers also report them outside revenue or as a subset of revenue:
   `RevenueFromRelatedParties`, `ShippingAndHandlingRevenue`,
   `PhaseInPlanAmountOfCapitalizedCostsRecovered`, `OtherIncome`, `OtherOperatingIncome`, and
   `RealizedInvestmentGainsLosses`. `SaleOfTrustAssetsToPayExpenses`, `NetInvestmentIncome`,
   `RevenuesExcludingInterestAndDividends`, `NoninterestIncome`, and
   `InterestIncomeExpenseAfterProvisionForLoanLoss` are other parts of all parts, so the list does
   not hold them.
3. **The concepts below `UtilityRevenue` and `OilAndGasRevenue` are own other parts of the goods
   and services lines.** The 10 concepts below `UtilityRevenue` and the 16 concepts below
   `OilAndGasRevenue` count, as for the utility and oil and gas parts. So a goods or services line
   and a utility or oil and gas line block each other.

The list holds 63 concepts, the two lines among them. Each concept has reference data in the 2026
release or in the table of removed elements.

### Options Considered

Measured on 2026-11-29 on `main` at `d323ded`, with each option in `mappings.rs`. Filing 1 is
the filing above. Filing 2 reports `SalesRevenueServicesNet` = 300 and
`ElectricDomesticRegulatedRevenue` = 2,400, with no total.

| Option | Filing 1 | Filing 2 | A1 to A4 lines that change |
| ------ | -------- | -------- | -------------------------- |
| **A. Siblings, siblings of `SalesRevenueNet`, and the concepts below the other new parts (chosen)** | open | open | 0 |
| B. The 32 siblings of the 2017 tree, without two (the first draft) | open | 300, `Synonym` | 0 |
| C. No change | 6,000, `Synonym` | 300, `Synonym` | 0 |

A1 to A4 pass unchanged for option A. Option B blocks a subset of what option A blocks, so it
changes no line either. No fixture 10-K reports a goods or services line next to a sibling in the
same period, so no fixture tells the options apart.

Option A wins because the goods and services lines then follow the rule of the utility and oil and
gas parts. A part of `Revenue` below `SalesRevenueNet` stands for `Revenue` only if the filing
reports no other line of `SalesRevenueNet`. Option B misses `FranchiseRevenue`, the siblings of
`SalesRevenueNet`, and the lines below the utility and oil and gas parts. Option C keeps the low
value.

### Consequences of the Amendment

- A1 to A4 do not change.
- The own other parts of the goods and services lines hold 63 concepts, against 1 before.
- A goods line next to a services line still gives no `Revenue` from the part rule. Each blocks
  the other.
- A filer that reports a sibling as a subset of a goods or services line gets no `Revenue` from
  the part rule. An example is `SubscriptionRevenue` in a note. No fixture 10-K shows the case.
  10 fixture 10-Ks report a goods or services line. One, Crown Castle `0001051470-14-000008`,
  reports `SalesRevenueServicesNet` next to `OperatingLeasesIncomeStatementLeaseRevenue` in 2011,
  2012, and 2013. The two lines add up to `SalesRevenueNet`, for example
  2,503.620 + 518.764 = 3,022.384 million USD in 2013, and the alias gives the value.
- Not covered: the siblings of `SalesRevenueNet` below `Revenues` in the industry roles of 2011 to
  2013, such as `StatementOfIncomeRealEstateExcludingREITs` and
  `StatementOfIncomeInsuranceBasedRevenue`. They hold `InterestIncomeOperating`,
  `InterestAndDividendIncomeOperating`, `FeesAndCommissions`, `PolicyChargesInsurance`, and
  `GainLossOnInvestmentsExcludingOtherThanTemporaryImpairments`. None blocks a goods or services
  line.
- Not covered: the release of 2009. Its files are not on `xbrl.fasb.org`.
- Not covered: a concept below a sibling that is no part, such as a concept below
  `RevenueMineralSales`.

### Sources of the Amendment

- The FASB releases of 2011 to 2017, for example
  ([us-gaap-2011-01-31.zip](https://xbrl.fasb.org/us-gaap/2011/us-gaap-2011-01-31.zip), accessed
  2026-11-29) and
  ([us-gaap-2017-01-31.zip](https://xbrl.fasb.org/us-gaap/2017/us-gaap-2017-01-31.zip), accessed
  2026-11-29): the arcs of the files `stm/*-cal-*.xml`. In the role `StatementOfIncome`,
  `FranchiseRevenue` is a child of `SalesRevenueNet` in 2011 and 2012 only.
- ([us-gaap-2009-01-31.zip](https://xbrl.fasb.org/us-gaap/2009/us-gaap-2009-01-31.zip), accessed
  2026-11-29): HTTP 404.
- `xbrl/tests/acceptance_roll_ups.rs`, `xbrl/tests/acceptance_open_roll_ups.rs`,
  `xbrl/tests/acceptance_balance_sheet_identity.rs`, and `xbrl/tests/acceptance_cash_identity.rs`
  at `d323ded`, run on 2026-11-29 with the local copy of `mappings.rs`.
- `xbrl/src/tests/fixtures/data/notes/<accession>/num.tsv.gz` at `d323ded`: the values without
  dimensions and without a co-registrant of the fixture 10-Ks, read on 2026-11-29.

## Amendment 5: The Cash of Banks

| Field | Value |
| ----- | ----- |
| Date | 2026-12-23 |
| Decided by | The project lead chose the two elements in [STA-844](https://linear.app/state-machine/issue/STA-844), accessed 2026-12-23 |

Decision 8 gives the balance sheet line `CashAndEquivalents` of a bank no value. A reader of the
balance sheet then sees no cash.

`CashAndDueFromBanks` is a part of `CashAndEquivalents`, and the sum of `CashAndDueFromBanks` and
`InterestBearingDepositsInBanks` is its line total
([ADR 0156](0156-blocking-lines-of-a-line-total.md)). `DueFromBanks` still gets no mapping. The other
decisions stay.

## Options Considered

Measured on 2026-11-27 on `main` at `e398432`. The fixture rows come from
`xbrl/src/tests/fixtures/data/`. A local copy of `mappings.rs` held the aliases and parts of
decisions 1, 3, and 4 as plain entries, and A1 ran against it. The copy was not committed.

### The Narrow Cash Concepts

| Option | A1 lines filled | 2018 break | Closed group before 2018 |
| ------ | --------------- | ---------- | ------------------------ |
| **A. Scope on the value (chosen)** | 33 (31 by alias, 2 derived) | Visible on each value | Checks and derives within one scope |
| B. `Synonym` | 33 | Not visible | Mixes scopes with no sign |
| C. No mapping | 0 | No values before 2018 | Derives nothing before 2018: the exchange rate effect has no value |
| D. A new standard concept for the narrow scope | 33 | Visible as a second series | `net-change-in-cash` needs two parents |

- A keeps the series whole and gives each value one meaning. A reader filters on the scope.
- B breaks the series in 2018 with no sign. `NetChangeInCash` of 2017 and of 2018 measure different
  balances.
- C leaves `NetChangeInCash` open for 31 of the 34 10-Ks before 2018. All 31 report
  `CashAndCashEquivalentsPeriodIncreaseDecrease`.
- D splits one line of the statement into two concepts, and the group changes its parent by era.

### Where the Scope Lives

| Option | Silver schema | Reader | Check of a group |
| ------ | ------------- | ------ | ---------------- |
| **A. A field and a column (chosen)** | One nullable column | Filters on `scope` | Compares one field |
| B. A separate rule ID per scope | No change | Must know which rule IDs carry the narrow scope | Needs a table from rule ID to scope |

### Cash at the End of the Period

| Option | Values after 2018 | Values before 2018 | Copies of another concept |
| ------ | ----------------- | ------------------ | ------------------------- |
| **A. New concept, ASU 2016-18 concepts only (chosen)** | 36 of 36 fixture 10-Ks of fiscal years 2018 and later | None | None |
| B. New concept, plus the balance sheet line with the scope before 2018 | 36 of 36 | Most | The value of `CashAndEquivalents` before 2018 |
| C. No concept | None | None | None |

- B copies `CashAndEquivalents` before 2018, and for a bank such as JPMorgan Chase 2013, the
  statement reconciles `CashAndDueFromBanks`, a third balance.
- C leaves the check of the change in cash with no balance with restricted cash.

### Bank Cash

In the 2026 tree, `CashAndCashEquivalentsAtCarryingValue` is `CashAndDueFromBanks` plus
`InterestBearingDepositsInBanks` plus `CashEquivalentsAtCarryingValue`. `CashAndDueFromBanks` is
`Cash` plus `DueFromBanks`.

| Option | Fixture 10-Ks that gain a value |
| ------ | ------------------------------- |
| **A. No new rule (chosen)** | 0 |
| B. `CashAndDueFromBanks` as a part of `CashAndEquivalents` | 0. Each of the 5 bank 10-Ks reports `InterestBearingDepositsInBanks` next to it, which blocks the part |
| C. `DueFromBanks` as a part | 0. It is a part of a part, and `Cash` or the deposits block it |

- The sum of the two bank lines fills the bank case, for example Regions Financial 2013:
  1,661 + 3,612 = 5,273 million USD, its `CashAndCashEquivalentsAtCarryingValue`. A sum along the
  calculation tree is no part rule.

### A Change in Cash From Two Balances

| Option | Gain | Cost |
| ------ | ---- | ---- |
| **A. Check only (chosen)** | A finding when the reported change and the balances disagree | No value for a filing with no change line |
| B. Derivation rule | A value for a filing with no change line | The check then compares the value with itself |

- Before 2018 the balance sheet line can differ from the cash of the statement: banks, and cash of
  discontinued operations. A derived value from the wrong balance has no check left to catch it.

## Consequences

- A1 changes 58 of its 68 open lines (measured with the local copy):
  - Decision 1: Coca-Cola 2013, Deckers 2013, and General Mills 2013 get `Revenue`.
  - Decision 3: 22 cash flow totals of 3M, AbbVie, Air Products, Deckers, Digital Realty,
    ExxonMobil, and KKR 2013, and of Air Products 2025.
  - Decision 4: `NetChangeInCash` for 31 10-Ks by alias, and for AbbVie 2013 and Deckers 2013 by
    `core/roll-up/net-change-in-cash@1`.
- Ten lines stay open: Air Products 2013 operating and investing cash flow (discontinued
  operations block the part), KKR 2013 revenue and change in cash, APA 2013 and 2025 revenue,
  Evergy 2013 revenue, and Regions Financial 2013, 2021, and 2025 revenue.
- The acceptance tests A3 and A4 still pass with the local copy.
- The three cash flow totals keep one meaning across 2018: the total of each activity. ASU 2016-18
  moved restricted cash transfers out of them, as ASU 2016-15 moved other lines in the same year.
  A value carries no scope for a change of the lines inside a total.
- `ExchangeRateEffect` before 2018 now has values, so `net-change-in-cash` derives in a filing
  before 2018 only within the narrow scope.
- A 10-K of 2018 restates the 2017 comparative with the full scope. Dedup takes the newest filing,
  so a period can mix values of two scopes. `MixedScopes` reports it.
- Silver gains one column and one finding kind. A row stored before the change has a null `scope`,
  which reads as the full scope. A rebuild from the as-is layer sets it.
- Not covered: `CashAndCashEquivalentsPeriodIncreaseDecreaseExcludingExchangeRateEffect`. No
  fixture 10-K reports it.

## Open Questions

- The 2026 tables cannot place the concepts of decisions 1 and 4, because the 2026 release removed
  them. The fixture rows support the placement: Amazon 2014, Baker Hughes 2013, and Intuitive
  Surgical 2013 report goods plus services equal to `SalesRevenueNet`. 3M 2013 reports
  5,817 − 856 − 5,246 − 17 = −302 million USD as
  `CashAndCashEquivalentsPeriodIncreaseDecrease`. The table of removed elements will confirm the
  placement in the earlier releases. A difference there reopens decisions 1 and 4.
- The other parts of `SalesRevenueGoodsNet` and `SalesRevenueServicesNet` are only each other. A
  filer that splits revenue into goods and a third line, such as `OtherSalesRevenueNet`, gets the
  goods line as `Revenue` with no finding. The table of removed elements will list the siblings of the
  two concepts. A sibling there joins the other parts.
- No fixture 10-K reports `EffectOfExchangeRateOnCashAndCashEquivalentsDiscontinuedOperations`. The
  table of removed elements will confirm its name.
- The sum of `CashAndDueFromBanks` and `InterestBearingDepositsInBanks` waits for a rule along the
  calculation tree.
- A second scope, such as cash of discontinued operations, adds a variant to `Scope` and reopens
  decision 6.

## Sources

- `xbrl/src/us_gaap/taxonomy.rs` at `e398432`: the 2026 calculation arcs, and the absence of the
  removed concepts.
- `xbrl/src/tests/fixtures/data/` at `e398432`: the Notes rows of the fixture 10-Ks.
- `xbrl/tests/acceptance_roll_ups.rs` at `e398432`: the 68 open lines of A1.
- [Linear document "Carry-Over of the MVP Decision Spike: Findings"](https://linear.app/state-machine/document/carry-over-of-the-mvp-decision-spike-findings-38a199f5009c),
  accessed 2026-11-27, "Inventory" items 13, 15, 18, and 19, and "Alternatives": the spike shares
  before 2018 and the three options.
- [STA-541 comment `d2a35b0a`](https://linear.app/state-machine/issue/STA-541#comment-d2a35b0a),
  accessed 2026-11-27: the split of the work with the design of the check against two balances and
  the ticket that adds the concept of decision 7.
- The owner chose the options of decisions 4, 5, and 7 in the session of 2026-11-27.

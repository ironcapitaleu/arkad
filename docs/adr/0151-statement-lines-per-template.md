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

## Amendment 1: Parts in Two Alias Lists

| Field | Value |
| ----- | ----- |
| Date | 2026-12-23 |
| Decided by | The agent of STA-951 |

The later concepts of `DebtChange` and `StockIssued` are parts of the first concept. **They stay in the
alias list and do not use the part rule.** That rule gives no value if the filing reports a sibling of
the part.

The agent of [STA-951](https://linear.app/state-machine/issue/STA-951) (accessed 2026-12-23) ran the
options on the 105 fixture filings of `xbrl`, without dimensions. A temporary test on commits
`a41ae5a` and `17569d2` listed the values. The repository does not hold the test.

| Concept | Option | Values from a part | Values lost |
| ------- | ------ | ------------------ | ----------- |
| `DebtChange` | Alias list (chosen) | 101 in 39 filings | 0 |
| `DebtChange` | Part rule with every sibling | 88 | 13 in 6 filings |
| `DebtChange` | Part rule without the two maturity siblings and without the lines of `DebtIssued` and `DebtRepaid` | 95 | 6 in 3 filings |
| `StockIssued` | Alias list (chosen) | 59 in 23 filings | 0 |
| `StockIssued` | Part rule with every sibling | 58 | 1 in 1 filing |

- **`DebtChange`.** Each part rule loses filed net flows.
  - 7 of the 13 values are of Apple. A note splits its commercial paper by maturity, with two
    siblings in the tree. The third option keeps these values.
  - The other 6 are two each of AES, AbbVie, and Evergy. Both part rules lose them. For example,
    AbbVie reports commercial paper of 499 million USD for 2025 next to other short-term debt repaid of
    2,798 million USD. The two are different debts, so the second does not make the first wrong.
- **`StockIssued`.** The count does not decide this one. The one loss is Dow for 2011: common stock of
  236 million USD next to treasury stock sold of 98 million USD. The list stays, because the
  measurement of this ADR used it. `ShareRepurchases` has the same shape and uses the part rule.
  No property of the filings makes the two differ.
- **Cost.** The value can leave out a sibling, and no finding shows it.
- **Limit.** The 105 filings are of 33 companies. If more than 5% of the filings of a larger sample
  that report `ProceedsFromIssuanceOfCommonStock` without the total also report a sibling, decide
  `StockIssued` again. The fixture filings give 1 of 23, or 4%.

**A later concept uses the part rule.** It uses an alias list with a part only if a count shows that the
part rule loses correct values, as for `DebtChange`.

## Amendment 2: Four Alias Lists of the Insurer

| Field | Value |
| ----- | ----- |
| Date | 2026-12-23 |
| Decided by | The agent of STA-948. The project lead fixed the alias lists on 2026-12-23 |

**The lists of `ReinsuranceRecoverables`, `PremiumsReceivable`, `PolicyholderDeposits`, and
`PolicyholderWithdrawals` stay alias lists.** In the first list, the second name is a part. In
`PremiumsReceivable`, it is wider than the first. In the two cash flow lists, it is a separate line.

The agent of [STA-948](https://linear.app/state-machine/issue/STA-948) (accessed 2026-12-23) counted
the filers of each concept at the end of 2024. The source is the frames API of the SEC, frame
`CY2024Q4I`, for example
([ReinsuranceRecoverables](https://data.sec.gov/api/xbrl/frames/us-gaap/ReinsuranceRecoverables/USD/CY2024Q4I.json),
accessed 2026-12-23).

| Concept | Filers with the first name | Filers with only the second name |
| ------- | -------------------------- | -------------------------------- |
| `ReinsuranceRecoverables`, then `ReinsuranceRecoverablesOnPaidAndUnpaidLosses` | 70 | 28 |
| `PremiumsReceivableAtCarryingValue`, then `PremiumsAndOtherReceivablesNet` | 69 | 25 |

- **`ReinsuranceRecoverables`.** The calculation tree makes the total the sum of the part and
  `PrepaidReinsurancePremiums`. 14 filers report the total and the part, and for none of them is the
  total that sum. For 7 of the 14, the total equals the part, and all 7 also report prepaid premiums
  above zero. So the total of these filers leaves out the prepaid premiums, and the part is the
  correct value. The other 7 report a total that differs from the part and from the sum. 22 of the
  28 filers with only the part also report the prepaid premiums. The part rule would drop their
  values, which is the case that Amendment 1 allows.
- **`PremiumsReceivable`.** Without the second name, the 25 filers get no value. The name gets no
  `Scope`, because gold drops each scope that it does not list, so a new scope would hide the value.
  This reason holds for no other wider concept: the project lead fixed this list.
- **`PolicyholderDeposits` and `PolicyholderWithdrawals`.** For the year 2024 (frame `CY2024`), 17 and
  18 filers report only the second name, and 2 and 1 filers report both. For both concepts, the two
  amounts of CIK 318673 are equal, so a sum would count them twice. For CIK 850141,
  `PolicyholderDeposits` leaves out 796 million USD.
- **Cost.** `ReinsuranceRecoverables` and the two cash flow concepts can be too low, and
  `PremiumsReceivable` can be too high. No finding shows it.
- **Limit.** The count holds one date. It does not say which of the 28 filers have a larger total.

## Amendment 3: Two Wider Names of the Insurer

| Field | Value |
| ----- | ----- |
| Date | 2026-12-23 |
| Decided by | The agent of STA-986. The project lead fixed both lists on 2026-12-23 |

**`PolicyholderFunds` keeps a wider second name in its alias list, and `FuturePolicyBenefits` keeps a
wider name as its part.** The agent of [STA-986](https://linear.app/state-machine/issue/STA-986)
(accessed 2026-12-23) counted the filers in the frame `CY2024Q4I` of the SEC, for example
([PolicyholderFunds](https://data.sec.gov/api/xbrl/frames/us-gaap/PolicyholderFunds/USD/CY2024Q4I.json),
accessed 2026-12-23).

- **`PolicyholderFunds`.** The first name is `PolicyholderContractDeposits`, and 25 filers report it.
  21 filers report only the second name, the element `PolicyholderFunds`. Without it, they get no
  value. 15 filers report both, and the two are equal for 9.
- **`FuturePolicyBenefits`.** 12 filers report one line for the future policy benefits and the unpaid
  claims, and no line for the benefits alone. 6 of the 12 also report the unpaid claims, so the
  combined line would count the claims twice. They get no value. The other 6 get the combined line,
  unless they report the claims with a member.
- **No subtraction.** The combined line less the claims is no option. In the calculation tree, the line
  also holds guaranteed interest contracts and reinsurance payables, so the rest can be too high.
- **No `Scope`.** Gold drops each scope that it does not list, so a new scope would hide these values.
  This amendment extends the reason of Amendment 2 to these two concepts.
- **Cost.** Both concepts can be too high. The confidence is `Synonym`, and no finding shows the
  difference.
- **Limit of the count.** The count holds one date and only facts without dimensions. The reasons hold
  for no other wider concept.
- **Limit across filings.** The part rule reads one filing, and the newest filing gives the value of a
  date. If a later filing reports only the combined line for an old date, two errors can occur:
  - An older filing reports the claims too. `FuturePolicyBenefits` takes the combined line, and
    `UnpaidClaims` keeps the claims. The two values count the claims twice. 14 filers have such a date.
  - An older filing reports the benefits alone. The combined line replaces them and sets `restated`.
    12 filers have such a date.
- **Count across filings.** The frames for the quarter ends of 2019 to 2025 hold 48 filers of the
  combined line. The concept data of each filer gives all its dates, and 18 filers have at least one of
  the two errors, for example ([Prudential Financial](https://data.sec.gov/api/xbrl/companyconcept/CIK0001137774/us-gaap/LiabilityForFuturePolicyBenefitsAndUnpaidClaimsAndClaimsAdjustmentExpense.json),
  accessed 2026-12-23).
- **Fix.** A fix changes the rule across filings, so
  [STA-990](https://linear.app/state-machine/issue/STA-990) (accessed 2026-12-23) holds it. The error
  needs the candidates of both filings. New filings have them, and an older filing gets them only from
  a full replay. If the replay runs after the fix, it writes the correct values. If it runs before, the
  18 filers get the errors until the series are written again. If the fix adds a rule kind, that needs
  a second full replay. The project lead decides when the replay runs.
- **Not a narrow part.** A narrow part gives way only to a higher total
  ([ADR 0161](0161-a-weaker-value-gives-way-to-a-filed-total.md)). The combined line is higher than the
  benefits, so the mark has no effect.

## Amendment 4: The Combined Line of the Insurer Gets a Scope

| Field | Value |
| ----- | ----- |
| Date | 2026-12-23 |
| Decided by | The agent of [STA-990](https://linear.app/state-machine/issue/STA-990) (accessed 2026-12-23) |

**The combined line of the future policy benefits and the unpaid claims has the scope
`IncludesUnpaidClaims`, and it gives way to a better value of any filing.** This replaces two points of
Amendment 3 for this line: "No `Scope`" and "Limit across filings".

1. **The benefits alone win.** A value with a scope never replaces a filed total
   ([ADR 0161](0161-a-weaker-value-gives-way-to-a-filed-total.md)), so the line needs no new rule for this.
2. **The claims remove the line.** If `UnpaidClaims` has a value other than zero at the same date, from an
   older or a newer filing, `FuturePolicyBenefits` gets no value. The part rule is stricter inside one filing:
   claims with a member or with a conflict also block the line.
3. **Gold keeps the value.** Gold accepts the scope `IncludesUnpaidClaims`, so no value leaves the
   products because of its scope. Gold has no column for the scope, so a reader of gold cannot tell
   that the value also holds the claims.

The effect, from the concept data of the 48 filers of Amendment 3. The count holds 1,735 dates with a
value of `FuturePolicyBenefits`, and only facts without dimensions:

| Case at one date | Dates | Filers |
| ---------------- | ----- | ------ |
| The newest filing gives the combined line | 764 | |
| The benefits alone replace the line, with another value | 16 | 7 |
| The benefits alone replace the line, with the same value | 9 | 5 |
| The claims remove the line | 74 | 16 |

- 22 filers have at least one of the last three cases. Amendment 3 counts 18 filers with an error. No one
  compared the two counts filer by filer.
- In 41 of the 74 dates, only a filing after the combined line reports the claims.
- Example: at the end of 2021, Prudential Financial keeps 287.6 billion USD of benefits. The combined line
  of the 10-K for 2023 is 324.9.

Options:

| Option | Benefits alone win | No double count | Second replay |
| ------ | ------------------ | --------------- | ------------- |
| **A (chosen): scope** | Yes, by the rule of ADR 0161 | With one new check | No, if it merges before the replay |
| B: new rule kind | With a new comparison | With one new check | No, if it merges before the replay |
| C: the series step reads the concept name in `inputs` | With a new comparison | With one new check | No |
| D: keep the line, and remove the claims | No | Yes | No |

- A also tells a reader of silver that the value is wider. B hides this in the rule. C puts a name of one
  taxonomy into `core`.
- D loses the claims, which filers report as an exact line.

Consequences:

- 74 dates get no value, although a filing reports one line. A sum of two lines that overlap is worse.
- If a removed date lies between two dates with a value, the check over time can report a `Gap`.
- In 8 of the 74 dates, the claims are higher than the combined line. The part rule has the same limit.
- If an older filing gives the line and a newer one the benefits alone, the newer value still sets
  `restated`. 34 dates of 7 filers have this case, and no restatement caused it.
- The stored candidates need a full replay, because the scope is new. `TRANSFORM_VERSION` goes to 29.

## Amendment 5: Two Lines for the Other Businesses of an Insurer

| Field | Value |
| ----- | ----- |
| Date | 2026-12-25 |
| Decided by | The agent of [STA-1020](https://linear.app/state-machine/issue/STA-1020) (accessed 2026-12-25). The project owner approved the four revenue lines of Berkshire Hathaway: premiums, revenue from customers, lease income, and other revenue |

### Reason

Berkshire Hathaway earns most of its revenue outside insurance. For 2025, "Other revenue" held all of its
371,444 million USD of revenue, less the premiums. Its lines for sales, freight, energy, and investment income
are extension concepts, so no alias list can name them for other companies.

### Decision

The group `insurer-revenue` gets two standard concepts:

1. **`CustomerRevenue`** is the revenue from contracts with customers. Its two aliases are also parts of `Revenue`.
2. **`LeaseIncome`** is the income of a lessor. Its part `OperatingLeaseLeaseIncome` counts only if the filing
   reports no net investment income, because MetLife and others hold their rent in it.
   The total `LeaseIncome` always counts. One insurer of the count below reports it next to a net investment
   income: Markel, with 232 million USD for 2025. Its segments with the rent have no investment income.
3. **`OperatingLeaseLeaseIncome` is a narrow part**, by the rules of
   [ADR 0161](0161-a-weaker-value-gives-way-to-a-filed-total.md). In the same archives, companies of all
   industries report it next to the total in 73 periods. The two values differ in 57 of them.
4. **A segment gets `OperatingLeaseLeaseIncome` only if the part is the whole for the company.** The 57 periods
   show that the part is often not the whole. Amendment 2 of
   [ADR 0116](0116-segment-revenue-from-a-part-needs-the-whole.md) extends its check to this part.

| Option | Lines of Berkshire Hathaway for 2025 | Helps other insurers |
| ------ | ------------------------------------ | -------------------- |
| **A (chosen): two concepts of US GAAP** | 247,244 and 10,034 million USD | 22 more filings get a customer revenue |
| B: a list of the extension concepts of one company | Seven lines | No, and it breaks if the company renames one |
| C: no new line | None | No |

The counts are from the 137 insurer filings (SIC 6300 to 6399) of the Notes archives `2026_02`, `2026_03`, and
`2026_10`, read on 2026-12-25. 133 of them report `Revenues`.

### Consequence

- The railroad, the energy business, and the retailers of Berkshire Hathaway stay inside one line.
- Its investment income stays in "Other revenue", because it has only an extension concept.
- Every filing resolves the two concepts, so silver also holds them for companies of other templates. No layout
  of another template shows them.
- The line sum of [ADR 0171](0171-line-sum-fills-a-line-of-revenue.md) can now give both lines. For lease income, it reads only the element `LeaseIncome`.
- The transform version rises to 34, so the next run reads every company again.
- In 3 of the 23 filings, the lines are now more than `Revenue`, because the filing also tags premiums or
  other income as revenue from customers: Porch Group by 66 %, Hartford by 1.3 %, and Kingsway by 1.2 %. No
  check names them, because the negative other check reads no group of a template.

## Amendment 6: The Investment Income of Berkshire Hathaway Has a Line

Date: 2026-12-25. Decided by the project owner ([STA-1020](https://linear.app/state-machine/issue/STA-1020),
accessed 2026-12-25).

Amendment 5 left the investment income of Berkshire Hathaway in "Other revenue", and rejected a list of its seven
extension concepts. [ADR 0174](0174-an-approved-extension-concept-of-one-company.md) approves one of the seven, the
investment income. The other six stay without a line of their own, because `CustomerRevenue` holds most of their
revenue.

## Amendment 7: The Amortization of Policy Acquisition Costs Has a Second Element

Date: 2026-12-25. Decided by the agent of the session. The project lead asked for the missing cost lines of Voya
Retirement Insurance and Annuity. There is no ticket.

`PolicyAcquisitionCostAmortization` gets a second standard element of US GAAP, and it comes first:

1. `DeferredPolicyAcquisitionCostsAndPresentValueOfFutureProfitsAmortization1`, the **wide element**. It also holds the
   amortization of the value of acquired insurance contracts.
2. `DeferredPolicyAcquisitionCostAmortizationExpense`, the **narrow element**.

The counts are from the Notes archives `2020q1`, `2024q1`, `2025q1`, `2026_02`, and `2026_03` of the SEC, read on
2026-12-25 and 2026-12-26. They hold the values of the company for the fiscal year, without dimensions:

| Fiscal year | Filings with at least one element | Only the wide element | Both elements | Both, with different amounts |
| ----------- | --------------------------------- | --------------------- | ------------- | --------------------------- |
| 2019 | 107 | 4 | 12 | 7 |
| 2023 | 91 | 7 | 6 | 4 |
| 2024 | 98 | 8 | 6 | 3 |
| 2025 | 89 | 8 | 6 | 3 |

- **Why the wide element comes first.** In the 17 filings with different amounts, 8 show the wide element on the income
  statement, and none shows the narrow one. For 2023, American International Group and MetLife
  file the narrow element with a negative sign.
- **The other 9 filings.** Their income statements show neither element. Eight are from MetLife and Metropolitan Life. The
  notes of both label the wide element as charged to other expenses.
- **Fourth quarters.** The nine months are from the archives `2019q4`, `2023q4`, and `2024q4`. With this order, 1 company
  of 2019 mixes the two elements with two different amounts. No company of 2023 or 2024 does. With the other order, 5
  companies of 2019 and 1 of 2023 do. This amendment does not count the nine months of 2025.
- **Consequence.** The wide element also blocks the parts of `CostOfRevenue` and `DepreciationAmortization`, as the narrow
  element does. So `Depreciation` alone does not stand for the whole line if the insurer reports a wide element above or
  below zero.
- **Consequence.** The transform version rises to 41, so the next run reads every company again.
- **Consequence.** Athene, Brighthouse Financial, Corebridge, SiriusPoint, and Voya Financial also get the line.
- **Consequence.** A company that reports only the narrow element gets the confidence `Synonym` in place of `Exact`.
- **Not covered.** Voya Retirement files its interest and benefits under an extension concept. They stay in the other
  line.

## Amendment 8: Real Estate and Broker-Dealers Share Lines and Sum Their Statements

Date: 2027-01-02. Decided by the agent of
[STA-880](https://linear.app/state-machine/issue/STA-880), accessed 2027-01-02. Reason: decision 1 sets a
target of 25%, and real estate misses it for three of four totals. Also, a broker-dealer shares three lines of the
bank: net interest income, compensation, and occupancy. A concept can be a child of only one group.

1. **A template can share a line.** `Template::shared_members` names a group of the template, a concept of another
   group, and a weight. The placement of the concept does not change. Other templates can use it too.
2. **Eight concepts are statement sums.** These are debt, property costs, depreciation, impairment, gains, and three
   investing flows. Each adds the listed elements that one role of the calculation linkbase places below the
   root. This is the role where the most elements with a value lie below the root.
3. **A breakdown leaves out an overlapping line.** A line below another line in any role goes, unless the role of
   decision 2 adds both side by side. A line outside the sum of the total, in the role of decision 2, goes only if the
   lines are more than the total.
   **A step leaves out a line that its start already holds.** The line lies below an element of the start, in any
   role, with the sign of the step. The value stays in silver. The rule reads one filing. [STA-1234](https://linear.app/state-machine/issue/STA-1234),
   accessed 2027-01-02, designs how its result reaches gold and a reader.
4. **The income statement of real estate leads from `Revenue` to `NetIncome`.** That of a broker-dealer leads from
   `NetRevenue` to `PretaxIncome`.
5. **Each metric of a broker-dealer that reads revenue reads `NetRevenue`.** These are its margins, its revenue growth, its
   TTM revenue, and its research and development share. Its gross and operating margins are `null`. `Revenue` of StoneX
   holds 132,378 million USD, mostly sales of commodities, so its pretax margin is 0.3% in place of 19.9%.
6. **`NetRevenue` stays as filed.** No rule subtracts the interest expense from a `Revenues`.
7. **`NetRevenue` also sets the periods and the currency of a broker-dealer.** Its company file holds no `Revenue`, no
   `CostOfRevenue`, no `GrossProfit`, and no `OperatingIncome`. Its segments keep `Revenue`, because silver resolves
   the revenue of a segment to it.

Real estate gets lines for its property, joint ventures, and debt, its rent and property costs, and its purchases,
improvements, and sales of property. A broker-dealer gets lines for its balances with customers and brokers, its
traded instruments, its debt, and its costs. Measured on 2027-01-02 on the latest 10-Ks of 210 real estate companies and 10
broker-dealers, in the SEC Notes files of November 2025 to October 2026:

| Template | `Assets` | `Liabilities` | `InvestingCashFlow` | `FinancingCashFlow` |
| -------- | -------- | ------------- | ------------------- | ------------------- |
| `real_estate` | 94%, then 7% | 100%, then 11% | 100%, then 8% | 8%, then 8% |
| `broker_dealer` | 84%, then 14% | 100%, then 6% | 26%, then 26% | 34%, then 17% |

How a template gets a line of another group:

| Option | Code | Values |
| ------ | ---- | ------ |
| **A (chosen): a list of shared lines** | One more list per template | One value per concept |
| B: a second concept with the same elements | No new mechanism | Silver holds the same amount twice |
| C: more than one placement per concept | Changes the public trait `Placed` and each implementor | One value per concept |

How debt gets its value:

| Option | Reason |
| ------ | ------ |
| **A (chosen): the listed elements below `Liabilities` in the linkbase** | The sum is at most `Liabilities` in 187 of 187 10-Ks |
| B: the sum of all reported elements | A note repeats a part of the balance sheet, such as the secured debt, so the amount counts twice |
| C: one filed total | Only 55 of 210 10-Ks place `LongTermDebt` or a combined total below `Liabilities` |

Which roles of the linkbase count for a statement sum:

| Option | Result |
| ------ | ------ |
| **A (chosen): the role with the most elements with a value below the root** | No sum mixes a note into the statement |
| B: all roles together | Counts amounts twice. The debt of Bluerock Homes is 856.8 million USD in place of 428.4, above its `Liabilities` |

37 of the 220 10-Ks have more than one role with `Assets` as a sum.

Two lists hold a part and its total as aliases, by the count that Amendment 1 asks for:

- **Real estate.** The part rule loses 25 of the 155 values that have only `RealEstateInvestmentPropertyNet`, because the
  filing also reports joint ventures. These have their own line, so the part is the correct value. With the total first, 188
  companies have at most 25% of `Assets` in the other line, not 190.
- **Net revenue.** The part rule loses the revenue of MarketAxess of 846.3 million USD, because a realized gain is a
  sibling. The value is correct: less the operating expenses of 504.4, it gives the filed operating income of 341.8.

Joint ventures and segregated cash use the part rule, which loses no value there.

Which revenue the metrics of a broker-dealer read:

| Option | Result |
| ------ | ------ |
| **A (chosen): `NetRevenue` for each metric** | A margin times the TTM revenue gives the income, and the page shows the line |
| B: `NetRevenue` for the margins, `Revenue` for the rest | The same row has two bases. Revenue of StoneX grows 32.5%, and its net revenue 16.2% |
| C: `Revenue` for each metric | The sales of commodities hide the margin of StoneX |

What the company file of a broker-dealer holds:

| Option | Result |
| ------ | ------ |
| **A (chosen): no `Revenue`, `CostOfRevenue`, `GrossProfit`, or `OperatingIncome`** | One revenue, the base of each margin. The file loses the operating income that 4 of 10 report. Three of the four also have a pretax income |
| B: every line with a value | A reader who divides by `Revenue` gets a pretax margin of 0.3% for StoneX, next to the published 19.9% |
| C: as A, with `CostOfRevenue` | `NetRevenue` of StoneX is already after the cost of 128,251 million USD, so a reader can subtract it twice |

What `NetRevenue` is without a `RevenuesNetOfInterestExpense`, for 6 of 10 broker-dealers:

| Option | Result |
| ------ | ------ |
| **A (chosen): the filed revenue** | LPL, Oppenheimer, and Virtu have a revenue before interest expense, so their ratios are too low |
| B: less the interest expense | Cohen & Company already files `Revenues` after 35.2 million USD of it, so the amount counts twice. Virtu files most of its interest under an element of its own |

Which lines a breakdown of `Assets` leaves out, for real estate and the broker-dealer:

| Option | Real estate above `Assets` | Real estate at most 25% | Broker-dealer median |
| ------ | -------------------------- | ----------------------- | -------------------- |
| No rule | 7 of 210 | 190 of 210 | 14% |
| A nested line | 6 | 190 | 14% |
| **Chosen: also a line of a note, if the lines are more than the total** | 0 | 190 | 14% |
| Each line outside the sum of the total | 0 | 183 | 26% |

When a nested line stays. The 13 nested lines of real estate and the one of a broker-dealer go under each option. Victory
Capital, an asset manager, shows the difference. A note puts its cash of 163.7 million USD below other receivables of 4.8,
and its balance sheet adds both:

| Option | Result |
| ------ | ------ |
| A: never | The cash of Victory Capital goes, and the other line holds it |
| B: if it is larger than the line that holds it | The cash stays. A cash of 4 million in the same note goes, although the balance sheet adds it too |
| **C (chosen): if the balance sheet adds both lines side by side** | The cash stays, at every amount |

Which roles count for a line inside a start:

| Option | Result |
| ------ | ------ |
| A: only the role with the most elements below the start | A note with many kinds of revenue can win over the income statement, and the cost counts twice |
| **B (chosen): any role, with the sign as the proof** | The same one line in 10 broker-dealers, and none in 210 real estate companies |

What a step does with a cost that its start already subtracts, such as the clearing fees of StoneX of 382.2 million USD:

| Option | Result |
| ------ | ------ |
| **A (chosen): leave the line out, by the linkbase** | The other line of StoneX is −480.6. The rule changes one of 10 broker-dealers and none of 210 real estate companies |
| B: keep the line | The step subtracts the fees twice. The other line is −98.4 and hides 382.2 of other costs |
| C: add the cost to `NetRevenue` | The net revenue is no longer the filed total |
| D: an exception for StoneX | The next filer with such a net revenue has the same error |

Where the income statement of real estate ends:

| Option | 10-Ks with the end of the step |
| ------ | ------------------------------ |
| **A (chosen): `NetIncome`** | 206 of 210 |
| B: `PretaxIncome` | 101 of 210 |

Assumption: a filer adds its debt lines up to `Liabilities` in the linkbase. A `Borrowings` above `Liabilities`, or a
real estate company with debt on its balance sheet and no value, makes this false for that filer.

A script measured the values. It approximates the crate, so the build can differ by some points. The repository does not
hold the script.

Consequences:

- Silver gets new concepts, so `TRANSFORM_VERSION` rises, and the history needs a full replay.
- Gold has no linkbase, so it cannot know which lines a breakdown or a step leaves out. `layouts.json` shows each group
  of a template as soon as the crate lists it in `own_groups()`. So STA-1126 and STA-1127 can add the concepts and the
  rule, but not the groups of real estate and of the broker-dealer, before STA-1234 is built.
- The measurements of decision 3 read one 10-K per company. The Notes reader keeps only some groups of `cal.tsv`, so it can
  drop a role that the rule needs. STA-1234 decides both points.
- A statement sum gives no value for a segment, and none for a filing without a linkbase.
- Lines that a filer tags with its own elements stay in the other line. LPL's pay of its advisors is the
  largest case. To name it, the lead has to approve an element of the filer.

## Amendment 9: Lenders and Funds Get a Start of Their Own

Date: 2027-01-02. Decided by the agent of [STA-1120](https://linear.app/state-machine/issue/STA-1120), accessed
2027-01-02. Reason: the templates `lender` and `investment_fund` of ADR 0142, Amendment 4, need lines, and `Revenue` has no fixed
meaning in many of these filings.

1. The step of a lender leads from `NetInterestIncome` to `PretaxIncome`. The step of an investment fund leads from
   `NetInvestmentIncome` to `NetIncome`. Their layouts have no row for `Revenue`.
2. A lender without net interest income that reports `Revenues` gets the template `finance_company`. Its step leads from
   `Revenue` to `PretaxIncome`, and `InterestExpense` is a term of it. It has the balance sheet and the cash flow of a lender.
3. Business development companies and commodity trusts share the template `investment_fund`.
4. Lenders and funds use the statement sum `Borrowings` of Amendment 8. Nine elements join its list. `RepurchaseAgreements` and the loans
   made and collected of a lender are statement sums too. A broker-dealer also uses the first one, and no value changes there.
5. One rule for overlapping lines serves every template, in place of decision 3 of Amendment 8. It has four tests, in this order:
   1. A step leaves out a line that its start holds.
   2. A step leaves out a line that holds an element or a detail of its start. It also leaves out a line that the statement role does not have, if
      this line holds a line of the statement.
   3. A step and a breakdown leave out a line that another line of the group holds.
   4. If the lines of a breakdown are still more than the total by over 0.5%, it leaves out each line of a note.

   If the statement role has a line, only this role decides whether the line goes in the first three tests. For any other line, each role counts. Amendment 8 protects a
   line of the statement only in a breakdown. Here the protection covers a step too, so a note alone does not remove a cost of the statement. Breakdowns of `Assets` and
   `Liabilities` and the steps of the three templates use the rule.

A lender gets lines for its net interest income, provision, and noninterest income and expense. It also gets lines for its loans, securities,
servicing rights, leased equipment, debt, and repurchase agreements. A finance company gets lines for its interest, provision, and
depreciation of leased equipment. A fund gets lines for its investment income, expenses, fees, gains, investments, debt, and
payables, and for its net asset value per share.

The counts are from the latest 10-Ks of 113 active lenders and 296 active funds, in the SEC Financial Statement and Notes files of
November 2025 to October 2026, read on 2027-01-01 and 2027-01-02. The 113 include the finance companies. The median other share:

| Template | `Assets` | `Liabilities` | `InvestingCashFlow` | `FinancingCashFlow` |
| -------- | -------- | ------------- | ------------------- | ------------------- |
| `lender` and `finance_company` | 98%, then 16% | 100%, then 23% | 97%, then 18% | 21%, then 21% |
| `investment_fund` | 99%, then 2% | 100%, then 7% | 4 filings only | 1%, then 1% |

Where the income statement starts:

| Option | Result |
| ------ | ------ |
| **Net interest income or net investment income (chosen)** | 78 lenders and 220 funds have the start |
| `Revenue` for all | 48 lenders and 12 funds file `Revenues`. In none of the 14 lenders that also file `InterestIncomeExpenseNet` do the two agree. 22 of the 48 also report a gross interest income, and in 2 of these, `Revenues` equals it |

The 35 lenders without net interest income:

| Option | Result |
| ------ | ------ |
| **A (chosen): a template `finance_company`** | 28 of 35 get it. 27 of them have a period of a year, and 23 of these a pretax income. The other share of `Assets` is 10%. Silver, gold, and the site need no new mechanism, because each reads a layout by the name of the template |
| B: they stay `industrial` | 8 of these 27 have both an operating and a pretax income, so only these get a step that explains it. The other share of `Assets` is 95%, and no company is at 25% or less. Loans and debt have no line |
| C: a second start inside `lender`, chosen per period | The layout of one company can change between two periods. `layouts.json` needs a new field for a second start, and each reader a rule for it |
| D: they stay `lender` without a start | The balance sheet is right, but the income statement has single lines and no other line |

How debt gets its value, before decision 5. Each cell holds the median other share of `Liabilities`, the filings with at most 25%, and the filings with lines above
`Liabilities`:

| Option | Lenders | Funds |
| ------ | ------- | ----- |
| **The statement sum with nine more elements (chosen)** | 23%, 58 of 113, 0 | 7%, 161 of 273, 6 |
| The statement sum of Amendment 8 as it is | 60%, 43 of 113, 0 | 7%, 161 of 273, 6 |
| One filed total, else its parts | 16%, 63 of 113, 5 | 8%, 155 of 273, 6 |
| Each debt line next to `LongTermDebt` | 17%, and 23 lenders above `Liabilities` | Not measured |

The third option has the lower share for lenders, but it reads totals from notes. So its lines are above `Liabilities` in 5 filings, and it needs a second
concept next to `Borrowings`. The chosen sum is at most `Liabilities` in each of the 88 lenders and 155 funds that have one. The nine elements
keep the count of real estate at 187 of 187 and that of broker-dealers at 9 of 9.

What decision 5 changes in a breakdown:

| Option | Lenders above `Assets` | Funds above `Assets` | Funds above `Liabilities` | Funds with at most 25% of `Liabilities` |
| ------ | ---------------------- | -------------------- | ------------------------- | --------------------------------------- |
| No rule | 4 of 113 | 2 of 296 | 6 of 273 | 161 |
| **Leave out overlapping lines (chosen)** | 0 | 0 | 0 | 160 |

What decision 5 changes in a step, for the 78 lenders, 27 finance companies, and 220 funds with a start:

| Option | Result |
| ------ | ------ |
| A: only the rule of Amendment 8 for a line below the start | It changes 1 finance company and 5 funds. The operating expenses of Consumer Portfolio Services hold interest of 232.0 million USD that the start already subtracts, so it counts twice. The gains of Barings BDC hold the net investment income of 121.6 million USD again |
| **B (chosen): also a line that holds an element or a detail of the start or a line of the statement, and a line inside another line** | It changes 4 more lenders and 4 more funds. The amount that nothing else holds lands in the other line |
| C: as B, but each role counts for every line | It also takes the operating expenses of Beneficient and of PennyMac Mortgage. Those of PennyMac Mortgage are 213.6 million USD. A note places interest of 870.4 million USD below them, but the income statement does not |
| D: as B, but a line that goes still takes the lines inside it with it | The tax of three Barings funds goes too. Then no other line of the step holds it, and the other line is wrong by up to 3.8 million USD |
| E: as B, but a note decides unless the statement role adds the two amounts side by side | It changes the same filings, and also takes the operating expenses of Beneficient, which hold interest of 18.8 million USD in a note. But in made-up linkbases, a note alone removes a correct line of the statement |
| F: subtract the amount from the line | The line no longer shows the filed value |

How a list with a part and its total works, by the count that Amendment 1 asks for:

| Concept | Part | Correct values that the part rule loses | Choice |
| ------- | ---- | ---------------------------------------- | ------ |
| Servicing rights | `ServicingAssetAtFairValueAmount` | 2 of 22. Redwood Trust gets no value, and loanDepot a rounded one from a note | Alias list |
| Gains on sales of loans | `GainLossOnSaleOfMortgageLoans` | 0 | Part rule |
| Investment income of a fund | `InvestmentIncomeInterest` | 0. It drops 3 values, and each leaves out the dividends of the fund | Part rule |
| Realized gains of a fund | `DebtAndEquitySecuritiesRealizedGainLoss` | 0 | Part rule |

One template or two for funds:

| Option | Result |
| ------ | ------ |
| **One template (chosen)** | The 101 commodity funds fill the same main lines. Most of their rows for borrowings stay empty |
| Two templates | A second layout that differs only in rows left out |

A script measured the values. It approximates the crate, so the build can differ by some points. The repository does not
hold the script.

- **Assumption.** A lender reports either net interest income or gross revenue, and keeps to it. 4 of 113 companies have filings of both
  kinds within one year. If more than 10% do, the template changes too often, and the choice needs a new look.
- **Consequence.** `Template` gets a twelfth value, and two rules join those of ADR 0142 (its Amendment 5). Both enums of `template` in the contract of gold get the
  value too. A reader takes the layout from `layouts.json`, so it needs no new code to draw it.
- **Consequence.** `statement_layout` must accept a step that starts below `Revenue`. STA-1130 also changes it to join two steps with the same
  parent and start, `operating-cash-flow` and `fund-operating-cash-flow`.
- **Consequence.** A group has no statement role if its parent has no filed value, or if the linkbase places nothing below it. Then a note alone can remove a correct line. This holds for the steps of 31 of 105 lenders and finance companies, and of 23 of 220 funds.
- **Consequence.** In 8 of the 113 lenders and finance companies and in 17 of the 296 funds, decision 5 leaves out a line with an amount. `layouts.json` shows each
  group of a template as soon as the crate lists it in `own_groups()`, and it cannot show this. So STA-1129 and STA-1130 can add the concepts and the rule, but not the groups of
  the three templates, before [STA-1234](https://linear.app/state-machine/issue/STA-1234), accessed 2027-01-02, is built.
- **Consequence.** The measurements of decision 5 read one 10-K per company, as in Amendment 8.
- **Consequence.** On 2027-01-02, a script ran the four tests on 200,000 made-up linkbases with up to four lines, and on 665 10-Ks. These are the 629 of the four templates
  and 36 of asset managers. A note alone never removed a line of the statement, and the order of roles and lines never changed the result. Of the overlaps that
  the linkbase shows, eight layouts stay open. In six of them, an amount can count twice. In the other two, a line can go without a line that holds it. The 10-Ks show four of the first six, and none of the
  other two. An overlap that no role shows stays too, unless the fourth test finds an excess. No count covers it.
- **Consequence.** A line of the statement stays, also if only a note shows its overlap. In Beneficient, 18.8 million USD count twice.
- **Consequence.** In a breakdown, a line of a note stays if it holds a line of the statement. To leave it out takes a line of 181.1 million USD from the assets of
  Victory Capital, an asset manager, to avoid that 4.8 count twice. In the 665 10-Ks, no other breakdown has such a pair.
- **Consequence.** The rule gives real estate and the broker-dealer the results of Amendment 8: 19 of 210 and 2 of 10 10-Ks lose a line. The other line
  of StoneX stays at −480.6 million USD. These are counted on 2027-01-02 in the 10-Ks of Amendment 8.
- **Consequence.** The screener still reads `Revenue` as a fact, so its value for a lender can be gross or net. Lenders and funds get no
  margin over `Revenue`. Their company files keep the line, because the periods and the currency read it.
- **Consequence.** The step of a finance company is no identity. Its other line has a median of 39% of `Revenue`.

## Amendment 10: Lines of the Utility, Oil and Gas, and Health Plan Templates

| Field | Value |
| ----- | ----- |
| Date | 2027-01-02 |
| Decided by | The agent of [STA-1121](https://linear.app/state-machine/issue/STA-1121) (accessed 2027-01-02). The project owner decided the name rule for fuel on 2027-01-02 |

### Reason

[ADR 0142](0142-industry-template-per-filing.md), Amendment 4, adds the three templates. Before their lines, the median
other share of `Assets` is 23% for utilities, 53% for oil and gas companies, and 40% for health plans. For `Liabilities`,
it is 35%, 57%, and 66%.

### Decision

1. **The statement starts from one total of costs.** The new concept `TotalCosts` leads from `Revenue` to
   `OperatingIncome` in an open step. The step replaces the gross profit and the operating expenses in the layout.
2. **The cost lines, the property, and the debt are statement sums of Amendment 8.** The lines of other groups are its shared lines.
   Only the fuel of a utility has a second mechanism.
3. **`Borrowings` keeps one meaning: all debt.** `CurrentBorrowings` and `NoncurrentBorrowings` split it at `LiabilitiesCurrent`, because
   these templates keep their current subtotals. `Borrowings` gets the second root `LiabilitiesAndStockholdersEquity`, for a
   filing that gives no sum below `Liabilities`.
4. **Only standard elements of US GAAP count, in their own meaning.** The one exception is the fuel of a utility ("Fuel: A Fixed Name Rule"
   below). `OperatingLeaseExpense` gives no production cost, although 26 of 71
   oil and gas companies use it for that.
5. **A cost of sales alone is no total of costs.** `TotalCosts` has no value if the sum finds only a cost of sales. Without this, OGE Energy and
   Genie Energy have lines above their total by 95% and 25%. It also has no value if the calculation subtracts another cost beside the total, because the total is
   then too low. One fixed list of standard elements says which cost counts. It is the same for every filing, because resolution does not depend on the template
   ([ADR 0142](0142-industry-template-per-filing.md), decision 2). The condition removes none of the 153 values of the 161 10-Ks. It removes 11 of 571 in older 10-Ks of
   utilities, and 50 of 3,468 in the latest 10-Ks of all other companies. One of these 61 removed totals is correct, that of Antero Midstream. The list leaves out impairments, because a
   total without an impairment is correct. Any other element beside the total counts in no line of `TotalCosts`, and its concept keeps its value in silver.
6. **No list holds a part and its total as aliases.** Each such list is a statement sum, so Amendment 1 asks for no count. The part rule is
   no option for the long-term investments: Elevance Health reports a sibling, and the rule then gives no value.
7. **The one rule for overlapping lines also serves these templates.** It runs on `Assets`, on `Liabilities`, on the cost lines, and on the steps to
   the operating income and the pretax income. This amendment adds no case to the rule. 15 of the 161 10-Ks lose a line: 2 in `Assets`, 10 in `Liabilities`, and
   3 in the step to the pretax income. In none of them does the statement add the line that goes and its holder side by side.
8. **The rule covers the cost lines, although no cost line of the 161 10-Ks needs it.** The 10-Ks of Tucson Electric for fiscal 2018 to 2021 need it. Their fuel lies
   inside the cost of sales. Without the rule, the cost lines of fiscal 2020 add up to 1,563.5 million USD, and the total costs are 1,142.6.

All three templates get lines for the total costs, cost of sales, other taxes, depreciation, and current and noncurrent debt. A utility also
gets its property, fuel, operations, and regulatory balances. An oil and gas company gets its property, production, transport, exploration,
impairment, and sales of property. A health plan gets its medical costs, receivables, long-term investments, and unpaid claims.

The options for the total of costs:

| Option | Keeps operating income | Changes other templates |
| ------ | ---------------------- | ----------------------- |
| **A (chosen): new concept `TotalCosts`** | Yes | No |
| B: `BenefitsLossesAndExpenses` of the insurer | No, its step leads to pretax income | No |
| C: `OperatingExpenses` | Yes | Yes, it leaves out the cost of revenue for an industrial company |

The options for the source of a cost line, for utilities, oil and gas companies, and health plans:

| Option | `OperatingIncome` equals `Revenue` less the costs | 10-Ks with `TotalCosts` | Median share of the costs without a name |
| ------ | ------------------------------------------------- | ----------------------- | ---------------------------------------- |
| **A (chosen): statement sum** | 67 of 73, 51 of 59, 9 of 10 | 76, 67, 10 | 16%, 30%, 3% |
| B: alias list, only with a proof by the calculation | 64 of 70, 48 of 55, 8 of 9 | 73, 62, 9 | 44%, 52%, 1% |
| C: alias list only | 63 of 72, 49 of 57, 8 of 9 | 75, 65, 9 | 46%, 39%, 1% |

- The table is without the name rule for fuel. With it, the median share of the utilities is 3%.
- The table reads the revenue of the script. With the revenue of the crate, A gives 71 of 74, 52 of 59, and 9 of 10.
- C reads values of notes, so its shares are too low. Devon tags 14,507 million USD in a note, and its statement has 13,722.
- B and C read one element per line. A also has longer lists, which explain most of its lower share: with the lists of B, the sum leaves 43%
  and 50%.

The options for the debt, as the median other share of `Liabilities` before decision 7:

| Option | `utility` | `oil_gas` | `health_plan` |
| ------ | --------- | --------- | ------------- |
| **A (chosen): `Borrowings`, in two lines** | 14% | 11% | 24% |
| B: `ShortTermDebt`, `LongTermDebt`, and the current part of long-term debt | 20% | 21% | 24% |

### Consequence

- The median other share after the lines is 9%, 7%, and 22% for `Assets`, and 15%, 11%, and 24% for `Liabilities`.
- The second root changes no value of real estate or the broker-dealer: none of their 24 10-Ks without `Borrowings` gains one. The same
  holds for the asset manager, the lender, the finance company, and the investment fund, with 182 such 10-Ks.
- `DepreciationExpense` and `ImpairmentExpense` are one concept each for real estate and these templates. The joined element lists change
  none of the 196 and 96 values of the real estate 10-Ks.
- A script measured the values, with the values of the crate for each concept that it has. The script computes the new concepts, so the build can differ by some
  points. The repository does not hold the script.
- 11 older 10-Ks of ONE Gas, DPL, and El Paso Electric have no `TotalCosts`. Their statement shows the energy beside a total of the other costs.
- 4 older 10-Ks of Gas Natural, Summer Energy, and Oklahoma Gas and Electric keep a total that is too low. Their energy stands beside it under an element outside the list.
  [STA-1231](https://linear.app/state-machine/issue/STA-1231), accessed 2027-01-02, covers the total of ONE Gas and Gas Natural.
- HighPeak Energy keeps lines above its liabilities by 3.7%. It reports no `Liabilities`, so the rule cannot test the excess.
- A filing without a calculation linkbase gets none of the sums.
- Every filing resolves the new concepts, so the transform version rises and a full replay follows.
- No design says yet how a line that decision 5 or 7 leaves out reaches gold and a reader. So STA-1131, STA-1132, and STA-1133 can add
  the concepts and the rules, but not the groups of the three templates, before STA-1234 is built. This includes the health plan,
  although the rule leaves out no line in its 10 10-Ks. No one measured its 10-Qs and its older 10-Ks.
- The three tickets add the concepts only after [STA-957](https://linear.app/state-machine/issue/STA-957), accessed 2027-01-02, is built. Gold writes each concept with a value today, and some of the values are wrong for a company
  of another template. For example, Starbucks gets an `OperationsAndMaintenance` of 584.6 million USD. `FuelAndPurchasedPower` comes only together with the fuel rule. Without the
  rule, 7 utilities get a value that is too low. After STA-957, a company file holds a line of a template only for a company with that template.
  Until the crate ties a new concept to a template, no company file holds it. STA-1126 to STA-1130 of Amendments 8, 9, and 11 wait for STA-957 for the same reason.
  STA-1123 and STA-1124, and a full replay with their rules, come before STA-957 merges, because the next daily run uses the merge on real data. Until the replay, the stored filings of Annaly, Ares Capital, and
  UnitedHealth have the template `industrial`, and STA-957 cannot keep their own lines. The project lead starts the replay.
- A new name of a template does not raise `schema_version`, and readers must accept an unknown name. STA-1123, STA-1124, and STA-1129 each add their names to the two enums of `template` in the
  contract of gold, in the same PR as the template. Otherwise the export fails for every company at the first filing with the new template.
- STA-1134 writes the metrics in version 6 of the company file. The API (STA-1235) and the frontend (STA-1236) must accept it
  first.

### Fuel: A Fixed Name Rule

**The project owner decided this on 2027-01-02, as an interim solution and not as the final one.**
[STA-1231](https://linear.app/state-machine/issue/STA-1231) (accessed 2027-01-02)
looks for a proper replacement.

Before this rule, 47 of 80 utilities have no standard element for fuel in their statement. NextEra Energy and Xcel Energy use elements of
their own. Ameren has 348 million USD under a standard element, and 2,306 more under its own.

**Scope.** The approval covers one line, `FuelAndPurchasedPower` of the utility template, for all utilities and also for the elements of the
filer. It allows no other line, no other template, and no entry for one company.

**Where it runs.** The agent of STA-1121 decided this part. The rule runs for every filing, as each rule of the resolution does, and silver stores
the value. Gold publishes it only for a utility, because only that template has the line. STA-957 builds this rule of gold.

**Decision.** The rule has the form of [ADR 0177](0177-capital-expenditures-from-the-filed-sums.md):

1. **The rule reads only lines that the calculation of the filing subtracts from revenue, or adds to a total of costs.** It reads a total of
   costs only if the role of an income total has fewer than four lines with a value. Each sum with a value from the line to the root
   must add up.
2. **Fixed words in the name of the element sort the line.** They count it, call it unclear, or ignore it. The rule never reads a label. The
   same words serve the elements of US GAAP, the removed elements of US GAAP, and the elements of the filer.
3. **No part and its parent count twice.** A counted parent hides its parts. If a part is another kind of cost, the parent gives way to its
   parts.
4. **An unclear line, or a sum that does not add up, gives no value from this rule.** The standard elements then give the value, if the
   filing has them. Old Dominion, H2O America, and CMS Energy are such filers.
5. **Otherwise the sum of the rule is the value.** It replaces a partial value: 348 becomes 2,654 for Ameren, and 855 becomes 2,747 for PPL.
6. **The rule ID is `us-gaap/filed-sum/fuel-and-purchased-power@1`**, with the confidence `Computed`. If the standard elements give the same
   value, that value stays and its kind becomes `confirmed-statement-sum`. So a query finds every value that the rule gives or confirms, and a
   replacement can change them.
7. **The line is "Fuel, purchased power and gas".** Its description says that it includes delivery or transmission if the filer reports
   one line, as NorthWestern Energy and Eversource do.

**Fourth quarters and newer filings** follow ADR 0177, Amendment 1:

- The fourth quarter is the year less nine months. Both values must be confirmed, or both must be of one kind. If the rule gives the year, and
  the standard elements give an unconfirmed value for nine months, the fourth quarter stays empty. The other way around gives the same result.
- Of the 42 utilities with a value of the rule in the latest 10-K, 41 have 10-Qs in the data. For 38 of them, each 10-Q also gets a value.
- A confirmed value of an older filing wins over an unconfirmed value of a newer one, unless the newer value is higher. So a partial value
  of the standard elements does not replace it.

**Options.** The gain counts the 47 utilities without a standard element. The amounts are in million USD:

| Option | Gain among the 47 | NextEra, Xcel, Duke | Median share of the costs without a name | Wrong values, without Oncor |
| ------ | ----------------- | ------------------- | ---------------------------------------- | ------------ |
| A: standard elements only | 0 | none | 16.1% | 0, but 7 values miss a part |
| B: approved entries per company | 2 with 3 entries, 11 with 18 entries | 4,944, 5,002, none | 10.3% with 3 entries, 4.4% with 18 | 0 by reading each entry |
| C, strict: the label has only words of the standard labels | 5 | none | 8.1% | 2 |
| C, wide: the label names fuel and no other standard utility cost | 13 | 4,944, 3,961, none | 6.1% | 3 |
| D: one line for `TotalCosts` less depreciation and other taxes | 32 get the line, and none gets fuel | none, 8,447, 15,735 | Not comparable | 0 |
| **E (chosen, interim): fixed words in the element name** | 12 | 4,944, 5,002, none | 2.6% | 0 in the fresh test |

- **Oncor is wrong in each option except D.** Its standard element holds 1,475 of wholesale transmission, not fuel. The last column counts
  the other wrong values.
- **B** is a list of companies. [ADR 0174](0174-an-approved-extension-concept-of-one-company.md) keeps such a list for Berkshire Hathaway only.
- **C** takes 297 for Dominion Energy, which has 4,868. It also leaves out 1,041 of 5,002 for Xcel Energy. A label can change between two
  filings of one element.
- **D** is a remainder. It repeats `OperationsAndMaintenance` and the other line, and adds no fact.
- **E** gives 42 of 80 utilities a value. For 23, it equals the standard elements. For 7, it replaces a lower value. For 12, it is the only
  value. With the 3 values of decision 4, 45 utilities have a value. The costs without a name fall from 59% to 34% for NextEra
  Energy, and from 47% to 6% for Xcel Energy.

**How the words were tested.** The label of each line served only as the check of a result:

- **Changes.** The first two versions of the words changed after misses in the filings of fiscal 2014, 2021, and 2025. One was
  "depreciation excluding nuclear fuel", and another was a refueling outage. Then the words were frozen.
- **One wrong value after that.** The 10-K of Genie Energy for fiscal 2017 (0001213900-18-003067) gave −40.1 million USD, from a line of
  revenue. This led to the two conditions of decision 1. The words stayed the same.
- **Fresh test of the final version.** The 10-Ks of fiscal 2016 and 2020 show no wrong line, apart from Oncor in the limits below:

| 10-Ks of fiscal | Filers | Value of the rule | Value of the standard elements | Both equal |
| --------------- | ------ | ----------------- | ------------------------------ | ---------- |
| 2016 | 113 | 34 | 33 | 7 |
| 2020 | 96 | 37 | 30 | 22 |

- **Second proof.** A later 10-K repeats the amounts of earlier years. If an own element has the same amounts for two years as an
  earlier standard element, the filer replaced one with the other. This holds for the fuel lines of 10 filers in the 10-Ks of fiscal
  2018 to 2020. They are Xcel Energy and four of its subsidiaries, Eversource, Edison International, Dominion Energy, ALLETE, and American
  States Water. It does not cover NextEra Energy, which used its own element in every year of the test.

**Limits:**

- **FirstEnergy is partial in fiscal 2018 to 2021.** Its purchased power stands under `OperatingCostsAndExpenses`. For fiscal 2020, the value
  is 369 and 2,701 is missing. For fiscal 2021, it is 481 and 2,964 is missing. The standard elements give the same.
- **Tucson Electric is partial in fiscal 2018 to 2021.** Its total stands under `CostOfGoodsAndServicesSold`, so the fuel lies inside its cost of
  sales. For fiscal 2020, the value is 449.6,
  and the total is 515. STA-1231 covers this layout.
- **Oncor files wholesale transmission** under the standard element for purchased power, 1,475 for 2025. Only the label says so, and three other utilities file only this
  element, and there it holds energy. So no filed fact that the rule reads separates Oncor. STA-1231 covers the rule.
- **NextEra Energy has no value for fiscal 2020** (0000753308-21-000014). Its calculation subtracts a gain that its total of costs leaves out, so
  the sum does not add up.
- **Duke Energy has no value.** It files its fuel as `CostOfGoodsAndServicesSold`, and only by member.
- **Removed elements can be unclear.** `CostOfDomesticRegulatedElectric` is an example. An unclear line stops the rule for 37 of
  113 filers of fiscal 2016, 36 of 109 of fiscal 2017, and 10 of 99 of fiscal 2018. Most of these lines are removed elements.
- **A filing without a calculation gets no value from this rule.** The filings of fiscal 2011 had too few calculations for a test.
- **A new name can use words that the lists lack.** Then the line stays in the other line, or the value misses a part.

**What can replace the rule.** A source or a proof that does not read words of names is the goal. Two candidates exist, and neither is
known to work for all filers:

- The repeat of an amount across filings, as in the second proof. It does not cover NextEra Energy.
- Standard elements from new disclosures of segments or of expenses. No one has measured them.

**Open: lines filed only by member.** The two members of `CostOfGoodsAndServicesSold` of Duke Energy, 8,058 and 983, close its
`CostsAndExpenses`, together with a line of −4 under an element of its own. If the cost lines use the member rule of the capital expenditures, `CostOfSales` of Duke Energy is 9,041, and its
costs without a name fall from 38% to 0%. In all, 5 utilities gain a cost line. For New Jersey Resources, the lines are then more than the
total by 3%. The line is a cost of sales, not fuel.

Sources: the Notes data sets of November 2025 to October 2026 of the SEC, read on 2027-01-02. The fuel
rule also uses the data sets with the 10-Ks of fiscal 2011, 2014, 2016 to 2021, and 2023. The first set holds 80 utilities, 71 oil
and gas companies, and 10 health plans.

## Amendment 11: The Lines of an Asset Manager

Date: 2027-01-02. Decided by the agent of [STA-1119](https://linear.app/state-machine/issue/STA-1119), accessed
2027-01-02. Reason: the template `asset_manager` of [ADR 0142](0142-industry-template-per-filing.md) needs its own lines.
The median other share of its liabilities is 100%.

1. **A fee line takes `Revenue` of a standard member.** The line reads the segment value of `ProductOrServiceAxis` that
   silver already holds. Only members of US GAAP count. The three lines are management, performance, and distribution fees.
2. **`TotalExpenses` is its own concept.** It takes `CostsAndExpenses`, or its part `OperatingExpenses`. A filer with only
   `NoninterestExpense`, such as Piper Sandler, gets no value. `OperatingExpenses` keeps its alias list.
3. **Accrued compensation, contingent consideration, and the two flows with affiliates are statement sums.** They join the
   eight of Amendment 8, decision 2. Accrued compensation includes deferred compensation. The broker-dealer uses the same
   concept. `PayablesToCustomers`, `Borrowings`, and other lines come from other templates as shared lines.
4. **The template uses the rule for overlapping lines** of Amendment 9, decision 5, for `Assets`, `Liabilities`, and its steps.
   In 7 of 36 10-Ks, the total expenses already hold the interest expense, 508.3 million USD for Blackstone. In the 10-K of
   AllianceBernstein, the operating income already subtracts it. So the step to the pretax income leaves out the interest in these 8.

Silver also gets lines for receivables, deferred tax assets, operating lease liabilities, flows with affiliates and with noncontrolling
interests, and taxes paid for withheld shares. Measured on 2027-01-02 on the latest 10-Ks of 36 asset managers, in the SEC Notes
files of November 2025 to October 2026. Each cell is the median other share:

| `Assets` | `Liabilities` | `InvestingCashFlow` | `FinancingCashFlow` |
| -------- | ------------- | ------------------- | ------------------- |
| 56%, then 16% | 100%, then 24.5% | 12%, then 2% | 31%, then 27.5% |

For each concept that the crate has, the values come from a local run of the transform. A script computes the new concepts, so the build can
differ by some points. The repository does not hold the script.

Where a fee line gets its value:

| Option | Management fees found | Reason |
| ------ | --------------------- | ------ |
| **A (chosen): standard members** | 17 of 36 | The value and its meaning come from the standard |
| B: an element without dimensions | 2 of 36 (`FeeIncome`) | Few filers use such an element |
| C: also members of the filer | At most 31 of 36 | It needs a list per company and the approval of the lead |
| D: only the revenue split of the company page | 0 | The income statement shows one revenue line |

How accrued compensation gets its value. The other lines are the chosen ones:

| Option | 10-Ks with a value |
| ------ | ------------------ |
| **A (chosen): a statement sum of 14 elements** | 25 of 36 |
| B: only `EmployeeRelatedLiabilitiesCurrentAndNoncurrent` | 19 of 36 |

Option B also takes a value from a note. For Affiliated Managers, this amount is already in the payables of the balance sheet.

The lists that hold a part and its total use the part rule of Amendment 1. Total expenses lose none of 23 values that have only
`OperatingExpenses`. The list of fees receivable stays an alias list, because the calculation tree does not relate
`AccountsReceivableNet` and `AccruedFeesAndOtherRevenueReceivable`. 2 of 36 10-Ks report only the second.

What the rule for overlapping lines does with the liabilities:

| Option | Median | Lines above `Liabilities` |
| ------ | ------ | ------------------------- |
| **A (chosen): the rule** | 24.5% | 0 of 36 |
| B: no rule | 24.8% | 2 of 36, AlTi Global and Cohen & Steers |

What the step to the pretax income does with interest inside the total expenses, in the 7 10-Ks of decision 4:

| Option | Result |
| ------ | ------ |
| **A (chosen): leave the interest out, by the linkbase** | The step subtracts it once |
| B: keep both lines | The step subtracts the interest twice |
| C: no interest line for an asset manager | 12 more 10-Ks lose the line. In these, no role puts the interest inside the total expenses or the operating income |

Where total expenses go:

| Option | Result |
| ------ | ------ |
| **A (chosen): `TotalExpenses`** | Only this template gets the line |
| B: `NoninterestExpense` as the parent | `OperatingExpenses` becomes its alias, and each industrial company gets the line of a bank |

Assumption: filers keep the standard members of the fee lines. Fewer than 17 management fees in the 10-Ks of 2026 make
this false.

Consequences:

- `Assets` and `InvestingCashFlow` meet the target of 25% of the first decision of this ADR. `Liabilities` is at 24.5%, and the error of the script is larger than the
  margin of 0.5 points. So STA-1128 must measure it again with the crate.
- `FinancingCashFlow` misses the target by 2.5 points. 8 of 36 10-Ks report dividends, but get no `DividendsPaid`. In each of these, an other part
  blocks the part rule `us-gaap/part/dividends-paid@2`: the dividends of noncontrolling interests in 6, and the capital distributions in 2. With these 8 values, without
  the dividends of noncontrolling interests and without capital distributions, the median is 21%. That rule serves every company, so this amendment does not change it.
  ([STA-1238](https://linear.app/state-machine/issue/STA-1238), accessed 2027-01-02) covers the gap.
- 16 of 36 asset managers stay above 25% of `Liabilities`. In 7 of them, the largest part is under elements of the filer: accrued performance compensation, debt of consolidated
  funds, and tax receivable agreements. To name it, the lead has to approve such elements.
- 19 of 36 asset managers show no management fee.
- Silver gets new concepts, so `TRANSFORM_VERSION` rises, and the history needs a full replay.
- The groups of this template wait for [STA-1234](https://linear.app/state-machine/issue/STA-1234), accessed 2027-01-02, as
  those of Amendment 8 do. The rule leaves out a line in 17 of 36 10-Ks: 5 in
  `Assets`, 5 in `Liabilities`, and 8 in a step. Invesco is in the first two counts. Lazard has no `InterestExpense`. If STA-846 gives it one, the step
  has 9 and the total is 18. With a value for Victory Capital too, option C loses the line in 13 more 10-Ks, not 12.
- The values and the other shares of the 10 broker-dealers stay the same with the statement sum of accrued compensation.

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

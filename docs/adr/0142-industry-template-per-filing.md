# ADR 0142: One Industry Template per Filing, From Its Filed Facts

| Field | Value |
| ----- | ----- |
| Date | 2026-12-22 |
| Decided by | The project lead decided on 2026-12-21 that the standardization assigns one primary template per filing, with a rule ID and a reason. The agent of STA-873 chose the rules, the row of a filing, and that every filing resolves every concept |
| Ticket | [STA-873](https://linear.app/state-machine/issue/STA-873), accessed 2026-12-22 |

## Context

The standardization treats every company as industrial. Banks and insurers report no gross profit,
no operating income, and no current assets. So their margins and current assets stay empty.

The US GAAP 2026 release has an unclassified balance sheet per industry: `sfp-dbo` for deposits,
`sfp-ibo` for insurance, `sfp-sbo` for securities, and `sfp-ucreo` for real estate. Only `sfp-dbo`
and `sfp-ibo` have a calculation tree.

In this ADR, a **template** is one of `industrial`, `bank`, `insurer`, `broker_dealer`, and
`real_estate`. It chooses which required concepts, roll-up groups, and identity checks apply to a
filing. It never changes the meaning of a standard concept. A **classified** balance sheet splits
assets or liabilities into current and noncurrent parts.

On 2026-12-21, the project lead decided three points:

- All templates share one alias list per standard concept.
- The standardization assigns the template per filing, with a rule ID and a reason.
- A consolidated company has one primary template. A segment can carry its own. No template exists
  for conglomerates.

Two sources can tell the industry of a filing: its SIC code, and the facts that it files. On
2026-12-21, they disagreed for 418 of 6,009 active companies (7%).

The choice binds the `xbrl` crate, the standardize filing step and the series step of `sec`, the
silver dataset `filing_templates`, and the gold build.

## Assumptions

- A filing that reports `AssetsCurrent` fits the industrial template. A bank, an insurer, or a
  broker-dealer with a classified balance sheet makes this false.
- The limits of 25%, 40%, and 50% hold over time. A company whose statements do not fit its template
  makes this false.
- The SIC code of an insurance carrier (6300 to 6399) is correct.
- Few filings tag the concepts of another industry. If many do, the extra candidate rows cost more
  than a new resolution after a rule change.

## Decision

1. **The filed facts of a filing choose its template.** Seven rules run in a fixed order, and the
   first match wins: `classified`, `deposits`, `policy-liabilities`, `broker-assets`,
   `real-estate`, `insurance-carrier`, `default`. The SIC code decides alone only in
   `insurance-carrier`. It is a second condition of `broker-assets` and of one branch of
   `real-estate`.
2. **Every filing resolves every standard concept.** The template chooses only which concepts are
   required and which groups and checks run. The agent of STA-873 decided this. The lead's words of
   2026-12-21 were: "The aliases resolve from the shared list, plus the concepts that only the
   template adds."
3. **A missing input makes its condition false.** The next rule then runs. The rules never derive
   an input such as `Liabilities`.
4. **A filing without consolidated `Assets` at its period of report gets no template.** `default`
   means that the rules read a balance sheet and none matched. It never stands for a missing balance
   sheet.
5. **`filing_templates` stores the result with its rule, reason, inputs, and taxonomy release.** Its
   key is the filing and the dimensions. A segment member can have a row of its own.
6. **Gold reads the template of the latest annual filing that has one** for the layout of a company.
   If no annual filing has one, gold reads the latest quarterly filing that has one. The latest filing
   is the one with the latest period of report. If two filings cover that period, the one filed later
   counts.
   If no filing has one, the company has no template in gold.

## Amendment 1: A Notes Row Counts if No Instance Row Exists

Date: 2026-12-22. Decided by the agent of
[STA-877](https://linear.app/state-machine/issue/STA-877), accessed 2026-12-22. Reason: a unit key
of the instance documents can lack its unit of `filing_templates`, while the Notes unit of the same
filing has a row. The decision did not say whether gold then reads the Notes row.

1. **Gold takes the instance row of a filing. If none exists, it takes the Notes row.** Gold does not
   check whether the instance unit is missing, or present without a row for the filing.

| Option | Instance unit missing, Notes row exists | Reads |
| ------ | --------------------------------------- | ----- |
| **A (chosen): fall back to the Notes row** | The filing keeps its template | `filing_templates` |
| B: no fallback | The filing has no template, so an older 10-K or a 10-Q decides | `filing_templates` |
| C: fall back only if the instance unit is missing | As A | Also `unit_manifests` and `filings`, to find the instance unit of each filing |

- Both rows come from the same filing and the same rules, so a Notes row is a template of that filing.
  A label of a member falls back in the same way.
- B lets an older filing or a 10-Q decide the layout, although silver knows the template of the
  latest 10-K.
- C differs from A only if the instance facts give no template and the Notes facts give one. No
  count of such filings exists.

Consequences: a full replay replaces the Notes row with the instance row, and the template can then
change. The series step of STA-876 makes its own choice. A count that shows many filings of the case
that separates A from C reopens this amendment.

## Amendment 2: A Segment Member Has Rules of Its Own, Without the SIC Code

Date: 2026-12-23. Decided by the agent of
[STA-878](https://linear.app/state-machine/issue/STA-878), accessed 2026-12-23. Reason:
decision 5 lets a segment member have a row, and the open question leaves its rules to
STA-878. The seven rules do not fit a member. The SIC code names the industry of the company, so `insurance-carrier` makes the railroad
and energy member of Berkshire Hathaway an insurer. Few members report `Liabilities`, the whole of two
rules: 71 of the 1,312 below.

1. **A member with `Assets` gets a template from five rules of its own.** They run in
   this order, and the first match wins:

   | Name | Template | The rule matches if the member reports |
   | ---- | -------- | -------------------------------------- |
   | `classified` | `industrial` | `AssetsCurrent` |
   | `deposits` | `bank` | Deposits of at least 25% of its assets |
   | `policy-liabilities` | `insurer` | Policy liabilities of at least 10% of its assets |
   | `real-estate` | `real_estate` | Real estate of at least 40% of its assets |
   | `property` | `industrial` | Property, plant, and equipment of at least 40% of its assets |

2. **No rule reads the SIC code or the template of the company.**
3. **A member that matches no rule gets no template.** There is no `default`.
4. **A member is one pair on an axis of business segments, products, or regions.** A member with
   `Assets` only next to a second axis gets no template.

Measured on 2026-12-23 on the 10-K and 10-Q filings of the Notes files of February, March, and
October 2026. They hold 1,312 members with positive `Assets` at the period of report, of 415 companies:

| Rule | Members | Companies |
| ---- | ------- | --------- |
| `classified` | 17 | 7 |
| `deposits` | 7 | 3 |
| `policy-liabilities` | 25 | 12 |
| `real-estate` | 5 | 1 |
| `property` | 22 | 13 |
| No rule | 1,236 | 400 |

- **Limit of 10%.** Berkshire's `InsuranceAndOther` has policy liabilities of 18.5% of its assets at
  2025-12-31, and 17.6% at 2026-09-30. The figure of 17% in "Consequences" leaves out its
  policyholder funds. The life segment of Brighthouse Financial has 10.4%. The asset manager of Principal has 8.8%, so 10%
  keeps it out.
- **No upper limit.** A member can lend its deposits to another member. The Virgin Islands of First
  BanCorp have deposits of 276% of their assets. For a filing, an upper limit catches an asset
  that is tagged as a deposit. For a member, the whole is its assets, so an asset cannot exceed it.
- **`property`.** It gives Berkshire's `RailroadUtilitiesAndEnergy` the template `industrial`, with a
  share of 75.0%. Without it, that member has none. If a member has no
  `PropertyPlantAndEquipmentNet`, the element that includes finance lease assets counts. Chevron
  reports only that one per region.

| Option | Railroad and energy member | A member that reports only `Assets` |
| ------ | -------------------------- | ----------------------------------- |
| **A (chosen): own rules, no `default`** | `industrial` | None |
| B: the seven rules of a filing | `insurer`, from the SIC code | `insurer`, `real_estate`, or `industrial`, from the SIC code or `default` |
| C: own rules, with `default` | `industrial` | `industrial` |
| D: the template of the company | `insurer` | That of the company |

- C calls a member industrial although nothing shows it: 690 of the 1,312 members report only
  `Assets`.
- D says nothing that a reader cannot read from the company.

Consequences: 76 of the 1,312 members get a template, and every other segment stays without one.
`property` also matches a segment that tags its real estate as `PropertyPlantAndEquipmentNet`, such
as the real estate segment of Icahn Enterprises (70.0%). Two segments of Aflac, Japan (1.4%) and the
United States (0.4%), get none, although they sell insurance. No rule finds a broker-dealer. A
segment with a wrong template reopens the limit of its rule.

## Amendment 3: The Series Step Ranks the Rows as Gold Does

Date: 2026-12-24. Decided by the agent of
[STA-989](https://linear.app/state-machine/issue/STA-989), accessed 2026-12-24. Reason: Amendment 1
leaves the choice of the series step open.

1. **The series step takes the instance row of a filing, else the Notes row.** It ranks only units
   that have a row of the filing. Of two Notes rows, that of the quarterly file wins.

| Option | Instance unit has candidates, only the Notes unit has a template | Gold and silver |
| ------ | ---------------------------------------------------------------- | --------------- |
| **A (chosen): the rule of gold** | The periods of the filing have the Notes template | Same template |
| B: the row of the unit that gives the candidates | The periods have no template | Gold shows the layout of a bank, and silver derives no line of it |

- Both units hold the facts of the same filing, and the same rules read them.
- `candidates` needs one unit per filing, because two units give the same values twice. A template
  is one row, so the rank alone is enough.
- On the sample below, A and B give the same template for each filing. 140 filings sit in both
  sources, and the instance unit of each filing with a Notes template has the same template. A and B
  differ only if the unit that gives the candidates has no template row for the filing, and another
  unit has one.

Measured on 2026-12-24 on the stored rows of `transform_version` 29, for about 3,300 companies of
13 of the 64 buckets, and the 17 companies that lost a fourth quarter of `Revenue`. The numbers
compare a run with templates to a run without them, not A to B:

- 89 banks gain 2,339 values of a duration of one quarter or more, and lose none.
- 60 of the 65 lost quarters of `Revenue` come back. Three banks file a wrong total for the nine
  months, and two companies have the industrial template.
- 793 of 869 derived values of `PretaxIncome` lie within 1% of net income plus tax. 57
  differ by more than 5%. In some of them, net income holds a discontinued business.
- Companies with an unclassified balance sheet lose 128 derived current and noncurrent subtotals,
  because their filings report no such split.

Consequences: the layout in gold and the derived lines in silver come from the same source of a
filing. Gold takes the Notes row that was loaded last, not that of the quarterly file. Both hold the
same facts.

The templates also turn on their own checks. In the sample, `RollUpMismatch` findings of banks rise
from 403 to 959, and `MissingRequired` findings of insurers rise from 178 to 434.

## Amendment 4: Six More Templates, and 16 Rules in One Order

Date: 2027-01-02. Decided by the agent of
[STA-1118](https://linear.app/state-machine/issue/STA-1118), accessed 2027-01-02. Reason: in the
measured filings below, `default` gives `industrial` to 568 companies, most of them funds, lenders,
and asset managers. And `classified` runs first, so a utility with current assets cannot reach a rule of its own.

1. **Six templates join the list:** `asset_manager`, `lender`, `investment_fund`, `utility`,
   `oil_gas`, and `health_plan`. No candidate of STA-1118 is left out.
2. **16 rules choose the template of a filing, in the order of "The 16 Rules".** `broker-assets` gets
   the ID `us-gaap/template/broker-assets@2`, because it gets a second condition. The rules of a segment
   member stay those of Amendment 2.
3. **The filed facts choose first.** The rules that read only the SIC code are `insurance-carrier`,
   `bank-industry`, `asset-manager`, `real-estate-industry`, one condition of `investment-fund`, and
   one condition of `lender-industry`. Except for `insurance-carrier`, they run after each rule that
   reads only a share of the balance sheet. `insurance-carrier` runs before `lender-assets` and
   `investment-fund`, because a carrier holds large investments. `health-plan` reads the SIC code and `AssetsCurrent`, and runs before `classified`.
4. **Gold changes the template of a company only after two annual filings in a row agree.** This
   replaces the first sentence of decision 6. Gold reads the annual filings with a template from
   the newest to the oldest. Of the filings with one period of report, such as a 10-K and its
   10-K/A, only the one filed last counts. The first filing whose next older one has the same template
   gives the template of the company. If no two agree, the newest one counts. The rule covers
   companies, not segments.

### The 16 Rules

| Order | Rule | Template | The rule matches if |
| ----- | ---- | -------- | ------------------- |
| 1 | `regulated-utility` | `utility` | Regulatory assets and liabilities are at least 2% of assets, with a SIC code of 4900 to 4949. Or at least 10%, with a SIC code of 100 to 5999. Both leave out 4922 |
| 2 | `oil-gas-property` | `oil_gas` | Oil and gas property is at least 40% of assets. Or that property and other property are at least 40%, with the SIC code 1311 |
| 3 | `health-plan` | `health_plan` | The filing reports current assets, and the SIC code is 6324 |
| 4 | `classified` | `industrial` | Unchanged |
| 5 | `deposits` | `bank` | Unchanged |
| 6 | `policy-liabilities` | `insurer` | Unchanged |
| 7 | `broker-assets` | `broker_dealer` | The old condition. Or payables to customers are at least 10% of liabilities, with a SIC code of 6200 to 6299 but not 6221 or 6282 |
| 8 | `real-estate` | `real_estate` | Unchanged |
| 9 | `insurance-carrier` | `insurer` | Unchanged |
| 10 | `lender-assets` | `lender` | Loans and debt securities are at least 40% of assets, with a SIC code of 6100 to 6799 |
| 11 | `investment-fund` | `investment_fund` | Investments at fair value are at least 50% of assets. Or net assets are 50% to 101% of assets. Or the filing reports a net asset value per share. Or the SIC code is 6221 |
| 12 | `bank-industry` | `bank` | The SIC code is 6000 to 6099 |
| 13 | `lender-industry` | `lender` | The SIC code is 6111, 6141, 6153, 6159, or 6162. Or the filing reports interest income or a servicing asset, with the SIC code 6199, 6500, or 6798 |
| 14 | `asset-manager` | `asset_manager` | The SIC code is 6211 or 6282 |
| 15 | `real-estate-industry` | `real_estate` | The SIC code is 6798 |
| 16 | `default` | `industrial` | Always |

### Count per Rule

Measured on 2027-01-02 on the latest 10-K or 10-KT of 5,457 active companies. The data is the SEC
Financial Statement and Notes files of November 2025 to October 2026. A script ran the rules on the consolidated values. With the seven rules of today, it gives
the stored template of gold for 5,426 of the 5,450 companies that have one there. 682 active companies have
no such filing in these files.

| Rule | Template | Companies | Of them, a new template |
| ---- | -------- | --------- | ----------------------- |
| `regulated-utility` | `utility` | 80 | 80 |
| `oil-gas-property` | `oil_gas` | 71 | 71 |
| `health-plan` | `health_plan` | 10 | 10 |
| `classified` | `industrial` | 4,041 | 0 |
| `deposits` | `bank` | 347 | 0 |
| `policy-liabilities` | `insurer` | 101 | 0 |
| `broker-assets` | `broker_dealer` | 10 | 3 |
| `real-estate` | `real_estate` | 199 | 0 |
| `insurance-carrier` | `insurer` | 8 | 0 |
| `lender-assets` | `lender` | 84 | 84 |
| `investment-fund` | `investment_fund` | 296 | 296 |
| `bank-industry` | `bank` | 7 | 7 |
| `lender-industry` | `lender` | 29 | 29 |
| `asset-manager` | `asset_manager` | 36 | 36 |
| `real-estate-industry` | `real_estate` | 11 | 11 |
| `default` | `industrial` | 102 | 0 |
| No `Assets` | None | 25 | 0 |

- 627 companies change their template. Each of them has `industrial` with the seven rules. No bank,
  insurer, broker-dealer, or real estate company changes.
- The agent read the names of the 20 largest companies of each template, or all if fewer exist. MarketAxess is the one name that
  fits badly: it runs a trading venue, and has broker assets of 25.3%.
- `broker-assets` covers Interactive Brokers, LPL, and Edward Jones through a second measure: payables to
  customers are 84%, 18%, and 61% of their liabilities.

### Companies Near a Limit

Measured on 2027-01-02 with the same script. Rows 1 and 3 read the SEC Financial Statement and Notes
files of November 2025 to October 2026. Row 1 compares the two balance sheet dates of the latest 10-K.
Row 3 reads each 10-K and 10-Q. Row 2 also reads the file of the first quarter of 2020. Each total
counts the active companies with a template on both sides, and in row 3 with two filings or more.

| Measure | Seven rules | 16 rules |
| ------- | ----------- | -------- |
| The template differs between the last two year ends of the 10-K | 10 of 5,241 | 25 of 5,241 |
| The template differs between the 10-K of 2019 and that of 2025 | 24 of 2,621 | 46 of 2,621 |
| The template differs between two filings of one year, 10-Qs included | 26 of 5,619 | 43 of 5,619 |

Ameriprise shows the need for decision 4. Its policy liabilities are 25.2% of its liabilities in the latest
10-K and below 25% one year before. Without them, it is an asset manager.

| Option | A company that crosses a limit each year | A company that changes its business |
| ------ | ---------------------------------------- | ----------------------------------- |
| **A (chosen): two annual filings agree** | Keeps its template, if two older filings in a row agree. Otherwise it changes each year | Changes one year later |
| B: the latest annual filing | Changes each year | Changes at once |
| C: a second, lower limit to keep a template | Keeps its template inside the band | Changes at once |

- C makes the template of a filing depend on an older filing. The rules read one filing, so a replay
  of one filing then needs the whole history.
- The cost of A is a late layout. Silver derives the lines of a period with the template of its
  filing. So until the next 10-K, the derived lines of the kept template are empty. Filed values
  stay. For a company that changes back, the gap stays.
- A new rule needs no wait, because a replay assigns the template of old filings again.

### Options per Group

| Group | Chosen | Rejected, with the reason |
| ----- | ------ | ------------------------- |
| Utility | Regulatory assets and liabilities of at least 2% of assets | The SIC code 49xx alone. It also holds waste companies, pipelines such as Enterprise Products, and plants that sell at market prices, such as Vistra |
| Utility, limit | 2% | 0.5% to 2% gives 80 utilities, and 3% gives 79 |
| Utility, amount | Per side: the noncurrent part plus the current one, else the total, else the current part | The total first. In its 10-K for 2025, Public Service Company of Colorado tags 273 million USD as the total of its regulatory assets, and parts of 1,773 million. It is the one filer of the 89 with a regulatory balance whose total is smaller than its parts |
| Oil and gas | Oil and gas property, or the SIC code 1311 with property | The facts alone. Occidental, Coterra, and Ovintiv use `PropertyPlantAndEquipmentNet` or elements of their own, so 18 companies fall to `classified` |
| Health plan | The SIC code 6324 with current assets | Premiums of at least 50% of revenue. Centene and Trupanion file no consolidated `PremiumsEarnedNet`, and Porch, a property insurer, matches |
| Lender | Loans and debt securities of at least 40% of assets, with a SIC code of 6100 to 6799 | The share without the SIC code. CNH Industrial, a maker of tractors, has 54% |
| Lender, limit | 40% | 25% to 60% gives 110 to 113 lenders, because `lender-industry` catches the rest. So the limit decides little |
| Investment fund | Investments or net assets of at least 50% of assets, net asset value per share, or the SIC code 6221 | The SIC code alone. A business development company has none |
| Asset manager | The SIC codes 6282 and 6211, after each rule that reads a share | A share of fees. The fee elements differ per company, and no standard element holds them for all |

- **`investment-fund` runs after `policy-liabilities`.** KKR consolidates funds, so its investments
  are 78% of its assets. Its policy liabilities make it an insurer first.
- **Not a template of their own:** homebuilders, lessors, and makers with a finance arm, such as
  D.R. Horton, GATX, and Deere. They keep `industrial`, because they report revenue and operating costs.

### Assumptions of the Amendment

- A company with regulated rates reports regulatory assets or liabilities. A utility in `industrial`
  makes this false.
- The SIC codes 6282 and 6211 hold companies that earn fees, once the other rules ran. An exchange or
  a data company in `asset_manager` makes this false.
- A change of business lasts two years or more. A company that shows a wrong layout for a year after a
  merger makes decision 4 worth a new look.

Consequences:

- Three companies with the SIC code 1311 get `oil_gas` and produce no oil: Hess Midstream, Atlas Energy
  Solutions, and Blue Dolphin Energy. Their extra lines stay empty.
- Asset managers with current assets, such as Evercore and Morningstar, stay `industrial`.
- HG Holdings and FBRED-C Feeder REIT Trust get `real_estate` through the SIC code 6798, and hold no
  real estate.
- Until STA-1123 and STA-1124 build the rules, the seven rules decide.

## Amendment 5: A Template for Finance Companies, and 18 Rules

Date: 2027-01-02. Decided by the agent of
[STA-1120](https://linear.app/state-machine/issue/STA-1120), accessed 2027-01-02. Reason: 35 of the 113 lenders of
Amendment 4 report no net interest income, so the income statement of a lender has no start for them.

1. **The template `finance_company` joins the list.** It is for a lender whose income statement starts with gross revenue, such as
   Ford Credit and Credit Acceptance. ADR 0151, Amendment 9, decides its lines.
2. **Two rules choose it, so 18 rules decide.** Each runs directly before a lender rule and needs the condition of that
   rule. The order and the conditions of the other 16 do not change.

| Order | Rule | Template | The rule matches if |
| ----- | ---- | -------- | ------------------- |
| 10 | `finance-assets` | `finance_company` | The condition of `lender-assets` holds, the filing reports `Revenues`, and it has no net interest income |
| 11 | `lender-assets` | `lender` | Unchanged |
| 12 | `investment-fund` | `investment_fund` | Unchanged |
| 13 | `bank-industry` | `bank` | Unchanged |
| 14 | `finance-industry` | `finance_company` | The condition of `lender-industry` holds, the filing reports `Revenues`, and it has no net interest income |
| 15 | `lender-industry` | `lender` | Unchanged |
| 16 | `asset-manager` | `asset_manager` | Unchanged |
| 17 | `real-estate-industry` | `real_estate` | Unchanged |
| 18 | `default` | `industrial` | Unchanged |

Rules 1 to 9 stay as in Amendment 4. A filing has **no net interest income** if two conditions hold:

- It does not report `InterestIncomeExpenseNet`.
- It reports none of `InterestAndDividendIncomeOperating` and `InterestIncomeOperating`, or none of `InterestExpenseOperating` and
  `InterestExpense`.

Each test reads values without dimensions that end at the balance sheet date.

Measured on 2027-01-02 on the 5,457 companies and the files of Amendment 4:

| Rule | Template | Companies |
| ---- | -------- | --------- |
| `regulated-utility` | `utility` | 80 |
| `oil-gas-property` | `oil_gas` | 71 |
| `health-plan` | `health_plan` | 10 |
| `classified` | `industrial` | 4,041 |
| `deposits` | `bank` | 347 |
| `policy-liabilities` | `insurer` | 101 |
| `broker-assets` | `broker_dealer` | 10 |
| `real-estate` | `real_estate` | 199 |
| `insurance-carrier` | `insurer` | 8 |
| `finance-assets` | `finance_company` | 20 |
| `lender-assets` | `lender` | 64 |
| `investment-fund` | `investment_fund` | 296 |
| `bank-industry` | `bank` | 7 |
| `finance-industry` | `finance_company` | 8 |
| `lender-industry` | `lender` | 21 |
| `asset-manager` | `asset_manager` | 36 |
| `real-estate-industry` | `real_estate` | 11 |
| `default` | `industrial` | 102 |
| No `Assets` | None | 25 |

So 28 companies get `finance_company`, and 85 stay `lender`. No other company changes.

| Measure | 16 rules | 18 rules |
| ------- | -------- | -------- |
| The template differs between the last two year ends of the 10-K | 25 of 5,241 | 25 of 5,241 |
| The template differs between the 10-K of 2019 and that of 2025 | 46 of 2,621 | 53 of 2,621 |
| The template differs between two filings of one year, 10-Qs included | 43 of 5,619 | 47 of 5,619 |

| Option | Result |
| ------ | ------ |
| **A (chosen): two rules before the two lender rules** | A filing that fits no lender rule cannot get the template |
| B: one rule before `lender-assets` | It needs the conditions of both lender rules. Then a fund that meets the industry condition can match before its own rule |
| C: no template, and a second start inside `lender` | The layout depends on the values of a period, not on the template. ADR 0151, Amendment 9, compares it |

A script measured the values. It approximates the crate, so the build can differ by some companies. The repository does not
hold the script.

- **Assumption.** A finance company reports `Revenues`. Toyota Motor Credit and American Honda Finance report only parts of it, so
  they stay `lender` without a start. If more than 10 lenders have no start, the condition needs a new look. Today 7 have none.
- **Consequence.** The rules need a test for the absence of a value, and a test that joins others with "and". `TemplateTest` gets the variants
  `NoneReported` and `All` for them.
- **Consequence.** Until STA-1129 builds the two rules, a finance company gets the template of the rules in the code.

## Options Considered

### Source of the Template

Measured on 2026-12-21 on the 6,009 active companies of gold build `61923c10` with `Assets` in the
SEC frames API. The quarter ends are 2025-09-30 to 2026-09-30. The 418 disagreements compare B with
the rules of A. The 7 carriers are insurers under both, so they are not among the 418.

| Option | Fits the statements, of the 418 disagreements | Broker-dealers | Carriers missed |
| ------ | --------------------------------------------- | -------------- | --------------- |
| **A (chosen): filed facts, with the SIC code for carriers** | 204 | 8 | 0 |
| B: SIC code only | 95 at most | 223 | 0 |
| C: the rules of A without `insurance-carrier` | 204 | 8 | 7 |
| D: one template per company | Not measured | Not measured | Not measured |

- A follows how the company presents its statements. Goldman Sachs, Morgan Stanley, Charles Schwab,
  and American Express are banks by their facts. UnitedHealth and Marsh & McLennan are industrial.
- B follows the business at registration. Of its 223 broker-dealers, 8 present a broker-dealer
  balance sheet.
- C gives 7 carriers the industrial template. Their policy liabilities lie below the limit or only
  in a segment. Examples are Berkshire Hathaway, MBIA, and Principal.
- Rules that never read the SIC code are worse than C. On the data of 2026-12-22, `broker-assets`
  without its SIC condition matches 13 more companies, 11 of them commodity funds. `real-estate`
  without its SIC branch loses 10 companies to `default`.
- D breaks the decision of the lead. A merger changes the business, and old filings then get the
  wrong template.
- Neither source fits 119 of the 418, which are commodity pools.

### Concepts a Filing Resolves

| Option | A wrong template costs | A change of a template rule needs |
| ------ | ---------------------- | --------------------------------- |
| **A (chosen): every concept** | A layout and a check | New templates and a new series run |
| B: the shared concepts and those of the template | Values: a bank with the wrong template loses `Deposits` | Also new candidates of every filing whose template changes |

A costs a few candidate rows on industrial filings that tag a concept such as `Deposits`.

### Missing `Liabilities`

Measured on 2026-12-22 on the SEC frames API. The alternative computes a missing `Liabilities` as
`LiabilitiesAndStockholdersEquity` less equity.

| Quarter ends | Companies with `Assets` | Templates that the alternative changes |
| ------------ | ----------------------- | -------------------------------------- |
| Latest of 2025-09-30 to 2026-09-30 | 6,030 active companies | 0 |
| 2018-12-31 | 6,053 | 1 |
| 2012-12-31 | 7,602 | 1 |

The alternative adds a derived input to a rule that otherwise reads only filed facts. It changes at
most one template per date, so the rules leave it out.

### Elements for Real Estate

Ventas reports `RealEstateInvestmentPropertyNet` in its 10-K, but only the gross
`InvestmentBuildingAndBuildingImprovements` in its 10-Q. Without the gross element, the template of
Ventas changes between the two forms. As the last fallback, the element moves 3 companies from
`default` to `real-estate`: Ventas, Presidio Property Trust, and Lodging Fund REIT III (measured on
2026-12-22).

## Consequences

- On 2026-12-22, a script ran the rules on the 6,030 active companies of gold build `550191b2` with
  `Assets` in the frames. The result: 5,323 industrial, 377 bank, 212 real estate, 110 insurer, and
  8 broker-dealer.
- By rule: `classified` 4,687, `default` 636, `deposits` 377, `real-estate` 212,
  `policy-liabilities` 104, `broker-assets` 8, `insurance-carrier` 6. The seventh carrier of
  2026-12-21, White Mountains, matches `policy-liabilities` on this data. Its premiums are 80.8% of
  its revenues at 2026-09-30.
- The script read the value of the quarter for `PremiumsEarnedNet` and `Revenues`, or of the year at a
  December quarter end. The rule reads the longest duration, which is the year to date in a 10-Q. So
  the count of `policy-liabilities` in the code can differ.
- The template can change between two filings of a company. On 2026-12-22, it did for 31 of the
  5,809 companies with at least two of the five quarter ends. 18 of them change between industrial
  and real estate.
- Goldman Sachs (deposits 27.6% of liabilities) and Morgan Stanley (30.4%) lie near the limit of
  25%. Nelnet (24.4%) lies just below it.
- `broker-assets` misses Interactive Brokers, whose broker assets are 13.2% of its assets. Robinhood
  reports `AssetsCurrent`, so `classified` matches first.
- Not covered: commodity pools, and lenders without deposits, such as mortgage REITs and captive
  finance companies. They get `default` or `classified`.
- Not covered: the template of a segment member, and values that exist only per segment. Berkshire's
  insurance member has policy liabilities of 17% of its assets, so the limits need a review there.
- Not covered: filings under IFRS. No plug-in has rules for them, so they get no template.

## Open Questions

- STA-878 decides which rules and limits apply to a segment member.
- STA-845 decides the concepts and checks of the bank and insurer templates. STA-880 decides those
  of the broker-dealer and real estate templates.
- STA-504 decides which signal starts a replay after a rule change.
- The lead can prefer option B of "Concepts a Filing Resolves". Then a template change also needs new
  candidates.
- A release with a calculation tree for `sfp-sbo` or `sfp-ucreo` reopens the checks of those
  templates.

## Sources

- `xbrl/taxonomy/us-gaap/2026/stm/` at commit `70803d2`: the statement groups and their calculation
  trees.
- SEC frames API, `https://data.sec.gov/api/xbrl/frames/us-gaap/<element>/USD/<period>.json`, for
  `CY2025Q3I` to `CY2026Q3I` and the matching durations, accessed 2026-12-21 and 2026-12-22, and
  for `CY2012Q4I` and `CY2018Q4I`, accessed 2026-12-22.
- Gold releases of builds `61923c10` (2026-12-21) and `550191b2` (2026-12-22): the active companies
  and their SIC codes.
- Linear document "STA-865 Findings: Industry Templates for Standardization"
  ([link](https://linear.app/state-machine/document/sta-865-findings-industry-templates-for-standardization-c809f740a1b5),
  accessed 2026-12-22): the measurements of 2026-12-21 and the decisions of the lead.

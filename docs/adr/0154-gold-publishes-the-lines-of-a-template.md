# ADR 0154: Gold Publishes the Lines and the Layout of Each Template

| Field | Value |
| ----- | ----- |
| Date | 2026-12-23 |
| Decided by | The agent of STA-845 |
| Ticket | [STA-845](https://linear.app/state-machine/issue/STA-845), accessed 2026-12-23 |

## Context

[ADR 0151](0151-statement-lines-per-template.md) gives each industry template its own statement lines.
The company file of gold holds one array per standard concept and no order of lines. So a reader
cannot tell which lines a bank shows, or in which order.

Every filing resolves every standard concept ([ADR 0142](0142-industry-template-per-filing.md)). So
silver holds bank concepts for commercial companies, where they mean something else: Walmart 2013
has a net interest income of −2,216 million USD, which is interest outside operations.

A **layout** is the ordered list of the lines of a statement. The choice binds the gold build, its
files, and the frontend.

## Assumptions

- A layout depends only on the template, not on the company.
- The frontend reads one more file per visit.

## Decision

1. **Gold publishes the layouts as one file, `layouts.json`.** The build writes it from the groups of
   the `xbrl` crate. The frontend holds no list of lines.
2. **A company file holds a concept of a template only if the company has that template.**
3. **The file of a bank holds no `GrossProfit` and no `OperatingIncome`.** Banks use these elements for
   other amounts, such as noninterest income.

## Amendment 1: The Form of `layouts.json`

Date: 2026-12-24. Decided by: the agent of
[STA-961](https://linear.app/state-machine/issue/STA-961), accessed 2026-12-24. Reason: the first
build of the file.

1. **The job `gold-export` writes the file, and no SQL builds it.** The rows come from
   `statement_layout` of the crate `xbrl`, which SQL cannot call. The file passes the checks of every
   other file. So `gold` depends on `xbrl`, and a change to the code of `xbrl` builds a new
   `gold-export` image.
2. **Each term holds `start`.** It is `true` for the start of a step. A start without a value gives no
   other line, and any other term without a value counts as its children or as 0. Without the field, a
   reader shows a wrong other line for a company with no value of `NetIncome`.
3. **The labels live in `gold`, with the words of the company page.** The labels of `xbrl` are names
   of concepts, such as "Operating Interest Income". A row of a page reads "Interest income". The
   `Revenue` of a bank reads "Net revenue".
4. **The frontend accepts the file before gold writes it.** Its Pages build fails on a kind of file
   that it does not know. The build of its branches `main` and `dev` must accept `layouts` first.

| Option for the source of the file | Second copy of the rows | New image after a change to `xbrl` |
| --------------------------------- | ----------------------- | ---------------------------------- |
| **A (chosen): `gold-export` calls `xbrl`** | Only the fixture, which a test compares | Yes. The build of the 4 `sec` images grows from 281 s to 336 s with `gold-export` ([ADR 0141](0141-one-image-key-per-crate.md)) |
| B: a generated file in the repository, compiled in | The file that readers get | Only after a change to the file |
| C: a SQL file | The rows in SQL | No |

## Amendment 2: The File of a Broker-Dealer Leaves Out Four Lines

Date: 2027-01-02. Decided by the agent of
[STA-880](https://linear.app/state-machine/issue/STA-880), accessed 2027-01-02. Reason:
[ADR 0151](0151-statement-lines-per-template.md), Amendment 8, makes `NetRevenue` the revenue of a broker-dealer.

This extends decision 3, from version 6 of the company file on. The file of a broker-dealer holds no `Revenue`, no
`CostOfRevenue`, no `GrossProfit`, and no `OperatingIncome`. The first three have another base than `NetRevenue`, which
each margin reads. `OperatingIncome` has no row, because the layout leads from `NetRevenue` to `PretaxIncome`. Silver
keeps the values.

STA-957 writes version 5, and STA-1134 writes version 6. Before gold writes a version, the API and the frontend must
accept it, and both must still accept the older one. If the API does not, each read of a company file fails, for every
company. If the frontend does not, the Pages build fails, and the site keeps its last good deployment.
[STA-1233](https://linear.app/state-machine/issue/STA-1233), accessed 2027-01-02, adds version 5 to the API and blocks
STA-957. [STA-1235](https://linear.app/state-machine/issue/STA-1235), accessed 2027-01-02, adds version 6 and blocks
STA-1134. Both readers reject a version that they do not know.

The assumption "A layout depends only on the template, not on the company" is open for some filings of a broker-dealer
or a real estate company. There, one line already holds the amount of another one (ADR 0151, Amendment 8, decision 3),
and `layouts.json` cannot show that. [STA-1234](https://linear.app/state-machine/issue/STA-1234), accessed 2027-01-02,
designs how a reader learns of it.

Consequence: of the latest 10-Ks of 10 broker-dealers, measured on 2027-01-02, four report an operating income that the file
leaves out. Three of the four also report a pretax income, which the file keeps.

## Amendment 3: The Files of Lenders and Funds Keep Every Line

Date: 2027-01-02. Decided by the agent of
[STA-1120](https://linear.app/state-machine/issue/STA-1120), accessed 2027-01-02. Reason:
[ADR 0151](0151-statement-lines-per-template.md), Amendment 9, gives the layouts of a lender and a fund no row for `Revenue`.

Decision 3 does not extend to the templates `lender`, `finance_company`, and `investment_fund`. Their files keep `Revenue`, `GrossProfit`, and
`OperatingIncome`. The five margins of a lender and of a fund are `null`, so no published ratio has a base that the page does not show.
`Revenue` stays, because the periods, the currency, and the growth read it. Of 85 companies with the template `lender`, 21 report it, and of 296 funds, 12 do. The counts are
from the latest 10-Ks in the SEC Financial Statement and Notes files of November 2025 to October 2026, read on 2027-01-02.

The assumption "A layout depends only on the template, not on the company" is open for some filings of these templates too. There, one line
already holds the amount of another one (ADR 0151, Amendment 9, decision 5).

## Amendment 4: Gold Derives No Gross Profit for a Utility, an Oil and Gas Company, and a Health Plan

Date: 2027-01-02. Decided by the agent of
[STA-1121](https://linear.app/state-machine/issue/STA-1121), accessed 2027-01-02. Reason:
[ADR 0151](0151-statement-lines-per-template.md), Amendment 10, leads the statement of these templates from `Revenue` less
`TotalCosts` to `OperatingIncome`, without a gross profit.

1. **A filed `GrossProfit` stays in the file, with its gross margin.** The element means the same as for an industrial company. So the
   reason of decision 3 does not hold here. The layout has no row for it.
2. **Gold derives no `GrossProfit` from `Revenue` and `CostOfRevenue` for these templates.** The gross margin is then `null`. The cost of revenue is
   often only one of several costs. National Fuel Gas (0000070145-25-000039) has 2,277.5 million USD of revenue in fiscal 2025 and a cost of revenue of 213.4, which is purchased gas. The derived
   gross margin is 0.906284, next to an operating margin of 0.357165.
3. **`OperatingExpenses` loses its derived value too**, because gold derives it from `GrossProfit`. It gets one only from a filed `GrossProfit`.

Of the latest 10-Ks of 161 such companies, measured on 2027-01-02:

- 7 report a gross profit: 2 utilities, 4 oil and gas companies, and 1 health plan. For Genie Energy and VIA Renewables, it equals the revenue less the
  cost of revenue, 124.7 and 141.6 million USD. All 7 keep the line.
- 31 report a revenue and a cost of revenue, and no gross profit: 10 utilities, 16 oil and gas companies, and 5 health plans. For 26 of them, our
  files hold both values, so a derived gross profit goes: 9 utilities, 15 oil and gas companies, and 2 health plans.
- 19 of these 26 also lose a derived `OperatingExpenses`: 7 utilities, 11 oil and gas companies, and 1 health plan. The other 7 have a filed value or no
  `OperatingIncome`.

| Option | Result |
| ------ | ------ |
| **A (chosen): the filed value only** | 26 companies lose a derived value, and 7 of these values are correct. They are named below |
| B: no `GrossProfit`, as for a bank | The 7 companies with a filed gross profit lose a correct figure |
| C: also the derived value | National Fuel Gas shows a gross margin of 0.906284 |

Consequence: a derived value that subtracts most costs goes too. Molina Healthcare loses a margin of 0.130718 for fiscal 2025, because its cost of
revenue holds its medical costs. The 10-K has no element for this figure.

**When a derived gross profit is correct.** It is correct if the cost of revenue holds all direct costs of the company. Direct costs are the costs to make or deliver
what it sells, such as production, energy, medical, and field costs. Depreciation, depletion, taxes, and administrative expenses do not count as direct costs here. A direct cost beside the cost of revenue does not count if it is less than 1% of it.
A derived `OperatingExpenses` is correct if its gross profit is.
An agent read the cost lines of the 26 income statements on 2027-01-02. 7 derived values are correct:

| Company | Derived gross margin | Costs in the cost of revenue |
| ------- | -------------------: | ---------------------------- |
| Energy 11 | 0.648 | Production |
| Energy Resources 12 | 0.451 | Production |
| Evolution Petroleum | 0.417 | Lease operation |
| Northern Oil & Gas | 0.809 | Production |
| Blue Dolphin Energy | 0.031 | Refining. Other operating expenses of 0.6 million USD stand beside it |
| Trupanion | 0.161 | Claims and other direct costs |
| Molina Healthcare | 0.131 | Medical care. A cost of services of 78 million USD stands outside it |

If depletion and production taxes count as direct costs, the first four fail. In the other 19, a direct cost stands beside the cost of revenue, such as the operations of
WEC Energy.

**No fixed rule finds the correct values yet.** One candidate derives the gross profit only if two conditions hold. The cost of revenue lies below an income total, and no direct cost of the fixed list of
`TotalCosts` stands beside it. It sorts 19 of the 26 correctly. It drops the correct value of Molina Healthcare. It keeps the wrong values of
Phoenix Energy One, Amplify, Matador, Gulfport, Berkshire Hathaway Energy, and National Fuel Gas. Their other costs stand under elements outside the list.

**Open: the owner decides before STA-1134 starts.** The decision covers every period of every company of the three templates. The 7 are the cases of the
latest 10-Ks. No one read older 10-Ks or 10-Qs. Either all derived values go, or STA-1134 first finds a fixed rule that derives only the correct ones.

**A comparison comes before the change.** [ADR 0188](0188-names-from-our-rules-sums-from-the-filing.md), decision 4, asks for it before a
present figure goes. STA-1134 compares `GrossProfit`, `OperatingExpenses`, and the gross margins of all companies of the three templates, with and without the
change. The change merges only if no score of the benchmark falls and no correct figure changes. A derived value that is correct by the definition above is such a
figure. Only the decision of the owner allows the loss of a correct derived value.

STA-1134 writes version 6, and the change comes with it. The order of the versions in Amendment 2 holds here too.
[STA-1236](https://linear.app/state-machine/issue/STA-1236), accessed 2027-01-02, adds version 6 to the frontend.

The assumption "A layout depends only on the template, not on the company" is open for these templates too. One line can hold
the amount of another one. STA-1234 designs how a reader learns of it.

## Options Considered

| Option | New line needs |
| ------ | -------------- |
| **A (chosen): a gold file from the groups** | A change in `xbrl` |
| B: a list in the frontend | A change in `xbrl` and in the frontend. The two lists can drift |
| C: the layout inside each company file | As A, but about 15,000 copies of five layouts |

For the concepts of another template:

| Option | A user who compares net interest income |
| ------ | --------------------------------------- |
| **A (chosen): leave them out of the company file** | Sees banks only |
| B: publish every concept | Sees two measures under one name |

## Consequences

- The schema version of the company files increases.
- On 2026-12-23, 23 of 707 banks with a fiscal year lose an `OperatingIncome` line, and 13 a
  `GrossProfit` line. Silver keeps the values.
- If the template of a company changes, the lines of its older periods change too.

## Sources

- Gold release of 2026-12-23 in `development`: the counts of banks, and 15,298 companies on 2026-12-04.
- [ADR 0056](0056-revenue-of-banks-utilities-and-producers.md): the value of Walmart 2013.

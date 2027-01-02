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

## Amendment 3: The File of a Utility, an Oil and Gas Company, and a Health Plan Has No Gross Profit

Date: 2027-01-02. Decided by the agent of
[STA-1121](https://linear.app/state-machine/issue/STA-1121), accessed 2027-01-02. Reason:
[ADR 0151](0151-statement-lines-per-template.md), Amendment 10, leads the statement of these templates from `Revenue` less
`TotalCosts` to `OperatingIncome`, without a gross profit.

This extends decision 3, from version 6 of the company file on. The file of a company with one of these templates holds no
`GrossProfit`, and gold derives none. Its gross margin is `null`. `OperatingIncome` stays. Silver keeps the values.

STA-1134 writes version 6. The order of the versions in Amendment 2 holds here too.
[STA-1236](https://linear.app/state-machine/issue/STA-1236), accessed 2027-01-02, adds version 6 to the frontend.

The assumption "A layout depends only on the template, not on the company" is open for these templates too. One line can hold
the amount of another one. STA-1234 designs how a reader learns of it.

| Option | Result |
| ------ | ------ |
| **A (chosen): no `GrossProfit`** | The file, the page, and the margin agree |
| B: the filed or derived value stays | The file shows a gross profit next to an empty gross margin. The cost of revenue is only a part of the costs of these companies |

Consequence: of the latest 10-Ks of 161 such companies, measured on 2027-01-02, 7 report a gross profit that the file leaves out.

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

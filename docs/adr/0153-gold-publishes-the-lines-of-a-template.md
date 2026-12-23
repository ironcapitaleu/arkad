# ADR 0153: Gold Publishes the Lines and the Layout of Each Template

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

# ADR 0211: A Filing Proves That It Has No Operating Income

| Field | Value |
| ----- | ----- |
| Date | 2026-12-28 |
| Decided by | The owner, for the reason "not reported" with a proof from the filing. The agent of STA-1142, for the rule |
| Ticket | [STA-1142](https://linear.app/state-machine/issue/STA-1142), accessed 2026-12-28 |

## Context

`OperatingIncome` has one alias, `OperatingIncomeLoss`. Many filers report no such line. Exxon Mobil and Johnson & Johnson
subtract all costs in one step and go straight to the pretax income (0000034088-24-000018, 0000200406-24-000013). Their
empty value is right. The empty value of a company whose line we miss looks the same, so the coverage counts both as a gap.

The silver layer has the finding `MissingRequired` with a reason, but only for the 11 required roll-ups. `OperatingIncome`
is not one of them. Its reason `Untagged` says that we found no value. It does not say that the filing has no line.

In this document, a **result** is a sum of the calculation linkbase that a revenue adds to and another line lowers.

## Assumptions

- A filer that shows a subtotal on its income statement also has a sum for it in its calculation linkbase.
- The 10-Ks of the first quarter of 2024 stand for the filings of other periods.

## Decision

1. **The filing gives the proof, with fixed rules and no list of companies.** All four parts must hold:
   - No fact of the filing is an operating income, for any period and in any dimensions.
   - At least one result with a label is the pretax income or comes after it. A line is also the pretax income if a sum holds only
     this line and subtracts the income tax.
   - No role has another result, apart from the gross profit and a net revenue.
   - No label of a sum names an operating result, and no label of a line below the pretax income or below a result after it does.
2. **If one part fails, the value has no reason.** An empty value without the proof still counts as a gap.
3. **The result is a finding, never a value.** `NotReported` names the filing and the standard concept. It is a filing row of
   `findings`. We compute no operating income of our own.

## Amendment 1: The Company File Names the Concept and the Proof

Date: 2026-12-28. Decided by: the agent of [STA-1142](https://linear.app/state-machine/issue/STA-1142), accessed
2026-12-28. Reason: "Open Questions" leaves the reason in the company file to a later part.

1. **The company file gets the optional key `not_reported`.** Each entry holds a standard concept and the accession
   number of the annual report that proves it. An optional key does not raise `schema_version`.
2. **The latest annual report decides.** Only the annual filings with the latest `period_of_report` count. Any of them
   can give the proof, because an amendment often holds no statement. The entry names the one filed last. If a newer
   annual report gives no proof, the entry goes away.
3. **A value wins over a proof.** A company with a value of the concept at that date or later gets no entry.
4. **Two dates up to 15 days apart count as one.** A Notes file gives the nearest month end, and an instance document
   gives the exact date. This holds for the dates in points 2 and 3.
5. **The source of the filing decides the proof.** The Notes reader sees fewer sums than the instance reader. So a
   Notes proof does not count if the filing has an instance document, also if the instance gives no proof.

An entry for each period is the alternative. A page shows one reason for one empty line, and the latest report answers
it. So the file holds one entry per concept.

Consequences:

- The silver rows exist from `TRANSFORM_VERSION` 72 on. So most companies get the key only after a full silver replay.
- A company without an entry can still have an empty value. Gold then does not know why.

## Amendment 2: A Filing Proves That It Has No Earnings per Share

Date: 2026-12-29. Decided by: the agent of [STA-1142](https://linear.app/state-machine/issue/STA-1142), accessed
2026-12-29. Reason: a company whose shares all belong to one parent files a 10-K for its bonds, and has no amount per share. Its
empty earnings per share count as a gap.

1. **The filing gives the proof.** All three parts must hold:
   - A sum of the calculation linkbase has the net income as its total or as a line.
   - No fact is an income per share or per unit, for any period and in any dimensions. The name of the element decides, so an element
     of the filer counts too. A text counts too. Without this rule, two more filings give the proof, and both are wrong: TV Channels
     Network (0001952670-26-000018) and Global Asset Management Group (0001477932-26-005182). Their only text on earnings per share
     describes how they compute a loss per share.
   - No fact is an average number of shares or units.
2. **The proof covers the basic and the diluted amount together.** A filing that reports only one of them proves nothing.

Measured on 2026-12-29 on the Notes files `2026_02` and `2026_08`. 100 filings of 79 companies give the proof, and 30 of them are 10-Ks.
Nearly all of them are subsidiaries, cooperatives, Federal Home Loan Banks, or companies before their first listing or after a takeover.
Two have earnings per share in another filing: Tri Pointe Homes before its takeover, and Obsidian Therapeutics in its prospectus.

| Option | Result |
| ------ | ------ |
| **A (chosen): the three parts** | Qwest (0000068622-26-000005), Wisconsin Electric Power (0000107815-26-000003), and Athene (0001527469-26-000013) get the reason |
| B: A without the first part | Also covers an amendment without statements. The 10-K/A of Lesaka Technologies holds the net income only next to the pay of its managers (0001562762-26-000013) |
| C: the unit of the fact decides, not the name | A Notes file gives an amount per share the unit `USD`, so C finds nothing there |

Consequences:

- Some correct filings prove nothing, so their empty value has no reason. Examples:
  - A filing with a net income per share of an acquired company.
  - A filing with an average number of shares for a plan of its parent.
  - A filing with a text that says why it reports no earnings per share.
- `TRANSFORM_VERSION` goes to 85. Stored units get the finding only after a full replay.

## Amendment 3: A Filing Proves That All Its Cash Is Restricted

Date: 2027-01-02. Decided by: the agent of [STA-1142](https://linear.app/state-machine/issue/STA-1142), accessed
2027-01-02. Reason: some companies hold only cash that a contract ties to a purpose. Their empty cash counts as a gap.

1. **The filing gives the proof.** Both parts must hold:
   - The filing names no other cash. No fact at an instant has an element that starts with `Cash` or is a part of the cash, such as the
     deposits in banks. The closing cash with restricted cash does not count. Apart from restricted cash, no line that the
     calculation linkbase adds to the total assets or the current assets has the word "cash" in its name.
   - At each date of the balance sheet, the lines with restricted cash add up to the closing cash, within the rounding. If one of
     these dates has no closing cash, the filing proves nothing.
2. **A line is restricted cash by its name and its labels.** Its name starts with `RestrictedCash`. A name or a label ends the proof if it
   has the word "cash" before "restricted" or without it. It also ends the proof if it negates "restricted", as in "unrestricted". So
   "Cash, restricted" also ends it, although it names no free cash. A label such as "Restricted cash, cash and cash equivalents" does
   not end it. Its word order is the one of "Restricted cash and cash equivalents". The Notes files `2026_02` and `2026_08` have no
   such label.
3. **The filing gets a reason, and no value.** A zero would say that the filer reports an amount, and it reports none.

Measured on 2027-01-02 on the Notes files `2026_02` and `2026_08`. Six filings of four companies give the proof: Antero Resources
(0001104659-26-013386), Sabine Pass Liquefaction (0001499200-26-000002 and 0001499200-26-000012), Cheniere Corpus Christi Holdings
(0001693317-26-000003 and 0001693317-26-000009), and Evofem Biosciences (0001493152-26-038328).

| Option | Result |
| ------ | ------ |
| **A (chosen): the two parts** | The four companies above get the reason |
| B: each element with the words "restricted cash" is a line with restricted cash | `CashAndCashEquivalentsAndRestrictedCashAtCarryingValue` of Mynd.ai holds free cash too (0001708441-26-000102). B alone would call it restricted |
| C: no element at an instant has the word "cash" in its name | No filing gives the proof. Each of them has an element such as `DerivativeCollateralRightToReclaimCash` or `FutureNetCashFlowsRelatingToProvedOilAndGasReservesNetCashFlows` |

Consequences:

- A filing with an element such as `CashSurrenderValueOfLifeInsurance` proves nothing, so its empty cash has no reason.
- `TRANSFORM_VERSION` goes to 97. Stored units get the finding only after a full replay.

## Options Considered

Measured on 2026-12-28 on the 3,987 10-Ks of `2024q1_notes.zip`, with the code of this ADR. 958 of them have no fact of the element.

| Option | Result |
| ------ | ------ |
| **A (chosen): the calculation linkbase, the facts, and the labels** | 444 proofs. The labels of the income statements name no operating result of the company in any of them |
| B: no fact with the element | Also covers each filer with the line under another element. Eastman Chemical shows earnings before interest and tax, with its own meaning (0000915389-24-000016) |
| C: A without the labels | SWK Holdings labels a cost total "Income from operations" (0001552781-24-000162), and Monarch Casino a gross profit (0001558370-24-002025). C gives both the wrong reason |
| D: a list of companies | Goes out of date when a filer changes its statement |

## Consequences

- A segment value of the operating income stops the proof, although the statement can lack the line. Such a filing keeps an empty value
  without a reason.
- A filing without a calculation linkbase, such as most filings before the third quarter of 2013, proves nothing. The same
  holds for a filing without labels.
- The Notes reader keeps only some groups of `cal.tsv`. The instance reader keeps each role. So a subtotal in a role of a note can
  stop the proof for an instance, and not for the same filing in a Notes file.
- A label such as "Operating losses" for another item stops a correct proof, as for Wells Fargo (0000072971-24-000064).
- A filer can add a negative cost to a subtotal and subtract no line. The rule does not see such a subtotal. Of the proven 10-Ks,
  none has one.
- Older filings get the finding only after a full replay with the new `transform_version`.

## Open Questions

- The gold layer does not read the finding yet. STA-1142 adds the reason to the company file.
- Other figures, such as `GrossProfit`, can need the same proof.

## Sources

- The filings above, by accession number, and the Notes file `2024q1_notes.zip` of the SEC, read on 2026-12-28.

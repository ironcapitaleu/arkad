# ADR 0177: Capital Expenditures Come From the Filed Sums, and Are Zero if None Are Reported

| Field | Value |
| ----- | ----- |
| Date | 2026-12-25 |
| Decided by | The product owner chose the zero in the free cash flow session. The agent of STA-850 chose the rest |
| Ticket | [STA-850](https://linear.app/state-machine/issue/STA-850), accessed 2026-12-25 |

## Context

Of 6,139 active companies, 3,008 have no trailing free cash flow. Most of them lack `CapitalExpenditures`.
[ADR 0176](0176-investing-sums-from-the-linkbase-of-the-filer.md) names the causes and picks the source: the
calculation linkbase of the filer, which says which lines add up to which total. It leaves open how a rule sorts
the lines, and when the value is 0.

A **filed sum** is a total of that linkbase with its lines. It is **proven** if the values of the lines give the
filed value of the total, within the rounding of the values.

The rules before this decision read lists of elements. No list can hold the elements that filers add themselves, and
a list cannot show that a statement has no purchase of property.

## Assumptions

- A filer shows each purchase of property as a line of its cash flow statement, or in an "other" line. A filing with
  a purchase in a note only shows that this is false.
- The name of an element says what its line holds. Filers build their own names from the words of US GAAP.
- The annual reports of one quarter stand for the other quarters.

## Decision

1. **If the present rules give no value, the filed sum of the investing cash flow gives it.** The sum must be proven.
   If the filing reports no investing cash flow, or 0, the sum of the whole cash flow statement takes its place.
2. **The words in the name of an element sort its line.** One list serves the elements of US GAAP and of the filer.
   The counted lines are purchases of property, plant, equipment, real estate, and software.
3. **The value is 0 if no line is counted and no line is unclear.** The rule has its own ID,
   `us-gaap/none-reported/capital-expenditures@1`, so a reader can tell "none reported" from a filed 0.
4. **An unclear line stops the zero.** Examples are "other investing activities", "purchase of assets", and a net
   line that is cash in.
5. **A purchase of intangible assets does not count and does not stop the zero**, as in
   [ADR 0166](0166-sum-of-the-capital-expenditure-lines.md).
6. **Both values are of the weakest kinds.** A newer one gives way to an equal or higher value of another kind, as in
   [ADR 0161](0161-a-weaker-value-gives-way-to-a-filed-total.md). A fourth quarter still needs a year and nine
   months of one kind. The one exception: nine months with none reported fit every year, because they subtract
   nothing. A year with none reported does not fit nine months that have a value.

## Options Considered

Measured on 2026-12-25 on the 3,953 filings of the Notes file `2024q1` that are a 10-K, 10-K/A, or 10-KT
and have a full year of operating cash flow.

| Option | Filings with a value |
| ------ | -------------------- |
| The present rules alone | 2,967 (75%) |
| Filed sums, with no zero | 3,327 (84%) |
| **Filed sums, with the zero (chosen)** | 3,834 (97%) |
| Zero for every filing without a value | 3,953 (100%), but 72 have an unclear line and 28 have no proven sum |

- **Filed sums against the present rules.** For 2,819 filings, a script gave both values. In 2,660 they are equal. In
  most of the others, the filed sum is higher, because the present rules miss a line. For Entergy, they give 35 million USD
  and miss 4,441 million of capital improvements (0000065984-24-000012).
- **The zero against the present rules.** Of the filings with a value above 0 today, the script gave one a zero: Alpha
  Pro Tech, with 0.8 million USD. Its purchase of property is a line directly under the change in cash. So the rule also
  sorts the lines of the whole statement.
- **Replace the present rules.** Not chosen here. It changes the values of about 160 of 2,819 filings, and each
  change needs a reason. The filed sum only fills a gap, so no present value changes inside one filing.
- **A list of elements in place of words.** Not measured. The counted lines of 463 filings without a value today use 200
  elements, and 157 of these occur once.

## Consequences

- 119 of the 3,953 filings still have no value: 72 have an unclear line, 28 have an investing cash flow whose lines
  do not give it, 6 have only a net line that is cash in, and 13 have another reason. An empty value is right for them.
- For a real estate company, the purchase of properties counts as capital expenditures. Its free cash flow can be
  far below 0 in a year of growth.
- For a bank or an insurer, the value is right and says little, because its operating cash flow holds the
  business itself.
- A wrong name leads to a wrong value. `xers_ProceedsPaymentsFromCapitalExpenditures` starts like cash in, and is a
  purchase (0001867096-24-000031). The rule reads this form as a net line.
- The present rules and the filed sum can count different lines in two filings of one company. Then their kinds
  differ, and the fourth quarter stays empty.

## Open Questions

- 44 of the 2,819 filings have a present value above the filed sum. For example, Williams has 4,313 million USD against
  2,516 million in its cash flow statement (0000107263-24-000019). The present rules read an amount of a note there. A
  ticket must decide if the filed sum goes first.
- How the zero helps the 470 companies of ADR 0176 that report the line only in some periods depends on their quarterly
  reports. The replay shows how many get a trailing value.

## Sources

- `https://www.sec.gov/files/dera/data/financial-statement-notes-data-sets/2024q1_notes.zip`, read on 2026-12-25. The
  scripts and the program that ran the pipeline on this file were not committed.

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
2. **The words in the name of an element and the direction of its cash sort the line.** One list serves the elements
   of US GAAP and of the filer.
   The counted lines are purchases of property, plant, equipment, real estate, and software.
3. **The value is 0 if no line is counted and no line is unclear.** The rule has its own ID,
   `us-gaap/none-reported/capital-expenditures@1`, so a reader can tell "none reported" from a filed 0.
4. **An unclear line stops the zero.** Examples are "other investing activities", "purchase of assets", and a net
   line that is cash in. A purchase that any investing sum of the filing names stops it too, also if that sum proves
   nothing.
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
| Filed sums, with no zero | 3,329 (84%) |
| **Filed sums, with the zero (chosen)** | 3,830 (97%) |
| Zero for every filing without a value | 3,953 (100%), but 76 have an unclear line and 28 have no proven sum |

- **Filed sums against the present rules.** For 2,819 filings, a script gave both values. In 2,660 they are equal. In
  most of the others, the filed sum is higher, because the present rules miss a line. For Entergy, they give 35 million USD
  and miss 4,441 million of capital improvements (0000065984-24-000012).
- **The zero against the present rules.** Of the filings with a value above 0 today, the script gave one a zero: Alpha
  Pro Tech, with 0.8 million USD. Its purchase of property is a line directly under the change in cash. So the rule also
  sorts the lines of the whole statement.
- **Replace the present rules.** Not chosen here. It changes the values of about 160 of 2,819 filings, and each
  change needs a reason. The filed sum only fills a gap, so no present value changes inside one filing.
- **A list of elements in place of words.** Not measured. In 463 filings with a counted line, the alias list and the
  line total give no value. Their counted lines use 200 elements, and 157 of these occur once. The parts total gives a
  value for some of the 463.

## Consequences

- 123 of the 3,953 filings still have no value, and an empty value is right for them:
  - 76 have an unclear line.
  - 28 have an investing cash flow whose lines do not give it.
  - 7 have only a net line that is cash in.
  - 12 have another reason, such as a statement that does not add up.
- For a real estate company, the purchase of properties counts as capital expenditures. Its free cash flow can be
  far below 0 in a year of growth.
- For a bank or an insurer, the value is right and says little, because its operating cash flow holds the
  business itself.
- **A misleading name can lead to a wrong value.** The cash-out lines of the filings with a proven investing sum and a
  zero used 98 elements. A check of the names found two purchases with a name of cash in, such as
  `ProceedsFromAcquisitionOfPropertyAndEquipment` with 36 million USD (0000950170-24-021154). So a name of cash in
  counts only for a line that is cash in. The words `acquired`, `acquisition`, `invest`, and `lease` alone say nothing
  about a line, so the list does not hold them. It holds `investments`, so a line such as "investments in ships" counts
  as no purchase of property. It also holds `deposit` and `advance`, so a deposit on
  equipment counts as no purchase if its name does not say what it is for.
- An element with `IntellectualProperty` in its name is unclear, because the name also holds `property`. It stops the
  zero, although decision 5 does not ask for that.
- **The rounding can hide a small line.** With 20 lines in millions, a missing line of up to 10 million USD still counts
  as proven. If the linkbase names a purchase and the filing gives it no value, the value can then be a wrong 0.
- **An unclear line can stay unseen.** The rule does not read a line outside a proven investing total that is not 0. It
  also does not read an unclear line below a subtotal that does not add up, if the name of the subtotal is clear.
  The rule skips a line that combines investing and financing, so a purchase in it stays unseen. `2024q1` has no such
  line in a cash flow statement.
- **A net line can make the value too low or too high.** If the filer reports only the net of purchases and sales, and it is cash
  out, the rule counts the net. If the linkbase also proves the purchase and the proceeds below it, the rule counts the
  purchase. The name of the proceeds must start with `Proceeds`. In `2024q1`, this changes one filer: Avis Budget has
  15,458 million USD in place of 7,346 million (0000723612-24-000007). Terreno Realty deducts assumed debts below a
  purchase, not proceeds, so its cash line counts (0001476150-24-000004). Proceeds split a net line even if another
  line below it is unclear or an assumed debt. The value can then be too low or too high.
- **A mixed line can make the value too high.** If one line holds property and intangible assets, and the linkbase does
  not split it into clear lines, the rule counts the whole line.
- **The Notes reader must also keep the group of the whole cash flow statement.** It keeps only the groups with an
  investing total, so decision 1 gives no value for a filing without one until the reader keeps both.
- **A sum that is no cash flow statement can count as one.** If the filing reports no investing total, a measure of the
  filer that starts from the operating cash flow can prove a wrong 0.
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

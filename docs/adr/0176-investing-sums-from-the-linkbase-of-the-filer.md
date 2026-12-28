# ADR 0176: The Investing Sums Come From the Calculation Linkbase of the Filer

| Field | Value |
| ----- | ----- |
| Date | 2026-12-25 |
| Decided by | The product owner, in the free cash flow session |
| Ticket | [STA-1075](https://linear.app/state-machine/issue/STA-1075), accessed 2026-12-25 |

## Context

Of 6,139 active companies, 3,131 have a trailing free cash flow, and 3,008 have none. The latest annual filing
of each of the 3,008 shows these causes:

| Cause | Companies |
| ----- | --------- |
| The filing has a property line under an element or a basis that no rule counts | 1,024 |
| The filing names every line, and none is a purchase of property | 275 |
| The investing cash flow is 0 or not reported | 568 |
| The property line is only in some of the needed periods | 470 |
| No four quarters, or no usable annual cash flow statement | 574 |
| A line that the measurement could not sort, such as "other" | 97 |

Of the 1,024, 850 use a standard element or basis that no rule counts, and 174 use only an element that no list
names, often one of their own. A longer list of elements never ends, because each filer can add its own.
The next two causes need proof that the statement is complete.

A **calculation linkbase** says which elements add up to which total, with a weight of 1 or -1. Two kinds
exist. The one of US GAAP is the same for every filer, and `xbrl` holds it as the calculation tree. The one of
the filer belongs to one filing, and it also holds the elements of the filer. The **investing sums** are the
part of it that adds up to the investing cash flow.

The choice binds the tickets that follow STA-1075: the fetch of the linkbase in the daily run, the rule for
`CapitalExpenditures`, and the check of its coverage.

## Assumptions

- The linkbase of a filing shows every line of its cash flow statement. A sum that differs from the filed total
  shows a filing where this is false.
- The SEC keeps `cal.tsv` in the Notes files, with the same columns.

## Decision

1. **The rule for `CapitalExpenditures` finds the lines in the investing sums of the filing.** It does not
   guess from a list of elements which lines belong to the investing cash flow.
2. **For a filing of the Notes files, the sums come from `cal.tsv`.** For a filing of the daily run, they come
   from the calculation linkbase in its folder.
3. **The present rules stay for a filing without these sums.** This holds for almost every filing before
   `2013q3`.

A later ADR holds the rule itself: how it sorts the lines, and when the value is 0.

## Amendment 1: The Stored Calculation File

Date: 2026-12-25. Decided by the agent of [STA-1082](https://linear.app/state-machine/issue/STA-1082), accessed
2026-12-25. Reason: decision 2 names the source of the sums, but not how the daily run stores it, nor when a filing
can lack it.

1. The run stores the one `_cal.xml` of the folder, or the one `.xsd` if there is no `_cal.xml`. Both get the key
   `cal.xml` and the type `raw_xbrl_calculations`, so a reader must expect both, and a `.xsd` without sums.
2. If the SEC answers 404, or a content type other than XML, the run keeps the filing without the file, because the
   instance is complete without it. A folder without exactly one candidate also gives no file and no error.
3. Every other failure, such as a 403 or a 503, fails the filing. The SEC can still serve the file later, and a filing
   kept without it gives no error that starts a rerun.

While one calculation file keeps failing and its date is in the window of the run, the run exits with code 1, and
silver does not start. The label file has the same effect.

## Amendment 2: The Reader Also Keeps the Groups of the Whole Statement

Date: 2026-12-25. Decided by the agent of [STA-850](https://linear.app/state-machine/issue/STA-850), accessed
2026-12-25.

[ADR 0177](0177-capital-expenditures-from-the-filed-sums.md) needs the whole statement if a filing reports no
investing cash flow, or 0. It also looks there for a purchase before it gives a zero. So the reader also keeps
each group that has the operating cash flow as a line. This replaces the first consequence. In the last
consequence, 495 filings of `2024q1` without any kept sum take the place of the 978.
This also answers the second open question: the transform keeps the cash flow group of the 405 filings.

For `2024q1`, the reader keeps 165,316 rows of 5,267 filings. After the read, the process holds 88 MB more
than without these rows, and the read takes 1.5 s longer. The 12 MB of the first consequence are the
change of the peak, for the groups with an investing total alone.

### Sources

- The rows, the memory, and the time: a local program that ran `NotesMaps::read` at `46bfcf0` on `2024q1` three times with
  and three times without the `cal` rows, on 2026-12-25.

## Amendment 3: The Labels Come From the Schema of a Filing Without a Label File

Date: 2026-12-28. Decided by the agent of [STA-850](https://linear.app/state-machine/issue/STA-850), accessed
2026-12-28.

**Reason.** A filer that puts its linkbases into its `.xsd` has no `_cal.xml` and no `_lab.xml`. Amendment 1 stores this `.xsd` as
`cal.xml`, so the transform reads its sums, but not its labels. The rules that read a label then decide without it. Of 5,574
stored 10-K and 10-Q filings of the daily run, 960 have a `cal.xml` and no `lab.xml`. One is the 10-Q of Cousins Properties
(0000025232-26-000079). Its line "Capital expenditures" has 180 million USD for nine months of 2025. Without the label, the
capital expenditures are 428 million, because the purchases of real estate count too.

**Decision.**

1. If a filing has no stored label file, the transform reads the labels in its calculation file.
2. If the filing has a label file, only that file gives labels.
3. If the calculation file is not UTF-8 or not XML, it gives one finding, `InvalidCalculationFile`, and none for the labels.
4. The word `consideration` in a label no longer says that a line is another purchase. Only `contingentconsideration` does. The
   word says that the filer paid something, not what it bought. A schema or a label file also gives the labels of the notes, such
   as "Total consideration for asset purchase" of Ascent Solar (0001193125-26-451929). Its cash flow statement says "Payments
   on purchase of assets", so the line still counts.

This widens decision 4 of Amendment 2 of [ADR 0177](0177-capital-expenditures-from-the-filed-sums.md), which names the sources of the
labels, and it narrows the words of its decision 1.

**Options.**

| Option | Result |
| ------ | ------ |
| **Read the labels in the stored calculation file (chosen)** | Needs no new request and no new file. Works for each stored filing |
| Store the `.xsd` a second time as `lab.xml` | Holds the same bytes twice, and needs a new fetch of each old filing |

**Consequences.**

Measured on 2026-12-28. The first three results and the 75 proofs are from the 960 filings, once without the labels and
once with them:

- 35 values appear in 11 filings. 32 are of `PretaxIncome`, because the label names the income before the tax
  ([ADR 0185](0185-the-tax-line-proves-a-pretax-income-part.md), Amendment 3), as for Range Resources (0001193125-26-434351). 3 are
  of `CapitalExpenditures`.
- 10 values of `CapitalExpenditures` change in 7 filings. No value disappears.
- In four of the 7, the filer has its own line "Capital expenditures", so the real estate next to it leaves the sum
  ([ADR 0177](0177-capital-expenditures-from-the-filed-sums.md), Amendment 4). These are Cousins, Getty Realty, Sealy Industrial
  Partners IV, and Vivmark. In the other three, the label of a general name says that the line is another purchase (Amendment 2 of
  that ADR).
- Decision 4 changes no value of `CapitalExpenditures` in the Notes files 2026_02, 2026_05, and 2026_08. It also applies to a
  filing with a label file. Of the 5,574 stored filings, 748 have a label file and a value for an element with the word
  `productiveasset`. In 11 of them, a label of such an element has the word `consideration`, and no value changes.
- **Known limit.** A takeover on a line with a general name counts if its labels have no other word for a takeover than
  `consideration`.
- The members of these filings also get their labels.
- 75 of the 960 filings now prove that they report no operating income
  ([ADR 0211](0211-a-filing-proves-that-it-has-no-operating-income.md)), because that proof needs a label. A script
  searched the names and labels of all lines of the 75 income statements for an operating result. The agent read each hit and each
  subtotal. The hits are lines of other income, one pretax income, and one heading. None is an operating income.
- `TRANSFORM_VERSION` goes to 74. The stored values change only after a full replay.

### Sources

- A local program that ran `ParseInstanceFiling` and `StandardizeFiling` on the stored files of the 960 filings, on 2026-12-28.
  This program also held the change of [#1164](https://github.com/ironcapitaleu/arkad/pull/1164), accessed 2026-12-28, which was not
  on `main`. A second run on the 19 filings with a change, without #1164, gave the same changes. A third run with
  decision 4 removed the change of Ascent Solar. The programs were not committed. A last run
  on the same day compared this change with `main` at `42af0a1`, which holds #1164. It gave the same values and the 75 proofs. The
  script for the 75 income statements read their schemas.
- Decision 4 on other filings: a query on `mirror_filed_amounts` and `mirror_filings` gave the filings with an element
  `productiveasset`, and a file listing gave the 748 with a label file. A script read their label files and found the 11. A
  local program ran the 11 filings and the three Notes files, once with the old word and once with the new one, on 2026-12-28. It
  ran without the change of #1164. The other 737 filings have no label with the word, so the program did not run them.

## Options Considered

Measured on 2026-12-25 on the latest annual filing of each company. A **control** company has a value for
`CapitalExpenditures` today. A **gap** company has none.

| Option | Control filings whose sums give the filed total | Gap filings whose sums give the filed total |
| ------ | --- | --- |
| **Linkbase of the filer (chosen)** | 128 of 130 | 115 of 128, and 115 of 130 with an unnamed element |
| Calculation tree of US GAAP | 65 of 130 | 49 of 128 |
| More elements in the present rules | Not measured: it has no sums | The last such rule reaches at most 92 companies ([ADR 0173](0173-capital-expenditures-from-the-parts-of-property-and-equipment.md)) |

The first two rows use the same filings. The control filings are a random sample of all companies with a value.
The 128 gap filings are a random sample of the 850, and the 130 are one of the 174. The tree was not measured
on the 130, because it does not hold most of their elements.

- **The linkbase of the filer** also shows if a statement is complete. A second measurement read the
  gap companies that report no standard element for a purchase of property. It took all 533 filings that have
  investing sums and name no property line in them. For 413, the sums give the filed total. In the table of
  causes, 266 of them are in the second row, 59 in the third, 86 in the last, and 2 in the first. Of the other
  120, 101 have no full year, 10 have no investing total, and 9 do not add up.
- **The tree of US GAAP** does not hold the elements of the filer, so half of the statements stay incomplete.
- **More elements** help one group of filers at a time.

Coverage of `cal.tsv` in the filings of the selected forms:

| Notes file | Filings | With `cal` rows |
| ---------- | ------- | --------------- |
| `2013q1` | 6,556 | 94 |
| `2013q2` | 8,794 | 89 |
| `2013q3` | 7,674 | 7,096 |
| `2014q1` | 6,888 | 6,844 |
| `2024q1` | 5,762 | 5,605 |

## Consequences

- The transform keeps only the groups with an investing total. For `2024q1`, this adds 12 MB of memory and
  1.8 s.
- In `2024q1`, 821 filings have `cal` rows and no US GAAP investing total as a parent. 282 report in IFRS. 405
  have a cash flow statement without an investing part. In 82, the total has no lines below it. 51 have no sums
  for the cash flow, and 1 has no investing total among its sums.
- The daily run fetches one more file per filing. In a sample of 240 filings, 47 have no `_cal.xml`, only the
  `.xsd`. In a second sample of 240, all 30 filings without a `_cal.xml` hold the linkbase in their `.xsd`.
- The decision does not fill the 574 companies without four quarters or a usable statement. For the 470 with
  missing periods, it helps only if the other filings name the purchases under another line.
- Of the 568 companies with an investing cash flow of 0 or none, the investing sums prove a complete statement
  for 59, and for 12 they do not. The script could not read 16 filings. The linkbase of the other 481 has no
  investing sums. In a random sample of 130 of them, the lines of their cash flow group give the filed change in
  cash for 123. So these 123 have no line without a value. The other 7 can lack one.
- Two rules exist for one concept. The present rules serve almost every filing before `2013q3`, and each later
  filing without investing sums. In `2024q1`, these are 978 of 5,762 filings.

## Open Questions

- The daily run must also read a linkbase inside a `.xsd`, or it misses 12% to 20% of the filings. The ticket of
  the fetch, [STA-1082](https://linear.app/state-machine/issue/STA-1082) (accessed 2026-12-25), covers the
  file. The ticket of the rule, [STA-850](https://linear.app/state-machine/issue/STA-850) (accessed
  2026-12-25), covers its parse.
- The 405 filings without an investing part look like filings without a linkbase, because the transform keeps
  no group for them. The ticket of the rule decides if it keeps their cash flow group too.
- IFRS filings need the IFRS totals. No ticket covers them yet.
- The same source can replace other lists of elements, such as those for debt. The measured result of this
  rule decides.

## Sources

- `https://www.sec.gov/files/dera/data/financial-statement-notes-data-sets/<period>_notes.zip`, `cal.tsv` and
  `sub.tsv`, read on 2026-12-25. The scripts were not committed.
- The instance and the linkbases of the latest annual filings, read from
  `https://www.sec.gov/Archives/edgar/data/` on 2026-12-25.
- The screener file of the site with `as_of` 2026-12-24, read on 2026-12-25.
- `NotesMaps::read` at `e088434`, on the small tables of `2024q1`.

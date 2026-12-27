# ADR 0187: The Cash Line of the Balance Sheet

| Field | Value |
| ----- | ----- |
| Date | 2026-12-26 |
| Decided by | The agent of STA-1107 |
| Ticket | [STA-1107](https://linear.app/state-machine/issue/STA-1107), accessed 2026-12-26 |

## Context

Some filers report the cash line of their balance sheet with
`CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents`. This **wider element** holds the restricted cash too, and
it belongs to the end of the cash flow statement. So `CashAndEquivalents` has no value for these filers. Celanese,
Lincoln National, BorgWarner, and Restaurant Brands are examples.

An alias would be wrong. Many filers use the wider element only in the cash flow statement, where it adds restricted
cash from other lines of the balance sheet.

## Assumptions

- A filer with a material amount of restricted cash reports that amount.
- The filings of 2026 stand for the filings of other years.

## Decision

1. **The wider element counts as the cash if it is the cash line of the balance sheet.** The calculation linkbase of the
   filer must add it to `AssetsCurrent` or `Assets`, and the lines must give the filed total. The same sum holds no
   other cash line with a value.
2. **An amount of restricted cash blocks the rule.** It counts at any instant and in any dimensions of the filing.
3. **The value has the scope `CanIncludeRestrictedCash`.** So a filed total of an older filing goes first, and a
   reader of silver can tell the two apart. A narrow part or a line total of an older filing gives way to the new value.
   Gold takes the value.
4. **The rule only fills a gap.** An instant with a candidate of `CashAndEquivalents` keeps it.
5. **The rule has its own ID, `us-gaap/balance-line/cash-and-equivalents@1`.**
6. **The Notes reader also keeps each group of `cal.tsv` in which such an element is a line.**

The element with the cash of disposal groups does not count, because it holds two extra amounts.

## Options Considered

| Option | Result |
| ------ | ------ |
| **A (chosen): the linkbase shows the line on the balance sheet** | Gives a value for the four companies above |
| B: the wider element as an alias | Wrong for each filer that uses it only in the cash flow statement |
| C: the label of the line in `pre.tsv` | Labels are free text. The daily path reads no presentation file and keeps only the labels of members |

**Check of option A.** The code of option A ran on the Notes files of 2026-02, 03, 04, 05, 07, 08, and 10. It gives
1,593 values of 372 companies. For 1,488 of them, the label on the balance sheet names no restricted cash. For 100
values of 26 companies, such as BorgWarner, it does, but the filing reports no amount of it. For five, the balance
sheet shows no label for the element.

## Consequences

- 302 companies get a cash value for 1,220 quarters or years that the release of 2026-12-26 lacks.
- Four dates of three companies change, because a newer filing now replaces a narrow part of an older one. Bank of Marin
  goes from 35.2 to 225.3 million USD for 2025-12-31 (0001403475-26-000028). Birchtech goes from 2.2 to 2.245 for
  2025-12-31 (0001477932-26-003054) and from 3.5 to 3.456 for 2024-12-31 (0001477932-26-001835). Advanced Biomed goes
  from 2.867 to 0.031 for 2025-06-30. The old value is a narrow part of the full cash of 2.904. The newest 10-K
  (0001213900-26-109029) moves 2.873 of the full cash to discontinued operations, and 0.031 stays.
- A narrow part of the same filing keeps its place, also if the balance sheet has a larger cash line. CF Industries is an
  example, with 629 instead of 1,982 million USD for 2025-12-31 (0001324404-26-000007).
- For the 26 companies whose label names restricted cash, the cash can hold an unknown amount of it. The scope says so, and the
  explanation of the rule in the public files says so too.
- A filer that reports an amount of restricted cash and uses the wider element for its cash line still gets no value.
- The Notes reader drops all sums of a filing if a kept row of `cal.tsv` is broken. Decision 6 keeps more rows, so a
  broken row in a sum of the balance sheet also stops the other rules that read these sums. For `2024q1`, the reader
  keeps 263,710 rows in place of 253,711.
- Stored units get the values only after a full replay.

## Sources

- The Notes files `2026_02`, `2026_03`, `2026_04`, `2026_05`, `2026_07`, `2026_08`, and `2026_10` of the SEC, with their
  files `cal.tsv` and `pre.tsv`, read on 2026-12-26.
- The filings 0001306830-26-000031 of Celanese, 0000059558-26-000016 of Lincoln National, 0000908255-26-000011 of
  BorgWarner, and 0001618755-26-000009 of Restaurant Brands.
- The release of the gold files of 2026-12-26.

## Amendment 1 (2026-12-27): The Limit "Only Fills a Gap" Ends Later

Decided by the owner. The agent of STA-1107 decided that a filed total still goes first.
[ADR 0188](0188-names-from-our-rules-sums-from-the-filing.md) lets the proven cash line replace a narrow part or a line
total that is only a part of it. The reason is a narrow part next to a larger cash line, as for CF Industries. A filed
total still goes first, because the cash line can hold restricted cash.

The limit of decision 4 holds until the step of ADR 0188 for the cash merges. Then the consequence that a narrow part keeps
its place ends too.

## Amendment 2 (2026-12-27): A Cash Line That Equals the Wider Element

Decided by the agent of STA-1107.

**Context.** Some filers report the cash line of the balance sheet with an element that is neither the standard concept nor the
wider element. For Target it is `CashCashEquivalentsAndShortTermInvestments`, with 5,411 million USD
(0000027419-26-000042). The definition of this element also covers short-term investments, so it is no alias. The cash flow
statement of Target ends with the wider element, also with 5,411 million USD. So the line holds cash and cash equivalents only.

**Decision.**

1. **A line with another element counts as the cash if its value equals the wider element.** The name of the line must hold
   `Cash`. The linkbase must add the line to `AssetsCurrent` or `Assets`, and the lines must give the filed total.
2. **It must be the only cash line of the sum with a value.** A line counts as another one if its name holds `Cash`, or if it is
   one of the shares of cash, for example `InterestBearingDepositsInBanks`.
3. **An amount of restricted cash still blocks the rule** (decision 2 above). Otherwise the line of Antero Resources would
   count: its only cash line is `RestrictedCashCurrent` (0001104659-26-013386).
4. **The wider element as a line goes first.** The rule ID, the scope, and the limit "only fills a gap" stay.
5. **The Notes reader also keeps each group of `cal.tsv` in which `AssetsCurrent` or `Assets` has a line with `Cash` in its name.**

**Options.** Measured on 2026-12-27 with a script that models the rule, on the Notes files `2026_02` and `2026_08`:

| Option | Companies without a cash value that get one |
| ------ | ------------------------------------------- |
| **A (chosen): the only cash line equals the wider element** | 49 of 246, for example Target, 3M, KeyCorp, and Henry Schein |
| B: also with a second cash line in the sum | 14 more, all of them banks. Their second line is mostly a deposit in another bank, and the filing does not say why it is no cash |
| C: an alias for each such element | Wrong for each filer whose line also holds short-term investments |

A run of the pipeline on the two files also gives a value for 49 of the 246 companies. Neither program was committed.

**Check.** In `2026_08`, 22 companies pass the tests and also report the standard concept outside the balance sheet with another
value. For most of them that value is zero or a rounded text of a note. For the others, such as Aether Holdings
(0001493152-26-037828), it is a smaller amount. The line of the balance sheet equals the closing cash in each of them. The
rule leaves these filings as they are, because the standard concept goes first.

An element such as `CashSegregatedUnderOtherRegulations` has a limited use, but no `RestrictedCash` in its name. In the two
files, no filing that the rule reaches has such an element as its cash line.

**Consequences.**

- `TRANSFORM_VERSION` goes to 63. Stored units get the values only after a full replay.
- `mirror_filed_amounts` in gold has no amount of an element such as `CashCashEquivalentsAndShortTermInvestments`. So the
  company file shows the value, but it does not name the filed fact behind it
  ([STA-1157](https://linear.app/state-machine/issue/STA-1157), accessed 2026-12-27).
- The Notes reader keeps more rows, so a broken row in one more sum can stop the rules that read the sums of a filing.

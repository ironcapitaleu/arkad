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

- `TRANSFORM_VERSION` goes to 64. Stored units get the values only after a full replay.
- `mirror_filed_amounts` in gold has no amount of an element such as `CashCashEquivalentsAndShortTermInvestments`. So the
  company file shows the value, but it does not name the filed fact behind it
  ([STA-1157](https://linear.app/state-machine/issue/STA-1157), accessed 2026-12-27).
- The Notes reader keeps more rows, so a broken row in one more sum can stop the rules that read the sums of a filing.

## Amendment 3 (2026-12-27): The Cash Without the Consolidated Funds

Decided by the agent of STA-1107.

**Context.** Some managers of funds report the cash only on the axis `ConsolidatedEntities`: one member without the funds that
they consolidate, and one or more members for these funds. Every cash value has a dimension, so `CashAndEquivalents` is empty. For
example, Artisan Partners reports 214.446 million USD without the funds and 41.060 for them at the end of 2025
(0001517302-26-000047). Its wider element is 255.506.

**Decision.**

1. **The member without the funds counts as the cash.** Its name starts with `ConsolidatedEntityExcluding`.
2. **The filing must prove the split.** All members and the filed restricted cash must add up to the wider element, within the
   rounding of the values. The member `ParentCompany` does not count, because it is a part of the filer.
   The linkbase must add `CashAndCashEquivalentsAtCarryingValue` to `AssetsCurrent` or `Assets`, and not the wider element.
   Otherwise the balance sheet can have one cash line for all entities, and the members can come from a note. Without a
   linkbase, the sum decides alone.
3. **The rule only fills a gap**, and it runs after the rules above.
4. **The rule has its own ID, `us-gaap/entity-split/cash-and-equivalents@1`, and its value has no scope.** The member is the
   cash line on the balance sheet of these filers. The cash of the funds is another line. Other filers report the same line
   without dimensions, and their value has no scope either.

**Options.**

| Option | Result |
| ------ | ------ |
| **A (chosen): the member without the funds** | The cash that the filer names as its own |
| B: the sum of the members | Holds cash that only the investors of the funds can use. It also differs from the value of the years in which the same filer reports the line without dimensions |
| C: the member without a proof | Wrong if the members overlap or if one is missing |

**Check.** A script that models the rule ran on 2026-12-27 on the stored facts of 15 Notes files, from `2012q1` to `2026_10`. It
finds 48 dates of nine companies. For three of these dates, the release of 2026-12-27 already has a value, from another filing
that reports the cash without dimensions. All three are equal to the member without the funds:

- Apollo, 2022-12-31: 8,980 million USD (0001858681-25-000034).
- Hamilton Lane, 2020-06-30: 71.091 million USD (0001433642-21-000103).
- StepStone, 2021-12-31: 135.885 million USD (0001796022-23-000011).

The other 45 dates, of eight companies, have no value in the release. The script was not committed. The other archives were
not measured, and a full replay runs the rule on all of them.

The 48 dates come from 29 filings. The linkbase of each one adds `CashAndCashEquivalentsAtCarryingValue` to `AssetsCurrent` or
`Assets`, and none adds the wider element.

**Consequences.**

- `TRANSFORM_VERSION` goes to 66. Stored units get the values only after a full replay.
- A filer whose members do not add up still has no value, for example SEI Investments or Voya Financial.
- `mirror_filed_amounts` in gold holds no amount with dimensions. So the company file shows the value, but it does not name the
  filed fact behind it ([STA-1157](https://linear.app/state-machine/issue/STA-1157), accessed 2026-12-27). For this reason
  `gold/sql/files.sql` has no text for the rule.

## Amendment 4 (2026-12-29): A Cash Line Next to Restricted Cash

Decided by the agent of STA-1142.

**Context.** Decision 2 blocks each filing with an amount of restricted cash. So companies such as Chevron, Chubb, and Zoetis have no
cash value, although their filings show what the line holds.

**Decision.** This replaces decision 2 for a filing that proves one of these cases:

1. **The label of the line names no restricted cash.** The wider element then counts as before, with the scope. Zoetis is an example: its line
   "Cash and cash equivalents" has 2,312 million USD for 2025 (0001555280-26-000011).
2. **Each label of the line names restricted cash.** The value is the line less the filed restricted cash. The instant must have
   exactly one amount of it. The element must be one of four US GAAP elements that report only restricted cash, for example
   `RestrictedCash`. An element of only the noncurrent part is not one of them. If a sum of the filing adds the amount to a total other than the wider element or restricted
   cash, the amount is a line of its own, and the instant gets no value.
   V2X has 365.994 million USD for 2025 (0001601548-26-000015).
3. **Another cash line and the restricted cash add up to the wider element.** The other line then holds no restricted cash and
   counts. The line must be smaller than the wider element, because an equal line can hold the restricted cash. If one amount of
   restricted cash is the sum of the others, it counts alone. Chevron has 6,293 of cash
   and 174 and 818 of restricted cash, together 7,285 (0000093410-26-000078).

A label with a word for a period, such as "Cash at end of year", comes from the cash flow statement and does not count. The
same holds for a label with a month that does not name restricted cash, such as "Cash at December 31".

Case 2 has the rule ID `us-gaap/net-balance-line/cash-and-equivalents@1`, because it is another calculation. The rule ID of this
ADR goes to `@2`. The values of cases 2 and 3 have no scope, because they leave the restricted cash out.

**Options.** The pipeline ran on 2026-12-29 on the Notes files `2026_02` and `2026_08`, before and after the change. The program was
not committed.

| Option | Result |
| ------ | ------ |
| **A (chosen):** the three cases | 56 companies get 120 values. No value changes and none goes away |
| B: the wider element for each filing | Counts restricted cash as cash, although the label names it |
| C: the line less the sum of all amounts of restricted cash | A filing can report one amount twice, as a total and as its parts. The sum is then too large |
| D: a list of words that stop an element in case 2, such as `investment` | A filer can invent another name, for example with securities. Then the value is wrong and no test shows it |
| E: one of several amounts proves case 3 | Popular shows why not: one of its three amounts fits by itself, but its line also holds another one (0000763901-26-000019) |

**Check.** Some filings report the cash, the wider element, and the restricted cash. The cash equals the difference of the other two in
2,298 of 2,654 dates in `2026_02`. In `2026_08`, it does in 1,776 of 2,081. Among the filings of
`2026_02` that match case 2 and also report the cash, this holds for 18 of 19. The other one is Redwire, and it differs only by its
rounding to 0.1 million USD (0001819810-26-000029).

**Consequences.**

- `TRANSFORM_VERSION` goes to 87. Stored units get the values only after a full replay.
- A line whose label names restricted cash stays empty if the filing reports several amounts of it, or one with another
  element.
- `mirror_filed_amounts` in gold holds no restricted cash. So the company file shows a value of case 2, but it does not name the filed
  facts behind it.

## Amendment 5 (2026-12-29): Cash per Group of Entities

Decided by the agent of STA-1142.

**Context.** Amendment 3 needs a member without the consolidated funds, and a sum that has room for all filed restricted cash. Voya,
Ameriprise, Textron, and Ares report their cash only on the axis `ConsolidatedEntities`, but each of them fails one test. Their filings
still prove the amount.

**Decision.** This extends decision 2 of Amendment 3:

1. **Segregated cash can complete the sum**, if the filing reports no amount other than zero for the elements of all restricted
   cash, at the same date and without dimensions. Ameriprise has 9,953 million USD, its funds have 150, and 1,055 are segregated,
   together 11,158 (0000820027-26-000011).
2. **The sum can also fit without the restricted cash.** One of the members can then hold it, so the value has the scope. Voya has
   1,228, and its funds have 120, together 1,348. It also reports 25 of restricted cash (0001535929-26-000043). Restricted cash with
   any element and in any dimensions gives the scope. It also gives the scope if the sum fits with and without it, and next to
   segregated cash that completes the sum. So the value of Ameriprise has the scope, because its filing also reports 616 of
   `RestrictedCashAndCashEquivalents`, only with dimensions: for the member without the funds, in the table of fair values.
   Restricted cash that the filing reports only for the funds gives no scope, as at Acadian Asset Management (0001628280-26-012856).
3. **Without a member that leaves entities out, the value is the sum of the members.** Textron has 1,940 in its manufacturing group and
   85 in its finance group, together 2,025 (0000217346-26-000006). The rule ID is `us-gaap/entity-sum/cash-and-equivalents@1`. Each
   member must be in a list of accepted groups, which holds these two. Managers of funds use names such as
   `ConsolidatedSponsoredInvestmentProducts` and `VotingInterestEntities` for their funds, and option B of Amendment 3 rejected a sum
   with this cash. With a list of accepted names, an unknown name gives no value.
4. **The parent company alone counts if it equals the wider element**, and the filing reports no restricted cash in any form.
   This cash is a part of the cash line, and the cash line is a part of the wider element. So all three are equal. Ares has 488.896
   (0001628280-26-011413).

The rule ID `us-gaap/entity-split/cash-and-equivalents` goes to `@2`, because it accepts more filings.

**Options.** The pipeline ran on 2026-12-29 on the Notes files `2026_02` and `2026_08`, before and after the change. The program was
not committed.

| Option | Result |
| ------ | ------ |
| **A (chosen):** the four cases | Voya, Ameriprise, Textron, and Ares get 13 values. No other value changes, and none goes away |
| B: any member that equals the wider element | AGCO reports such an amount as a reconciling item for 2023 (0000880266-26-000010). The amount is right, but the member says nothing about the cash line |
| C: the value of Voya without the scope | Hides that the amount holds 25 million USD of restricted cash |
| D: a list of names that stop the sum | A filer can invent another name for its funds. Then the value is too high, and no test shows it |

**Consequences.**

- `TRANSFORM_VERSION` goes to 89. Stored units get the values only after a full replay.
- `mirror_filed_amounts` in gold holds no amount with dimensions. So the company file shows the value, but it does not name the filed
  facts behind it.

## Amendment 6 (2027-01-02): A Cash Line next to the Cash of the Funds

Decided by the agent of STA-1142.

**Context.** CNO Financial and AllianceBernstein report the cash line of their balance sheet with an element of their own, which leaves
the consolidated funds out. Amendment 4 accepts a line with another element only if it equals the wider element, or if restricted
cash completes it. Here the cash of the funds completes it.

**Decision.** If no other rule gives the cash a value, such a line counts. All of these must hold:

1. The name of the line has the word "cash".
2. The linkbase adds the line to `AssetsCurrent` or `Assets`, and adds no other cash line to them. A line counts as another one if its
   name has the word "cash", or if it is one of the shares of the cash, for example `FederalFundsSold`. Restricted cash,
   `CashAndSecuritiesSegregatedUnderFederalAndOtherRegulations`, and a line of the funds do not count.
3. The cash of the funds completes the line to the wider element, within the rounding. This cash is a line of these totals, or the
   amount of one member of `ConsolidatedEntities`. CNO has 956.1 million USD, and its funds have 27.4, together 983.5
   (0001224608-26-000017). AllianceBernstein has 778.847, and its funds have 17.726, together 796.573 (0001109448-26-000017).

The value has the scope `CanIncludeRestrictedCash` in each of these cases:

- The name of the line has restricted cash.
- The filing reports restricted cash in any form other than for a member of the funds.
- The filing reports `CashAndSecuritiesSegregatedUnderFederalAndOtherRegulations` at the same date and without
  dimensions.

The value of AllianceBernstein has the scope, because 499.063 million USD are segregated. The value of CNO has no scope, because its
filing reports the same two amounts as the filers of Amendment 3. It uses an element in place of a member.

The rule ID `us-gaap/balance-line/cash-and-equivalents` goes to `@3`, because it accepts more filings.

**Options.** The pipeline ran on 2027-01-02 on the Notes files `2026_02` and `2026_08`, before and after the change. The program was
not committed.

| Option | Result |
| ------ | ------ |
| **A (chosen):** the cash of the funds completes the line | CNO and AllianceBernstein get 6 values. No other value changes, and none goes away |
| B: also ask that the lines of the total give its filed value | AllianceBernstein gets no value. It reports two lines of its assets only for the funds, so its lines give 8,495 of 9,278 million USD |
| C: an alias for the element | The two filers use the same name, but it is no element of US GAAP. Another filer can use it for another amount, and an alias proves no amount |

**Consequences.**

- `TRANSFORM_VERSION` goes to 95. Stored units get the values only after a full replay.

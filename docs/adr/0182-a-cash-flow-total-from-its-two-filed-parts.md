# ADR 0182: A Cash Flow Total from Its Two Filed Parts

| Field | Value |
| ----- | ----- |
| Date | 2026-12-26 |
| Decided by | The agent of STA-1110 |
| Ticket | [STA-1110](https://linear.app/state-machine/issue/STA-1110), accessed 2026-12-26 |

## Context

Some filers report no total of a cash flow. They report the flow of the **continuing operations** and the flow of the
**discontinued operations**. The 10-Q of AT&T 0000732717-26-000206 reports an operating cash flow of 7,595 million USD
and -38 million. 17 of the 1,000 largest companies lack a recent operating cash flow for this reason.

[ADR 0049](0049-concepts-before-2018-and-the-cash-scope.md), Amendment 1, lets the continuing flow stand for the total only
if the filing reports no discontinued flow other than zero. So these filings give no total.

A filer can place the discontinued flow in two ways:

- **Separate.** The total is the sum. The linkbase of AT&T adds both flows up.
- **Inside.** The continuing flow already holds the discontinued flow. The linkbase of 0001039828-26-000022 places the
  discontinued flow below the continuing flow.

The element names are the same in both cases. The choice binds the crate `xbrl`, silver, and gold.

## Assumptions

- The calculation linkbase of a filer describes its own statement. A filing whose arcs contradict its values shows the
  opposite.
- If the sum with the discontinued flows gives the change in cash, and the sum without them does not, the flows are
  separate.

## Decision

1. **A filing gives the total only if it proves how the two flows relate.** The rule covers the operating, the investing,
   and the financing cash flow of every company. Otherwise the total stays empty.
2. **The calculation linkbase decides first.** If both flows add up to one parent, the total is their sum,
   `us-gaap/proven-sum/<flow>@1`. If the discontinued flow is below the continuing flow, the total is the continuing flow,
   `us-gaap/proven-part/<flow>@1`. If two roles differ, the linkbase proves nothing.
3. **The change in cash can prove only the sum.** The flows must give the change in cash with the discontinued flows,
   and must not give it without them.
4. **If the two proofs contradict each other, the total stays empty.** This is so if the linkbase says "inside", but the flows
   match the change in cash only with the discontinued flows.
5. **Both rules count as a filed total** in the comparison of kinds, because the filing proves the whole.

## Options Considered

Measured on 2026-12-26 on all filings in silver with a discontinued flow other than zero, with the code of this
decision.

| Option | Result |
| ------ | ------ |
| **Linkbase, then change in cash for the sum (chosen)** | 6,558 sums and 122 parts for the operating cash flow |
| Always add both flows | Wrong for the 122 periods where the flow is inside |
| Linkbase only | Loses the filings without a calculation linkbase |
| Change in cash also proves "inside" | Wrong for filers that reconcile only the continuing cash |

- **Always add.** 29 "inside" periods have an earlier filed total. In 27, it equals the continuing flow. In 1, it equals both
  the flow and the sum within the rounding, and in 1 neither.
- **Change in cash for "inside".** In 0000041719-23-000048 and 0000075208-17-000024, the flows match the change in cash only
  without the discontinued flows. The linkbases of both add the two flows up.
- **The two proofs agree.** They give the same relation in 9,875 periods. Decision 4 stops no value in this data.

## Consequences

- The operating cash flow gains 701 fiscal years of 275 companies and 2,031 quarters of 301 companies. 225 fiscal
  years and 600 quarters change, because a newer filing now gives a value. The total of Raytheon Technologies for 2020
  goes from 1,875 to 3,606 million USD.
- 5 quarters of 3 companies go away. The newest filing states a start date that differs by a day, so the
  year-to-date values no longer make a pair.
- A filing without a proof stays empty. The 10-Q of Encompass Health 0000785161-26-000239 puts its discontinued flow in no
  sum, so its third quarter of 2026 has no operating cash flow.
- An earlier filing can use the element of the total for the continuing flow. The newer sum then replaces it.

## Sources

- The cash flow facts and the calculation rows of the Notes archives of the SEC in the raw store, read on 2026-12-26. The
  scripts were not committed.
- The filings that this document names, by accession number.

## Amendment 1 (2026-12-26): The Linkbase Can Replace a Filed Total Later

Decided by the owner for the linkbase, and by the agent of STA-1107 for the change in cash.
[ADR 0188](0188-names-from-our-rules-sums-from-the-filing.md) lets a proven total replace a filed total that the linkbase
shows to be only a part. The rule covers only filings without a total until the step of ADR 0188 for a cash flow merges.

Inside one filing, the change in cash never replaces a filed total. It tests the three cash flows together, so it does not
say which of them is only a part. A newer filing can still replace the total of an older one, as "Consequences" says.

## Amendment 2 (2026-12-27): The Change in Cash Can Replace a Filed Total

Decided by the agent of STA-1104. This amendment replaces the second paragraph of Amendment 1.

**Context.** Some filers give the continuing flow the element of the total. The annual report of Restaurant Brands
0001618755-26-000009 files 1,714 million USD as `NetCashProvidedByUsedInOperatingActivities`, and a discontinued flow of -100
million. Only both together give the change in cash. Silver then shows the continuing flow as the total.

**Decision.** Inside one filing, the sum of the filed total and its discontinued flow replaces the filed total under these
conditions:

1. Each discontinued flow other than zero has a filed total, and no conflict blocks it.
2. The totals, the effect of exchange rates, and all discontinued flows give the change in cash within the rounding.
3. No selection of the discontinued flows without the flow of this total also gives the change in cash. The change in cash
   tests the three flows together. So this condition says which of the totals is only a part.
4. No role of the linkbase places a discontinued flow below its total.

If condition 1, 2, or 4 fails, all filed totals of the period stay.

**Options.** Measured on 2026-12-27 on the facts of 15 Notes archives of the SEC from `2012q1` to `2026_10`, with a script that
repeats the rule. The script was not committed.

| Option | Result |
| ------ | ------ |
| **Conditions 1 to 4 (chosen)** | Corrects 233 periods of 82 companies |
| Without condition 4 | Also changes 6 periods of 4 companies whose linkbase places the flow inside the total |
| Wait for the linkbase step of ADR 0188 | Leaves the error of Restaurant Brands, whose linkbase does not add the two flows up |

**Consequences.**

- 73 of the 120 corrected filings are in the archives `2012q1` and `2014q1`.
- The operating cash flow of Coca-Cola for 2017 in 0000021344-18-000008 is
  6,995 + 111 = 7,106 million USD.
- A discontinued flow with an element of the filer does not count. The operating cash flow of Ryder in 0000085961-26-000007
  stays 1 million USD too high.
- A newer filing still replaces the total of an older one.
- A replay must run before the next annual reports. Otherwise a fourth quarter can subtract the continuing flow of a stored
  quarterly report from a corrected year. After the replay, this can still happen if the quarterly report proves nothing.
  The number of such quarters is not measured.

## Amendment 3 (2026-12-27): The Label Names the Discontinued Flow

Decided by the agent of STA-1104. This amendment replaces condition 3 of Amendment 2, and its consequence that a discontinued
flow with an element of the filer does not count.

**Context.** Two gaps are left:

- Some filers report a discontinued flow with another element. Ryder uses an element of its own in 0000085961-26-000007. Its label is
  "Net cash used by operating activities from discontinued operations". SBA Communications uses the element for the flow of all
  discontinued operations, and its label names only the operating activities (0001193125-13-320820).
- The discontinued flow of Ryder is -1 million USD. This is within the rounding of the six amounts, so the change in cash fits
  with and without it.

**Decision.**

1. **A line stands for the discontinued flow of an activity if its label says so.** The label names the activity and the
   discontinued operations, and each other word is in a fixed list. The filing does not report the element of the rule. A
   line that already gives a cash flow total does not count as such a line. If two lines have such a label, or the labels
   of one line name two activities, the line does not count.
2. **The line needs the same proof as the element of the rule.** If the filing reports no total and the line has an
   element of the filer, the part rule already gives the continuing flow. Then only the change in cash can correct it.
   `NetCashProvidedByUsedInDiscontinuedOperations` stops the part rule, so the linkbase can also prove its sum.
3. **The linkbase decides within the rounding.** If it adds a filed total and its discontinued flow up to one parent, the total does
   not hold the flow. Then only the selections with this flow count in condition 3. The flows must still give the change in
   cash.

**Options.** Measured on 2026-12-27 on 14 Notes archives of the SEC, eight of 2026 and six from `2013q3` to `2024q1`, with the
code of `main` and of this decision. The program was not committed.

| Option | Result |
| ------ | ------ |
| **Label and linkbase (chosen)** | Corrects 29 values of 14 companies, and gives 3 values that were missing to one company. No value goes away |
| Label without the linkbase | Leaves the error of Ryder, and of 8 companies that use the element of the rule |
| Linkbase without a proof by the change in cash | Accepts a linkbase that contradicts the amounts. Not measured |
| A list of the elements of single filers | Covers one filer per entry. Ryder changes its element between two filings of 2026 |

**Check.** For each of the 32 values, the filed flows and the effect of exchange rates of the new total give the filed change in
cash. Examples in million USD:

- ITT for 2018 (0000216228-19-000006): 371.8 - 4.2 = 367.6. No value before.
- Motorola Solutions for 2013 (0000068505-16-000017): 555 + 389 = 944.
- Ryder for 2025 (0000085961-26-000007): 2,594 - 1 = 2,593.

**Consequences.**

- The label counts only if the linkbase has the line, because the reader keeps no other labels.
- A label with a name, such as the name of the sold business, does not count.
- Gold does not know such a line if it has an element of the filer. The company file shows the value, but it does not name
  the filed facts behind it. Gold knows `NetCashProvidedByUsedInDiscontinuedOperations`, so only a fourth quarter with
  this element lacks its facts.
- The other archives were not measured. A full replay runs the rule on all of them.

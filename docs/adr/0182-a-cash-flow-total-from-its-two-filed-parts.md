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

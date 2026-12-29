# ADR 0215: One Filed Amount Can Be the Basic and the Diluted Earnings per Share

| Field | Value |
| ----- | ----- |
| Date | 2026-12-29 |
| Decided by | The agent of STA-1185 |
| Ticket | [STA-1185](https://linear.app/state-machine/issue/STA-1185), accessed 2026-12-29 |

## Context

A company without dilution, or with a loss, often prints one line for the basic and the diluted earnings per share. US GAAP
has no current element for such a line. `EarningsPerShareBasicAndDiluted` exists only in older taxonomies. So the filer picks
`EarningsPerShareBasic` or `EarningsPerShareDiluted`, and its label says that the amount is both. Our rules read only the element,
so the other amount was empty.

An example is Costamare Bulkers. Its 20-F reports a loss of 2.28 USD per share for 2025 as `EarningsPerShareBasic`, with the label
"Earnings / (Losses) per common share, basic and diluted" (0001140361-26-011994).

## Assumptions

- A filer with one element for the whole filing has no second amount. A filer that prints two amounts files both.
- The label of the filer is right about the amount that it names.

## Decision

1. **If a label of the filed element names both, the amount is the basic and the diluted one.** Only `and`, `&`, `/`, or
   `and fully` can stand between the words `basic` and `diluted`.
2. **The filing must report the other amount nowhere,** for no period and for no class of shares. It
   must also report no part that belongs only to the other amount, such as the diluted amount of the continuing operations. A
   part that stands for both amounts does not count.
3. **The value counts as a filed total.** Its rule has the kind `shared-amount`, so a reader sees where it comes from. Its
   confidence is `Synonym`, because the filer used the other element. A newer
   filing replaces the value of an older one, as for each filed total.
4. **The two readers keep the labels of the two elements,** also if no sum of the calculation linkbase has them.

## Options Considered

Measured on 2026-12-29 on the Notes files `2026_01` to `2026_06`, against the release of the gold build `0f79e0e3`. A script
models the options, and is not committed.

| Option | Result |
| ------ | ------ |
| **A (chosen): the label, and no second amount in the filing** | 463 filings of 259 companies pass. 784 empty amounts of 248 companies get a value |
| B: the label alone | Also passes for filers with two amounts. Of 160 pairs of amounts in such filings, 16 differ, as for Iridium (0001418819-26-000009) |
| C: no second amount, without the label | Nothing in the filing says that the amount is both. A filer can leave out the diluted amount |
| D: equal if the company has a loss | Leaves out companies with a profit, such as Costamare Inc. (0001140361-26-007868), and does not come from the filing |

## Consequences

- **Comparison for decision 4 of [ADR 0188](0188-names-from-our-rules-sums-from-the-filing.md).** Of the other periods that
  pass, 57 equal the release. 12 periods, from 9 companies, do not. In each of the 12, the release has the amount of an older filing next to the
  newer one. An example is NextPlat for the first quarter of 2025: -0.75 USD as the basic and -0.50 as the diluted amount
  (0001437749-26-017156). The rule gives -0.75 for both.
- **Benchmark.** The comparison read the earnings per share of each benchmark company. No score falls, and no correct figure
  changes.
- A wrong label gives a wrong amount. No case is known.
- `TRANSFORM_VERSION` goes to 80. Stored units get the values only after a full replay.

## Sources

- The files `2026_01_notes.zip` to `2026_06_notes.zip` of the SEC, with their files `num.tsv` and `pre.tsv`, read on
  2026-12-29 in our raw copy
- The filings that this ADR names by accession number

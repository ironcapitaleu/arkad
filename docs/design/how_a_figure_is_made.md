# How a Figure Is Made

One page on how a filing becomes a figure, and how we know that the figure is right. Each new rule for a figure follows
it. The details are in [`xbrl/DESIGN.md`](../../xbrl/DESIGN.md),
[`transform_per_filing.md`](../../sec/design/pipeline/transform_per_filing.md), and
[`gold/DESIGN.md`](../../gold/DESIGN.md).

```mermaid
flowchart LR
    A[Filing] --> B[1. Name] --> C[2. Prove] --> D[3. Keep or leave empty] --> E[4. Show the source]
    E --> F[Company files]
    F --> G[Checks: all companies]
    F --> H[Benchmark: answer key]
    G -->|suspects| B
    H -->|wrong or missing| B
```

## Transform

**Our rules say what a line means. The filing says how its lines add up.** The second part is the calculation linkbase,
a file in which the company lists its own sums.

1. **Name.** The synonym rules find the line for a figure, for example `Revenues` for revenue.
2. **Prove.** The linkbase of the same filing decides if the line is the total or only a part. If it is only a part, the
   proven total counts.
3. **Keep or leave empty.** If the linkbase cannot decide, the value of the synonym rules stays and counts as not proven.
   If it shows that the line is only a part, but proves no total, the figure stays empty. An empty figure is better
   than a wrong one.
4. **Show the source.** Each figure names its filing, its lines, its rule, and if it is proven.

A rule covers all companies, never one. Two kinds of figures need no proof from a linkbase:

- Earnings per share are a division, not a sum.
- Most fourth quarters are the year less the first nine months, because no filing reports them.

## Benchmark

**The checks find suspects in all companies. The benchmark measures a few companies against the truth.**

- **Answer key:** figures that a person or an agent reads from the original reports, without a look at our values.
- **Correct:** the share of the figures we show that match the key.
- **Complete:** the share of the figures in the key that we show correctly.
- **Report:** each run lists every figure with the key value, our value, the source, and the cause of each miss.

We fix the cause of a miss for all companies, and then measure again. **A change of the rules never lowers a score.** If it
lowers one, or changes a correct figure, it does not merge.

## What the Code Does Today

| Figure | Use of the linkbase |
| ------ | ------------------- |
| Revenue, pretax income | Proves a part as the whole, if the synonym rules find no total |
| Operating cash flow | Relates the two filed parts, if the filing has no total |
| Capital expenditures | Adds the lines. Confirms or replaces the value of another rule |
| All others | None |

Only for the capital expenditures can the linkbase replace a value of another rule. Only their rule says that the
linkbase confirmed it.

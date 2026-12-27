# How a Figure Is Made

One page on how a filing becomes a figure, and how we know that the figure is right. The details are in
[`xbrl/DESIGN.md`](../../xbrl/DESIGN.md),
[`transform_per_filing.md`](../../sec/design/pipeline/transform_per_filing.md),
[`gold/DESIGN.md`](../../gold/DESIGN.md), and [`data_quality/DESIGN.md`](../../data_quality/DESIGN.md).
[ADR 0188](../adr/0188-names-from-our-rules-sums-from-the-filing.md) says why.
[ADR 0195](../adr/0195-fixed-rules-make-every-figure.md) says why only fixed rules make a figure.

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
   proven total counts. If the linkbase does not decide, the filed values can, as the change in cash does for a cash flow
   without a filed total.
3. **Keep or leave empty.** If nothing decides, the value of the synonym rules stays and counts as not proven. If the
   line is only a part and no total is proven, the figure stays empty. An empty figure is better than a wrong one.
4. **Show the source.** Each figure names its filing, its lines, its rule, and if it is proven.

A rule covers all companies. The one exception is an element of one company that the owner approves
([ADR 0174](../adr/0174-an-approved-extension-concept-of-one-company.md)).

Some figures are no sums, so they need no proof of their own:

- Earnings per share are a division.
- Share counts are counts.
- Most fourth quarters are the year less the first nine months. They are as good as these two values.

## Benchmark

**The checks find suspects in all companies. The benchmark measures a few companies against the truth.**

- **Answer key:** figures that a person or an agent reads from the original reports, without reading our values.
- **Correct:** of the figures that we show and the key covers, the share that matches the key.
- **Complete:** of the figures in the key, the share that we show correctly.
- **Report:** each run lists every figure with the key value, our value, the source, and the cause of each miss.

We fix the cause of a miss for all companies, and then measure again. **A change of the rules never lowers a score.** If it
lowers one, or changes a correct figure, it does not merge.

## What the Code Does Today

| Part of this page | Today |
| ----------------- | ----- |
| Prove: revenue | The linkbase proves a part as the whole. The part gives a missing value. It also replaces a filed total that no sum of an income uses |
| Prove: pretax income | The linkbase proves a part as the whole, only if the synonym rules give no value. It never corrects a value |
| Prove: operating, investing, and financing cash flow | The linkbase or the change in cash relates the two filed parts, if the filing has no total |
| Prove: cash | The linkbase shows that an element that can also hold other amounts, such as restricted cash, is the cash line of the balance sheet, only if the synonym rules give no value |
| Prove: capital expenditures | The linkbase adds the lines. It confirms or replaces the value of another rule. It gives zero if the proven statement has no such line and no unclear line |
| Prove: all others | The linkbase has no part in the value |
| Show the source | The company file names the facts and the rule for 26 lines. For revenue, pretax income, operating cash flow, cash, and capital expenditures, the rule tells if a filed value is proven. For a derived fourth quarter, it can name the rule without the proof. No field says it for all lines |
| Checks | They run on each build ([`daily_build.md`](../../gold/design/daily_build.md)) |
| Benchmark | A local run of the crate `data_quality` gives both scores and lists each figure to check ([`data_quality/DESIGN.md`](../../data_quality/DESIGN.md), "Benchmark"). It can write each figure with its source to a CSV file and an HTML page. The cause of a miss is only in the `note` of the key. The key is not in the repository |

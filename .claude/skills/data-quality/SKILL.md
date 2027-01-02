---
name: data-quality
description: >
  Use when a figure of a company is missing or wrong, when work closes data gaps or raises coverage, when a new resolution
  rule is planned, or when work touches the answer key or the benchmark. Also use when the user asks "why is this figure
  empty", "fix the gaps", "is this number right", "build ground truth", or "what is our coverage".
version: 0.1.0
---

# Data Quality

## Purpose

This skill holds the order of work from a missing or wrong figure to a tested rule. The `xbrl-standardization` skill holds
the rules inside the resolution. [`data_quality/DESIGN.md`](../../../data_quality/DESIGN.md) holds the checks and the
benchmark.

## Three Parts

| Part | Task | How it works |
| ---- | ---- | ------------ |
| Resolution | Finds each figure in the filed data | Automated. The same input and the same commit of the code always give the same figure, and a person can follow each rule |
| Ground truth | Says what the correct figure is. The answer key holds it | A person or an agent reads the original report, in any way |
| Test | Compares our figures with the ground truth | Automated. The same release and key always give the same scores |

- Every figure in the product is 100% reproducible. The data comes from an API or a published data file, and fixed rules do
  the rest. No machine learning, no language model, no guess, and no HTML page takes part
  ([ADR 0195](../../../docs/adr/0195-fixed-rules-make-every-figure.md)).
- The resolution never reads the answer key. A rule holds because a filing proves it, not because it raises a score.

## Fix a Missing or Wrong Figure

Follow these steps for every figure and every company. If a step gives no answer, go to the next step. If a synonym rule
gives a value, still do step 3. Rules name the line, and the calculation linkbase of the filing decides if the line is the
total or only a part ([ADR 0188](../../../docs/adr/0188-names-from-our-rules-sums-from-the-filing.md)).

1. **Look for an existing rule.** Search the resolution rules, `gold/sql/`, the ADRs, and the open PRs.
   [`transform_per_filing.md`](../../../sec/design/pipeline/transform_per_filing.md), "Data Between the States", names the
   `transform_version` of a rule. The Linear project "Data Quality" names the version of the last full replay. If the rule
   is newer, it waits for a replay, so build nothing.
2. **Check the synonym rules.** If an element does not always mean the figure, never add it to an alias list. If it does,
   add it as the `xbrl-standardization` skill says, "Resolution Procedure". That section also says when to derive the
   figure from other figures.
3. **Let the filing prove the line.** Use the test of the figure:
   - Revenue: [ADR 0183](../../../docs/adr/0183-a-calculation-proves-a-revenue-part.md). Pretax income:
     [ADR 0185](../../../docs/adr/0185-the-tax-line-proves-a-pretax-income-part.md). The line must lead to a known line, such as the
     operating income or the income tax. The lines must add up to the filed value, and no second line of the same kind
     adds to it.
   - Net income of the parent: [ADR 0193](../../../docs/adr/0193-the-net-income-of-the-parent-from-its-filed-sum.md). The filer
     subtracts only the shares of other owners. Equity of the parent:
     [ADR 0194](../../../docs/adr/0194-the-equity-of-the-parent-from-a-line-of-the-filer.md).
   - Capital expenditures: [ADR 0177](../../../docs/adr/0177-capital-expenditures-from-the-filed-sums.md). The value is the sum of the
     counted lines.
   - Cash flow totals: [ADR 0182](../../../docs/adr/0182-a-cash-flow-total-from-its-two-filed-parts.md). Cash:
     [ADR 0187](../../../docs/adr/0187-the-cash-line-of-the-balance-sheet.md).

   If the line is only a part, use the proven total. If the filing does not prove the amount of the total, the figure stays
   empty. ADR 0188, decision 2, holds the limits for the cash. A proven revenue part replaces a filed total that the income
   statement does not use (ADR 0188, Amendment 1). A proven pretax income replaces a filed total that only a note shows
   (ADR 0185, Amendment 4). This step also finds an element of the filer, and a standard element
   that usually has another meaning. A filing without a linkbase, such as most filings before `2013q3`, gives no answer.
   The exception is a cash flow total, because the change in cash can prove it (ADR 0182, decision 3).
4. **Prove that the figure is rightly empty.** This needs a named reason, such as a fund without revenue. "The filing has no
   such line" needs two facts: the statement shows no such line, and no standard element of the figure is in the filing.
   For a single check, read the filing in any way. A script must read the lines and labels from the linkbases of the
   filing, never from an HTML page. Write the reason and the accession number into the ticket. Exception: if the complete statement has no line
   of capital expenditures and no unclear line, such as "other investing activities", the value is 0 (ADR 0177, decisions 3
   and 4).
5. **If nothing decides, change nothing.** A present value stays and counts as not proven. An empty figure stays empty. Name
   it in the ticket as an open gap, never as a success.

The linkbase cannot prove every figure. It holds no division, so it proves few earnings per share. It also does not say
which subtotal is the operating income of a filer that uses no known element for it.

## Add a Rule

1. Write one rule for all companies. The only exception is an entry in `EXTENSION_CONCEPTS`, which the owner approves
   ([ADR 0174](../../../docs/adr/0174-an-approved-extension-concept-of-one-company.md)).
2. Count the companies that the rule reaches before you build it. Name the filings that prove it, with their accession
   numbers.
3. Look for filings where the rule gives a wrong value. If two lines pass the proof, fill no gap.
4. Write a test for a filing that the rule must fill, and one for a filing that it must leave alone.
5. If the rule replaces or removes a present figure, also one from another filing, run the benchmark first. If a score
   falls, or a correct figure changes, do not merge. If you cannot read the key, the change waits (ADR 0188, decision 4 and
   "Consequences").
6. If the rule changes rows of silver, raise `TRANSFORM_VERSION`, and name the new version in `transform_per_filing.md`,
   "Data Between the States". These figures change only after a full replay. A replay costs money, so ask the owner first.
   If the rule is only in `gold/sql/`, do not raise the version. Its figures change with the next build of gold.

## Build Ground Truth

1. Read the figure in the report of the company, and write a row with the columns that `data_quality/DESIGN.md` names,
   "Benchmark". Each row names its accession number.
2. Never copy our own figure into the key. A key from our output always agrees with it.
3. If the report has no such line, the answer is `no_such_line`. If the report allows more than one figure, the
   answer is `no_single_value`. If nobody read the figure, the answer is `open`. For a quarter that no report shows,
   follow `data_quality/DESIGN.md`, "Benchmark".
4. If our figure and the key differ, read the filing again before you change one of them. The key can be wrong too.
5. Never put the key, the scores, or the reports in a public place, such as this repository, a PR, or the bucket of the
   releases ([ADR 0190](../../../docs/adr/0190-the-benchmark-is-a-module-of-data-quality-and-its-key-stays-private.md)). In a PR, say
   only that no score falls and that no correct figure changes.

## Measure

- **Correctness:** run the benchmark on a release, as `data_quality/DESIGN.md` says.
- **Coverage:** put each figure of each company into one of three states: shown, rightly empty with a named reason, or open
  gap. Coverage is the shown figures and the rightly empty ones, divided by all. The Linear project "Data Quality" holds
  the goals.
- Report two groups of open gaps separately: figures that nobody has checked, and figures that the filing shows but no rule
  finds.

## Authoritative Sources

- [`xbrl/DESIGN.md`](../../../xbrl/DESIGN.md)
- [`data_quality/DESIGN.md`](../../../data_quality/DESIGN.md)
- The Linear project "Data Quality", for the goals and the last full replay

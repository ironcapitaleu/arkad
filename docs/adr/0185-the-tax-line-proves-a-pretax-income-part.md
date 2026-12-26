# ADR 0185: The Tax Line Proves a Pretax Income Part

| Field | Value |
| ----- | ----- |
| Date | 2026-12-26 |
| Decided by | The agent of STA-1107 |
| Ticket | [STA-1107](https://linear.app/state-machine/issue/STA-1107), accessed 2026-12-26 |

## Context

Many filers show their pretax income as
`IncomeLossFromContinuingOperationsBeforeIncomeTaxesMinorityInterestAndIncomeLossFromEquityMethodInvestments`. This
element is the **wider part** of `PretaxIncome`. It leaves out the income of equity method investments. So this income
blocks the part, because a filer can add it before the income tax ([ADR
0162](0162-domestic-pretax-income-next-to-equity-method-income.md)).

Most filers report this income after the tax. Then the wider part is the pretax income of the income statement, and
the block leaves `PretaxIncome` empty. Dole, Global Payments, Kimberly-Clark, Super Micro Computer, and Uber have no
value for their newest fiscal year for this reason. Post Holdings has one, because a note of its 10-K
0001530950-26-000101 reports the same amount again with the element of the alias.

[ADR 0183](0183-a-calculation-proves-a-revenue-part.md) reads the calculation linkbase of the filer to unblock a part
of the revenue.

## Assumptions

- The line from which a filer takes its income tax is its pretax income.
- The filings of 2026 stand for the filings of other years.

## Decision

1. **The wider part counts as the whole pretax income if the linkbase subtracts the income tax from it.** One sum must
   hold the part with the weight 1 and the income tax with the weight −1. The lines must give the filed value of the sum.
   In the order of the linkbase, the part must be the only line with a value before the tax. The income of equity method
   investments can stand after the tax. The domestic part never counts with this proof, because the foreign income can
   stand next to it.
2. **The rule only fills a gap,** as ADR 0183, decision 2, says. A filed alias goes first, also if it holds the
   income of equity method investments.
3. **The rule has its own ID, `us-gaap/proven-part/pretax-income@2`.**
4. **The Notes reader also keeps each group of `cal.tsv` in which the income tax is a line.**
5. **A derived quarter has one basis.** The alias can hold the income of equity method investments, and the proven part
   leaves it out. Silver and gold never subtract one from the other.

ADR 0162 stays in force for a filing without this proof.

## Options Considered

| Option | Result |
| ------ | ------ |
| **A (chosen): the linkbase subtracts the tax from the part, and the part is the only line before the tax** | Proves all five companies above, and 1,076 values of 180 companies |
| A without the order | Gives 508 values more, for 76 more companies. At about ten of them, such as First Industrial and Sabra, the income stands before the tax on the income statement, so the value leaves income out |
| B: remove the block | Gives a value that leaves income out if a filer adds the income before the tax |
| C: the values alone, part less tax plus the income is the net income | Does not show if the income stands before or after the tax, because both give the same sum |

**Check of option A.** The code of option A ran on the Notes files of 2026-02, 03, 04, 05, 07, 08, and 10. It gives
1,076 values of 180 companies. Each of them shows the element on an income statement, and none shows another income
between the element and the tax. In 233 periods of 58 companies, a filing reports both the alias and a part that passes
the test. In 186, the two are equal. In 28 of the other 47, the alias is the part plus the income of equity method
investments. The filer then uses the alias in its tax note. The other 19 periods belong to seven companies. In four of
the 19 periods, the alias has the wrong sign, and in two it is zero. No check explains the other 13. The rule does not change these 233 periods.

**Check of the order.** The order of the lines comes from the attribute `order` in `cal.xml`, or from the column `arc` of
the Notes files. For 68 sums with the part and the tax in raw filings of 2026, the two agree.

## Consequences

- 141 companies get a pretax income for 648 quarters or years that the release of 2026-12-26 lacks.
- For 37 quarters or years, the release has the same value from another filing. For 14, it has another one, and the
  newest filing decides. Eight of the 14 are quarters of Post Holdings and years of Kimberly-Clark.
- The order of the linkbase is not always the order of the income statement. A filer that lists the income or the tax
  first gets no value, also if its statement shows the income after the tax. Dole has no value for its quarters for this
  reason (0001857475-26-000076). An empty value is better than a wrong one.
- The Notes reader drops all sums of a filing if a kept row of `cal.tsv` is broken. Decision 4 keeps more rows, so a
  broken row in a tax group also stops the proof of the revenue and of the capital expenditures.
- The income of equity method investments lands in the line "Other items after tax".
- The pretax income of one company can hold this income in one year and leave it out in another, if the filer changes
  the element. Decision 5 then leaves a derived quarter empty.
- A filer can use the alias in the tax note of its 10-K only. Its year is then an alias value, and its nine months are a
  proven part. Decision 5 then leaves the fourth quarter empty, also if the two amounts are equal. In the measured files
  and the 10-K filings of the Notes file `2026_06`, this affects 10 fourth quarters of 9 companies. In 8 of the 10
  quarters, the two amounts are equal. Post Holdings is one more case (0001530950-26-000101). Its 10-K is in none of
  these files.
- A filer that shows its pretax income with an element of its own, such as Oracle, still gets no value.
- Stored units get the values only after a full replay.

## Open Questions

- A line that a filer names itself and that bears the tax can also be the pretax income. The element says nothing about
  its content, so this needs its own check.

## Sources

- The Notes files `2026_02`, `2026_03`, `2026_04`, `2026_05`, `2026_07`, `2026_08`, and `2026_10` of the SEC, with their
  files `cal.tsv` and `pre.tsv`, read on 2026-12-26.
- The Notes file `2026_06`, read on 2026-12-26, only for the count of the empty fourth quarters.
- The filings that this ADR names by accession number.
- The release of the gold files of 2026-12-26.

## Amendment 1 (2026-12-26): The Limit "Only Fills a Gap" Ends Later

Decided by the owner. [ADR 0188](0188-names-from-our-rules-sums-from-the-filing.md) lets a proven total replace a value that
the linkbase shows to be only a part. The limit "only fills a gap" of decision 2 holds for the pretax income until the step
of ADR 0188 for this figure merges. After that, a proven part still never
replaces a filed total. A proven total can, if the linkbase shows that the filed line is only a part.

# ADR 0184: The Tax Line Proves a Pretax Income Part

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

1. **A part counts as the whole pretax income if the linkbase takes the income tax off it.** One sum must hold the part
   with the weight 1 and the income tax with the weight −1. The lines must give the filed value of the sum. The income
   of equity method investments can be another line of the sum.
2. **The rule only fills a gap,** as ADR 0183, decision 2, says. A filed alias goes first, also if it holds the
   income of equity method investments.
3. **The rule has its own ID, `us-gaap/proven-part/pretax-income@2`.**
4. **The Notes reader also keeps each group of `cal.tsv` in which the income tax is a line.**

ADR 0162 stays in force for a filing without this proof.

## Options Considered

| Option | Result |
| ------ | ------ |
| **A (chosen): the linkbase takes the tax off the part** | Proves all five companies above, and 1,439 of the 1,518 blocked periods of a query |
| B: remove the block | Gives a value that leaves income out if a filer adds the income before the tax |
| C: the values alone, part less tax plus the income is the net income | Does not show if the income stands before or after the tax, because both give the same sum |

- Option C cannot tell the two cases apart. The linkbase can, because it names the line that bears the tax.

**Check of option A.** The code of option A ran on the Notes files of 2026-02, 03, 04, 05, 07, 08, and 10. It gives
1,584 values of 256 companies. On the income statement, 255 of them show the element. In 334 periods of 77 companies,
a filing reports both the alias and a part that passes the test. In 248, the two are equal. In 67 of the other 86, the
alias is the part plus the income of equity method investments. The filer then uses the alias in its tax note. The
rule does not change these periods.

## Consequences

- 187 companies get a pretax income for 943 quarters or years that the release of 2026-12-26 lacks.
- For 51 quarters or years, the release has the same value from another filing. For 16, it has another one, and the
  newest filing decides. Ten of the 16 are quarters of Post Holdings and years of Kimberly-Clark and of RH.
- The income of equity method investments lands in the line "Other items after tax".
- The pretax income of one company can hold this income in one year and leave it out in another, if the filer changes
  the element. RH does so for fiscal year 2024: 77.2 and 88.6 million USD (0001104659-26-037992).
- A filer that shows its pretax income with an element of its own, such as Oracle, still gets no value.
- Stored units get the values only after a full replay.

## Open Questions

- A line that a filer names itself and that bears the tax can also be the pretax income. The element says nothing about
  its content, so this needs its own check.

## Sources

- The Notes files `2026_02`, `2026_03`, `2026_04`, `2026_05`, `2026_07`, `2026_08`, and `2026_10` of the SEC, with their
  files `cal.tsv` and `pre.tsv`, read on 2026-12-26.
- The filings that this ADR names by accession number.
- The release of the gold files of 2026-12-26.

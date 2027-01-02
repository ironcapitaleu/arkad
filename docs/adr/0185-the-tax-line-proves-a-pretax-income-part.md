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

## Amendment 2 (2026-12-27): A Line That the Filer Names Itself Can Be the Pretax Income

Decided by the agent of [STA-1107](https://linear.app/state-machine/issue/STA-1107), accessed 2026-12-27. The owner
asked for the linkbase as a fallback for Oracle. This amendment answers the open question.

**Reason.** Oracle, McDonald's, LabCorp, Flowserve, and Sterling Infrastructure show their pretax income with an element of
their own. No list of elements can hold these names, so `PretaxIncome` stays empty.

**Decision.**

1. **If the filing does not prove the wider part, a line that the filer names itself can take its place.** It must pass the
   same proof: one sum subtracts the income tax from it, the lines give the filed value, and no other line with a value stands
   before the tax.
2. **The name of the element must hold `BeforeIncomeTaxes`.** Arbor Realty Trust names its line
   `...BeforeEquityMethodInvestmentsExtinguishmentOfDebtSaleOfRealEstateIncomeTaxes...`. Its name says that other income
   is not in the line, although the linkbase shows none (0001253986-26-000063). A gain or a loss after these words stops the
   line, as in `IncomeBeforeIncomeTaxesAndGainOnSaleOfRealEstate`.
3. **If two lines of the filer pass the proof, neither counts, whatever their names are.** A gain or a loss with a
   value in the sum of the tax also stops the line, because the line can leave it out. The rule does not see a gain or a
   loss in a sum above, unless the name of the line says it. It finds a gain by the word
   `Gain`, and a loss by `LossOn` or `LossesOn`. It does not see another spelling. A gain on discontinued operations
   stops the line too, although it never belongs to the pretax income. An empty value is safer than a wrong one.
4. **The rule still only fills a gap, and its ID stays `us-gaap/proven-part/pretax-income@2`,** because the proof is the
   same.

**Options.** Measured on 2026-12-27 on the Notes files of 2026-02 to 2026-08 and 2026-10:

| Option | Result |
| ------ | ------ |
| **The proof and the name (chosen)** | 107 values of 13 companies |
| The proof alone | Also accepts Arbor, Welltower, and Hexcel, whose names leave out other income |
| An approved element per company ([ADR 0174](0174-an-approved-extension-concept-of-one-company.md)) | Needs a decision of the owner for each company |

**Check.** In 14 of the 107 cases, the filing also reports the domestic and the foreign pretax income. Their sum equals the
line in all 14. In the release of 2026-12-26, the values fill 59 empty quarters and years of 11 companies. Another 11 equal the
value of the release, and none differs. The other 37 cover six or nine months, repeat a period of an older filing, or
belong to a company without a file in the release.

**Consequences.**

- Oracle has 19,554 million USD for its fiscal year 2026 (0001193125-26-277521), and McDonald's has 10,897 million USD for 2025
  (0000063908-26-000035).
- The line can hold the income of equity method investments, if the filer counts it in its operating income, as Flowserve
  does. Decision 5 still keeps the line and the alias apart in a derived quarter. It does not keep the line and the wider
  part apart, because both have the same rule. This matters only if a filer changes its element within a year.
- A line with another spelling, such as `BeforeIncomeTax`, `BeforeTaxes`, or `BeforeProvisionForIncomeTaxes`, gives no
  value.
- Arbor, Welltower, and Hexcel still get no value from their own lines.
- `TRANSFORM_VERSION` goes to 49. Stored units get the values only after a full replay.

## Amendment 3 (2026-12-27): The Label Names a Standard Element, and the Order Has Two Exceptions

Decided by the agent of [STA-1107](https://linear.app/state-machine/issue/STA-1107), accessed 2026-12-27. The owner asked
to close the gaps of the largest 1,000 companies with rules, and with the linkbase where the rules give nothing.

**Reason.** Some filers show their pretax income with a standard element that has another meaning. PayPal uses
`IncomeLossAttributableToParent` (0001633917-26-000024), Phillips 66 uses
`IncomeLossIncludingPortionAttributableToNoncontrollingInterest`, and American Financial Group uses `OperatingIncomeLoss`
(0001042046-26-000024). No list can hold these elements, because most filers use them for something else.

Other filers list the tax or the income of equity method investments first in their linkbase, although the income statement
shows the pretax income first. So decision 1 leaves the wider part of Caterpillar (0000018230-26-000008) and Fiserv
(0000798354-26-000009) out.

**Decision.**

1. **If neither the wider part nor a line of the filer counts, a standard element can take the place.** It must pass the
   proof of decision 1, and no other line of the filing can pass it. A gain or a loss with a value in the sum of the tax
   stops the line, as in Amendment 2.
2. **Each label of the filer with the word `before` must say that the line is the income before the income tax.** After
   the word `before`, the label can hold only the tax, words such as `provision for`, and the noncontrolling interest.
   So "before income taxes and other items" and "before interest and income taxes" do not count. The label
   of the taxonomy decides only if the filer has no label of its own, as for Energy Transfer (0001276187-26-000013). It
   is the standard label of the release in use. If that label does not repeat the name of the element, a label that does
   counts too.
3. **A label with the word `investment` or `discontinued` before `before` does not count.** Funds such as Rand Capital
   tax their net investment income, and their gains on investments come after the tax (0000950170-24-025396).
4. **The order of decision 1 has two exceptions.** If a label of the wider part names the tax first after `before`, another
   line with a value can stand before the tax in the linkbase. An example is "Income before income taxes and equity in
   earnings of affiliates". Each label of the filer with `before` must do so, and the label of the taxonomy does not count. The
   order also says nothing if no other line of the sum has a value. This second exception holds for each line of the proof.
5. **The rule still only fills a gap in its filing, and its ID stays `us-gaap/proven-part/pretax-income@2`,** because the
   proof is the same.

**Options.** Measured on 2026-12-27 with a script that models the rule, on the Notes files `2024q1`, `2026_02`, and `2026_08`:

| Option | Result |
| ------ | ------ |
| **The proof and the label (chosen)** | Fills 597 empty quarters and years of 215 companies in the release of 2026-12-27 |
| The proof without the order | Also takes the wider part of First Industrial and Sabra, which add the income of joint ventures before the tax |
| The proof alone | Also accepts the operating income of filers without interest, and the income of equity method investments of Ball and Freeport-McMoRan |
| A list of elements | Gives a wrong value for each filer that uses the element with its own meaning |

**Check of the order.** The presentation linkbase shows the order of the income statement. The two exceptions add 367 periods
of the wider part to the 899 of decision 1. In 364, no other line with a value stands between the wider part and the tax. The
other three belong to Morningstar (0001289419-24-000010), whose label names the tax first. For other lines, the second
exception adds 286 periods, all without such a line.

**Check of the amounts.** In 226 periods, a filing reports the alias and also a line that passes the label test. 217 are
equal. The other nine belong to Perspective Therapeutics, Connexa Sports, Keemo Fashion, and Snap One, and there the alias
stays. In 116 of 119 periods, the line is the sum of the domestic and the foreign pretax income. In the other three, of
Nelnet and Arbutus, the line is still the amount that the income statement taxes.

**Present figures.** 996 quarters and years of the release already have the same value. 41 have another one, from another
filing or from a calculation. In the larger ones, the new value less the tax gives the net income of the filing. For example,
Driven Brands has a loss of 848 million USD for 2023 (0001804745-24-000008), and the release shows 41 million. Some of the
others hold the income of equity method investments, which the wider part leaves out.

**Consequences.**

- A filer whose label has another wording, such as "Pretax income", still gets no value.
- A labeled element can hold the income of equity method investments, and the wider part leaves it out. Both have the same rule
  ID. If a filer changes from one to the other within a year, the fourth quarter is wrong, as in Amendment 2.
- No value of a line that the filer names itself is lost in the three Notes files, although more lines now pass the proof.
- The Notes files hold only the labels of the statements. An instance filing also has the standard label of the
  element. The label file of Fiserv holds both, so a test has these two labels.
- An older filing can have a standard label of another release. The rule can take it for a
  label of the filer, and the wider part can then stay empty. For another element, such a label can
  decide although the filer has its own label. No such label is known.
- `TRANSFORM_VERSION` goes to 59. Stored units get the values only after a full replay.

## Amendment 4 (2027-01-02): The Income Statement Wins Over the Tax Note

The owner decided on 2027-01-01 that the pretax income of the income statement counts if the tax note shows another one. The agent of
[STA-1185](https://linear.app/state-machine/issue/STA-1185), accessed 2027-01-02, decided the test. This amendment replaces the last two
sentences of Amendment 1.

**Reason.** Some filers report two pretax incomes. Advanced Micro Devices shows 4,140 million USD for 2025 in its income statement
and takes its tax from it. Its tax note adds the 26 million of equity method investments and shows 4,166 million with the element of the alias
(0000002488-26-000018). The alias went first, so the product showed the amount of the note.

**Decision.** The wider part replaces the filed total of its period if all of these hold:

1. The calculation proves the part, as decision 1 and Amendment 3 say.
2. The two values differ by more than the rounding.
3. No sum of the filer subtracts the income tax from a total of the pretax income. A sum that does not give its filed value counts too.

A line that the filer names itself and a standard element with another meaning still only fill a gap. The rule keeps its ID
`us-gaap/proven-part/pretax-income@2`, because the proof is the same.

**Options.** Measured on 2027-01-02 on the Notes files `2026_01` to `2026_06`:

| Option | Filed totals that it replaces | Why it won or lost |
| ------ | ----------------------------: | ------------------ |
| **The test of the decision (chosen)** | 84 of 33 companies | Each total stands only in a note |
| Without point 3 | 92 of 36 companies | For Kestrel, Lamb Weston, and Hesai, a sum also takes the tax from the total, so nothing decides between the two |
| Only if the two differ by the income of equity method investments | 59 | Leaves the other 25 wrong. Nomura shows 539,821 million JPY in its income statement and 531,550 million in its note (0001193125-26-277134) |
| The total goes first | 0 | Shows an amount that the income statement does not show |

**Check.** In all 84 periods, the income statement shows the part, and it does not show the total. In 76, the part less the tax
gives the filed net income, with or without the income of equity method investments. The other eight have another line after the tax, or the filing
lacks the tax or the net income of the period.

**Consequences.**

- Two filers with the wrong sign in their note, Tuniu and Huize, get the amount of the income statement.
- Two fourth quarters of `AeroVironment` go away. Both were wrong, because its year held the income of equity method investments and its
  nine months did not. Decision 5 now keeps the two apart.
- A filer with the same amount in both places keeps its alias value.
- `TRANSFORM_VERSION` goes to 94. Stored units get the values only after a full replay.

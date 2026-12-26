# ADR 0171: The Members of One Axis Give a Missing Line of Revenue

| Field | Value |
| ----- | ----- |
| Date | 2026-12-25 |
| Decided by | The agent of STA-1020. The project owner asked for the right income statement of Berkshire Hathaway |
| Ticket | [STA-1020](https://linear.app/state-machine/issue/STA-1020), accessed 2026-12-25 |

## Context

Berkshire Hathaway files its income statement in two groups: `InsuranceAndOther`, and
`RailroadUtilitiesAndEnergy`. It reports the revenue of the company. It reports its premiums, 88,902
million USD for 2025, only for the first group. So the largest insurer by revenue had no `PremiumsEarned`.

[ADR 0149](0149-segment-sum-fills-a-missing-value.md) fills a missing balance from members, but no flow.
Its proof is that the members add up to `Assets`, and that each member reports the concept. For the premiums, the
second group reports nothing. A missing fact is not a zero, unless something proves it.

## Assumptions

- A member that lists every line of its revenue leaves out no line. The rule accepts the list only if the
  lines add up exactly to the revenue of the member.
- No listed line holds an amount of another line, unless the calculation tree shows it. The rule reads the tree and
  then gives no sum. If an extension concept or a concept without an arc holds the amount, the sum is too low.
- A filing reports few lines per member. The rule reads up to 16.

## Decision

1. **The lines of a member prove which lines it does not have.** The members of one axis must add up exactly
   to the revenue of the company. In each member, exactly one set of two or more lines must add up exactly to its
   revenue. Then a line outside the set is zero, and the sum over the members is the value of the company.
   The rule gives no sum if such a member reports the line or a concept below it in the calculation tree.
   It also gives none if the set of the member holds a concept above the line.
2. **The rule gives only lines of revenue.** These are the standard concepts in an open group below `Revenue`, in any
   template, such as the premiums. A closed group, such as `bank-revenue`, already derives its one missing line. A sum
   there can replace a right value: a member that lists the parts of its noninterest income has no line for the total.
3. **A cost or a profit is no line.** The search leaves out each concept with a debit balance. It also leaves out each
   concept that the plug-in maps to a standard concept other than a line of revenue, such as the net income. A concept
   that the release in use does not hold, such as `CostOfGoodsSold`, has no known balance, so it is no line either. An
   alias of a line of revenue and a part of `Revenue` always count.
4. **An extension concept is a line**, although its balance is unknown. Without it, Berkshire Hathaway gets no value.
5. **The rule runs per filing**, after the alias lists. So the choice of the newest filing and the derivation of
   the fourth quarter treat the value as any other.

`xbrl/DESIGN.md`, "Line Sum", holds the rule in full.

## Amendment 1: Two More Cases Give No Sum

Date: 2026-12-25. Decided by the agent of [STA-1020](https://linear.app/state-machine/issue/STA-1020),
accessed 2026-12-25. Reason: the lines of a set do not overlap, so a relative in the set holds another part
of the amount. If two axes give different sums, nothing shows which one is right.

1. **Decision 1 has two more cases.** An axis gives no sum if the set of a member holds the line and a relative of
   it. A relative is another alias, or a concept above or below an alias in the calculation tree. A line gets no
   value if two axes give two of its aliases different sums.
2. **An approved extension concept can give a line its value**
   ([ADR 0174](0174-an-approved-extension-concept-of-one-company.md)).

Consequence: a company can lose a value in the replay. Nobody has counted these values yet.

## Amendment 2: An Alias of the Revenue Can Be a Line

Date: 2026-12-26. Decided by the agent of [STA-1112](https://linear.app/state-machine/issue/STA-1112),
accessed 2026-12-26. Reason: `RegulatedAndUnregulatedOperatingRevenue` is an alias of `Revenue`
([ADR 0056](0056-revenue-of-banks-utilities-and-producers.md), Amendment 4), but a filer can report it for one line.

**Decision 3 has one exception.** An alias of `Revenue` that needs the segment check of
[ADR 0116](0116-segment-revenue-from-a-part-needs-the-whole.md) counts as a line of a member. The other aliases of
`Revenue` are still no lines.

Consequence: the element counts as a line, like a concept without a mapping. Oncor reports it for one line of a product
(0001193311-26-000007). No filing is known where the exception changes a line sum.

## Options Considered

Measured on 2026-12-25 on the 10-K and 10-Q filings of the Notes archives `2026_02`, `2026_03`, and
`2026_10`, which are 5,942 filings. A value that differs by one rounding unit counts as equal. A comparison is one line of one filing and period that the filing also reports for the
company. The table counts every line, not only the standard concepts, to test the proof. The options
differ only in the lines that they accept.

| Option | Comparisons | Wrong values | Premiums of Berkshire Hathaway |
| ------ | ----------- | ------------ | ------------------------------ |
| **A (chosen):** extension concepts count, mapped costs and profits do not | 104 | 0 | 83,403, 88,257, and 88,902 million USD for 2023 to 2025 |
| B: extension concepts and mapped profits count | 96 | 3 | The same |
| C: only concepts with a known credit balance count | 66 | 0 | None |
| D: a table with the members of Berkshire Hathaway | None | Not measured | The same |

- B reads `OperatingIncomeLoss` and a cost as two lines of revenue. J.P. Morgan Real Estate Income Trust is the
  example: its operating income for 2025 becomes 47.0 million USD, and it filed 60.7 million.
- D breaks when the company renames a member, and helps no other company.

## Consequences

- In the three archives, the rule gives a value to one company, for three years. Every other sum
  belongs to a concept that is no standard line of revenue, such as those of Evercore and Hudson Pacific Properties.
- The rule never gives a cost. The costs of Berkshire Hathaway do not add up per group, because
  the groups report subtotals among them.
- A filing whose lines miss the revenue by a rounding unit gives no value. No tolerance applies.
- The transform version rises to 33, so the next run reads every company again. The filings of the past need a replay.

## Open Questions

- A filing can use extension concepts for a cost and a profit. If only these two add up to the revenue, the
  rule is wrong. No such case is in the three archives. A wrong value reopens part 4.
- The archives hold filings of 2026 only. The replay is the first run on older filings.

## Sources

- The 10-K of Berkshire Hathaway for 2025, accession `0001193125-26-083899`, and the 10-Q for the third quarter of 2026, accession
  `0001193125-26-452412`, read on 2026-12-25.
- The Notes archives `2026_02`, `2026_03`, and `2026_10` of the raw store, read on 2026-12-25.
- [ADR 0149](0149-segment-sum-fills-a-missing-value.md), for the balances.

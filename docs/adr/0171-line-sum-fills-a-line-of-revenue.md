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
- No listed line holds an amount of another line under a wider or narrower concept, such as direct premiums next to net
  premiums. The rule does not see this, and the sum is then too low.
- A filing reports few lines per member. The rule reads up to 16.

## Decision

1. **The lines of a member prove which lines it does not have.** The members of one axis must add up exactly
   to the revenue of the company. In each member, exactly one set of two or more lines must add up exactly to its
   revenue. Then a line outside the set is zero, and the sum over the members is the value of the company.
2. **The rule gives only lines of revenue.** These are the standard concepts in a group below `Revenue`, in any template.
3. **A cost or a profit is no line.** The search leaves out each concept with a debit balance. It also leaves out each
   concept that the plug-in maps to a standard concept other than a line of revenue, such as the net income.
   An extension concept has no known balance,
   and it counts as a line. Without it, Berkshire Hathaway gets no value.
4. **The rule runs per filing**, after the alias lists. So the choice of the newest filing and the derivation of
   the fourth quarter treat the value as any other.

`xbrl/DESIGN.md`, "Line Sum", holds the rule in full.

## Options Considered

Measured on 2026-12-25 on the 10-K and 10-Q filings of the Notes archives `2026_02`, `2026_03`, and
`2026_10`, which are 5,942 filings. A value that differs by one rounding unit counts as equal. A comparison is one line of one filing and period that the filing also reports for the
company. The table counts every line, not only the standard concepts, to test the proof.

| Option | Comparisons | Wrong values | Premiums of Berkshire Hathaway |
| ------ | ----------- | ------------ | ------------------------------ |
| **A (chosen):** extension concepts count, mapped costs and profits do not | 104 | 0 | 83,403, 88,257, and 88,902 million USD for 2023 to 2025 |
| B: extension concepts and mapped profits count | 96 | 3 | The same |
| C: only concepts with a known credit balance count | 68 | 0 | None |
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

- The rule can be wrong where a filing uses concepts of unknown balance for a cost and a profit that add up to the revenue, and no
  other set does. Extension concepts have no known balance, and neither has a
  concept that the release of 2026 does not hold, such as `CostOfGoodsSold`. No such case is in the three archives. A wrong value reopens part 3.

## Sources

- The 10-K of Berkshire Hathaway for 2025, accession `0001193125-26-083899`, and the 10-Q for the third quarter of 2026, accession
  `0001193125-26-452412`, read on 2026-12-25.
- The Notes archives `2026_02`, `2026_03`, and `2026_10` of the raw store, read on 2026-12-25.
- [ADR 0149](0149-segment-sum-fills-a-missing-value.md), for the balances.

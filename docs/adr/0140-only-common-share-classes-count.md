# ADR 0140: Only Common Share Classes Count

| Field | Value |
| ----- | ----- |
| Date | 2026-12-21 |
| Decided by | The agent of STA-868 |
| Superseded by | ADR 0143 |
| Ticket | [STA-868](https://linear.app/state-machine/issue/STA-868), accessed 2026-12-21 |

## Context

`add_share_totals` in `xbrl` gives the total of `SharesOutstanding` as the sum over the facts of
`CommonStockSharesOutstanding` on the axis `ClassOfStock`. It also gives one candidate per class,
which the company file and card 5.6 of the frontend show
([ADR 0128](0128-share-total-as-a-standardized-fact.md), Amendment 2).

Filers put more than classes of common shares on this axis:

- preferred stock, such as `SeriesAPreferredStock`
- treasury stock, which is not outstanding
- restricted stock and restricted stock units, which a class already counts
- warrants
- Berkshire's `EquivalentClassA`, the whole company counted in class A shares

Each of them adds to the sum and shows as a class. Berkshire's total grows by 1,418,900 shares, or
about 0.1%, and card 5.6 shows a third class.

The rule must tell these members from classes of common shares. A standard member is one of a
fixed list. An extension member has any name its filer gives it. The US GAAP taxonomy puts every
member of `ClassOfStockDomain` at one level, so its tree does not tell common from preferred stock.

In this ADR, "other stock" is a member of `ClassOfStock` that is not a class of common shares
outstanding.

## Assumptions

- Filers name members in English camel case, so a word starts at a capital. A member such as
  `SeriesB2preferredShares` escapes the rule. If many members break this, the rule is open again.
- The 400 most common members of the survey cover the cases that change a total. A new kind of
  other stock in more than a few companies opens the rule again.

## Decision

1. **A member of `ClassOfStock` is other stock if its name holds one of these words: `Preferred`,
   `Treasury`, `Warrant`, `Warrants`, `RestrictedStock`, `RestrictedCommon`, `EquivalentClass`.**
   A word matches only if it starts at a capital and the next letter is not lowercase. So
   `UnrestrictedStock`, `Nonpreferred`, and `NonVotingCommonEquivalentStock` stay classes.
2. **Other stock gives no class candidate and no part of the class sum.** If every class of a date
   is other stock, the equity component gives the total, as for a filing without classes.
3. **The rule lives in `core`, not in a plug-in.** Most of these members are extension members,
   which belong to no taxonomy. `core` already reads the word `Class` in member names.
4. **The rules `class-sum` and `class` get new versions, and `TRANSFORM_VERSION` goes up.**

## Options Considered

Measured on 2026-12-21 on the member survey of this session: the 400 most common members of
`ClassOfStock` in silver, with 182,451 facts in all.

| Option | Members dropped | Facts dropped | Drops a class of common shares |
| ------ | --------------- | ------------- | ------------------------------ |
| **A (chosen): a list of words for other stock** | 44 | 1,408 | No |
| B: keep a member only if it names `Common`, `Class`, `Ordinary`, `Share`, or `Unit` | 61 | 2,084 | Yes: `SubordinateVoting`, `MultipleVoting`, `LimitedPartner`, `SeriesA`, `Adr` |
| C: a list of the standard preferred members in the US GAAP plug-in | Only standard members | Fewer than A | No, but it keeps `TreasuryStock`, `RestrictedStock`, and `EquivalentClassA` |
| D: keep every member | 0 | 0 | No, but it keeps each member that "Context" lists |

- A drops each kind of other stock in the survey and no class of common shares.
- B drops real classes whose names hold none of its words.
- C misses each extension member, Berkshire's among them.
- D keeps the wrong totals.

## Consequences

- Berkshire's total is the sum of its class A and class B shares, and card 5.6 shows two classes.
- A company that puts preferred stock on the axis loses the preferred row on card 5.6.
- Members that name an event, such as `ReverseStockSplit` or `ExerciseOfIsos`, still count. The
  survey has 9 such members with 51 facts.
- Stored data changes only after a full replay of the transform, which the project lead starts.

## Sources

- The member survey of 2026-12-21: member, companies, and facts of the 400 most common members of
  `ClassOfStock`. The counts above come from it.
- Berkshire (CIK 0001067983) in gold in dev, read on 2026-12-21: `CommonClassA` 481,584,
  `CommonClassB` 1,405,974,025, `EquivalentClassA` 1,418,900, total 1,407,874,509.
- `xbrl/taxonomy/us-gaap/2026/stm/us-gaap-stm-com-def-2026.xml` at commit `5ce211d`: the members
  of `ClassOfStockDomain`, all at one level.

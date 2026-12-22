# ADR 0143: Silver and Gold Hold Share Counts as Filed

| Field | Value |
| ----- | ----- |
| Date | 2026-12-22 |
| Decided by | The project lead, in the chat of the STA-894 session. The agent of STA-900 chose the element as the source of the kind, and the order of the steps |
| Ticket | [STA-900](https://linear.app/state-machine/issue/STA-900), accessed 2026-12-22 |

## Context

[ADR 0140](0140-only-common-share-classes-count.md) drops a member of the axis `ClassOfStock` if
its name holds a word such as `Preferred` or `EquivalentClass`. The goal was a correct total for
Berkshire, which reports its whole company counted in class A shares as one more class.

[STA-894](https://linear.app/state-machine/issue/STA-894), accessed 2026-12-22, measured the share
counts of all companies. A list of words does not find the larger error: some companies report a
class and also a combined class that holds it. Brown-Forman reports class A, nonvoting stock, and
"class A and nonvoting", so its total in gold is double.

Rules that infer the meaning of a class would have to grow with each new case. The choice binds
`xbrl`, silver, gold, and the frontend.

In this ADR, the **kind** of a share count says which stock it counts: common, preferred, or
treasury.

## Assumptions

- The element that a company uses for a count tells its kind in most filings. For example,
  `PreferredStockSharesOutstanding` counts preferred shares. Some companies use the
  element of common shares for other stock, so these counts get the kind common. Of the 190,434
  class facts of `CommonStockSharesOutstanding`, 1,139 (0.6%) have `Preferred` in the class name,
  and 412 (0.2%) have `Treasury`. The preferred elements hold 166,122 facts with `Preferred` in the
  class name. If either percentage grows above 2%, the decision is open again.
- The frontend can show the classes without a total from gold.

## Decision

1. **Silver and gold hold each share count as filed.** The class keeps its name and its value. No
   rule drops a class, merges two classes, or marks a class because of its name or its value.
2. **The kind of a count comes from the element that the company uses.** No rule reads the kind
   from the name of a member, and no rule infers it with arithmetic.
3. **The frontend derives what a page needs beyond the filed counts**, such as a sum over the
   classes. Silver and gold do not.
4. **The word list goes first.** The PR of this ADR removes it. STA-896 removes the class sum and
   the rule for copied classes ([ADR 0129](0129-member-family-next-to-each-dimension.md)) from
   silver. Gold and the frontend must work without a total before that step reaches the data.

## Options Considered

Measured on 2026-12-22 on the current files of `as_is_facts` in dev, for STA-894.

| Option | Finds | Misses or gets wrong |
| ------ | ----- | -------------------- |
| **A (chosen): as filed, kind from the element** | Every count that a company reports | Gives no total for a company that files none |
| B: the word list of ADR 0140 | The names with a listed word | 948 of the 1,228 class names belong to one company. In 260 cases with a filed total, the sum matches the total in 80 cases with the listed members and in 34 without them |
| C: arithmetic, such as "a class is the sum of two others" | 29 companies with a combined class, and Berkshire on 37 dates | Chance matches on small or rounded counts, such as class C of Visa |

- A adds no guess of ours to the data. A reader can compare each number with the filing.
- B and C infer a meaning that the filing does not state. Each new case needs a new rule.

## Consequences

- `EquivalentClassA` is a class of Berkshire again, with its filed name.
- Until STA-896, a filing without a total of its own gets the class sum. The sum counts each member
  of the axis except a copied extension class: a combined class, an equivalent class, preferred
  stock, treasury stock, warrants, and restricted stock. So the totals of
  Brown-Forman and Visa stay too high, and the total of Berkshire is too high again.
- In such a filing, treasury stock alone on the axis becomes the total, and the equity component
  does not count. A conflict on any member of the axis blocks the total.
- After STA-896, a company that files its shares only per class has no total in silver or gold.
- The rules are `class-sum@2` and `class@1` again, because they behave as those versions do.
  `TRANSFORM_VERSION` goes up.
- After the deploy, the next daily run writes the filing days of its window again, and the next
  series run writes a base. Older units change only after a full replay.
- Until the replay, `split_events` compares no class sum of version 9 with one of version 10,
  because their rule IDs differ. So it can miss a split between the two filings.

## Open Questions

- How does gold find a stock split of a company without a filed total? `split_events` compares the
  totals of two filings. STA-895 answers it.
- Does the frontend show a sum over the classes, and how does it treat a combined class? The
  mockup of STA-899 answers it.

## Sources

- The project lead in the chat on 2026-12-22, on option C: "That's a hack, we will not do that.
  Worst case, report as is and classified by us as 'common shares' 'preferred shares' 'treasury
  shares' etc in a suitable visualization. [...] In fact, remove all the hacks so far". And: "If
  needed, the frontend can hack stuff together but not us".
- Linear document
  [Findings: Which Share Counts Companies Report (STA-894)](https://linear.app/state-machine/document/findings-which-share-counts-companies-report-sta-894-db36428fc92d),
  accessed 2026-12-22: the counts of "Options Considered".
- The same Linear document, "Class Names per Element": the counts of "Assumptions", and how to
  repeat them. The counts cover facts with one dimension, the class.
- Brown-Forman (CIK 0000014693) in the gold files of 2026-12-21 in dev: total 917,406,000 at
  2026-04-30, with the combined class at 458,703,000.

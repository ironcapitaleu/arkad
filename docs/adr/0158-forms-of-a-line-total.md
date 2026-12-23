# ADR 0158: Zero, Missing, and Conflicting Lines in the Forms of a Line Total

| Field | Value |
| ----- | ----- |
| Date | 2026-12-23 |
| Decided by | The agent of STA-945 |
| Ticket | [STA-945](https://linear.app/state-machine/issue/STA-945), accessed 2026-12-23 |

## Context

A **line total** adds filed lines into one standard concept. [ADR 0151](0151-statement-lines-per-template.md)
needs one that subtracts a line, one that needs only one line, one that replaces parts, and one that
runs before the alias list. It does not say what happens at the edges of these forms. The choices bind
each definition that uses a form. The first ones are the provision of a bank (STA-950) and the
investment and debt flows (STA-951).

An **upper line** is a line whose value already holds its parts, such as the proceeds from the sale and
maturity of securities. A **conflict** is two copies of one fact that disagree inside one filing.

## Assumptions

- If an upper line of zero is a true total, its parts add up to zero.
- No planned definition both subtracts a line and needs only one line.

## Decision

1. **An upper line of zero does not replace its parts.** A value other than zero does, and so does a
   conflict.
2. **A sum needs an added line.** If the filing reports only a subtracted line, there is no value.
3. **A conflict on a line of the sum blocks the value, also before the alias list.** The alias does not
   take its place. If the sum has no value for another reason, such as a missing line, the alias list
   and the parts run.

## Amendment 1: Count of Smaller Sums

| Field | Value |
| ----- | ----- |
| Date | 2026-12-23 |
| Decided by | The agent of STA-951 |

The open question asks how often a smaller sum of a newer filing replaces a full one. The agent
counted the seven cash flow concepts of [STA-951](https://linear.app/state-machine/issue/STA-951)
(accessed 2026-12-23) on the 105 fixture filings of `xbrl`, without dimensions. A temporary test on
commit `4f5fff9` ran tiers 1 and 2 on each filing and compared the values per company, concept, and
period. The repository does not hold the test.

- **21 values have the same concept and period in more than one filing. 2 of them differ:**
  `DebtIssued` and `DebtRepaid` of Disney for the nine months to June 2025. In both, the newer
  sum is smaller.
- **Both smaller sums are the better value.** The 10-Q of 2025 reports the debt lines of the
  statement and also totals in a note, so its sum counts an amount twice. The 10-Q of 2026 reports
  only the lines of the statement.
- **No filing reports `ProceedsFromSaleAndMaturityOfAvailableForSaleSecurities` as zero.** So
  decision 1 changes no value of the fixture filings.

The decisions stay. The sample is small, so it does not prove that every smaller sum is better.

## Options Considered

No count exists: no definition used a form on 2026-12-23. The mechanism decides each choice.

| Case | Chosen | Other option | What the other option does |
| ---- | ------ | ------------ | -------------------------- |
| Upper line 0, part 300, other line 20 | 320 | The zero replaces the part: 20 | Drops a filed value of 300 with no finding. If the zero is a true total, both options agree |
| Only the subtracted line, 300 | No value | -300 | Shows a cost as a negative total |
| Conflict before a filed alias | Blocked | Take the alias | Takes the weaker source and hides that the better one disagrees |

- A zero already counts as absent for a blocking line
  ([ADR 0156](0156-blocking-lines-of-a-line-total.md)). Choice 1 follows the same rule.
- A conflict on the first concept of an alias list also blocks, and the next concept does not take its
  place. Choice 3 follows the same rule.

## Consequences

- With the form that needs only one line, a missing subtracted line gives a sum that is too high, with
  no finding.
- If two lines of a sum have different start dates, there is no value, also with the form that needs
  only one line.
- A newer filing can report fewer lines for an old period. The newest filing wins, so its smaller sum
  replaces the full one.
- A reversal after STA-950 or STA-951 changes stored values and needs a replay.

## Open Questions

- STA-951 is the first ticket that can count how often a smaller sum of a newer filing replaces a full
  one.

## Sources

- `xbrl/src/core/alias.rs` at `845f068`: the rules for a zero and for a conflict.
- The review of [ironcapitaleu/arkad#1012](https://github.com/ironcapitaleu/arkad/pull/1012), accessed
  2026-12-23: the case of the upper line of zero.

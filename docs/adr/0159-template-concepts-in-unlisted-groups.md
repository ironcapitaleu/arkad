# ADR 0159: A Template Concept Sits in a Group That No List Holds Yet

| Field | Value |
| ----- | ----- |
| Date | 2026-12-23 |
| Decided by | The agent of STA-946 |
| Ticket | [STA-946](https://linear.app/state-machine/issue/STA-946), accessed 2026-12-23 |

## Context

[ADR 0151](0151-statement-lines-per-template.md) gives each industry template its own statement
lines and groups, such as `LoansNet` in `bank-assets`. A **template concept** is a concept of such a
group.

The concepts and the groups arrive in different tickets. STA-946, STA-947, STA-948, and STA-950 add
the concepts. STA-876 adds the groups to the templates later. In between, each concept of a statement
needs a placement: the top of the statement, or a child of one group with a weight.

`statement::groups()` lists the groups of every company. A statement gets its lines, its checks, and
its derived values from that list. So a wrong placement changes the statement of companies that are
no bank and no insurer.

[ADR 0011](0011-concept-hierarchy.md), Amendment 1, lets a group have a name before a
list holds it.

## Assumptions

- STA-876 adds each group with the name, the parent, and the weights of ADR 0151. If a group changes,
  the placement of its concepts changes too.
- No code needs the lines of a template before STA-876. If gold needs them earlier, it cannot take
  them from `Statement`.

## Decision

1. **A template concept is a child of its template group from the start.** It has the group and the
   weight of ADR 0151. The enum of its statement, such as `BalanceSheetGroup`, holds the group name.
2. **`statement::groups()` does not list the group.** So the concept resolves and reaches silver, but
   it gets no line, and it enters no other line, no roll-up check, and no roll-up derivation. The rules
   that read a series, such as the fourth quarter and the chronology check, still apply.
3. **The rule binds STA-947, STA-948, and STA-950.** STA-876 adds the groups to the lists of the
   templates and moves no concept.

## Amendment 1: The Groups Keep the Enum of Their Statement

Date: 2026-12-23. Decided by the agent of
[STA-876](https://linear.app/state-machine/issue/STA-876), accessed 2026-12-23. Reason: the open
question leaves this choice to STA-876.

1. **A template group needs no enum of its own.** Each statement module lists the groups of the bank in
   `BANK_GROUPS` and those of the insurer in `INSURER_GROUPS`, next to `GROUPS`. `Template::groups` joins
   them. A rule ID and a finding name every group in the same way, so one enum per statement is enough.
2. **The roll-up checks and the roll-up derivation read a template group only for a period with that
   template.** `Statement` still gives a template concept no line.

## Options Considered

Read on 2026-12-23 in `xbrl/src/core/statement/mod.rs` and `xbrl/src/core/roll_up_check.rs` at
`845f068`.

| Option | Lines of every company | Checks and derived values of every company | Work of STA-876 |
| ------ | ---------------------- | ------------------------------------------ | --------------- |
| **A (chosen): template group, not listed** | No change | No change | Adds the groups |
| B: top of the statement | One more line per concept, empty for most companies | No change | Adds the groups and moves each concept |
| C: template group, listed in `statement::groups()` | More lines and other lines | New groups run for every company | Moves the groups |
| D: an existing group, such as `current-assets` | More lines, and other lines with other values | Other lines change | Adds the groups and moves each concept |

- Option B also calls a component such as `LoansNet` a total.
- Option D is wrong for a bank: it reports no current assets.

## Consequences

- No line, check, derivation, or value of an existing concept changes.
- **`Statement` does not show a template concept.** It accepts the fact and gives it no line.
  A reader finds the value in the standardized facts.
- A template concept resolves for every company that reports the element. For example, an industrial
  company with debt securities gets `AvailableForSaleSecurities`.
- A flow such as `DepositsChange` gets a derived fourth quarter. If a company
  reports a concept in two 10-Ks and leaves it out of the 10-Qs between them, the chronology check
  reports a `Gap` for each of these quarters.
- **Gold shows these values too early.** ADR 0154 leaves a template concept out of the file of a company
  with another template. The build of gold has no such filter on 2026-12-23. Until it has one, a
  company file holds each template concept with a value. The filter has its own ticket
  ([STA-957](https://linear.app/state-machine/issue/STA-957), accessed 2026-12-23).

## Open Questions

- Does a template group need its own enum? STA-876 answers it when it builds the lists.

## Sources

- `xbrl/src/core/statement/mod.rs`, `xbrl/src/core/roll_up_check.rs`, and
  `xbrl/src/core/elements/roll_up.rs` at `845f068`: how a statement uses the listed groups.
- `gold/sql/statement_lines.sql` and `gold/sql/files.sql` at `845f068`: both take every concept with a
  value.
- [ADR 0154](0154-gold-publishes-the-lines-of-a-template.md): the filter of the company files.

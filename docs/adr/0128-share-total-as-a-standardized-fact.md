# ADR 0128: The Total of Shares Is a Standardized Fact of `SharesOutstanding`

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project lead on 2026-12-15 ([STA-769 comment `81dc8cc1`](https://linear.app/state-machine/issue/STA-769#comment-81dc8cc1), accessed 2026-12-15). Amendment 1 accepted by the project lead on 2026-12-16 ([STA-772 comment `6e16928d`](https://linear.app/state-machine/issue/STA-772#comment-6e16928d), accessed 2026-12-16), with decision 3 as corrected ([STA-772 comment `38f69ed2`](https://linear.app/state-machine/issue/STA-772#comment-38f69ed2), accessed 2026-12-16) |
| Date | 2026-12-15 |
| Deciders | The project lead |
| Ticket | [STA-769](https://linear.app/state-machine/issue/STA-769), accessed 2026-12-15 |

## Context

Gap 5 of [ADR 0113](0113-gold-reads-standardized-values-from-silver.md): gold
computes the total of shares outstanding of a filing and date itself, in `shares.sql` and
`split_events.sql`. It takes the value without dimensions, else the sum over the members of
`ClassOfStock`, else the member `CommonStock` of `EquityComponents`, else
`CommonStockIncludingAdditionalPaidInCapital`. So gold names two axes and two members.

The `xbrl` crate must give one total per filing and date, and silver must keep the rule that gave
each total. Gold then reads the total (STA-772). STA-770 decides how the sum drops a duplicate
extension class.

**Share-class axis**: an axis whose members split the shares of a company, of kind class of stock
or equity components. The trait `ShareClassAxes` names them per plug-in.

No as-is fact with a dimension becomes a candidate of `SharesOutstanding` today: `resolve_aliases`
takes a disclosure concept only without dimensions. So the rule runs on the as-is facts of one
filing, in the transform state `StandardizeFiling`.

## Decision

1. **The total is a candidate of `SharesOutstanding` without dimensions**, so it becomes a
   standardized fact. A plain value keeps its alias rule. A total from the sum over the classes, or
   from a common-stock component, gets a rule of its own.
2. **The fields that every standardized fact has keep the rule.** `rule` names the rule that gave
   the total, `confidence` its tier, and `inputs` the keys of the class or component facts. Silver
   needs no new column and no new table.
3. **A plain value wins over the classes and the component.** This holds also if the alias rule
   blocks the plain value. The component with the first `ComponentRole` wins over the second.
4. **The transform runs again.** The rule runs in `StandardizeFiling`, so `TRANSFORM_VERSION` goes
   up by one in the PR that wires the rule.

## Amendment 1: Gold Reads the Total from the Candidates

Date: 2026-12-16.

### Why

"Consequences" says that gold reads the total from the standardized facts. `silver.standardized_facts`
holds one current value per entity, concept, period, unit, and dimensions, with no value per
filing. Gold finds a stock split from the totals of two filings for one date, so it needs the total
of each filing. `silver.candidates` holds it, with `rule`, `inputs`, `filing_id`, `filed`, and
`accepted`.

### Decision

1. Gold reads the candidates of `SharesOutstanding` without dimensions and without a scope.
2. The step `refresh_mirror` copies them into the table `mirror_share_totals`, by the units of the
   dataset `candidates`. The table replaces `mirror_as_is_facts`, which held the share facts.
3. The next run in the mode `daily` moves the ledger `built_units` from units of `as_is_facts` to
   units of `candidates`. The old ledger rows are all in the delete set, and every candidate unit
   is in the insert set: 0.68 GB of files on 2026-12-16, under the guard of 2 GB. No run in the
   mode `full` is needed.

### Consequences

- `shares.sql` and `split_events.sql` name no element, axis, or member of US GAAP.
- A blocked candidate has no value, so its filing gives no total for that date.

## Options Considered

Measured on 2026-12-15 on `main` at `5b951074`.

| Option | Holds the value | Schema change | Replay of the transform |
| ------ | --------------- | ------------- | ----------------------- |
| **A (chosen): a standardized fact** | Yes | None | Yes |
| B: a finding kind, as `ProductTotal` | No: `findings` has no value column | None | No |
| C: a new dataset `share_totals` | Yes | A row type, a table, a view, a writer | Yes |

- A reuses `rule`, `confidence`, and `inputs` of `StandardizedFact`, which every standardized fact
  carries.
- B marks facts but holds no value, so gold would still add the classes.
- C repeats what `standardized_facts` already holds. ADR 0121 rejected the same kind of option.

## Consequences

- Gold reads `SharesOutstanding` without dimensions from the standardized facts and names no class
  axis or member (STA-772).
- To compare two totals, gold compares their `rule` and the member pairs of their `inputs`, so it
  names no member.
- The replay of the transform rewrites the candidates of every filing once.
- STA-770 changes the sum over the classes behind the same rule ID, with a new version of the rule.

## Open Questions

- STA-770 decides how the sum drops a duplicate extension class, such as `CapitalClassC` of
  Alphabet.

## Sources

- `gold/sql/shares.sql:72-86` and `gold/sql/split_events.sql`, at `5b951074`: the rule of gold.
- `xbrl/src/core/standardized.rs:40-48`, at `5b951074`: `confidence`, `rule`, and `inputs` of
  `StandardizedFact`.
- `xbrl/src/core/alias.rs:93-120`, at `5b951074`: `resolve_aliases` skips a disclosure concept with
  dimensions.
- `sec/src/lib/implementations/states/transform/standardize_filing/mod.rs:79-82`, at `5b951074`:
  the transform calls `resolve_aliases`.
- [ADR 0113](0113-gold-reads-standardized-values-from-silver.md), "Gaps", row 5.
- [ADR 0121](0121-product-totals-as-findings.md), "Options Considered".

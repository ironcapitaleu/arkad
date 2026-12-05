# ADR 0115: Shares Outstanding Is a Disclosure Concept With a Fixed Unit

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project lead on 2026-12-05 ([STA-768 comment `b972c55a`](https://linear.app/state-machine/issue/STA-768#comment-b972c55a), accessed 2026-12-05) |
| Date | 2026-12-05 |
| Deciders | The project lead |
| Ticket | [STA-768](https://linear.app/state-machine/issue/STA-768), accessed 2026-12-05 |

## Context

[ADR 0113](0113-gold-reads-standardized-values-from-silver.md), gap 4, needs a standard concept for
the shares outstanding: an instant in shares, with `CommonStockSharesOutstanding` as its alias. Gold
reads `CommonStockSharesOutstanding` from as-is facts today. STA-772 switches gold to the standard
concept, so gold binds to its stored name.

**Standard concept**: a concept of the `xbrl` crate, such as `Revenue`. Silver stores its name in
the column `concept` of `standardized_facts`.

**Fixed unit**: one unit that every value of a standard concept has. A standard concept of money has
no fixed unit, because a filer can report in any currency.

The crate has 60 standard concepts before this change. Each is an amount of money or a per-share
amount. Tiers 1 and 2 of resolution read no unit: a fact in any unit gives a candidate.

## Decision

1. **The shares outstanding are the standard concept `SharesOutstanding` of a new disclosure
   `ShareCount`.** Its alias list holds `CommonStockSharesOutstanding`, with the rule
   `us-gaap/alias/shares-outstanding@1`. It has no placement in the roll-up tree.
2. **A new trait `Measured` gives a standard concept a fixed unit.** `ShareCountConcept` implements
   it with the unit `shares`. Tiers 1 and 2 give a concept with a fixed unit no candidate from a fact
   in another unit.

## Options Considered

Measured on 2026-12-05 in `arkad-dev-516509`, on the instance unit of the filing day 2026-11-16,
and on the fixture 10-Q `0001628280-26-068246` of the crate.

| Option | Roll-up tree | Unit check | Plug-ins that repeat the check |
| ------ | ------------ | ---------- | ------------------------------ |
| **A (chosen): disclosure `ShareCount`, trait `Measured`** | Unchanged | In the core, from the concept | None |
| B: a concept of the balance sheet | Needs a placement, but a count adds to no amount | In the core | None |
| C: a concept of the disclosure `PerShare` | Unchanged | None | Each |
| D: disclosure `ShareCount`, unit in the alias list of the plug-in | Unchanged | In each plug-in | Each |

- A keeps the count out of every group and every check of the tree. The unit belongs to the concept,
  so a later plug-in, such as `ifrs`, gets the check without code of its own.
- B puts a count into a tree of amounts. Each group would need to skip it.
- C files a count under per-share amounts. A per-share amount divides money by shares, so the name
  misleads.
- D repeats the unit in each alias list of each plug-in that maps the concept.

On 2026-11-16, 4,196 facts of `CommonStockSharesOutstanding` at copy rank 0 are in the unit
`shares`, and none is in another unit. 1,652 of them, in 396 filings, have no dimensions. The
unit check rejects no value of that day. It stops a value in a wrong unit, such as `USD`, from
reaching gold as a count.

The fixture 10-Q reports `CommonStockSharesOutstanding` in `shares` at 2 instants. Both sources of
the fixture, the Notes rows and the instance, give 2 values of `SharesOutstanding`.

## Consequences

- Silver gets a row of `SharesOutstanding` for each filing and instant with a value without
  dimensions. Silver runs again to fill the past units.
- A filing that reports the count only per class of stock has no value. Gap 5 of ADR 0113 adds the
  total over the classes as a rule of the crate.
- `dei:EntityCommonStockSharesOutstanding` is not an alias. It holds the count at the date of the
  cover page, not at the end of the period.
- A later concept with a fixed unit, such as the weighted average shares, implements `Measured`.
  No existing trait changes.
- The decision does not cover the split adjustment. Gold keeps it.

## Open Questions

- Whether a later list adds a concept of the shares issued, for a filer that reports no count of
  the shares outstanding. The ticket of gap 5 decides.

## Sources

- `xbrl/src/core/elements/` and `xbrl/src/core/alias.rs` at commit `7557ec79`
  ([xbrl/src/core](https://github.com/ironcapitaleu/arkad/tree/7557ec79/xbrl/src/core), accessed
  2026-12-05): 60 standard concepts, no unit check in tiers 1 and 2.
- [ADR 0113](0113-gold-reads-standardized-values-from-silver.md), "Consequences", gap 4.
- Query of 2026-12-05 on `silver.as_is_facts_all_units`, `source = 'instance'`,
  `unit_key IN UNNEST(['2026-11-16'])`, `CommonStockSharesOutstanding` at copy rank 0, grouped by
  unit and by whether the fact has dimensions: 99,614,720 bytes billed.
- `xbrl/tests/dedup_real_filing.rs`: the count of `SharesOutstanding` values of the fixture 10-Q.

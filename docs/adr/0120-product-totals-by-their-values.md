# ADR 0120: The `xbrl` Crate Finds Product Totals by Their Values

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project lead on 2026-12-09 ([STA-822 comment `184bf6d1`](https://linear.app/state-machine/issue/STA-822#comment-184bf6d1), accessed 2026-12-09). Amendment 1: accepted by the project lead on 2026-12-09 ([STA-822 comment `cdb2ca75`](https://linear.app/state-machine/issue/STA-822#comment-cdb2ca75), accessed 2026-12-09) |
| Date | 2026-12-09 |
| Deciders | The project lead |
| Ticket | [STA-822](https://linear.app/state-machine/issue/STA-822), accessed 2026-12-09 |

## Context

Gold shows the revenue of the business segments and the regions of a company. The project lead
wants it to show the revenue of each product too, such as iPhone, Mac, and iPad of Apple
(STA-798, STA-824). Filers tag this revenue on the axis `ProductOrService`, which the `us_gaap`
plug-in gives the kind `Product`.

The members of one filing mix totals and parts:

- Apple tags `Product` next to `IPhone`, `Mac`, `IPad`, and `WearablesHomeandAccessories`.
  `Product` is the sum of the four.
- Amazon and Microsoft tag `Product` and `Service`, or `ServiceOther`, next to their product
  lines.
- Alphabet tags its products inside the business segment `GoogleServices`. In its filings up to
  2019, `AdvertisingRevenue` is the sum of `GoogleProperties` and `GoogleNetworkMembersProperties`.

A list of all members counts revenue twice. A name does not tell a total from a part:
`ServiceOther` is the service total of Microsoft and one line of Meta.

**Group**: one filing, entity, standard concept, period, unit, and set of other pairs, such as one
business segment.

**Total**: a product member whose value equals the sum of other members of its group.

[ADR 0113](0113-gold-reads-standardized-values-from-silver.md) puts each rule that picks values
among the facts of a filing in the `xbrl` crate, not in the gold SQL. The project lead chose on
2026-12-09 that silver holds this rule too.

## Decision

1. **A product member is a total if its value lies within 0.5% of the sum of a set of at least two
   other members of its group.** Every other member is a part. A member with the value zero is a
   part, so two members that cancel out make no total.
2. **`mark_product_levels` in the `xbrl` crate marks each reported product candidate.** A blocked
   candidate gets no mark and takes part in no sum. The rule ID is `core/segment/product-level@1`.
3. **A group with more than 16 members gets no mark.** The check tries each set of members, and
   a group of 16 members has 65,536 sets.

The decision does not cover where silver stores the mark. STA-823 decides it.

## Amendment 1: Only Members With the Sign of the Total Join Its Sets

Date: 2026-12-09. The review of
[ironcapitaleu/arkad#904](https://github.com/ironcapitaleu/arkad/pull/904) (accessed 2026-12-09)
found two cases where the rule of Decision 1 marks parts as totals:

- A member of zero joins a set. With `Service` 80, `Services` 80, and a line of zero, each of the
  two equal members equals the sum of the other and the zero, so both become totals and a reader
  leaves out the 80. A line with the value zero is common in the comparative years of a product
  that a company stopped selling.
- A member of the other sign joins a set. With `Hardware` 10, `Software` 5, and `Returns` −5,
  `Software` equals `Hardware` + `Returns`, so `Software` becomes a total.

**Decision:** a set of a total holds only members with the sign of the total. A member of zero is
a part and joins no set. Every other part of Decision 1 stays.

**Consequences:**

- A total that the filing reports net of a negative line, such as revenue net of returns, is not
  found. It stays a part.
- The two cases above give no total.

## Options Considered

Measured on 2026-12-09 in `arkad-dev-516509`, on the current rows of
`silver.standardized_facts_all_units` in the buckets `t13` and `t36`: 858 company-years that tag
one-year `Revenue` on `ProductOrService` with no other axis.

| Sum of the product members against the consolidated revenue | Company-years | Share |
| ----------------------------------------------------------- | ------------- | ----- |
| Within 0.5% of the revenue: parts only | 413 | 48% |
| Within 0.5% of twice the revenue: one full level of totals | 48 | 6% |
| Between 1 and 2 times the revenue: some totals | 208 | 24% |
| Below the revenue: a partial list | 88 | 10% |
| Other | 101 | 12% |

| Option | Finds Apple's `Product` | Data it needs | Where the rule lives |
| ------ | ----------------------- | ------------- | -------------------- |
| **A (chosen): a set of other members sums to the member** | Yes | The values of one filing | The crate |
| B: the member equals the sum of all other members | No, `Service` is not part of `Product` | The values of one filing | The crate |
| C: the hierarchy of the definition linkbase of the filing | Yes, if the filer nests the members | A linkbase that silver does not store | The crate |
| D: no mark, the reader shows each member as reported | No | None | None |
| E: rule A in the gold SQL | Yes | The values of one filing | Gold, against ADR 0113 |

- A finds a total that sums only some of the other members, as Apple's `Product` does. The
  allowance of 0.5% covers values rounded to millions on a revenue of 100 million, as in
  [ADR 0116](0116-segment-revenue-from-a-part-needs-the-whole.md).
- B misses the totals of the 208 company-years between 1 and 2 times the revenue.
- C needs a new parser and a new dataset, and many filers place all members directly below the
  domain.
- D counts revenue twice in at least 30% of the company-years: the 256 of 858 with one full level
  or some levels of totals. The 101 of "Other" can add more.
- E puts a value rule back into gold.

## Consequences

- A part can match a set of other parts by chance, for example 40 = 28 + 12. Rule A then marks it
  a total, and a reader leaves it out. The rate is not measured.
- A total with only one part, such as `Service` next to an equal `Services`, stays a part. A reader
  then shows two equal values.
- A partial list keeps all its members as parts. Their sum lies below the consolidated revenue.
- A group with more than 16 members has no mark. A reader that shows only marked values shows none
  of its products.
- A company that nests a member below a sum of totals still gets the right marks, because each
  level is a set of other members.
- The rule changes no value and gives no finding.
- STA-823 stores the mark in silver, and STA-824 shows the parts in gold.

## Open Questions

- How often a part matches a set by chance, and how many groups have more than 16 members. The
  run of the rule over the stored units of STA-823 counts both. A rate that hides real products
  reopens the decision.

## Sources

- `xbrl/src/us_gaap/mod.rs` at commit `cd3d79ed`
  ([xbrl/src/us_gaap](https://github.com/ironcapitaleu/arkad/tree/cd3d79ed/xbrl/src/us_gaap),
  accessed 2026-12-09): the axis `ProductOrService` of kind `Product`.
- Query of 2026-12-09 on `silver.standardized_facts_all_units`, the base and delta units of the
  buckets `t13` and `t36` that `silver.unit_manifests` lists, the current row per key, one-year
  `Revenue`: 205,520,896 bytes billed. It gives the table of "Options Considered".
- Query of 2026-12-09 on the same table, the buckets `t13`, `t36`, `t41`, `t44`, `t55`, and `t60`,
  the 6 fixture companies (Apple, Microsoft, Alphabet, Amazon, Meta, NVIDIA), one-year `Revenue`
  with at most two pairs: 120,586,240 bytes billed. It gives the members of "Context".
- The choice of the project lead of 2026-12-09 that silver holds the rule, a form answer in the
  session of [STA-822](https://linear.app/state-machine/issue/STA-822), accessed 2026-12-09.

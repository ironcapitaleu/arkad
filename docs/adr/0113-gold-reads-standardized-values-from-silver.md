# ADR 0113: Gold Reads Standardized Values From Silver and Names No US GAAP Element

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project lead on 2026-12-05 ([STA-765 comment `b4ed0851`](https://linear.app/state-machine/issue/STA-765#comment-b4ed0851), accessed 2026-12-05) |
| Date | 2026-12-05 |
| Deciders | The project lead |
| Ticket | [STA-765](https://linear.app/state-machine/issue/STA-765), accessed 2026-12-05 |

## Context

The project lead decided on 2026-12-05 that gold holds no hardcoded labels or values. Asked where
gold gets the US GAAP names that its SQL holds, the lead answered on 2026-12-05: "it should
definitely be from the silver layer, not hardcoded inside gold. If the silver layer currently
cannot support it then we need to see".

**US GAAP name**: the name of an element, an axis, or a member, as silver writes it: without the
prefix `us-gaap:`, without the suffix `Axis` or `Member`, and, for an axis, without the prefix
`Statement`. For example, `BusinessSegments`
stands for `us-gaap:StatementBusinessSegmentsAxis`.

**Standard concept**: a concept of the `xbrl` crate, such as `Revenue` or `EarningsPerShareBasic`.
Its name belongs to the contract of the gold files, so the SQL keeps it.

**Extension member**: a member that a company defines in its own namespace, such as `CapitalClassC`
of Alphabet. The US GAAP release does not hold it.

`git grep -noE "'(us-gaap:)?[A-Z][A-Za-z]{6,}'" -- gold/sql/` on `main` (`e860c538`) and on the
open gold PRs #869 (`490ae5f5`), #870 (`3441d31d`), and #871 (`9cd774c2`) finds 39 literals that
are not standard concepts. #872 (`0b444896`) and #873 (`c902f5b1`) change no file of `gold/sql/`.

| File | Literals | Names |
| ---- | -------- | ----- |
| `refresh_mirror.sql` | 7 | `CommonStockSharesOutstanding`, `RevenueFromContractWithCustomerExcludingAssessedTax`, `Revenues`, `SalesRevenueNet`, `OperatingIncomeLoss`, `BusinessSegments`, `Geographical` |
| `segments.sql` | 14 | `RevenueFromContractWithCustomerExcludingAssessedTax`, `Revenues`, `SalesRevenueNet`, `OperatingIncomeLoss`, `BusinessSegments`, `Geographical`, `ConsolidationItems`, `OperatingSegments` |
| `shares.sql` | 9 | `CommonStockSharesOutstanding`, `ClassOfStock`, `CommonClassC`, `CapitalClassC`, `EquityComponents`, `CommonStock`, `CommonStockIncludingAdditionalPaidInCapital` |
| `split_events.sql` | 9 | The same 7 names as `shares.sql` |

`CapitalClassC` is an extension member. The other names are in the US GAAP release of 2026.

Gold reads the share and segment facts as filed, from `as_is_facts`, through
`mirror_as_is_facts`. Silver already holds segment values in standardized form: a segment fact
gives a row of `standardized_facts` under its own dimensions, as filed
([ADR 0029](0029-segment-values-keep-their-dimensions.md)).

## Decision

1. **Gold reads standardized values from silver and names no US GAAP element, axis, or member.**
   The SQL names only standard concepts and the columns of silver.
2. **What gold needs and silver lacks, silver adds first.** Each gap of "Consequences" has its own
   ticket. Gold changes its SQL for a table only after silver closes the gaps of that table.
3. **The rules of a value belong to the `xbrl` crate.** A rule that picks one value among the
   facts of a filing, such as the sum over the classes of stock, moves from the gold SQL to the
   crate. Gold keeps the rules that work across filings, such as the latest filing of a fiscal
   year and the split adjustment.

## Amendment 1: Gold Leaves Out an Entry That Contains Others

Date: 2026-12-24. Decided by the agent of STA-1019
([STA-1019](https://linear.app/state-machine/issue/STA-1019), accessed 2026-12-24).

### Reason

Some companies file a total or a group next to its parts, so the segments of a year count one revenue twice.
The proof needs the revenue that the file shows for the year and the members that gold shows. The crate sees
one filing and has neither.

### Decision

A rule that compares the entries of a year after gold picked them belongs to gold. Decision 3 stays for a rule
that picks a value among the facts of one filing.
[ADR 0170](0170-leave-out-a-segment-that-contains-others.md) holds the first such rule.

### Consequence

The totals of products have two rules. The crate marks them inside one filing
([ADR 0120](0120-product-totals-by-their-values.md)), and gold leaves out what still counts twice.

## Options Considered

Measured on 2026-12-05 in `arkad-dev-516509`, on the current units of silver of 2026-12-04 and
2026-12-05, and on commit `e860c538`.

| Option | Names in gold | Segment values of the 6 fixture companies | Shares |
| ------ | ------------- | ----------------------------------------- | ------ |
| **A (chosen): standardized values of silver, gaps closed in silver** | None | 467 of 467 equal | After silver adds a standard concept |
| B: a CSV of names that the `xbrl` crate generates, read as a view in gold | None in the SQL, but a list in gold | Unchanged | Unchanged |
| C: keep the literals | 39 | Unchanged | Unchanged |

- A puts each rule in one place, the crate, and gold reads its result. It needs the work of
  "Consequences" first.
- B keeps a list of US GAAP names in the dataset `gold`, against the answer of the lead.
- C keeps two places for each alias list, the crate and the SQL, and the two already differ:
  `REQUIRED_CONCEPTS` ranks `Revenues` first, gold ranks
  `RevenueFromContractWithCustomerExcludingAssessedTax` first.

### Segments: What Silver Holds Today

For the 6 fixture companies (Apple, Microsoft, Alphabet, Amazon, Meta, NVIDIA), the current rows
of `standardized_facts` with dimensions, for `Revenue` and `OperatingIncome` over 4 quarters, hold
each of the 467 segment values of the gold fixtures. Each value is equal. 8 values of NVIDIA sit
under `GraphicsSegment` and `ComputeAndNetworkingSegment`. Gold shows them under `Graphics` and
`ComputeAndNetworking`, by its rule for renamed members. Silver resolves the revenue values from
`RevenueFromContractWithCustomerExcludingAssessedTax` (rule `us-gaap/part/revenue@1`), `Revenues`,
and `SalesRevenueNet`, the three revenue concepts of gold.

Across all companies, silver also resolves segment revenue from other concepts. In one of the 64
entity buckets (base unit `t7`), the segment `Revenue` values on `BusinessSegments` or
`Geographical` come from:

| Rule | As-is concept | Values | Entities |
| ---- | ------------- | ------ | -------- |
| `us-gaap/alias/revenue@1` | `Revenues` | 2,972 | 61 |
| `us-gaap/part/revenue@1` | `RevenueFromContractWithCustomerExcludingAssessedTax` | 2,023 | 41 |
| `us-gaap/alias/revenue@1` | `SalesRevenueNet` | 643 | 19 |
| `us-gaap/part/revenue@1` | `RevenueFromContractWithCustomerIncludingAssessedTax` | 441 | 12 |
| `us-gaap/part/revenue@1` | `SalesRevenueGoodsNet` | 270 | 5 |
| `us-gaap/part/revenue@1` | `SalesRevenueServicesNet` | 193 | 2 |
| `us-gaap/total/revenue@1` | `InterestIncomeExpenseNet` and `NoninterestIncome` | 60 | 1 |
| `us-gaap/part/revenue@1` | `OilAndGasRevenue` | 42 | 1 |
| `us-gaap/part/revenue@1` | `UtilityRevenue` | 1 | 1 |

506 of the 6,645 values (7.6%) come from a component of revenue: goods, services, oil and gas, or
utility. The part rule of the crate takes a part only if no other part blocks it
(`xbrl/src/core/alias.rs`, `resolve`). For a segment fact, an other part outside its dimensions
blocks only at 1% or more of the consolidated value. So the value is the whole revenue of the
segment if the filing tags it with the component only. It is too low if the filing tags the rest
of the revenue in a way that the part rule does not see. Gold today shows no value for these
segments.

The other concepts of the table that are not components also give segment `Revenue` that gold
does not read today: `RevenueFromContractWithCustomerIncludingAssessedTax` (441 values) and the
total rule `us-gaap/total/revenue@1` (60 values). `RevenuesNetOfInterestExpense` is an alias of
`Revenue` too (`xbrl/src/us_gaap/mappings.rs`).

### Shares: What Silver Holds Today

No standard concept of the crate holds the shares outstanding. The current rows of the base unit
`t7` hold 60 standard concepts and none of them counts shares. `CommonStockSharesOutstanding`
exists only in `as_is_facts`.

In the instance unit of the filing day 2026-11-16, 1,406 filing dates report
`CommonStockSharesOutstanding` at copy rank 0. The rule of gold that would count each one:

| Rule of gold | Filing dates | Filings |
| ------------ | ------------ | ------- |
| 1. Value without dimensions | 826 | 396 |
| 2. Sum over the members of `ClassOfStock` | 250 | 124 |
| 3. Member of `EquityComponents` | 229 | 53 |
| None: one other axis | 23 | 21 |
| None: two or more axes only | 78 | 32 |

The members of `ClassOfStock` on that day include `CommonClassA` and `CommonClassB` of the US
GAAP release, and extension members such as `ClassAOrdinaryShares` and `ClassACommonStock`. The
dimensions of silver hold a member without its namespace. So silver cannot tell an extension member
from a member of the release.

## Consequences

Each gap below blocks the gold change of its table. The tickets are proposed. The coordinator of
STA-765 creates them.

| Gap | Gold today | What silver adds | Crate | Size |
| --- | ---------- | ---------------- | ----- | ---- |
| 1. The kind of a segment axis | `BusinessSegments` and `Geographical` in `refresh_mirror.sql` and `segments.sql`, and the mapping to `business` and `geographic` | The kind of each segment axis: business segment, geography, product, consolidation items. `SegmentAxes` of the `us_gaap` plug-in holds it | `xbrl` (source), `sec` (writer) | 7 axes per release |
| 2. The role of a member of the consolidation axis | `OperatingSegments` of `ConsolidationItems` in `segments.sql` | The role of each member: segment, elimination, corporate. `MEMBER_ROLES` of the `us_gaap` plug-in holds it | `xbrl`, `sec` | 5 members per release |
| 3. A segment revenue from a component | None: gold reads 3 revenue concepts | A decision: whether a component alone gives the segment `Revenue`, or a mark on such a value. Also whether `RevenueFromContractWithCustomerIncludingAssessedTax`, `RevenuesNetOfInterestExpense`, and `us-gaap/total/revenue@1` give segment `Revenue` | `xbrl` | 506 of 6,645 values in one bucket |
| 4. A standard concept for the shares outstanding | `CommonStockSharesOutstanding` in 3 files | A standard concept, an instant in shares, with `CommonStockSharesOutstanding` as its alias | `xbrl` | 1,406 filing dates on one filing day |
| 5. The total over the classes of stock | `ClassOfStock`, `EquityComponents`, `CommonStock`, `CommonStockIncludingAdditionalPaidInCapital` in `shares.sql` and `split_events.sql` | The axes of a share class and their kinds, in a new trait next to `SegmentAxes`. A rule of the crate that gives one total per filing and date: the value without dimensions, else the sum over the classes, else the common stock component. Each total carries the rule that gave it. Gold compares only totals of the same rule | `xbrl`, `sec` | 479 of 1,406 filing dates (34%) of one filing day need the sum or the component |
| 6. A class that a company reports twice | `CommonClassC` and `CapitalClassC` in `shares.sql` and `split_events.sql` | The namespace of each member in the dimensions of silver, and a rule of the crate that drops an extension class only if it names the same class letter as a class of the release and has the same value in the same filing and date, as `CapitalClassC` matches `CommonClassC` (letter C). A match on the value alone drops a real class, for example `ClassBCommonStock` with the count of `CommonClassA` | `xbrl` (parsers, rule), `sec` (writer) | One company known: Alphabet |

- The segment values reach gold through `mirror_standardized_facts`. The mirror gains the column
  `dimensions`. It keeps a row with dimensions only for `Revenue` and `OperatingIncome` over
  4 quarters. Its current row partitions by `dimensions` too, else a segment row replaces the
  value without dimensions of the same key. In bucket `t7`, these rows number 14,991, so all
  64 buckets hold about 1 million (estimate). The case `excluded_rows` of
  `gold/tests/cases/mirror_standardized_facts/` changes with it.
- `companies.sql`, `statement_lines.sql`, and `statement_periods.sql` read the mirror and expect
  values without dimensions. Each of them then filters on `ARRAY_LENGTH(dimensions) = 0`.
- The step that fills `mirror_standardized_facts` already reads the full view
  `silver.standardized_facts`. The read bills the same.
- Gap 1 and gap 2 change no row of `standardized_facts`. Gap 4, gap 5, and gap 6 add rows or
  columns to `as_is_facts` or `standardized_facts`, so silver runs again for them.
- Gold changes its segment rule where silver differs: silver ranks `Revenues` before the parts,
  and silver also reads `SegmentReportingInformationBySegment` and the concepts of gap 3. The cases
  of `gold/tests/cases/segments/` show each change.
- `segments.sql` keeps its rules across filings: the fiscal year, the latest filing, the renamed
  members, and the one value per segment.
- Gap 6 adds a namespace to the dimensions of silver, which ADR 0029 sets. The ticket of gap 6
  checks whether ADR 0029 needs an amendment.
- The decision does not cover the labels of gold. STA-764 removes them.

## Open Questions

- Gap 3: whether a component alone counts as the revenue of a segment. The project lead decides.
- Gap 6: whether the values of Alphabet for `CommonClassC` and `CapitalClassC` are equal in every
  filing. The test case of gold assumes it. A query of the as-is units of Alphabet checks it.
- Gap 1 and gap 2: whether the kinds and roles sit in a reference dataset next to
  `taxonomy_elements`, or in each pair of `dimensions`. The ticket of gap 1 decides.

## Sources

- `gold/sql/` at commit `e860c538`
  ([gold/sql](https://github.com/ironcapitaleu/arkad/tree/e860c538/gold/sql), accessed
  2026-12-05), and the PRs
  [ironcapitaleu/arkad#869](https://github.com/ironcapitaleu/arkad/pull/869),
  [#870](https://github.com/ironcapitaleu/arkad/pull/870),
  [#871](https://github.com/ironcapitaleu/arkad/pull/871),
  [#872](https://github.com/ironcapitaleu/arkad/pull/872), and
  [#873](https://github.com/ironcapitaleu/arkad/pull/873), all accessed 2026-12-05.
- `xbrl/src/us_gaap/mappings.rs`, `xbrl/src/us_gaap/mod.rs`, and `xbrl/src/us_gaap/taxonomy.rs`
  at commit `e860c538`
  ([xbrl/src/us_gaap](https://github.com/ironcapitaleu/arkad/tree/e860c538/xbrl/src/us_gaap),
  accessed 2026-12-05).
- `gold/fixtures/companies/` at commit `e860c538`
  ([gold/fixtures](https://github.com/ironcapitaleu/arkad/tree/e860c538/gold/fixtures), accessed
  2026-12-05): the segment values of gold.
- Queries of 2026-12-05 on `silver.standardized_facts_all_units`, filtered on `unit_key`, with the
  current row per key (latest `computed_at`, then `loaded_at`):
  - The 6 fixture companies, base units `t13`, `t36`, `t41`, `t44`, `t55`, `t60`, and every
    delta unit: 1,398 rows, 436 MB billed.
  - Bucket `t7`, segment `Revenue` by rule and as-is concept: 44 MB billed.
  - Bucket `t7`, the list of standard concepts: 10 MB billed.
- Query of 2026-12-05 on `silver.as_is_facts_all_units`, `source = 'instance'`,
  `unit_key IN UNNEST(['2026-11-16'])`, `CommonStockSharesOutstanding` at copy rank 0: 355 MB
  billed.
- The answer of the project lead of 2026-12-05, quoted in "Context", relayed by the coordinator
  of STA-765.

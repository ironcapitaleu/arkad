# ADR 0113: Gold Reads the US GAAP Names From a File the `xbrl` Crate Generates

| Field | Value |
| ----- | ----- |
| Status | Proposed. The project lead confirms |
| Date | 2026-12-05 |
| Deciders | The project lead |
| Ticket | [STA-765](https://linear.app/state-machine/issue/STA-765), accessed 2026-12-05 |

## Context

The project lead decided on 2026-12-05 that gold holds no hardcoded labels or values. STA-765 removes
the US GAAP names from the gold SQL. The names of the standard concepts, such as `Revenue` or
`EarningsPerShareBasic`, are names of the contract of the gold files. They stay in the SQL.

**US GAAP name**: the name of an element, an axis, or a member of the US GAAP taxonomy, as silver
writes it: without the prefix `us-gaap:` and without the suffix `Axis` or `Member`. For example,
`BusinessSegments` stands for `us-gaap:StatementBusinessSegmentsAxis`.

**Name list**: the US GAAP names that one rule of gold reads, in the order of the rule. For example,
the revenue concepts of a segment fact.

`git grep -noE "'(us-gaap:)?[A-Z][A-Za-z]{6,}'" -- gold/sql/` on `main` (`e860c538`) and on the
open gold PRs #869 (`490ae5f5`), #870 (`3441d31d`), and #871 (`9cd774c2`) finds these US GAAP
names. #872 (`0b444896`) and #873 (`c902f5b1`) change no file of `gold/sql/`.

| File | Literals | US GAAP names | Held by the `xbrl` crate |
| ---- | -------- | ------------- | ------------------------ |
| `refresh_mirror.sql` | 7 | `CommonStockSharesOutstanding`, `RevenueFromContractWithCustomerExcludingAssessedTax`, `Revenues`, `SalesRevenueNet`, `OperatingIncomeLoss`, `BusinessSegments`, `Geographical` | All but `CommonStockSharesOutstanding` |
| `segments.sql` | 14 | `RevenueFromContractWithCustomerExcludingAssessedTax`, `Revenues`, `SalesRevenueNet`, `OperatingIncomeLoss`, `BusinessSegments`, `Geographical`, `ConsolidationItems`, `OperatingSegments` | All |
| `shares.sql` | 9 | `CommonStockSharesOutstanding`, `ClassOfStock`, `CommonClassC`, `CapitalClassC`, `EquityComponents`, `CommonStock`, `CommonStockIncludingAdditionalPaidInCapital` | None |
| `split_events.sql` | 9 | The same 7 names as `shares.sql` | None |

The other matches are standard concepts: `statement_lines.sql`, `statement_periods.sql`,
`companies.sql`, `metrics.sql`, `screener.sql`, `per_share_lines.sql`, and `files.sql`. This
includes `EarningsPerShareBasic` and `EarningsPerShareDiluted`, which are the standard concepts of
`PerShareConcept` of the `xbrl` crate.

The `xbrl` crate holds some of these names, in other lists than gold:

- `REQUIRED_CONCEPTS` in `xbrl/src/us_gaap/mappings.rs` gives `Revenue` the aliases `Revenues`,
  `SalesRevenueNet`, and `RevenuesNetOfInterestExpense`. `PART_CONCEPTS` holds
  `RevenueFromContractWithCustomerExcludingAssessedTax` as a part of `Revenue`. Gold ranks
  `RevenueFromContractWithCustomerExcludingAssessedTax` first, then `Revenues`, then
  `SalesRevenueNet`. So the two lists already differ.
- `SEGMENT_AXES` in `xbrl/src/us_gaap/mod.rs` holds `BusinessSegments` and
  `SegmentReportingInformationBySegment` as business-segment axes, and `Geographical`. Gold reads
  `BusinessSegments` only.
- `MEMBER_ROLES` gives `OperatingSegments` of `ConsolidationItems` the role `Segment`.
- No list of the crate holds `CommonStockSharesOutstanding`, `ClassOfStock`, `EquityComponents`, or
  their members.

Gold reads the share and segment facts as filed, from `as_is_facts`, through `mirror_as_is_facts`.

## Decision

1. **Gold reads each name list from one file, which a binary of the `xbrl` crate writes from the
   constants of the crate.** The file is a CSV in the repository. A test of the crate fails if the
   file differs from the output of the binary.
2. **OpenTofu turns the file into a view of literal rows in the dataset `gold`.** The view
   `gold.segment_labels` works the same way.
3. **The gold SQL reads every US GAAP name from that view.** The SQL keeps the names of the
   standard concepts.
4. **A name list that the crate does not hold enters the crate first.** The share lists are the
   first case. If the lists need a new trait, the trait sits next to `SegmentAxes`, and no existing
   trait changes.
5. **The file holds the lists in the order of the crate.** Where gold ranks a list in another
   order, gold takes the order of the crate.

## Options Considered

Measured on 2026-12-05 in `arkad-dev-516509`, on the current units of silver and on commit
`e860c538`.

| Option | Holds the axis and share names | Drift from the crate | Bytes billed per read | New parts |
| ------ | ------------------------------ | -------------------- | --------------------- | --------- |
| **A (chosen): CSV the crate generates, view of literal rows** | Yes | A test of the crate fails at the PR | 0, measured on `gold.segment_labels` | A binary, a CSV, a test, a view |
| B: a new silver dataset that a binary of the crate writes | Yes | Until a person runs the binary after a merge | At least 10 MB per statement, the minimum of BigQuery | A binary, a writer, a schema, an external table, a view, a run per change |
| C: read the standardized segment values of silver | No: only the revenue and operating income concepts | None for the concepts | 8.1 GB per day for the full read of `silver.standardized_facts`, already billed by the mirror step, plus the dimensional rows | A wider `mirror_standardized_facts`, a new rule for segments |
| D: keep the literals and add a test that compares them with the crate | Yes | A test fails at the PR | 0 | A test that parses SQL |

- A keeps one place for each list, checks drift at the PR, and bills nothing. The view of
  `gold/segment_labels.csv` already shows the path from a file to a view.
- B has the same lists as A. It needs a run of the binary for each change, and it bills a read.
- C leaves the axis names, the member names, and the share names in the SQL, because silver gives
  them no standard name. In one of the 64 entity buckets of the base unit of 2026-12-04, silver
  holds 14,991 pairs of dimensions on one-year values of `Revenue` and `OperatingIncome`. The axis
  `BusinessSegments` alone holds 5,354 of them, on at most 71 entities. The segment values of gold
  would change: the crate picks `Revenues` before the parts.
- D keeps two places for each list, so a new alias still needs a change of the SQL.

## Consequences

- A new alias, axis, or member changes a constant of the crate and the generated file. The SQL
  stays the same.
- The segment values of gold follow the order of the crate. `Revenues` wins over
  `RevenueFromContractWithCustomerExcludingAssessedTax` in a filing that reports both. A filing of
  2011 with the axis `SegmentReportingInformationBySegment` enters `segments`. The cases of
  `gold/tests/cases/segments/` show each change.
- The crate gains the share lists of gold: the share count concept, the class axis with the class
  that replaces another class, and the members of `EquityComponents`.
- A change of a list reaches BigQuery only with the OpenTofu apply that changes the view.
- `gold/tests/run.py` reads the view as an input file, as it does for `segment_labels`.
- The decision does not cover the labels of gold. STA-764 removes them.
- The decision does not cover the comments of the SQL that name a US GAAP name.

## Open Questions

- The columns of the file. The PR of the file fixes them.
- Whether gold reads the standardized segment values of silver later. A gold that reads them needs
  no revenue list. The project lead decides after STA-765.

## Sources

- `gold/sql/` at commit `e860c538`
  ([gold/sql](https://github.com/ironcapitaleu/arkad/tree/e860c538/gold/sql), accessed
  2026-12-05), and the PRs
  [ironcapitaleu/arkad#869](https://github.com/ironcapitaleu/arkad/pull/869),
  [#870](https://github.com/ironcapitaleu/arkad/pull/870),
  [#871](https://github.com/ironcapitaleu/arkad/pull/871),
  [#872](https://github.com/ironcapitaleu/arkad/pull/872), and
  [#873](https://github.com/ironcapitaleu/arkad/pull/873), all accessed 2026-12-05.
- `xbrl/src/us_gaap/mappings.rs` and `xbrl/src/us_gaap/mod.rs` at commit `e860c538`
  ([xbrl/src/us_gaap](https://github.com/ironcapitaleu/arkad/tree/e860c538/xbrl/src/us_gaap),
  accessed 2026-12-05).
- `SELECT COUNT(*) FROM gold.segment_labels`, 2026-12-05: 45 rows, 0 bytes billed.
- `SELECT concept, d.item.axis, COUNT(*) FROM silver.standardized_facts_all_units, UNNEST(dimensions) d
  WHERE unit_key = 'base-2026-12-04T165348.361Z-t7' AND quarters = 4 AND concept IN ('Revenue',
  'OperatingIncome') GROUP BY 1, 2`, 2026-12-05: 14,991 pairs, 16.8 MB billed.
- A full read of the view `silver.standardized_facts` in `arkad-dev-516509` billed 8.1 GB on
  2026-12-04.
- The project lead decided on 2026-12-05 that gold holds no hardcoded labels or values
  ([STA-765](https://linear.app/state-machine/issue/STA-765), accessed 2026-12-05).

# ADR 0114: Silver Holds the Kinds of Segment Axes and the Roles of Members in a Reference Dataset

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project lead on 2026-12-05 ([STA-766 comment `ab5b311f`](https://linear.app/state-machine/issue/STA-766#comment-ab5b311f), accessed 2026-12-05) |
| Date | 2026-12-05 |
| Deciders | The project lead |
| Ticket | [STA-766](https://linear.app/state-machine/issue/STA-766), accessed 2026-12-05 |

## Context

Gold must name no US GAAP axis or member in its SQL. The project lead accepted this rule on
2026-12-05 ([ironcapitaleu/arkad#874](https://github.com/ironcapitaleu/arkad/pull/874), accessed
2026-12-05). Two of its gaps concern segments:

- Gold maps the axis names `BusinessSegments` and `Geographical` to a kind.
- Gold keeps the member `OperatingSegments` of the axis `ConsolidationItems`.

The `xbrl` crate holds both facts. `SegmentAxes` of the `us_gaap` plug-in lists 7 segment axes with
their kind, and 5 members of `ConsolidationItems` with their role: segment, elimination, or
corporate. Silver stores only the pairs of `dimensions`: the axis name and the member name.

**Segment axis**: an axis that `SegmentAxes::segment_axes` returns, such as `BusinessSegments`.

**Role**: the place of a member in the reconciliation of the segments to the consolidated value.

The choice binds the writer of silver (`sec`), the OpenTofu tables of the dataset `silver`, and the
gold ticket that removes the names from `segments.sql` and `refresh_mirror.sql`.

## Decision

1. **Silver holds the kinds and the roles in its own reference dataset, `segment_axes`.** It has
   one row per segment axis of a release, and one row per member with a role. The release job that
   writes `taxonomy_elements` writes it from the `SegmentAxes` of the plug-in.
2. **Gold joins `segment_axes` to the pairs of `dimensions`** on the axis name, and on the member
   name for a role. The rows of `standardized_facts` stay as they are.

## Options Considered

Measured on 2026-12-05 in `arkad-dev-516509`, on commit `7557ec79`.

| Option | Rows written | Schema change | Silver runs again |
| ------ | ------------ | ------------- | ----------------- |
| **A (chosen): reference dataset `segment_axes`** | 12 for `us-gaap/2026` | A new dataset | No |
| B: kind and role in each pair of `dimensions` | Every row of `standardized_facts` with dimensions | A new schema version of `standardized_facts` | Yes, every unit |

- A writes 12 rows once per release. A new axis or a new role writes a new unit of 12 rows.
- B repeats the kind and the role in each pair. In the 6 fixture companies alone, the `Revenue`
  and `OperatingIncome` rows hold 10,368 segment pairs, counted once in each unit that holds the
  row. A new axis or a new role in the crate rewrites all of them.
- B also needs a new `transform_version`, because the byte form of a row changes. So every unit of
  `standardized_facts` is written again.
- Both options give the same kind and role for each pair. The join of A gives a kind to each of the
  10,368 pairs, as the table below shows.

The segment pairs of the `Revenue` and `OperatingIncome` rows of the 6 fixture companies (Apple,
Microsoft, Alphabet, Amazon, Meta, NVIDIA), joined to the 12 rows of A:

| Axis | Kind | Role | Pairs | Companies |
| ---- | ---- | ---- | ----- | --------- |
| `BusinessSegments` | `business_segment` | | 4,498 | 6 |
| `ProductOrService` | `product` | | 2,771 | 6 |
| `Geographical` | `geography` | | 1,310 | 6 |
| `ConsolidationItems` | `consolidation_items` | `segment` | 1,214 | 5 |
| `ConsolidationItems` | `consolidation_items` | `corporate` | 226 | 4 |
| `ConsolidationItems` | `consolidation_items` | None | 189 | 1 |
| `SegmentReportingInformationBySegment` | `business_segment` | | 160 | 2 |

The 189 pairs without a role are members of one company: `CorporateAndReconcilingItems`,
`Commercial`, `DevicesAndConsumer`, and `AllOther`. They are not members of the US GAAP release.

## Consequences

- The release job writes two units: `taxonomy_elements` and `segment_axes`. Each unit skips on its
  own if its inputs did not change.
- `segment_axes` holds the names as `dimensions` holds them, without prefix. So a join needs no
  rule for names.
- A member of a company has no row. The join gives it no role, as the 189 pairs above show.
- The table exists in dev only after the release job runs once after the merge. One person starts
  the job by hand.
- The decision does not cover the share classes of gap 5 of
  [ADR 0113](0113-gold-reads-standardized-values-from-silver.md). That gap needs its own axes
  and kinds.

## Open Questions

- Whether `segment_axes` also holds the axes of the share classes, or a second dataset does. The
  share classes are gap 5 of
  [ADR 0113](0113-gold-reads-standardized-values-from-silver.md). The ticket of gap 5
  decides.

## Sources

- `xbrl/src/us_gaap/mod.rs` and `xbrl/src/core/taxonomy/segment.rs` at commit `7557ec79`
  ([xbrl/src](https://github.com/ironcapitaleu/arkad/tree/7557ec79/xbrl/src), accessed
  2026-12-05): the 7 axes and the 5 members.
- Query of 2026-12-05 on `silver.standardized_facts_all_units`, the units with keys ending in
  `-t13`, `-t36`, `-t41`, `-t44`, `-t55`, and `-t60` that `silver.unit_manifests` lists, the 6
  fixture CIKs, `Revenue` and `OperatingIncome`, joined to the 12 rows of A as literal rows:
  76,546,048 bytes billed. A second query of the same rows lists the members without a role:
  76,546,048 bytes billed.
- The answer of the project lead of 2026-12-05 that accepts the rule of gold
  ([ironcapitaleu/arkad#874](https://github.com/ironcapitaleu/arkad/pull/874), accessed
  2026-12-05).

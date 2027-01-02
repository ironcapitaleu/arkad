# ADR 0029: Segment Values Keep Their Dimensions and Stay Out of the Tree

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project lead on 2026-11-16 ([STA-502 comment `0ac1cf99`](https://linear.app/state-machine/issue/STA-502/design-segments-in-the-standardized-layer#comment-0ac1cf99)). Amendment 1: Accepted by the project lead on 2026-11-16 ([STA-530 comment `04b019ba`](https://linear.app/state-machine/issue/STA-530/feature-give-segment-facts-candidates-outside-the-roll-up-tree#comment-04b019ba)). Amendment 2: Accepted by the project lead on 2026-12-04 ([STA-692 comment `66a222a5`](https://linear.app/state-machine/issue/STA-692#comment-66a222a5), accessed 2026-12-04). Amendment 3: Accepted by the project lead on 2026-12-05 ([STA-763 comment `60e881d5`](https://linear.app/state-machine/issue/STA-763#comment-60e881d5), accessed 2026-12-05). |
| Date | 2026-11-15 |
| Deciders | The project lead |
| Ticket | [STA-502](https://linear.app/state-machine/issue/STA-502/design-segments-in-the-standardized-layer) |

## Context

The as-is layer keeps every fact with its dimensions, a set of axis and member pairs. The
standardized layer holds only consolidated values: in tiers 1 and 2, a fact with dimensions gives
no candidate (`xbrl/src/core/alias.rs`). The lead decided on 2026-10-18 to show the segments of a
company per report, and silver must hold them in the same form for every source.

Segment data differs from the consolidated statements in three ways:

- Each company names its own segments. In the S&P 500, 86% of the members on the business-segment
  axis are company-defined (Linear document "Segment Data for the Backfill and the Incremental
  Update: Findings", 2026-10-18).
- A segment reports a few lines. The profit of a segment is the measure that the chief operating
  decision maker uses (ASC 280-10-50-27), not always operating income under US GAAP.
- A segment value often has a second axis, such as segment × product.

Terms in this ADR:

- **Segment axes:** the axes that the plug-in of a concept names through the trait `SegmentAxes`.
  For `us_gaap`, seven axes, written as in `dimensions`: `BusinessSegments`,
  `SegmentReportingInformationBySegment`, `Geographical`, `ProductOrService`, `ConsolidationItems`,
  `Subsegments`, and `SubsegmentsConsolidationItems`.
- **Segment fact:** a fact with dimensions whose axes are all segment axes.
- **The tree:** the roll-up tree, its closed-group rule, its checks, and its other lines, with the
  balance sheet identity, the period identity `core/period/q4-from-fy@1`, and the sums of Tier 4.

The decision binds `core::taxonomy`, `core::alias`, `core::closed_group`, `core::roll_up_check`,
`core::period_identity`, `core::chronology`, the Tier 4 engine in `core::graph`, each taxonomy
plug-in, the silver writer, and the rows of `candidates` and `standardized_facts`.

## Decision

1. **A segment fact gives a candidate under its own dimensions.** Tiers 1 and 2 run on it with the
   alias lists of the consolidated value. The candidate keeps the pairs as filed, with no mapping
   and no change of form. A fact with any other axis gives no candidate. The plug-in that resolves
   the concept names its segment axes through a new trait `SegmentAxes`, next to `Taxonomy`. `core`
   reads only the kind of each axis, so it names no axis of a taxonomy.
2. **The tree and chronology run only on values without dimensions.** A segment value gets no
   derived or computed value, no check, no other line, no Q4 from the fiscal year, and no chronology finding.
   It still gets `restated`.
3. **A segment value is a row of `standardized_facts`.** The table and its key stay as they are.
   The key holds `dimensions` already, and `dimensions` is empty for a consolidated value.

## Amendment 1: A Segment Fact Gives No Candidate of a Disclosure Concept

Date: 2026-11-16.

**Reason.** Decision 1 says that tiers 1 and 2 run on a segment fact with the alias lists of the
consolidated value, with no exception. Some of those lists belong to a disclosure, not to a
statement. A per-share value divides by the shares of the whole company. On a segment member, such
as `EarningsPerShareBasic` with `BusinessSegments` = `Cloud`, it is not a value of that segment. The
rule must hold for each plug-in, so a later `ifrs` plug-in follows it too.

**Decision.** A segment fact gives no candidate of a standard concept of kind
`CanonicalElementKind::Disclosure`. It still gives its `Conflict` finding, and it still counts in
the part rule. Every other alias list of decision 1 applies to it as before.

**Options.**

| Option | Per-share value on a segment | A new disclosure kind |
| ------ | ---------------------------- | --------------------- |
| **A: no candidate of any disclosure concept (chosen)** | No candidate | No candidate until an amendment allows it |
| B: no candidate of `PerShare` only | No candidate | Gets segment candidates with no review |
| C: no exception | A candidate that counts the shares of the whole company | Gets segment candidates with no review |

- On 2026-11-16, `DisclosureConcept` in `xbrl/src/core/elements/mod.rs` at `e5eeef8` holds one
  kind, `PerShare`. So A and B give the same candidates today.
- A makes each new disclosure kind a decision. B and C let a new kind reach `candidates` on a
  segment without one.

**Consequences.**

- A new disclosure kind that holds values per segment needs a further amendment.
- The rule covers tiers 1 and 2 only. The as-is layer keeps the per-share fact with its dimensions.

## Amendment 2: A Small Other Part Outside the Segment Does Not Block a Segment Part

Date: 2026-12-04.

**Reason.** Decision 1 runs tiers 1 and 2 on a segment fact with no exception, so the part rule
ran as on a value without dimensions: an other part in any dimension of the period blocked the
part. A company often reports an other part for the whole company only. Alphabet's 10-K for 2025
(`0001652044-26-000018`) reports `RevenueNotFromContractWithCustomer` of -127,000,000 USD, its
hedging gains, without dimensions. It reports the revenue of each segment as
`RevenueFromContractWithCustomerExcludingAssessedTax`, a part of `Revenue`. The hedging gains
blocked that part on every segment, so Google Cloud got no revenue (58,705,000,000 USD). Amazon
reports no such other part, so its segments got revenue.

In dev on 2026-12-04, of 2,800,390 segment periods with
`RevenueFromContractWithCustomerExcludingAssessedTax`, 415,219 (14.8%) in 15,545 filings had no
`Revenue` candidate. The query joined `silver.as_is_facts` with `silver.candidates` on filing,
period, and dimensions. Not every one of them comes from this cause.

If no other part outside the segment blocks, banks get wrong values. Regions Financial's 10-K for
2021 (`0001281761-22-000016`) reports `NoninterestIncome` of 2,524,000,000 USD and net interest
income without dimensions. Its segments report only contract revenue, such as 983,000,000 USD
for the Consumer Bank. That is the fee income of the segment, not its revenue.

**Decision.** In the part rule, an other part in the same dimensions as a segment fact, or in
dimensions that add axes to them, blocks the part, as before. An other part anywhere else lies outside
the segment, such as one without dimensions, on a sibling segment, or on an axis the segment
lacks. It blocks only if its absolute value is at least 1% of the consolidated value of the
standard concept. If the standard concept has no consolidated value, it always blocks. A value
without dimensions keeps the check over every dimension. The rule for a total of other parts in
the amendment to ADR 0049 does not change.

**Options.**

| Option | Google Cloud revenue | Regions Consumer Bank revenue |
| ------ | -------------------- | ----------------------------- |
| **A: an other part outside blocks from 1% of the consolidated value (chosen)** | 58,705,000,000 | None |
| B: an other part outside never blocks | 58,705,000,000 | 983,000,000, the fee income only |
| C: no change, an other part in any dimension blocks | None | None |

In dev on 2026-12-04, 11,330 filing periods reported segment contract revenue on
`BusinessSegments` next to an other part of revenue without dimensions, with a consolidated
`Revenue` candidate. The largest such other part, as a share of the consolidated revenue:

| Share | Filing periods |
| ----- | -------------- |
| Below 0.1% | 435 |
| 0.1% to 1% | 1,066 |
| 1% to 5% | 1,474 |
| 5% to 20% | 1,563 |
| 20% and more | 6,792 |

- The shares show no gap, so any cut is a choice. At 1%, a segment value misses at most 1% of
  the consolidated value of the standard concept.
- B gives wrong revenue for banks and insurers, whose interest income or premiums sit outside the
  segments in the filing.
- C drops the segment part whenever the company reports any other part anywhere.

**Consequences.**

- 1,501 of the 11,330 filing periods can now get segment revenue from the part.
- If a segment holds a share of an other part below the cut, its value is low by that share. For
  a small segment, that share of the segment value can be larger than 1%.
- The rows of a fixed input change, so `transform_version` goes to 3, and silver runs again.

## Amendment 3: Silver Stores the Label That a Filing Gives Each Member

Date: 2026-12-05.

**Reason.** The consequences of the decision keep the company labels of `lab.xml` out of silver.
So the gold `segments` table names a member from the hand-made file `gold/segment_labels.csv`, or
builds a name from the member name by a rule. At `e860c53`, that file holds 49 rows for six
companies. Every other company gets a name such as "Amazon Web Services" from
`AmazonWebServicesSegment`. In the S&P 500, 86% of the members on the business-segment axis are
company-defined (see "Context"), so the rule names most segments of most companies. On
2026-12-05, the lead asked that no label is hardcoded, and that each segment shows the name that
the company filed ([STA-763](https://linear.app/state-machine/issue/STA-763), accessed
2026-12-05).

**Decision.** Silver stores the label that each filing gives each member of an axis, in a dataset
`member_labels` with one row per filing, member, and label role. A member is an element whose name
ends in `Member` or `Domain`. The row names the member as `dimensions` names it, without the
suffix, so a reader joins a label to a fact by the member name. Both ingestion paths fill the dataset:

- Backfill: the column `tlabel` of `tag.tsv` in the Notes file, for each member that the filing
  names in `dim.tsv`. It gives the role `label` only. For a standard member, it gives the label of
  the taxonomy.
- New filing: `lab.xml` of the filing, stored as `raw_xbrl_labels`. It gives the roles `label` and
  `terseLabel`.

A read picks one row per filing, member, and role, by the rule that picks one unit per filing for
`as_is_facts`: the instance row wins. A Notes row counts if no instance unit holds a row for that
member and role. A read that picked one unit per filing would drop the Notes labels of each filing
in an instance unit, for example a filing whose `lab.xml` the store does not hold.

**Options.**

| Option | Companies with filed names | History before the new-filing path | Change to `as_is_facts` |
| ------ | -------------------------- | ---------------------------------- | ----------------------- |
| **A: a silver dataset from both paths (chosen)** | Every company that labels its members | Yes, from `tag.tsv` | None |
| B: keep `gold/segment_labels.csv` and the rule | Six | Yes, for six companies | None |
| C: a label on each pair of `dimensions` | Every company that labels its members | Yes | A new field in each pair, repeated on each fact |
| D: gold reads `lab.xml` from the raw store | Every company with a stored `lab.xml` | No. The backfill stores no `lab.xml` | None |

- B hardcodes labels, which the lead ruled out on 2026-12-05.
- C changes the schema of the largest dataset, and repeats one label on every fact of a member.
- D leaves the filings since 2009 without labels. Gold is SQL in BigQuery, and it reads no XML
  file.

**Consequences.**

- Each transform unit writes a fifth dataset. A unit that the transform wrote before has no
  `member_labels` unit, so the next run writes only that dataset for it. The rows of the other
  datasets do not change, so `transform_version` stays.
- The backfill gives the label of the taxonomy for a standard member, not the label of the
  filing. Only `lab.xml` gives the label that a filing chooses for a standard member.
- A member that no fact of a filing names gets a row from `lab.xml`, but no row from `tag.tsv`.
- A member of another namespace without a suffix, such as `US` of the `country` namespace, gets no
  row.
- The gold `segments` table reads the dataset in a later ticket (STA-764). Until then, it keeps
  `gold/segment_labels.csv`.

## Amendment 4: A Segment Fact Gives a Candidate of Total Debt

Date: 2026-12-23. Decided by the agent of
[STA-878](https://linear.app/state-machine/issue/STA-878), accessed 2026-12-23.

**Reason.** [ADR 0150](0150-total-debt-as-its-own-concept.md) adds the disclosure concept `TotalDebt`.
Amendment 1 gives a segment fact no candidate of a disclosure concept. It asks for a further
amendment for each new kind that holds values per segment. Berkshire Hathaway
reports its debt only per segment member.

**Decision.** A segment fact gives a candidate of `TotalDebt`. Every other disclosure concept stays as
Amendment 1 says.

| Option | Debt of a segment | Per-share values, share counts, and maturities of a segment |
| ------ | ----------------- | ----------------------------------------------------------- |
| **A: `TotalDebt` only (chosen)** | A candidate | No candidate |
| B: every disclosure concept | A candidate | Candidates that count the shares of the whole company |
| C: no change | No candidate | No candidate |

- The debt of a segment is an amount of that segment, as its cash is. The reason of Amendment 1, that
  a per-share value divides by the shares of the whole company, does not hold for it.
- `candidates` gains few rows. At most 12 filers report one of its two elements on an axis of business
  segments, products, or regions. The count covers the 10-K filings in the Notes files of February and
  March 2026, read on 2026-12-23.

**Consequence.** The long-term debt that KKR reports per segment as `LongTermDebt` gives no candidate,
because that element belongs to the maturity ladder.

## Amendment 5: A Fee Line of an Asset Manager Takes a Segment Value

Date: 2027-01-02. Decided by the agent of
[STA-1119](https://linear.app/state-machine/issue/STA-1119), accessed 2027-01-02.

**Reason.** [ADR 0151](0151-statement-lines-per-template.md), Amendment 11, gives an asset manager three fee lines. 17 of 36
asset managers report the management fee as `Revenue` with a standard member of `ProductOrServiceAxis`, and 2 as an element
without dimensions. The count covers their latest 10-Ks, read on 2027-01-02 in the SEC Notes files. Decision 2 derives
nothing from such a value and keeps it out of the tree.

**Decision.** For the three fee concepts, the value of the member also gives a value without dimensions. The tree and the
chronology run on that value, so it gets a fourth quarter. The segment value stays as it is, and decision 2 still holds for it.

**The fourth quarter.** "Options Considered" rejects a derived fourth quarter of a segment, because it mixes the 10-K and the
10-Q. A fee line is a line of the income statement, and each other line there gets a fourth quarter with the same mix.
Without one, the quarterly page shows no fee in the last quarter of each year.

**Consequences.**

- Silver holds the amount twice, once as a segment and once as a line. No total adds the two.
- Every company with such a member gets the value in silver. Gold shows it only for an asset manager.
- If the 10-K and the 10-Q use different members, the fourth quarter mixes them. No one measured this.

## Options Considered

Measured on 2026-11-15 on `2026_10_notes.zip` of the SEC, 978 10-K and 10-Q filings, with the
scripts listed under "Sources".

| Option | Source-agnostic | New columns | Tree on segment values |
| ------ | --------------- | ----------- | ---------------------- |
| **A: standardized facts with dimensions as filed, no tree (chosen)** | Yes, the same pairs from Notes and the instance | None | No |
| B: A, with the tree on each set of dimensions | Yes | None | Yes |
| C: a separate dataset of segment values | Yes | A dataset and its writer | No |
| D: segment values only in the as-is layer | Yes | None | No |

- A uses the key and the code paths that exist. `SlotKey` of `core::roll_up_check` and the key of
  `core/dedup/newest-filing@1` hold the dimensions already.
- B applies identities that do not hold for segments. Operating income fails to add up over the
  segments in 458 of 851 groups (54%), and a segment reports a few lines, so most closed groups of
  a segment miss a member. A derived Q4 mixes the 10-K and the 10-Q, two reports. The lead decided
  to show segments per report.
- C splits one fact type in two. A reader then joins two datasets for one concept, and the writer
  needs a second path.
- D leaves the alias lists out. A reader then maps `Revenues` and
  `RevenueFromContractWithCustomerExcludingAssessedTax` again for segments. 371 and 218 filings use
  these two on the business-segment axis.

Where the segment axes live, checked against the trait `Taxonomy` in
`xbrl/src/core/taxonomy/mod.rs` at `dee3756`, on 2026-11-16:

| Option | An IFRS filing | Change to `Taxonomy` |
| ------ | -------------- | -------------------- |
| **A: a trait `SegmentAxes` in each plug-in (chosen)** | Gets segment values once `ifrs` implements the trait | None |
| B: a `const` list in `core` | Gets none. The list names US GAAP and `srt` axes only | None |
| C: a method on `Taxonomy` | Gets segment values | Every plug-in implements it |

- B makes `core` name the axes of one taxonomy, while the alias lists already live in the plug-in.
- C modifies `Taxonomy`, a trait that other code implements. A default method keeps every plug-in
  compiling, but the project keeps such a trait closed if a new trait can hold the change, and a new
  trait can. With C, a reader of `Taxonomy` also cannot tell which plug-ins have segment data.

Pairs filed in two forms stay apart: of 1,750 segment values that a filing reports both with
`BusinessSegments` alone and with `ConsolidationItems` = `OperatingSegments` added, 647 differ. So
a rule that merges the two forms loses values.

## Consequences

- `candidates` gains rows. A filing has a mean of 106 values without dimensions and 79 segment
  values on a concept of an alias list (median 110 and 52, maximum 708).
- A read of the consolidated values filters on empty `dimensions`.
- A conflict on a segment fact blocks the candidate of its own dimensions. The consolidated
  candidate stays.
- Members stay company-defined. Two companies compare on a segment only if both use a standard
  member, such as `US` from the `country` namespace.
- Silver stores no label of a member. The company labels of `lab.xml` stay out of the MVP, so a
  reader shows the member name, such as `AmazonWebServices`.
- A company that reports segments only on an axis of its own gets no segment values.
- The decision does not cover how the segments reconcile with the consolidated value.

## Open Questions

- The labels of the members: a later design of company labels decides where they live.
- A link between renamed members: the findings of 2026-10-18 leave it out of the MVP.
- The owner of the data model thesis confirms that a set of axis and member pairs on each fact,
  empty for a consolidated value, fits the thesis. If not, decision 3 reopens.

## Sources

- The key of `core/dedup/newest-filing@1` in `xbrl/src/core/dedup.rs`, and `SlotKey` in
  `xbrl/src/core/roll_up_check.rs`, at `dee3756`: both hold the dimensions.
- Linear document "Segment Data for the Backfill and the Incremental Update: Findings",
  2026-10-18: the axes, the member shares, and the lead decision on per-report display.
- `measure_segments.py`, `segment_tags.py`, and `segment_volume.py` on
  `https://www.sec.gov/files/dera/data/financial-statement-notes-data-sets/2026_10_notes.zip`,
  run on 2026-11-15. The scripts and their output are attached to the ticket.
- ASC 280-10-50-27: the measure of a segment item is the measure reported to the chief operating
  decision maker.

# ADR 0128: The Total of Shares Is a Standardized Fact of `SharesOutstanding`

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project lead on 2026-12-15 ([STA-769 comment `81dc8cc1`](https://linear.app/state-machine/issue/STA-769#comment-81dc8cc1), accessed 2026-12-15). Amendment 1 accepted by the project lead on 2026-12-16 ([STA-772 comment `6e16928d`](https://linear.app/state-machine/issue/STA-772#comment-6e16928d), accessed 2026-12-16), with decision 3 as corrected ([STA-772 comment `38f69ed2`](https://linear.app/state-machine/issue/STA-772#comment-38f69ed2), accessed 2026-12-16). Amendment 2 accepted by the project lead on 2026-12-20 ([STA-857 comment `89010760`](https://linear.app/state-machine/issue/STA-857#comment-89010760), accessed 2026-12-20) |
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

## Amendment 2: A Candidate for Each Class of Stock

Date: 2026-12-20. Ticket: [STA-857](https://linear.app/state-machine/issue/STA-857), accessed
2026-12-20.

### Why

The company file must show the count of each class of stock per date (STA-848). Decision 3 lets a
plain value win, so a total of the alias rule names no class in `inputs`. On 2026-12-20,
`gold.mirror_share_totals` held 81,016 totals of the class sum and 622,420 of the alias rule.
Alphabet reports a plain total and each class in its filing `0001652044-26-000084` for 2026-09-30.
Its total has the alias rule, so following `inputs` gives no class.

The value of a class lives only in `as_is_facts`. A read of the key columns and `value_numeric` of
all current as-is units needs about 47 GB: 7.6 GB of instance units and 39 GB of Notes units. One
monthly Notes unit needs 1.1 GB. The bytes come from the refusal of each query under a cap of 1
byte, on 2026-12-20. The step `refresh_mirror` reads the candidate units, about 1 GB of files,
under a cap of 20 GB.

### Decision

1. **Each class of stock is a candidate of `SharesOutstanding` with one dimension**, its class. A
   class counts by the same test as for the class sum, and a copied extension class drops out in
   the same way. The rule is `core/share-total/class@1`, the confidence `Synonym`, and `inputs` the
   key of the class fact.
2. **The class candidates do not depend on the total.** A filing gives them for each date with a
   class fact, whichever rule gives the total. Decision 3 still picks the total.
3. **A conflict on a class blocks only the candidate of that class.** Its `inputs` names each rank,
   sorted.
4. **Silver needs no new column**, so the schema of `candidates` stays at version 1. The transform
   runs again.

### Consequences

- Gold reads the classes from the same candidate units as the totals, with no read of
  `as_is_facts` (STA-848).
- `silver.standardized_facts` also holds the classes. Gold copies a fact with dimensions only for
  `Revenue` and `OperatingIncome`, so no gold file changes.
- A class reported only under a concept that the alias list of `SharesOutstanding` leaves out, such
  as `dei:EntityCommonStockSharesOutstanding`, gives no candidate.

### Options Considered

| Option | Classes of alias totals | Bytes of gold per full run | Schema change |
| ------ | ----------------------- | -------------------------- | ------------- |
| **A (chosen): a candidate per class** | Yes | No more than today | None |
| B: a column `input_values` next to `inputs` | No | No more than today | `candidates` version 2 |
| C: gold reads the classes from `as_is_facts` | No | About 47 GB more | None |

- B gives the value of each input, but an alias total has no class input.
- C breaks the cap of `refresh_mirror`, and a full run then bills about 47 GB more.

## Amendment 3: Issued Shares on the Component Lose the Treasury Shares

Date: 2026-12-23. Decided by: the agent of [STA-982](https://linear.app/state-machine/issue/STA-982),
accessed 2026-12-23. Reason: a user reported that the share count of Fiserv is flat.

### Why

Decision 1 takes the component of common stock as the total. Some companies give the issued shares
there. The 10-K `0000798354-26-000009` of Fiserv gives 784M on the component for 2025-12-31, 784M
issued shares, and 250M treasury shares. So 534M shares are outstanding. Its cover page gives 534.8M
for 2026-02-13.

Union Pacific gives a plain value for the balance sheet date, and issued shares on the component for
each date. The component then gives the total of the earlier dates. Gold shows 1,113M shares for
2023-12-31. About 610M were outstanding.

### Assumptions

- A filing counts on one basis on the component of common stock. A filing that gives issued shares
  for one date and shares outstanding for another shows this to be false.
- The treasury shares of a filing are in shares. A filing that gives their cost under a share element
  shows this to be false.

### Decision

1. **If the component counts the issued shares, the total is the component less the treasury
   shares.** The rule is `core/share-total/issued-less-treasury@1`, the confidence `Derived`, and
   `inputs` the keys of both counts.
2. **One comparison decides for all dates of a filing.** The statement of equity repeats earlier
   dates without an issued count. A test per date would give 784M again for 2022-12-31.
3. **The latest date with a plain value decides. If no date has one, the latest date with an issued
   count decides.** Only dates with treasury shares count. With a plain value, the subtraction must
   close more than half of the gap between the component and that value. With an issued count, the
   component must equal it within 0.5%, and the weighted average shares must not contradict.
4. **A date without treasury shares gives no total.** The filing does not say whether the company held
   none or left the count out, so the total is unknown. An earlier filing can still give it. A
   correct count from before the first buyback is lost too.
5. Decision 3 stays: a plain value wins.

### Measurements

Source: the SEC financial statement and notes files of 2014 Q4, 2015 Q1, 2026-02, and 2026-03, and a
file of 2026-06, read on 2026-12-23. They hold 2,590 10-K and 10-Q filings with a total from the
component, for 5,865 dates.

| Measure | Plain value decides | Issued count decides |
| ------- | ------------------- | -------------------- |
| Filings with a corrected total | 189 | 113 |
| Dates with a corrected total | 288 | 341 |
| Dates without a total now | 123 | 98 |
| Filings whose corrected count lies closer to the average shares of the same date | 161 of 172 | 106 of 106 |
| Dates closer to a plain value of another filing | 202 of 203 | 4 of 14 |

- The average shares are part of the test in the last column, so 106 of 106 proves nothing alone. The
  rule does not read the cover page. In 95 of the 103 filings with an average and a cover count, the
  corrected count lies closer to the cover count than the issued count does.
- In the other 8, the cover count lies closer to the issued count:
  - Two corrected totals are too low, because the issued count already leaves out the treasury
    shares: Cheniere at 2014-09-30 by 4.1%, and Hudson Global at 2014-09-30 by 0.4%.
  - Five fit. Southwestern Energy and Stereotaxis change by 0.02% or less. Norwood issued shares
    after the balance sheet date, so its cover count lies above both. The cover of the next 10-K of
    First West Virginia Bancorp and of the 10-Q before the 10-K of Alexion fit the corrected basis.
  - Art's Way stays open, because its cover count lies between the two.
- The one date in the first column is US Foods: 224.8M against a plain value of 225M, which is
  rounded.
- The 10 dates in the last column belong to Logitech, Mohawk, Tyler Technologies, and Artivion. The
  plain value of their other filing equals the issued count, so the company tags it wrongly there
  too. Decision 5 keeps that value.
- In 11 filings of the first column, such as Newmont and Pacira, the corrected count does not lie
  closer to the average. The average covers the whole period, so it can differ from the count at its
  end. The corrected count lies closer to the plain value of the same filing.
- In 8 filings, the average shares contradict the issued count, and the total stays. Consolidated
  Edison and Texas Capital are right to stay: the first counts its shares outstanding, and the second
  gives its treasury shares in dollars. Ingersoll-Rand bought nearly all its treasury shares in the
  year, so it keeps a count that is 1.3% too high. The others are Panhandle (2 filings), T-Mobile, KLX, and
  Restaurant Brands. If their component counts the issued shares, the error is below 3%.
- 215 of the 221 dates without a total lie before the first treasury count of the filing. Discover and
  American Tower are examples.
- Gold shows the uncorrected count for at least one of these dates at 172 companies, in the release
  of 2026-12-23.

Gold drops a total more than 25% below its neighbors, so a corrected 10-K next to uncorrected 10-Qs
disappears. 41 companies of the 2026 files have a correction of that size. The raw bucket held a
filing of late 2026 for 35 of them on 2026-12-23:

| The rule on that filing | Companies |
| ----------------------- | --------- |
| Corrects the component. Fiserv gives 531M for 2026-09-30, and its average is 532M | 29 |
| Has no value on the component of common stock | 3 |
| Has no plain value and no issued count, so the component stays: Avient, eHealth, Smith & Wesson | 3 |

With an issued count, the subtraction only has to bring the count closer to the average. In 10 of the
108 filings with an average, the subtraction closes half of the gap or less. The cover count supports the subtraction in 8 of them, such as Associated Banc-Corp
and Coherent. In the other 2, it changes the count by 0.02% or less. So a limit of one half would
make correct totals wrong.

With a plain value, the subtraction must close more than half of the gap. In 27 filings, the gap is
below 0.5% of the plain value, and in 24 of them the subtraction closes at least 90% of it. So a
minimum gap would leave correct cases out. The limit of one half excludes Roper, Pennant, and Q2, where the
subtraction closes about 0% to 2% of the gap.

### Options Considered

| Option | Result |
| ------ | ------ |
| **A (chosen): one decision per filing, from the plain value or the issued count** | 302 filings corrected |
| B: the issued count only | 113 filings corrected. Union Pacific stays wrong |
| C: a test per date | Earlier dates without an issued count stay wrong |
| D: always subtract the treasury shares | Wrong where the component already leaves them out, such as Consolidated Edison |

### Consequences

- Silver needs a replay of the transform before gold shows the corrected counts.
- `split_events` compares two totals of one rule and one set of inputs only, so a change from the old
  rule to the new one shows no split. A change of the source of the treasury shares hides a real split
  between two totals. The average shares can still show it.
- Gold can drop the corrected 10-K totals of Avient and eHealth, because their 10-Qs keep the issued
  count. Smith & Wesson keeps the issued count for its dates of 2025, because its 10-Q repeats them.
  It retired its treasury shares by 2026, so its issued shares are then its shares outstanding. That
  10-Q has no plain value and no issued count on a date with treasury shares, so no date allows a comparison.
- A company that reports its treasury shares as `CommonStockSharesOutstanding` on the treasury
  component keeps its uncorrected total. The files of 2014 and 2015 hold most of these filings.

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

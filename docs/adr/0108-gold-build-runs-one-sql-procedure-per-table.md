# ADR 0108: The Gold Build Runs One SQL Procedure per Table

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project lead on 2026-12-09 ([STA-707 comment `f0d0128d`](https://linear.app/state-machine/issue/STA-707#comment-f0d0128d), accessed 2026-12-09) |
| Date | 2026-12-04 |
| Deciders | The project lead |
| Ticket | [STA-707](https://linear.app/state-machine/issue/STA-707), accessed 2026-12-04 |

## Context

[ADR 0106](0106-gold-in-bigquery-served-as-static-files.md) puts gold in native BigQuery tables,
built by SQL once a day. It leaves open where the SQL lives, what runs it, how the build reads
silver, and how the SQL is tested. On 2026-12-04 the project lead decided that only the read of
`as_is_facts` uses changed units. The build reads `standardized_facts` and `filings` in full each
day. CI runs no BigQuery query.

The choice binds the tables and procedures of the dataset `gold`
([STA-708](https://linear.app/state-machine/issue/STA-708), accessed 2026-12-04), the SQL of each
gold table (STA-709 to STA-712, STA-718, STA-719), the staging tables (STA-713), and the workflow
`gold-daily` (STA-717).

Terms:

- **Unit**: one row of the view `silver.unit_manifests`, with its `unit_key` and its files.
- **Staging table**: a native table in `gold` that holds a copy of the silver rows that gold
  reads. Its name starts with `mirror_`.
- **Ledger**: the table `gold.built_units`, which lists each unit of `as_is_facts` that
  `mirror_as_is_facts` holds.
- **Output table**: a table of `gold` that the export or another output table reads.

## Decision

1. **Each output table and each of the two full staging tables has one SQL file with one
   `SELECT`.** The file `gold/sql/<table>.sql` yields all rows of its table, with the columns in
   schema order. It uses only the variables `${gold}` and `${silver}`. Only `mirror_standardized_facts.sql`, `mirror_filings.sql`, and
   `refresh_mirror.sql` read silver. Every other file reads only tables of `gold`.
2. **OpenTofu wraps each file as a procedure `gold.build_<table>()`.** The body of the procedure is
   `TRUNCATE TABLE ${gold}.<table>; INSERT INTO ${gold}.<table> (<columns>) <select>;`, with no
   transaction. `TRUNCATE TABLE` bills 0 bytes, but a `DELETE` bills the size of the whole table.
   The export reads the tables only after every step of `gold-daily` passed. A failed step fails
   the run before the export, so no export reads a half-built table. No step creates or replaces a
   table at run time. The procedures write with DML only.
3. **Two staging tables copy the silver views in full each day.** `mirror_standardized_facts` reads
   the view `silver.standardized_facts`, and `mirror_filings` reads the view `silver.filings`.
4. **`mirror_as_is_facts` holds the changed units through the ledger.** The script
   `refresh_mirror.sql` is the body of the procedure `gold.refresh_mirror(mode STRING, build_id
   STRING)`. In the mode `daily`, it compares `silver.unit_manifests` with the ledger. It reads the
   units that the ledger lacks, and deletes the rows of the units that are no longer current. The
   read filters on the Hive column `unit_key` with a script variable. In the mode `full`, it reads
   every unit. Only a person starts the mode `full`. The script also writes `build_lock` and
   `build_runs`. It changes `mirror_as_is_facts`, the ledger, and `build_runs` in one transaction,
   with a `DELETE` of the rows of the units that are no longer current.
5. **The workflow `gold-daily` calls the procedures in a fixed order.** The steps:
   1. A free load job copies the SEC tickers file into `mirror_company_tickers`.
   2. The workflow calls `build_mirror_standardized_facts`, `build_mirror_filings`, and
      `refresh_mirror`.
   3. The workflow calls the procedures of the output tables: `tickers`, `companies`, `filings`,
      `statement_periods`, `statement_lines`, `split_events`, `shares`, `per_share_lines`,
      `metrics`, `screener`, `segments`, and `files`.

   Each call sets `maximum_bytes_billed`: 20 GB for each staging step of a daily run, 120 GB for
   `refresh_mirror` in the mode `full`, and 5 GB for each output table. A failed step fails the
   workflow, and no later step runs.
6. **Agents test the SQL in BigQuery in dev.** The local runner `gold/tests/run.py` creates each
   input table of a case as a temporary table from literal rows, runs the SQL in one script, and
   compares the output with the expected rows. It reads no real table and writes no table. CI runs
   no BigQuery query.

## Amendment 1: Two Staging Tables Name the Current Files

Date: 2026-12-22. Decided by the agent of STA-899.

### Reason

Part 3 of the decision reads a silver view in full. A view limits its rows to the files of the
current units with a subquery. In a small query, BigQuery skips the other files. In the queries of
`mirror_standardized_facts` and `mirror_member_labels`, it billed the files of the replaced units
too. Silver keeps those files, so each full replay raised the bill: `build_mirror_standardized_facts`
billed 9.07 GB on 2026-12-08, 13.73 GB on 2026-12-21, and 17.89 GB on 2026-12-22. After one more
replay it needs 22.54 GB, above its cap of 20 GB, so the daily build fails.

### Decision

1. **These two procedures read the external tables of all units, also for `findings`.** Each
   procedure reads the unit keys and the files of the current units from `silver.unit_manifests`
   into two script variables, in one statement, as `refresh_mirror` does. The `SELECT` filters on
   both.
2. **The filter on the files is needed next to the filter on the unit keys.** A Notes unit keeps its
   key in each replay, so its folder holds the file of each replay.
3. **The caps stay as they are.** A higher cap hides the growth, and the next replay reaches it.

`mirror_filings` and `mirror_segment_axes` keep the views. A read of
`mirror_filings` billed 0.34 GB on 2026-12-22.

### Consequences

- The bill of the two steps follows the size of the current units, not the count of the replays. On
  2026-12-22 the steps billed 5.94 GB and 3.10 GB, against 22.54 GB and 15.58 GB through the views.
  The count and the hash of the rows were the same. A read of the same columns of the one current
  base of `standardized_facts` billed 5.63 GB, so the facts step reads one copy.
- These two files use the variables `current_unit_keys` and `current_paths` next to `${gold}` and
  `${silver}`. A case of `gold/tests/run.py` sets them in `args`.
- If another step that reads a view passes 5 GB, give it the same two variables.

## Amendment 2: The Decision Stands After December Passes Both Bounds

Date: 2026-12-23. Decided by the agent of STA-899.

Reason: the section "Consequences" reopens this decision if a daily build bills more than about 30 GB,
or if the builds of a month pass about 900 GB. Three daily builds of December 2026 passed
the first bound. The builds of December will pass the second bound before 2026-12-31.

Measured in dev, from the results of the executions of `gold-daily`, read on 2026-12-23. The counts of
changed units come from `gold.build_runs`.

| Builds of December up to 2026-12-23 | Bytes billed |
| ----------------------------------- | ------------ |
| 3 builds in the mode `full`, on 2026-12-05, 2026-12-07, and 2026-12-22 | 257 GB |
| 3 daily builds over 30 GB: two on 2026-12-21, with 43.5 GB and 47.5 GB, and one on 2026-12-22, with 33.5 GB | 125 GB |
| The 18 other daily builds | 467 GB |
| All 24 good builds | 849 GB |

The 4 failed builds report no bytes, so the table leaves them out. The real total is higher.

- **The daily bound.** Replays of silver caused the three daily builds over 30 GB. The facts step read
  the files of replaced versions too, and billed 13.7 GB to 17.9 GB. Amendment 1 stops this, and the
  step billed 5.9 GB on 2026-12-23. On 2026-12-21, `refresh_mirror` also read 80 and 118 changed
  units, for about 14 GB each time.
- **The monthly bound.** With 8 more daily builds of 25.8 GB, the good builds of December bill about
  1,055 GB. Other work used 600 GB up to 2026-12-04. Together, they pass the free tier by at least
  555 GB, which costs about US$4.40.
- **A usual month.** The daily build of 2026-12-23 billed 25.8 GB, with the filed share counts and with
  24 changed units. Thirty such builds bill about 774 GB. This is under both bounds. It rests on one
  build.

Decision: the read of silver stays as decided. The builds in the mode `full` and the replays put
December over the bounds, not the usual daily build. The two bounds stay in force.

Consequences: after each full replay of silver, a person starts a run in the mode `full`. Such a run
billed 44.8 GB on 2026-12-22. A month with several replays can pass 900 GB again.

## Amendment 3: One Step Computes Each Value From the Facts

Date: 2026-12-24. Decided by the agent of STA-999
([STA-999](https://linear.app/state-machine/issue/STA-999), accessed 2026-12-24).

### Reason

The daily build of 2026-12-24 billed 31.3 GB, above the bound of about 30 GB. Thirty such builds bill
about 940 GB, above the bound of about 900 GB. A full replay of silver raised
`mirror_standardized_facts` from 2.74 GB to 3.36 GB.
[ADR 0160](0160-fourth-quarter-of-one-basis.md), decision 5, also made `build_screener` read that table.
The step billed 4.12 GB of its cap of 5 GB, against 1.09 GB before.

### Decision

1. **`build_statement_lines` computes what a quarter adds to the trailing twelve months.** Its new
   column `trailing_value` holds the result, and `build_screener` reads the column. The step already
   reads each column of the facts that the value needs, and BigQuery bills a column once per query.
2. **An output step does not read the facts for a value that `build_statement_lines` can compute.**
3. **The caps and the two bounds stay as they are.** A higher cap hides the growth.

### Consequences

- On the tables of 2026-12-24, `build_screener` bills 1.19 GB, and `build_statement_lines` still bills
  3.36 GB. The daily build then bills about 28.4 GB, and thirty builds about 850 GB. The new SQL gave the
  same 15,312 rows of `screener` and the same 15,552,285 lines as the run of that day.
- The room under the bound of 30 GB is about 1.6 GB. If the facts grow by about 10%, a daily build can
  pass it again. The largest step is `build_mirror_standardized_facts`, with 7.04 GB on 2026-12-24.
- `build_statement_lines` has the least room under its cap, 1.64 GB of 5 GB.
- ADR 0160, Amendment 2, corrects its statement that `build_screener` reads the facts.
- A `DELETE` can bill less than the size of the whole table. On 2026-12-24, `refresh_mirror` billed
  0.43 GB with three `DELETE` statements on tables of 1.71 GB. The cause is unknown. The choice of
  `TRUNCATE TABLE` stands, because it always bills 0 bytes.

### Options Considered

| Option | Bytes of a daily build | Why |
| ------ | ---------------------- | --- |
| **`trailing_value` in `statement_lines` (chosen)** | 28.4 GB | One more column, and no step reads more |
| A cap of 10 GB for `build_screener` | 31.3 GB | The build stays over the bound |
| A short column for the kind of the rule in `mirror_standardized_facts` | Not measured. `rule` takes 0.75 GB of the read of each of two steps | `build_screener` still reads nine other columns of the facts |

### Sources

- The bytes before the change and the 0.43 GB of `refresh_mirror`: the workflow result of the run
  `fae0a591` in `arkad-dev-516509`, on 2026-12-24.
- The 1.09 GB of `build_screener` without the facts: the workflow result of the run `a500129f`, on
  2026-12-23.
- The 1.19 GB, the 3.36 GB, and the equal rows: a read-only script in dev on 2026-12-24, on the tables of
  the run `fae0a591`. It built both tables as temporary tables.
- The table sizes: `gold.__TABLES__` on 2026-12-23, and `bq show` on 2026-12-24.

## Amendment 4: One Run in the Mode `full` Can Pass the Monthly Bound

Date: 2026-12-24. Decided by the agent of STA-1014
([STA-1014](https://linear.app/state-machine/issue/STA-1014), accessed 2026-12-24).

Reason: `refresh_mirror` also reads the units of `as_is_facts`
([ADR 0167](0167-filed-amounts-from-the-as-is-facts.md)). A run in the mode `full` then bills about
110 GB. A month with 29 daily builds and one such run bills about 957 GB, above the bound of 900 GB.

Decision: a month that passes 900 GB only through one run in the mode `full` does not open this decision
again. The bound of 30 GB for a daily build stays.

Consequences: such a month leaves about 143 GB of the free tier for other work. A second run in the mode
`full`, on top of these 30 builds, leaves about 33 GB.

## Amendment 5: The Bounds Are 36 GB per Daily Build and the Free Tier per Month

Date: 2026-12-24. Decided by the agent of STA-1015
([STA-1015](https://linear.app/state-machine/issue/STA-1015), accessed 2026-12-24).

### Reason

The table `line_facts` names the filed facts behind the cash flow values. The project owner calls this
origin "absolutely critical". It adds about 4.1 GB to a daily build: 2.1 GB for the inputs in
`build_mirror_standardized_facts`, 1.9 GB for `build_line_facts`, and 0.1 GB for `build_statement_lines`.
A daily build then bills about 33.3 GB, above the bound of 30 GB.

### Decision

1. **The two bounds are 36 GB for a daily build and the free tier of 1,100 GB for a month.** They replace the
   30 GB and the 900 GB, also in Amendment 4.
2. **`inputs` and `sources` hold a value only for the concepts that `line_facts` shows.** The read of silver
   costs the same for one concept as for all, because BigQuery bills whole columns.
3. **The caps stay as they are.**

### Consequences

- Thirty daily builds bill about 1,000 GB. A run in the mode `full` bills about 128 GB. A
  month of 30 days with one such run bills about 1,095 GB, so about 5 GB stay for other work. A month of 31
  days bills about 1,127 GB, about 27 GB above the free tier, or about US$0.21. Such a month alone does not
  open the decision again. Each 100 GB above the free tier costs about US$0.80.
- A second run in the mode `full` in one month of 30 days passes the free tier by about 120 GB, about US$1.00. The run
  `31018254` billed 124.0 GB, so these numbers replace the 110 GB, the 957 GB, the 143 GB, and the 33 GB of
  Amendment 4.
- A further line in `line_facts` adds little to the bill, because the build already reads the columns.
- The numbers are estimates. The first daily builds after the merge give the measured ones.

### Options Considered

| Option | Bytes of a daily build | Why |
| ------ | ---------------------- | --- |
| **The inputs in the daily read (chosen)** | About 33.3 GB | Each value keeps its origin after every build |
| The origin only in the mode `full` | About 29.2 GB | A value of a new filing has no origin until a person starts such a run |
| Silver writes a short table of the two concepts | Not measured | It needs a new silver dataset and a second full replay |

### Sources

- The 2.1 GB: BigQuery refused both versions of `mirror_standardized_facts.sql` under a low cap on
  2026-12-24 and named the bytes. The difference is 2.07 GB.
- The 1.9 GB: the size of the columns of `statement_lines` that the step reads, about 1.1 GB, and of
  `mirror_filed_amounts`, about 0.8 GB (ADR 0167).
- The 124.0 GB: the workflow result of the run `31018254` in `arkad-dev-516509`, on 2026-12-24. The 95.0 GB of
  its step `refresh_mirror` also replace the 78 GB of ADR 0167
  ([Amendment 1](0167-filed-amounts-from-the-as-is-facts.md)).
- The quote of the project owner: the chat of 2026-12-24.

## Amendment 6: A Month with One Full Run Can Pass the Free Tier by 40 GB

Date: 2026-12-24. Decided by the agent of STA-1008
([STA-1008](https://linear.app/state-machine/issue/STA-1008), accessed 2026-12-24).

### Reason

`build_files` reads `line_facts`, about 0.3 GB per daily build. A daily build then bills about 33.6 GB. A month
of 30 days with one run in the mode `full` bills about 1,103 GB, so it no longer stays in the free tier.

### Decision

A month with one run in the mode `full` does not open the decision again if it passes the free tier by at most
40 GB. This replaces the exception for a month of 31 days in Amendment 5. The bound of 36 GB for a daily build
stays.

### Consequences

- A month of 30 days with one such run passes the free tier by about 3 GB. A month of 31 days passes it by about
  36 GB, about US$0.29.
- A second run in the mode `full` in one month of 30 days passes the free tier by about 130 GB, about US$1.00.

### Sources

- The 0.3 GB: the estimated size of `line_facts` in ADR 0167, Amendment 1. The step reads almost all columns.
- The 33.3 GB and the 128 GB: Amendment 5.

## Amendment 7: The Cap of an Output Table Is 10 GB

Date: 2026-12-26. Decided by the agent that repaired the gold run `d1d0a3ef`.

### Reason

The run `d1d0a3ef` failed at `build_line_facts`. BigQuery named 5,459,935,232 bytes for the step, above its cap of
5 GB. The run `00219107` of 2026-12-25 billed 2.29 GB for this step.

The table `mirror_filed_amounts` grew from 0.83 GB on 2026-12-24 to 3.43 GB. After the run `00219107`, its list of
elements in `refresh_mirror.sql` grew from 36 to 86 names. In a sample of 60,000 rows, about 14% have a word of
ADR 0167, Amendment 3. So most of the growth comes from the new names. The company files do not show every row:
most rows of the words belong to no value. In the sample, under 0.4% have a `copy_rank` above 0, and about 0.1%
repeat a fact of the sample. The second number can miss a filing that is in an instance unit and in a Notes unit.

### Decision

Each output table has a cap of 10 GB. This replaces the 5 GB of the decision. For the output tables, it also
replaces item 3 of Amendments 1, 3, and 5. The caps of 20 GB for a staging step and 120 GB for the mode `full` stay.

A higher cap hides the growth up to 10 GB, as Amendments 1 and 3 say. This amendment accepts that, because the cap
of 5 GB stops the export.

### Consequences

- A step that reaches the cap costs about US$0.08.
- `build_line_facts` has about 4.5 GB of room under its cap.
- The bounds of 36 GB for a daily build and of the free tier for a month stay. A daily build passes both: it
  bills an estimated 45 GB, and 30 of them bill about 1,350 GB.
  [STA-1079](https://linear.app/state-machine/issue/STA-1079) (accessed 2026-12-26) measures the total.

### Options Considered

| Option | Why |
| ------ | --- |
| **10 GB for each output table (chosen)** | Five output tables read `statement_lines`, so their steps grow with it. One cap keeps the workflow simple |
| 10 GB for `line_facts` only | The workflow needs a second cap and a condition in its loop. The next step that grows fails in the same way |
| Fewer bytes in `line_facts.sql` | A rewrite of the query needs its own check of the rows. The daily run fails until then |

### Sources

- The bytes of the step: the error of the execution `d1d0a3ef-95c7-44d8-8208-40f51f7e2e83` of `gold-daily` in
  `arkad-dev-516509`, on 2026-12-26.
- The 2.29 GB: the workflow result of the run `00219107` in `arkad-dev-516509`, on 2026-12-25.
- The sizes of the tables: `bq show` in `arkad-dev-516509`, on 2026-12-26. The 0.83 GB: ADR 0167, Amendment 1.
- The names of the list: the history of `gold/sql/refresh_mirror.sql` up to commit `4e7a119`.
- The sample: `bq head` of `gold.mirror_filed_amounts`, 5,000 rows at each of 12 places, on 2026-12-26.

## Amendment 8: The Cap of the Mode `full` Is 140 GB

Date: 2026-12-26. Decided by the agent that ran the full silver replay of 2026-12-26.

The step `refresh_mirror` has a cap of 140 GB in the mode `full`. This replaces the 120 GB of the decision and of
Amendment 7. [ADR 0167](0167-filed-amounts-from-the-as-is-facts.md), Amendment 4, holds the reason and the options for
the cap.

The run `7f169a78` shows that `maximum_bytes_billed` applies to each `CALL` as a whole. This answers the open question on
that limit. A run in the mode `full` bills an estimated 165 GB, which replaces the 128 GB of Amendment 5.

### Sources

- The 165 GB is a sum, rounded up: 123 GB for `refresh_mirror` (ADR 0167, Amendment 4), 36.0 GB for the other steps,
  3.2 GB for the growth of `build_line_facts` (Amendment 7), and 2.2 GB for the growth of `build_files`.
- The 36.0 GB: the workflow result of the run `00219107` in `arkad-dev-516509`, on 2026-12-25.
- The 2.2 GB: an estimate of 2026-12-26 from the estimated size of `line_facts` with 17 lines. The table was empty on that
  day.

## Amendment 9: The Bound Is 45 GB per Daily Build

Date: 2026-12-26, with the measured values of 2026-12-27. The project lead decided item 1. The agent of STA-1079
([STA-1079](https://linear.app/state-machine/issue/STA-1079), accessed 2026-12-26) derived the other items from it.

### Reason

The company files show the filed facts of 17 lines ([ADR 0168](0168-provenance-in-the-company-file.md)). Two runs in
the mode `daily` on 2026-12-26 billed 40.58 GB and 40.61 GB, above the bound of 36 GB. Both had no changed unit. On a
day with new filings, `refresh_mirror` also replaces rows, so the estimate for such a day is 44.7 to 46.3 GB.

### Decision

1. **The bound of a daily build is 45 GB.** It replaces the 36 GB of Amendment 5.
2. **The bound of a month is 1,400 GB**, 31 daily builds of 45 GB, rounded up. It replaces the free tier in Amendment 5
   and the exception in Amendment 6.
3. **A run in the mode `full` does not count toward the bound of a month.** The project lead approves each one.
4. **If a daily build bills more than 45 GB, this decision is open again.** A feature that raises the bytes above
   the bound needs a new decision of the project lead before the merge.

### Options

| Option | Result |
| ------ | ------ |
| **Accept 45 GB (chosen)** | A month of 30 days passes the free tier by about 250 GB |
| Read fewer bytes first | A rework of the queries, with its own check of the rows. The lead accepted the bytes instead |
| Build only the companies with a changed unit | The bytes then follow the filings of the day, not the whole history. Each step needs a new design |

### Consequences

- Each build reads the whole history, so the bytes grow with the stored filings. The history holds about 17 years, so one
  more year adds an estimate of 6%, or 2 to 3 GB per daily build.
- A day with new filings has at most about 0.3 GB of room below the bound, and it can pass the bound at once. The first
  measured day with new filings shows which one holds. The growth alone uses 0.3 GB in 1 to 2 months.
- The day of a new monthly Notes unit adds 1.1 GB for the read of its as-is facts
  ([ADR 0128](0128-share-total-as-a-standardized-fact.md)). The read of its candidates adds an estimate of 0.7 GB, at the
  ratio of 29.7 GB to 48.6 GB in [ADR 0167](0167-filed-amounts-from-the-as-is-facts.md). The estimate for that day is
  46 to 48 GB, rounded, above the bound. The project lead accepted on 2026-12-26 that this day passes the bound once a month, at
  an estimate of 45 to 47 GB.
- About once per quarter, the SEC merges three monthly Notes files into one quarterly file. The day of such a unit bills
  more than the day of a monthly unit. It has no measurement.
- The daily builds use the whole free tier of a month, so each other query in development costs money. Amendment 5 gives
  the price of 100 GB above the free tier.
- [ADR 0167](0167-filed-amounts-from-the-as-is-facts.md), Amendment 1, opens its option B again if runs in the mode `full`
  make three months in a row pass the free tier. The daily builds alone pass it now, so this condition says nothing about
  the runs in the mode `full`.
- A new line or a new fact raises the bytes at once. A daily build billed 25.79 GB on 2026-12-23 and 40.61 GB on
  2026-12-26.

### Sources

- The 40.58 GB, the 40.61 GB, and the 25.79 GB: the workflow results of the runs `f86beaa8`, `aa6af551`, and `a500129f` of
  `gold-daily` in `arkad-dev-516509`, read on 2026-12-26. The run `a500129f` had 24 inserted and 23 deleted units.
- The 44.7 to 46.3 GB: the 40.80 GB of the other steps in the run `c5934f5f` of 2026-12-26, plus an estimate for
  `refresh_mirror`. That run had the mode `full`, but only `refresh_mirror` reads the mode. The estimate adds the 3.43 GB
  of `mirror_filed_amounts`, which its `DELETE` reads, and the bill of the tables of the candidates. That bill was
  0.43 GB in the run `fae0a591` with 1 changed unit. It was 1.85 GB in the run `a500129f` with 24 inserted units,
  without the 0.25 GB of `mirror_average_shares`.
- The 17 years: the Notes files from `2009q1` in `silver.unit_manifests`, on 2026-12-26.

## Amendment 10: The Bound Is 48 GB per Daily Build, and 50 GB on the Day of a Notes Unit

Date: 2026-12-27. The project lead decided items 1 and 2 in the chat. The agent of STA-1143
([STA-1143](https://linear.app/state-machine/issue/STA-1143), accessed 2026-12-27) derived item 3.

### Reason

The charts of the debt, the stock-based compensation, the segments, and the share counts show no filed facts. These facts
add an estimate of 1.3 GB to a daily build, and of 1.7 GB on a day with new filings.

### Decision

1. **The bound of a daily build is 48 GB.** On the day of a new monthly Notes unit, it is 50 GB. Both replace the
   45 GB of Amendment 9.
2. **One run in the mode `full` fills the rows of the old units.** It starts after the merge of all of these facts.
3. **The bound of a month is 1,500 GB**, 31 daily builds of 48 GB and the 2 GB of one Notes unit, rounded up.

Items 3 and 4 of Amendment 9 hold for the new bounds.

### Options

| Option | Result |
| ------ | ------ |
| **These four groups of charts (chosen)** | An estimate of 46 to 48 GB on a day with new filings |
| All other lines of the statements too | An estimate of 53 to 55 GB. The step `build_line_facts` comes near its cap of 10 GB |
| No new facts | 45 to 46 GB. A user cannot check these charts against the filings |

### Consequences

- At the upper end of the estimate, a day with new filings has no room below the bound: 46.3 GB and 1.7 GB are 48 GB.
  Such a day can pass the bound at once. Then item 4 of Amendment 9 opens the decision again.
- A month at the bound bills 400 GB above the free tier of 1,100 GB.

### Sources

- The 1.3 GB and the 1.7 GB: an estimate of 2026-12-27. It counts the inputs of each line in 8 files of
  `standardized_facts` and the facts of each element in 8 files of `as_is_facts`. It scales them with the rows of
  `line_facts` and `mirror_filed_amounts` in development. The part of the segments and the share counts is the
  least certain, at about 0.6 GB.

## Amendment 11: The Standardized Facts Are Clustered by Concept First

Date: 2026-12-27. Decided by: the agent of STA-1060
([STA-1060](https://linear.app/state-machine/issue/STA-1060), accessed 2026-12-27). By estimate, a daily build then
stays below the bound of Amendment 10.

### Reason

The first run with the filed facts of all four groups of charts billed 45.53 GB without `refresh_mirror`. The same steps
billed 40.80 GB one day before, so they grew by 4.7 GB, not by the estimate of 1.3 GB of Amendment 10. Later changes to
`screener` and `statement_lines` are part of it. On a day with new filings, `refresh_mirror` adds 3.1 to 5.9 GB, so
the build bills 49 to 51 GB, above the bound of 48 GB.

Four steps read `mirror_standardized_facts` for at most two concepts each: `companies`, `statement_periods`, `shares`,
and `segments`. The table is clustered by `cik`, then `concept`. A filter on the second column alone skips no block, so
these steps bill 8.2 GB for all rows of their columns.

### Decision

`mirror_standardized_facts` is clustered by `concept`, then `cik`, as `mirror_share_counts` is. This is an exception to
item 1 of [ADR 0106](0106-gold-in-bigquery-served-as-static-files.md), "Each table is clustered by company".

### Options

| Option | Result |
| ------ | ------ |
| **`concept`, then `cik` (chosen)** | An estimate of 5 to 6 GB less per build. No SQL changes and no row changes |
| Raise the bound to about 52 GB | The money of a month grows, and the four steps still read rows that they drop |
| Leave out the facts of the segments | 1.5 GB less. A user cannot check the segment charts |

### Consequences

- No step of the build filters this table by a fixed company, so no step reads more.
- A person who asks for one company reads the blocks of all concepts. Such a query costs at most the 4 GB of the table.
- The next run of `gold-daily` writes the whole table, so it needs no run in the mode `full`.
- The first run after the change measures the result. If it saves less than 3.4 GB, a day with new filings can
  still pass the bound. If a daily build passes it, item 4 of Amendment 9 opens the decision again.

### Sources

- The 45.53 GB and the 40.80 GB: the workflow results of the runs `52f3b223` and `c5934f5f` of `gold-daily` in
  `arkad-dev-516509`, read on 2026-12-27.
- The 8.2 GB: a dry run of the read of each step on 2026-12-27, with 3.85 GB, 1.82 GB, 1.66 GB, and 0.84 GB.
- The 3.1 GB: `refresh_mirror` in the run `0971f019` in the mode `daily`, with 2 changed units. The 5.9 GB is an
  estimate: the 3.83 GB of `mirror_filed_amounts` and 2.1 GB for the tables of the candidates.
- The 5 to 6 GB: an estimate. It takes 25% to 40% of the bytes as the part of these concepts, because the segment values
  sit under `Revenue` and `OperatingIncome`.
- The clustering of BigQuery: [Introduction to clustered tables](https://docs.cloud.google.com/bigquery/docs/clustered-tables),
  accessed 2026-12-27.

## Amendment 12: Two Output Steps Read the Facts for the Length of a Period

Date: 2026-12-28. Decided by: the agent of STA-1185
([STA-1185](https://linear.app/state-machine/issue/STA-1185), accessed 2026-12-28).

### Reason

Item 2 of Amendment 3 says that an output step does not read the facts for a value that `build_statement_lines` can
compute. `build_metrics` reads them for the length of the period behind a revenue
([ADR 0214](0214-revenue-growth-of-periods-of-one-length.md)). `build_screener` needs the same length for the fiscal years
of foreign companies ([ADR 0165](0165-net-income-fills-gaps-of-revenue-periods.md), Amendment 2).

### Decision

This is an exception to item 2 of Amendment 3.

1. `build_metrics` and `build_screener` can read `mirror_standardized_facts` for the length of a period, and for nothing
   else.
2. The read has a constant filter on `concept`. The table is clustered by it (Amendment 11), so the filter limits the
   bytes.

### Options

| Option | Result |
| ------ | ------ |
| **Read the facts with a constant filter (chosen)** | At most 0.77 GB more per build. No stored table changes |
| A column for the days in `statement_lines` | No read of the facts, but a stored table and each of its cases change |

### Consequences

- The estimate for a daily build with changed units is up to 46.7 GB. The bound of Amendment 10 is 48 GB, so about
  1.3 GB of room stays.
- If a third step needs the length, the column in `statement_lines` is the better option.

### Sources

- The 0.77 GB: a dry run of `screener.sql` on 2026-12-28, with this change and on `main` at `73dfa01`. The upper bounds are
  2.74 GB and 1.96 GB.
- The 46.7 GB: the 39.41 GB of the run `7ed574e5` of `gold-daily` on 2026-12-28, less its 0.15 GB of `refresh_mirror`. The sum
  adds the 5.9 GB of `refresh_mirror` in Amendment 11, 0.81 GB more for `build_split_events` as in the run `0971f019`, and
  the 0.77 GB.

## Options Considered

Figures from BigQuery in dev (`arkad-dev-516509`, `europe-west6`), on the date each cell names.

| Option for the read of silver | Bytes billed per day | Restatement of an older period | Parts |
| ----------------------------- | -------------------- | ------------------------------ | ----- |
| **A (chosen):** full read of `standardized_facts` and `filings`, changed units of `as_is_facts` | 22.5 GB, measured on 2026-12-08 | The next daily build holds it | One ledger, for one dataset |
| B: changed units of every dataset, rebuild of each affected company | About 1 to 4 GB, estimate of 2026-12-04 | The build finds each affected company and rebuilds it in every output table | A ledger for three datasets, sets of affected companies in every procedure |
| C: full read of every dataset, `as_is_facts` included | About 108 GB: a run in the mode `full`, measured on 2026-12-07 | The next daily build holds it | None |

| Option for the procedures | Files that two tickets edit |
| ------------------------- | --------------------------- |
| **One procedure per table (chosen)** | None: each ticket owns the files of its tables |
| One procedure per group of tables, such as `gold.build` | The file of the group |

| Option for the body of a procedure | Bytes billed to empty the table | A reader sees |
| ---------------------------------- | ------------------------------- | ------------- |
| **`TRUNCATE TABLE`, then `INSERT`, no transaction (chosen)** | 0 | An empty table while the step runs, or after the `INSERT` fails |
| `DELETE ... WHERE TRUE` and `INSERT` in one transaction | The size of the table, at most about 4.9 GB a day over all tables | The rows of the last good run until the commit |

| Option for the runner | Fits the daily run | Version control | New service |
| --------------------- | ------------------ | --------------- | ----------- |
| **Procedures created by OpenTofu, called by the workflow (chosen)** | A workflow step | `gold/sql/` | None |
| Scheduled queries | Run on a clock, not after `silver-daily` | Outside the repository | None |
| Dataform | Its own trigger and its own repository link | Yes | Dataform |
| A Rust binary that sends the SQL | A Cloud Run job | Yes | A binary, an image, a job |

| Option for the tests | Fidelity to BigQuery | Runs in CI | Account for CI |
| -------------------- | -------------------- | ---------- | -------------- |
| **Local runner with literal rows in BigQuery dev (chosen)** | Full | No | None |
| Test dataset with Parquet in the Hive layout of silver, run by CI | Full | Yes | `gold-tester` |
| BigQuery emulator in CI | Not measured. The emulator covers a subset of GoogleSQL | Yes | None |
| Checks of the rendered SQL text in `tofu test` | None: it never runs the SQL | Yes | None |

Facts behind the tables:

- A full read of the view `silver.standardized_facts` bills about 8.1 GB (ADR 0106).
- A full read of the columns of the view `silver.filings` that gold needs billed 110 MB, for
  429,292 rows.
- A full read of `as_is_facts` bills about 98 GB (ADR 0106).
- A read of the changed units of `as_is_facts_all_units` for one filing day (2026-12-03), with the
  unit keys in a script variable and `unit_key IN UNNEST(keys)`, processed 6.5 MB and billed
  10 MB. The step that fills the variable billed 10 MB.
- A read of `as_is_facts_all_units` with `STRUCT(source, unit_key) IN (SELECT …)` billed 136 GB.
  The filter on the `STRUCT` skipped no unit.
- `TRUNCATE TABLE` is a metadata operation and bills nothing. A `DELETE` bills the size of the
  whole table.
- The statements query of ADR 0106 produced 11.0 million rows and 820 MB for all companies.
- BigQuery bills at least 10 MB per query. It bills nothing for the first 1 TiB (1,100 GB) of
  queries each month, and US$8.75 per TiB above it in `europe-west6` (ADR 0106).

The table below gives the bytes billed by each step of `gold-daily` in the mode `daily`, from the
workflow result of the run `cf65a3ca` on 2026-12-08. The run `da9b9812` on 2026-12-07 billed the
same bytes in each step. On 2026-12-09, `mirror_standardized_facts` holds 14.8 million rows,
2.4 GB. `mirror_as_is_facts` holds 2.5 million rows, 0.51 GB. `statement_lines` holds 1.4 GB.

| Step | Bytes billed | Source |
| ---- | ------------ | ------ |
| Load of the SEC tickers file | 0 | Measured. Load jobs bill nothing |
| `build_mirror_standardized_facts` | 8.76 GB | Measured |
| `build_mirror_filings` | 0.12 GB | Measured |
| `refresh_mirror`, day without a changed unit | 0.15 GB | Measured |
| `refresh_mirror`, day with a changed unit | About 0.5 GB more | Estimate. The `DELETE` bills the size of `mirror_as_is_facts`, 0.51 GB on 2026-12-09. The read of a filing day bills 10 MB, measured on 2026-12-04. A Notes file bills 0.27 GB, once a month |
| `build_mirror_member_labels` | 2.75 GB | Measured |
| The 12 procedures of the output tables | 10.72 GB | Measured. The largest, `build_statement_lines`, bills 2.39 GB. `TRUNCATE TABLE` bills 0 |

A daily build without a changed unit bills 22.5 GB. The runs of 2026-12-05 and 2026-12-06 billed
19.9 GB, because `build_mirror_member_labels` billed 0.2 GB then. A day with a changed unit bills about 23 GB.
Thirty daily builds bill at most about 700 GB, 64% of the free tier of 1 TiB (1,100 GB). The other
work in dev keeps about 400 GB of each month.

December bills more than a usual month. Two runs in the mode `full` billed 104.7 GB and 107.8 GB. The runs of
`gold-daily` up to 2026-12-08 billed 297 GB in total. With a daily build each day to 2026-12-31,
the builds of December bill about 800 GB. On 2026-12-04, other work in dev used about 600 GB of
December. Then December reaches about 1,400 GB, about 300 GB or US$2.40 over the free tier. One more run in the mode `full` in
December, on top of the daily builds, brings the builds of December past 900 GB.

Each call stays under its `maximum_bytes_billed`: at most 8.76 GB of a staging step under 20 GB,
85.5 GB of the mode `full` under 120 GB, and at most 2.39 GB of an output table under 5 GB.

Why A won:

- The project lead rejected B on 2026-12-04 for its complexity. Each procedure of B must know the
  affected companies of three datasets.
- C bills about 3.2 TB a month, about US$17 above the free tier, before any other query of dev.
- `TRUNCATE TABLE` empties a table for 0 bytes. A `DELETE` of all rows in a transaction bills at most
  about 4.9 GB a day over all tables, a fifth more than the build.
- A reads changed units only where a full read costs too much, and one ledger covers that dataset.
- One procedure per table lets each ticket change its own files only. One procedure per group puts
  the work of several tickets into one file.
- Procedures need no new service, run as a step of the workflow, and live in the repository.
- Only BigQuery runs every feature of the SQL, such as `QUALIFY`, scripts, and transactions. The
  literal rows of the local runner read no table, so a case bills little and needs no test
  dataset.

## Consequences

- Each table holds the rows of the latest call of its procedure. If the `INSERT` of a step fails,
  its table stays empty until the next good run, and the later tables keep the rows of the last
  good run. A failed step stops the run before the export.
- The body of a procedure has no transaction. If two executions of `gold-daily` overlap, both can
  truncate a table before either inserts. So the first step of `gold-daily` lists the executions
  of `gold-daily` and `daily-run` with the state `ACTIVE`. If it finds one other than its own and
  the `daily-run` that started it, the run fails and changes nothing.
- A restated value of `standardized_facts` or `filings` reaches every output table on the next
  daily build.
- A month of daily builds uses at most about 64% of the free tier. Other queries of dev share the
  other 400 GB. In December, two runs in the mode `full`, the daily builds, and the 600 GB of other
  work pass the free tier by about 300 GB.
- If a daily build bills more than about 30 GB, or the builds of a month pass about 900 GB, this
  decision reopens.
- A change to a filter of `mirror_as_is_facts` needs a run in the mode `full`, because older units
  hold the old filter. Such a run billed 104.7 GB and 107.8 GB in dev, 85.5 GB of it in
  `refresh_mirror`.
- CI runs no SQL. A wrong SQL change passes CI if no agent ran the local runner on it.
- No CI account `gold-tester` exists.

## Open Questions

- How CI tests the SQL. The project tracks this as an open point.
- No daily build up to 2026-12-08 had a changed as-is unit. The bytes of `refresh_mirror` on such
  a day are an estimate.
- STA-717 checks that `maximum_bytes_billed` applies to each `CALL` as a whole.
- Two overlapping runs rely on the lock row of `build_lock` and on BigQuery to cancel one of two
  transactions of `refresh_mirror`. STA-713 checks this with two overlapping runs in dev.
- If silver writes its own change log, the ledger becomes redundant.

## Sources

- The decisions of the lead on 2026-12-04: [STA-707 comment `c8cca06b`](https://linear.app/state-machine/issue/STA-707#comment-c8cca06b-8b7b-4707-9da7-61d9fb7a4cdf)
  (accessed 2026-12-04).
- The job statistics: `bq show -j` in `arkad-dev-516509`, on 2026-12-04, for the read of the
  changed units (`gold_measure_scriptvar2_1796405504`), the read of `filings`
  (`gold_measure_filings_view_1796406785`, 110 MB billed, 429,292 rows, 417,275 of the forms of
  gold), and the read through the `STRUCT` filter
  (`bqjob_r34c71cd0f3c826c5_000001a241decb4f_1`).
- The 600 GB of other work in December: the use of the project on 2026-12-04, as the work on STA-707
  stated it. No job of this ADR measured it.
- The bytes of each step: the result of the executions of `gold-daily` in `arkad-dev-516509`,
  read with `gcloud workflows executions describe` on 2026-12-09. Mode `daily`: `cf65a3ca`
  (2026-12-08) and `da9b9812` (2026-12-07), 22.5 GB each. Mode `full`: `e4138260` (2026-12-05),
  104.7 GB, and `9edea746` (2026-12-07), 107.8 GB. `gold.build_runs` lists 0 inserted units for
  each run in the mode `daily`.
- The table sizes: `gold.__TABLES__` in `arkad-dev-516509`, read on 2026-12-09.
- [ADR 0106](0106-gold-in-bigquery-served-as-static-files.md): the full reads of
  `standardized_facts` and `as_is_facts`, the output of the statements query, and the price per TiB.
- ([BigQuery pricing](https://cloud.google.com/bigquery/pricing), accessed 2026-12-04): the free
  tier, the minimum of 10 MB per query, and free loads.
- ([Multi-statement transactions](https://cloud.google.com/bigquery/docs/transactions), accessed
  2026-12-04): transactions over DML on native tables.
- ([TRUNCATE TABLE statement](https://cloud.google.com/bigquery/docs/reference/standard-sql/dml-syntax#truncate_table_statement),
  accessed 2026-12-04): a metadata operation that bills nothing.

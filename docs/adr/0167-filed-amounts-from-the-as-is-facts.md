# ADR 0167: Gold Reads the Filed Amounts From the As-Is Facts

| Field | Value |
| ----- | ----- |
| Date | 2026-12-24 |
| Decided by | The project owner chose decision 1 in the chat. The agent of STA-1014 made the other decisions |
| Ticket | [STA-1014](https://linear.app/state-machine/issue/STA-1014), accessed 2026-12-24 |

## Context

A company file must show the filed facts behind a value, and the facts that a rule left out. The first
values are the free cash flow, the operating cash flow, and the capital expenditures.

A row of the silver dataset `standardized_facts` names its rule and its inputs. An input is a key: the
filing, the element, and the period. It holds no amount. No row names a fact that a rule left out.
Snowflake filed 3.1 million USD of purchased intangible assets for the fiscal year to January 2026. The
capital expenditures do not count them, and `standardized_facts` does not mention them.

[ADR 0128](0128-share-total-as-a-standardized-fact.md), Amendment 2, rejected a read of `as_is_facts` for
the share classes. The read breaks a cap of `refresh_mirror` and adds about 47 GB to a full run, and a
candidate per class needs no such read. No candidate holds a fact that a rule left out, so here gold
accepts the cost.

The dataset `as_is_facts` holds every filed fact with its amount. The decision binds each later line and
metric whose files show filed facts.

## Assumptions

- The amounts of one filing do not change, so a new read of a unit is needed only after a new version of
  the unit.
- A full replay of silver is rare. December 2026 had several.
- The free tier of BigQuery stays at 1 TiB per month.

## Decision

1. **Gold copies the filed amounts from `as_is_facts`.** Silver does not store them a second time.
2. **`refresh_mirror` reads them, next to the candidates.** One ledger, one guard, and one transaction
   cover both datasets. A daily run reads only the changed units.
3. **The table `mirror_filed_amounts` holds a fixed list of elements, without dimensions.** A test
   derives the list from the crate `xbrl`: each element that can give or stop a value of one of the six
   flows, and each child of the filed total of the capital expenditures. A child that does not count is a
   fact that the rule left out.
4. **The caps of `refresh_mirror` stay: 20 GB in the mode `daily`, 120 GB in the mode `full`.** The mode
   `full` needs about 78 GB: 29.7 GB for the candidates and 48.6 GB for the as-is facts.

## Amendment 1: The First Full Run Billed More, and Option A Stays

Date: 2026-12-24. Decided by the agent of STA-1015
([STA-1015](https://linear.app/state-machine/issue/STA-1015), accessed 2026-12-24).

### Reason

The run `31018254` in the mode `full` billed 124.0 GB, and 95.0 GB of it in `refresh_mirror`. These numbers
replace the 78 GB of decision 4. The run started after a full silver replay. The cause of the 16.7 GB above
the estimate is unknown. 124.0 GB pass the 120 GB of "Open Questions", which does not say if it means the
run or the step.

### Decision

Option A stays. Option B is open again if the step `refresh_mirror` needs more than its cap of 120 GB, or if
runs in the mode `full` make three months in a row pass the free tier. This replaces the condition in "Open
Questions".

### Consequences

- The step has 25 GB of room under its cap.
- If the next full run after a replay bills about 112 GB in this step, compare the bill with the size of the
  current files. A higher bill points to the replaced files.
- `mirror_filed_amounts` takes 0.83 GB, as estimated. With the table and the columns of STA-1015, gold takes
  about 10.1 GB of storage, so about 0.6 GB of the free 10 GiB stay.

### Sources

- The 124.0 GB and the 95.0 GB: the workflow result of the run `31018254` in `arkad-dev-516509`, on 2026-12-24.
- The 0.83 GB: `bq show` of `gold.mirror_filed_amounts` in `arkad-dev-516509`, on 2026-12-24.
- The 10.1 GB: an estimate of 2026-12-24. It adds 8.6 GB for the other tables, 0.83 GB for
  `mirror_filed_amounts`, 0.3 GB for `line_facts`, and 0.4 GB for the columns `inputs` and `sources`.

## Amendment 2: `as_of` Follows the As-Is Facts

Date: 2026-12-24. Decided by the agent of STA-1008
([STA-1008](https://linear.app/state-machine/issue/STA-1008), accessed 2026-12-24).

The company files show filed amounts ([ADR 0168](0168-provenance-in-the-company-file.md)). So the date `as_of`
of the files follows `as_is_facts` too. This replaces the consequence that it does not.

### Sources

- [ADR 0168](0168-provenance-in-the-company-file.md): the key `provenance` in the company file.

## Amendment 3: The Words of a Filed Sum Join the List

Date: 2026-12-25. Decided by the agent of [STA-850](https://linear.app/state-machine/issue/STA-850), accessed
2026-12-25.

### Reason

[ADR 0177](0177-capital-expenditures-from-the-filed-sums.md) adds up the lines of the cash flow statement of the
filer. Such a line can be any element of US GAAP or of the filer. The fixed list of decision 3 cannot name it.

### Decision

`mirror_filed_amounts` also holds each fact without dimensions that covers 1 to 4 quarters and whose element, of
US GAAP or of the filer, has a counted word of ADR 0177. A test compares the words with the crate `xbrl`. This
extends decision 3.

| Option | Rows of `2024q1` above the 73,438 of the list | Problem |
| ------ | --------------------------------------------- | ------- |
| **Chosen: the counted words** | 40,535 | Some rows belong to no value |
| The counted words without the words that make a line unclear | 21,232 | A second list of words in the SQL |
| The inputs of the filed sums | At most 2,034 | A new version of an as-is unit alone loses its rows |

### Consequences

- The table grows by about 55%, or about 0.5 GB. The read of `as_is_facts` has the same columns, so it bills the same.
- About 0.1 GB of the free storage stays.
- A daily build bills about 1 GB more: 0.5 GB for the `DELETE`, and 0.5 GB for the read of `line_facts.sql`.
  [STA-1079](https://linear.app/state-machine/issue/STA-1079) (accessed 2026-12-26) measures the total and sets
  the bound of [ADR 0108](0108-gold-build-runs-one-sql-procedure-per-table.md).
- The next run needs the mode `full`, because the old units have no such row.
- Of the 1,186 filed sums of `2024q1`, 1,151 add up from the amounts as filed. The other 35 add up from the
  amounts without their signs, because the filer files a purchase as a negative amount.

### Sources

- The rows: a count over `num.tsv` of the Notes file `2024q1`, for the forms 10-K, 10-Q, and their variants, on
  2026-12-25.
- The filed sums: a local run of the parse and the standardization on the same file, on 2026-12-25.

## Amendment 4: The Cap of a Full Refresh Is 140 GB

Date: 2026-12-26. Decided by the agent that ran the full silver replay of 2026-12-26.

### Reason

The run `7f169a78` in the mode `full` failed in `refresh_mirror`. The step had billed 118.75 GB, and its next statement
needed 3.44 GB. The cap of 120 GB left 1.25 GB. The last run in this mode with a result, `00219107`,
billed 97.4 GB for the step. After it, the list of elements grew. The run `d1d0a3ef` of 2026-12-26 passed the step under
120 GB with the longer list, so the list alone does not explain the 123 GB. After that run, the step also reads the shares
of the large customers ([arkad#1077](https://github.com/ironcapitaleu/arkad/pull/1077), accessed 2026-12-26), and a full
silver replay ran.

The statement that failed is the `INSERT` into `mirror_filed_amounts`. The statements after it read small tables. So
the step needs an estimated 123 GB.

### Decision

1. **The step `refresh_mirror` has a cap of 140 GB in the mode `full`.** It replaces the 120 GB of decision 4, and the
   120 GB that [ADR 0108](0108-gold-build-runs-one-sql-procedure-per-table.md) names for this mode. The cap of 20 GB in
   the mode `daily` stays.
2. **Option A stays.** Amendment 1 opens option B if the step needs more than its cap. Option B is open again if the
   step needs more than 140 GB.

| Option | Why |
| ------ | --- |
| **A cap of 140 GB (chosen)** | About 17 GB of room for the growth of the history |
| Silver writes the amounts next to `inputs` (option B) | A new schema version of `standardized_facts` needs one more full silver replay, and gold gets no new data until then |
| Fewer bytes in `refresh_mirror.sql` | A rewrite of the query needs its own check of the rows. Gold gets no new data until then |

### Consequences

- After a full silver replay, the guard stops the mode `daily`. So gold gets no new data until a run in the mode `full`
  passes.
- The 20 GB of extra room cost at most about US$0.16 per run, at the price of ADR 0108, Amendment 5.
- The 123 GB are an estimate. The first run that passes gives the number.
- The bytes of each cause are not measured. The step passed the 112 GB of Amendment 1, and nobody has compared the bill
  with the size of the current files. If BigQuery bills the replaced files too, the next full replay can use the 17 GB of
  room.

### Sources

- The 118.75 GB, the 3.44 GB, and the 1.25 GB: the error of the execution `7f169a78-77b7-4fb5-ab37-0638f7af32b7` of `gold-daily` in
  `arkad-dev-516509`, on 2026-12-26.
- The `INSERT`: the same error names line 700 of the procedure, the `INSERT` into `mirror_filed_amounts`.
- The run `d1d0a3ef`: its argument `full: true` and its error in `build_line_facts`, a later step, on 2026-12-26.
- The 97.4 GB: the workflow result of the run `00219107`, on 2026-12-25.

## Options Considered

Measured on 2026-12-24 in development. BigQuery refused the read of option A under a low cap and named the
bytes that it needs: 48.6 GB.

| Option | Full replay of silver | Read per day | Read after a full replay |
| ------ | --------------------- | ------------ | ------------------------ |
| **A (chosen): gold reads `as_is_facts`** | None | The changed units | 48.6 GB, about US$0.40 |
| B: silver writes the amounts next to `inputs` | One, about 2 hours | The new columns of every current row | The new columns of every current row |
| C: gold reads `candidates` | None | The changed units | 0 GB more |

- A needs no change of silver. It also gives the facts that a rule left out.
- B needs a new schema version of `standardized_facts` and a second replay. Each later rule about the
  facts to show needs one more replay.
- C gives the amount of a value from one fact. It gives no line of a sum and no fact that a rule left out.

The 12.1 GB of Parquet files of the Notes units hold about 445 million facts. In a sample of 8 files with
834,739 facts, about 1% of the facts belong to the listed elements. So the table holds about 4.5 million
rows. A row takes about 170 bytes, so the table takes about 0.8 GB.

## Consequences

- The first run after the merge must have the mode `full`. The ledger holds no unit of `as_is_facts`, so
  the guard stops a run in the mode `daily`.
- A run in the mode `full` bills about 48.6 GB more than the 61.4 GB of 2026-12-24. A
  month with one such run passes 900 GB, and Amendment 4 of
  [ADR 0108](0108-gold-build-runs-one-sql-procedure-per-table.md) allows it.
- A daily build bills up to 0.8 GB more, for the `DELETE`, and about 0.01 GB for the read of one filing
  day. That is about 29.2 GB, under the 30 GB that reopen ADR 0108. The day of a new monthly Notes unit can
  pass 30 GB, because ADR 0128 measured 1.1 GB for the read of one such unit.
- The staging and output tables take about 9.4 GB of the 10 GiB of free storage.
- The table holds no fact with dimensions. `xbrl` lets an other part or a blocking line of one member stop
  the value of the whole company. The table does not show such a fact.
- The date `as_of` of the files does not follow `as_is_facts`, because no file shows a filed amount.
- The guard of 2 GB counts the files of both datasets. A day that replaces many units reaches it
  earlier, and then needs the mode `full`.
- A change of the mappings of one of the six flows changes the list, and the test fails until the SQL
  follows. A new element reaches the rows of old units only through the mode `full`.
- A filing in an instance unit and in a Notes unit has each amount twice. A reader picks one.

## Open Questions

- The daily bill and the storage are estimates. The first builds after the merge give the numbers.
- If a run in the mode `full` passes 120 GB, or the full runs of a month pass the free tier, option B is
  open again.

## Sources

- [ADR 0106](0106-gold-in-bigquery-served-as-static-files.md): the price of a query.
- [ADR 0166](0166-sum-of-the-capital-expenditure-lines.md): the lines of the capital expenditures.
- `gcloud storage ls -l` of the folder `as_is_facts/` in development, and the metadata of 8 files of it,
  read on 2026-12-24.
- The question to the project owner and the answer of 2026-12-24, quoted in the pull request of STA-1014.

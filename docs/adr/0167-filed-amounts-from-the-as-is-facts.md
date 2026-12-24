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
4. **The cap of `refresh_mirror` in the mode `full` is 200 GB.** The mode `daily` keeps its cap of 20 GB.
   Amendment 4 of [ADR 0108](0108-gold-build-runs-one-sql-procedure-per-table.md) records the new cap.

## Options Considered

Measured on 2026-12-24 in development. The sizes come from the Parquet files, not from a query.

| Option | Full replay of silver | Read per day | Read after a full replay |
| ------ | --------------------- | ------------ | ------------------------ |
| **A (chosen): gold reads `as_is_facts`** | None | The changed units | About 136 GB, about US$1.10 |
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
- A run in the mode `full` bills about 136 GB more than the 61.4 GB of 2026-12-24.
- A daily build bills up to 0.8 GB more, for the `DELETE`, and about 0.01 GB for the read of one filing
  day. That is about 29.2 GB, under the 30 GB that reopen ADR 0108.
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
- The bill of the first run in the mode `full` is an estimate from the 136 GB of a read on 2026-12-04. If
  a run passes 200 GB, or the full runs of a month pass the free tier, option B is open again.

## Sources

- [ADR 0106](0106-gold-in-bigquery-served-as-static-files.md): the 136 GB of a read of all units of
  `as_is_facts`, and the price of a query.
- [ADR 0166](0166-sum-of-the-capital-expenditure-lines.md): the lines of the capital expenditures.
- `gcloud storage ls -l` of the folder `as_is_facts/` in development, and the metadata of 8 files of it,
  read on 2026-12-24.
- The question to the project owner and the answer of 2026-12-24, quoted in the pull request of STA-1014.

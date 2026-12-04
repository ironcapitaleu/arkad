# Silver Review Queries

These queries read the BigQuery views of the dataset `silver` (`deploy/tofu/bigquery.tf`). They
measure what silver holds: the findings, the coverage of the standard concepts, the gaps, and the
size of each unit. The Looker Studio dashboard of the silver review uses each query except
`gaps_entities_without_values.sql` as one data source.

The queries name the dataset without a project, so BigQuery reads `silver` of the project that runs
the job. Run a query with:

```bash
bq query --project_id="$PROJECT" --use_legacy_sql=false < coverage_per_concept.sql
```

| Query | Answers | Bytes billed |
| ----- | ------- | ------------ |
| [`findings_per_kind_and_year.sql`](findings_per_kind_and_year.sql) | How many findings of each kind silver holds per year | 0.6 GB |
| [`coverage_per_concept.sql`](coverage_per_concept.sql) | How many annual reports have a value of each standard concept | 11.8 GB |
| [`gaps_annual_reports.sql`](gaps_annual_reports.sql) | Which annual reports have no value at their period end | 11.8 GB |
| [`gaps_entities_without_values.sql`](gaps_entities_without_values.sql) | Which entities have filings but no standardized fact, by taxonomy | 25.4 GB |
| [`dropped_rows_per_unit.sql`](dropped_rows_per_unit.sql) | How many rows and filings each unit dropped, by reason | 0.01 GB |
| [`row_counts_per_unit.sql`](row_counts_per_unit.sql) | Which units are much larger or smaller than the median unit | 0.01 GB |
| [`rows_per_year.sql`](rows_per_year.sql) | How many filings and standardized facts silver holds per year | 5.9 GB |

The bytes billed are the measurement of 2026-12-04 in dev. They grow with silver. A view of
`silver` cannot skip files by a filter, so each query reads every current unit of the datasets it
names. The current-row rules read the key columns of each row, such as `dimensions` and
`computed_at`. So the queries on `standardized_facts` and `findings` bill more than a plain count. `gaps_entities_without_values.sql` reads `as_is_facts`.
Keep it out of a dashboard that refreshes.

## Charts

[`charts/`](charts/) holds the charts of the silver review of 2026-12-04, drawn from the results of
these queries:

| Chart | Query |
| ----- | ----- |
| [`1_coverage_per_concept.png`](charts/1_coverage_per_concept.png) | `coverage_per_concept.sql` |
| [`2_gaps_annual_reports.png`](charts/2_gaps_annual_reports.png) | `gaps_annual_reports.sql` |
| [`3_findings_per_kind_and_year.png`](charts/3_findings_per_kind_and_year.png) | `findings_per_kind_and_year.sql` |
| [`4_filings_per_unit.png`](charts/4_filings_per_unit.png) | `row_counts_per_unit.sql` |

-- Table: files. Inputs: gold.tickers, gold.companies, gold.filings, gold.statement_periods, gold.statement_lines, gold.split_events, gold.shares, gold.per_share_lines, gold.metrics, gold.screener, gold.segments, gold.build_runs. Ticket: STA-719.
-- One row per file of the export: per path.
-- Stub: it reads no table and returns no rows, with the columns and types of the table.
SELECT
  CAST(NULL AS STRING) AS path,
  CAST(NULL AS STRING) AS cik,
  CAST(NULL AS STRING) AS kind,
  CAST(NULL AS INT64) AS schema_version,
  CAST(NULL AS STRING) AS body
FROM UNNEST(ARRAY<INT64>[])

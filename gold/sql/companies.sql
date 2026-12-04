-- Table: companies. Inputs: gold.mirror_filings, gold.tickers, gold.mirror_standardized_facts. Ticket: STA-718.
-- One row per company with a 10-K or 10-Q.
-- Stub: it reads no table and returns no rows, with the columns and types of the table.
SELECT
  CAST(NULL AS STRING) AS cik,
  CAST(NULL AS STRING) AS name,
  ARRAY<STRING>[] AS tickers,
  CAST(NULL AS STRING) AS currency,
  CAST(NULL AS INT64) AS fiscal_year_end_month,
  CAST(NULL AS STRING) AS sic,
  CAST(NULL AS DATE) AS latest_filed
FROM UNNEST(ARRAY<INT64>[])

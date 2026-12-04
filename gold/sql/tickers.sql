-- Table: tickers. Inputs: gold.mirror_company_tickers. Ticket: STA-718.
-- One row per company in the SEC file `company_tickers.json`.
-- Stub: it reads no table and returns no rows, with the columns and types of the table.
SELECT
  CAST(NULL AS STRING) AS cik,
  ARRAY<STRING>[] AS tickers,
  CAST(NULL AS STRING) AS name
FROM UNNEST(ARRAY<INT64>[])

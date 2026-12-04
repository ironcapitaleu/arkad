-- Table: shares. Inputs: gold.mirror_as_is_facts, gold.split_events. Ticket: STA-709.
-- One row per count of shares outstanding of a company: per CIK and period end.
-- Stub: it reads no table and returns no rows, with the columns and types of the table.
SELECT
  CAST(NULL AS STRING) AS cik,
  CAST(NULL AS DATE) AS period_end,
  CAST(NULL AS INT64) AS shares_outstanding,
  CAST(NULL AS FLOAT64) AS split_factor
FROM UNNEST(ARRAY<INT64>[])

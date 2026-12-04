-- Table: per_share_lines. Inputs: gold.statement_lines, gold.split_events. Ticket: STA-711.
-- One row per split-adjusted value per share: per CIK, block, period end, and concept.
-- Stub: it reads no table and returns no rows, with the columns and types of the table.
SELECT
  CAST(NULL AS STRING) AS cik,
  CAST(NULL AS STRING) AS block,
  CAST(NULL AS DATE) AS period_end,
  CAST(NULL AS STRING) AS concept,
  CAST(NULL AS BIGNUMERIC) AS value
FROM UNNEST(ARRAY<INT64>[])

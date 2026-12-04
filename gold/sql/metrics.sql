-- Table: metrics. Inputs: gold.statement_lines, gold.statement_periods. Ticket: STA-711.
-- One row per value of a metric: per CIK, block, period end, and metric.
-- Stub: it reads no table and returns no rows, with the columns and types of the table.
SELECT
  CAST(NULL AS STRING) AS cik,
  CAST(NULL AS STRING) AS block,
  CAST(NULL AS DATE) AS period_end,
  CAST(NULL AS STRING) AS metric,
  CAST(NULL AS FLOAT64) AS value,
  CAST(NULL AS BIGNUMERIC) AS amount
FROM UNNEST(ARRAY<INT64>[])

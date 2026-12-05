-- Table: statement_periods. Inputs: gold.mirror_standardized_facts, gold.mirror_filings. Ticket: STA-710.
-- One row per period of the statements of a company: per CIK, block, and period end.
-- Stub: it reads no table and returns no rows, with the columns and types of the table.
SELECT
  CAST(NULL AS STRING) AS cik,
  CAST(NULL AS STRING) AS block,
  CAST(NULL AS DATE) AS period_end
FROM UNNEST(ARRAY<INT64>[])

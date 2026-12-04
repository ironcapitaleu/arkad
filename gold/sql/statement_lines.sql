-- Table: statement_lines. Inputs: gold.mirror_standardized_facts, gold.mirror_filings, gold.statement_periods. Ticket: STA-710.
-- One row per value of a statement line: per CIK, block, period end, and concept.
-- Stub: it reads no table and returns no rows, with the columns and types of the table.
SELECT
  CAST(NULL AS STRING) AS cik,
  CAST(NULL AS STRING) AS block,
  CAST(NULL AS DATE) AS period_end,
  CAST(NULL AS STRING) AS concept,
  CAST(NULL AS BIGNUMERIC) AS value,
  CAST(NULL AS BOOL) AS derived,
  CAST(NULL AS STRING) AS filing_id,
  CAST(NULL AS DATE) AS filed
FROM UNNEST(ARRAY<INT64>[])

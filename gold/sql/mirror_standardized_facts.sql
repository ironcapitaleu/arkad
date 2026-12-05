-- Table: mirror_standardized_facts. Inputs: silver.standardized_facts. Ticket: STA-713.
-- One row per current standardized fact without dimensions: per CIK, concept, period, and unit.
-- Stub: it reads no table and returns no rows, with the columns and types of the table.
SELECT
  CAST(NULL AS STRING) AS cik,
  CAST(NULL AS STRING) AS concept,
  CAST(NULL AS DATE) AS period_start,
  CAST(NULL AS DATE) AS period_end,
  CAST(NULL AS INT64) AS quarters,
  CAST(NULL AS STRING) AS unit,
  CAST(NULL AS BIGNUMERIC) AS value,
  CAST(NULL AS STRING) AS rule,
  CAST(NULL AS BOOL) AS restated,
  CAST(NULL AS STRING) AS filing_id,
  CAST(NULL AS TIMESTAMP) AS computed_at
FROM UNNEST(ARRAY<INT64>[])

-- Table: split_events. Inputs: gold.mirror_as_is_facts. Ticket: STA-709.
-- One row per stock split of a company: per CIK and filing.
-- Stub: it reads no table and returns no rows, with the columns and types of the table.
SELECT
  CAST(NULL AS STRING) AS cik,
  CAST(NULL AS STRING) AS filing_id,
  CAST(NULL AS DATE) AS filed,
  CAST(NULL AS FLOAT64) AS ratio
FROM UNNEST(ARRAY<INT64>[])

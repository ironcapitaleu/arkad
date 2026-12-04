-- Table: segments. Inputs: gold.mirror_as_is_facts, gold.statement_periods, gold.segment_labels. Ticket: STA-712.
-- One row per segment value of a fiscal year: per CIK, axis, member, and fiscal year end.
-- Stub: it reads no table and returns no rows, with the columns and types of the table.
SELECT
  CAST(NULL AS STRING) AS cik,
  CAST(NULL AS STRING) AS axis,
  CAST(NULL AS STRING) AS member,
  CAST(NULL AS STRING) AS name,
  CAST(NULL AS STRING) AS name_source,
  CAST(NULL AS DATE) AS fiscal_year_end,
  CAST(NULL AS BIGNUMERIC) AS revenue,
  CAST(NULL AS BIGNUMERIC) AS operating_income
FROM UNNEST(ARRAY<INT64>[])

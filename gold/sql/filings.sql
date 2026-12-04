-- Table: filings. Inputs: gold.mirror_filings. Ticket: STA-718.
-- One row per filing of a company.
-- Stub: it reads no table and returns no rows, with the columns and types of the table.
SELECT
  CAST(NULL AS STRING) AS cik,
  CAST(NULL AS STRING) AS accession_number,
  CAST(NULL AS STRING) AS form,
  CAST(NULL AS DATE) AS filed,
  CAST(NULL AS DATE) AS period_of_report,
  CAST(NULL AS INT64) AS fiscal_year,
  CAST(NULL AS STRING) AS fiscal_period
FROM UNNEST(ARRAY<INT64>[])

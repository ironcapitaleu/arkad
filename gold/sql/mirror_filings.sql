-- Table: mirror_filings. Inputs: silver.filings. Ticket: STA-713.
-- One row per 10-K, 10-Q, 10-KT, or 10-QT filing, amendments included: per accession number.
-- Stub: it reads no table and returns no rows, with the columns and types of the table.
SELECT
  CAST(NULL AS STRING) AS filing_id,
  CAST(NULL AS STRING) AS cik,
  CAST(NULL AS STRING) AS accession_number,
  CAST(NULL AS STRING) AS form,
  CAST(NULL AS BOOL) AS is_amendment,
  CAST(NULL AS DATE) AS filed,
  CAST(NULL AS TIMESTAMP) AS accepted,
  CAST(NULL AS DATE) AS period_of_report,
  CAST(NULL AS INT64) AS fiscal_year,
  CAST(NULL AS STRING) AS fiscal_period,
  CAST(NULL AS STRING) AS company_name,
  CAST(NULL AS STRING) AS sic,
  CAST(NULL AS INT64) AS fiscal_year_end_month,
  ARRAY<STRING>[] AS tickers,
  CAST(NULL AS STRING) AS source
FROM UNNEST(ARRAY<INT64>[])

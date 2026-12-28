-- Table: mirror_filings. Inputs: silver.filings. Tickets: STA-713, STA-1187.
-- One row per 10-K, 10-Q, 10-KT, 10-QT, 20-F, or 40-F filing, amendments included: per accession number.
-- The rule of one row per filing is in `gold/DESIGN.md`, "Current Rows".
SELECT
  filing_id,
  LPAD(entity_id, 10, '0') AS cik,
  REGEXP_REPLACE(filing_id, r'^sec:', '') AS accession_number,
  form,
  is_amendment,
  filed,
  accepted,
  period_of_report,
  fiscal_year,
  fiscal_period,
  company_name,
  IF(industry_scheme = 'sic', industry_code, NULL) AS sic,
  fiscal_year_end_month,
  ARRAY(
    SELECT ticker.item.symbol
    FROM UNNEST(tickers) AS ticker WITH OFFSET AS position
    WHERE ticker.item.symbol IS NOT NULL
    ORDER BY position
  ) AS tickers,
  source
FROM `${silver}.filings`
WHERE form IN (
  '10-K', '10-Q', '10-KT', '10-QT', '20-F', '40-F',
  '10-K/A', '10-Q/A', '10-KT/A', '10-QT/A', '20-F/A', '40-F/A'
)
-- The instance document holds the exact period of report, so its row wins over a Notes row. On a tie
-- of `loaded_at`, the latest `unit_key` wins, so each rebuild picks the same row.
QUALIFY ROW_NUMBER() OVER (
  PARTITION BY REGEXP_REPLACE(filing_id, r'^sec:', '')
  ORDER BY IF(source = 'instance', 0, 1), loaded_at DESC, unit_key DESC
) = 1

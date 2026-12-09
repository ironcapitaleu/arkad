-- Table: companies. Inputs: gold.mirror_filings, gold.tickers, gold.mirror_standardized_facts. Ticket: STA-718.
-- One row per company with a 10-K or 10-Q.
-- `mirror_filings` holds only 10-K, 10-Q, 10-KT, 10-QT, and their amendments, so each CIK in it
-- is a company. The latest filing has the latest filing date, then the latest acceptance time,
-- then the highest accession number.
WITH
  latest_filings AS (
    SELECT
      cik,
      ARRAY_AGG(
        company_name IGNORE NULLS
        ORDER BY filed DESC, accepted DESC, accession_number DESC LIMIT 1
      )[SAFE_OFFSET(0)] AS company_name,
      ARRAY_AGG(
        fiscal_year_end_month IGNORE NULLS
        ORDER BY filed DESC, accepted DESC, accession_number DESC LIMIT 1
      )[SAFE_OFFSET(0)] AS fiscal_year_end_month,
      ARRAY_AGG(
        sic IGNORE NULLS
        ORDER BY filed DESC, accepted DESC, accession_number DESC LIMIT 1
      )[SAFE_OFFSET(0)] AS sic,
      MAX(filed) AS latest_filed
    FROM `${gold}.mirror_filings`
    WHERE cik IS NOT NULL
    GROUP BY cik
  ),
  -- The unit of the Revenue value with the latest period end. On a tie, the first unit in
  -- alphabetical order. A company without a Revenue value has the currency USD.
  -- `statement_lines.sql` must pick the unit of the lines by the same rule.
  currencies AS (
    SELECT cik, ARRAY_AGG(unit ORDER BY period_end DESC, unit LIMIT 1)[OFFSET(0)] AS currency
    FROM `${gold}.mirror_standardized_facts`
    WHERE concept = 'Revenue' AND ARRAY_LENGTH(dimensions) = 0 AND value IS NOT NULL
    GROUP BY cik
  )
SELECT
  latest_filings.cik,
  IFNULL(tickers.name, latest_filings.company_name) AS name,
  IFNULL(tickers.tickers, []) AS tickers,
  IFNULL(currencies.currency, 'USD') AS currency,
  latest_filings.fiscal_year_end_month,
  latest_filings.sic,
  latest_filings.latest_filed
FROM latest_filings
LEFT JOIN `${gold}.tickers` AS tickers USING (cik)
LEFT JOIN currencies USING (cik)

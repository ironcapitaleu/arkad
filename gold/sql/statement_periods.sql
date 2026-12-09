-- Table: statement_periods. Inputs: gold.mirror_standardized_facts, gold.mirror_filings. Ticket: STA-710.
-- One row per period of the statements of a company: per CIK, block, and period end.
-- gold/DESIGN.md, "`financials`", defines the period ends of both blocks.
WITH
  revenue AS (
    -- The one-year and one-quarter Revenue values. An instant has no period_start.
    SELECT cik, period_end, quarters
    FROM `${gold}.mirror_standardized_facts`
    WHERE concept = 'Revenue'
      AND ARRAY_LENGTH(dimensions) = 0
      AND quarters IN (1, 4)
      AND period_start IS NOT NULL
      AND value IS NOT NULL
  ),
  annual_reports AS (
    SELECT DISTINCT cik, period_of_report
    FROM `${gold}.mirror_filings`
    WHERE form IN ('10-K', '10-K/A', '10-KT', '10-KT/A')
      AND period_of_report IS NOT NULL
  )
-- An annual period end lies within 7 days of the period of report of an annual report. A period
-- of report from a Notes file is the nearest month end, so it can differ from the exact end of a
-- 52-53 week year by a few days.
SELECT DISTINCT revenue.cik, 'annual' AS block, revenue.period_end
FROM revenue
JOIN annual_reports
  ON annual_reports.cik = revenue.cik
  AND ABS(DATE_DIFF(revenue.period_end, annual_reports.period_of_report, DAY)) <= 7
WHERE revenue.quarters = 4
UNION DISTINCT
SELECT cik, 'quarterly' AS block, period_end
FROM revenue
WHERE quarters = 1

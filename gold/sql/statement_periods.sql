-- Table: statement_periods. Inputs: gold.mirror_standardized_facts, gold.mirror_filings. Ticket: STA-710.
-- One row per period of the statements of a company: per CIK, block, and period end.
-- gold/DESIGN.md, "`financials`", defines the period ends of both blocks.
WITH
  flows AS (
    -- The one-year and one-quarter Revenue and NetIncome values. An instant has no period_start.
    SELECT cik, concept, period_end, quarters
    FROM `${gold}.mirror_standardized_facts`
    WHERE concept IN ('Revenue', 'NetIncome')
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
  ),
  -- An annual period end lies within 7 days of the period of report of an annual report. A period
  -- of report from a Notes file is the nearest month end, so it can differ from the exact end of a
  -- 52-53 week year by a few days.
  candidates AS (
    SELECT DISTINCT flows.cik, 'annual' AS block, flows.concept, flows.period_end
    FROM flows
    JOIN annual_reports
      ON annual_reports.cik = flows.cik
      AND ABS(DATE_DIFF(flows.period_end, annual_reports.period_of_report, DAY)) <= 7
    WHERE flows.quarters = 4
    UNION DISTINCT
    SELECT cik, 'quarterly' AS block, concept, period_end
    FROM flows
    WHERE quarters = 1
  ),
  latest_ends AS (
    SELECT
      *,
      MAX(IF(concept = 'Revenue', period_end, NULL)) OVER company_block AS latest_revenue_end,
      MAX(IF(concept = 'NetIncome', period_end, NULL)) OVER company_block AS latest_net_income_end
    FROM candidates
    WINDOW company_block AS (PARTITION BY cik, block)
  )
-- The Revenue values set the period ends of a block. The NetIncome values add the period ends after
-- the latest Revenue period end if the company has no Revenue in the block, or if its latest
-- NetIncome period end lies more than 400 days after its latest Revenue period end. Four quarters
-- or one year span at most 371 days, and five quarters at least 455. So a gap of five quarters or
-- two years adds periods, and a shorter gap keeps the TTM values of a quarter whose Revenue is late.
SELECT cik, block, period_end
FROM latest_ends
WHERE concept = 'Revenue'
  OR latest_revenue_end IS NULL
  OR (
    period_end > latest_revenue_end
    AND DATE_DIFF(latest_net_income_end, latest_revenue_end, DAY) > 400
  )

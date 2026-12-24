-- Table: statement_periods. Inputs: gold.mirror_standardized_facts, gold.mirror_filings. Tickets: STA-710, STA-998.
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
  neighbors AS (
    -- The latest period end of each concept, and the nearest Revenue period ends on both sides.
    SELECT
      *,
      MAX(IF(concept = 'Revenue', period_end, NULL)) OVER company_block AS latest_revenue_end,
      MAX(IF(concept = 'NetIncome', period_end, NULL)) OVER company_block AS latest_net_income_end,
      MAX(IF(concept = 'Revenue', period_end, NULL)) OVER (
        PARTITION BY cik, block ORDER BY period_end
        RANGE BETWEEN UNBOUNDED PRECEDING AND CURRENT ROW
      ) AS previous_revenue_end,
      MIN(IF(concept = 'Revenue', period_end, NULL)) OVER (
        PARTITION BY cik, block ORDER BY period_end
        RANGE BETWEEN CURRENT ROW AND UNBOUNDED FOLLOWING
      ) AS next_revenue_end
    FROM candidates
    WINDOW company_block AS (PARTITION BY cik, block)
  ),
  gap_ends AS (
    -- The NetIncome period ends in a gap of the Revenue values: between two Revenue period ends, and
    -- at least 75 days from both. The shortest quarter spans 84 days, so a nearer end is no quarter
    -- of its own. If two such ends lie less than 75 days apart, this query does not decide which one is
    -- right, so neither counts.
    SELECT cik, block, period_end
    FROM neighbors
    WHERE concept = 'NetIncome'
      AND DATE_DIFF(period_end, previous_revenue_end, DAY) >= 75
      AND DATE_DIFF(next_revenue_end, period_end, DAY) >= 75
    QUALIFY
      IFNULL(DATE_DIFF(period_end, LAG(period_end) OVER ends, DAY) >= 75, TRUE)
      AND IFNULL(DATE_DIFF(LEAD(period_end) OVER ends, period_end, DAY) >= 75, TRUE)
    WINDOW ends AS (PARTITION BY cik, block ORDER BY period_end)
  )
-- The Revenue values set the period ends of a block, and the NetIncome values add the ends in the gaps.
-- After the latest Revenue period end, the NetIncome values add period ends in two cases. The company
-- has no Revenue in the block, or its latest NetIncome period end lies more than 400 days after its
-- latest Revenue period end. Four quarters or one year span at most 371 days, and five quarters at
-- least 455. So a gap of five quarters or two years adds periods, and a shorter gap keeps the TTM
-- values of a quarter whose Revenue is late.
SELECT cik, block, period_end
FROM neighbors
WHERE concept = 'Revenue'
  OR latest_revenue_end IS NULL
  OR (
    period_end > latest_revenue_end
    AND DATE_DIFF(latest_net_income_end, latest_revenue_end, DAY) > 400
  )
UNION DISTINCT
SELECT cik, block, period_end
FROM gap_ends

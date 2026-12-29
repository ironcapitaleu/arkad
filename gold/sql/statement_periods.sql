-- Table: statement_periods. Inputs: gold.mirror_standardized_facts, gold.mirror_filings. Tickets: STA-710, STA-998, STA-1140, STA-1187, STA-850.
-- One row per period of the statements of a company: per CIK, block, and period end.
-- gold/DESIGN.md, "`financials`", defines the period ends of both blocks.
WITH
  flows AS (
    -- The one-year and one-quarter Revenue and NetIncome values. An instant has no period_start.
    SELECT cik, concept, period_end, quarters, DATE_DIFF(period_end, period_start, DAY) + 1 AS days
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
    WHERE form IN ('10-K', '10-K/A', '10-KT', '10-KT/A', '20-F', '20-F/A', '40-F', '40-F/A')
      AND period_of_report IS NOT NULL
  ),
  -- An annual period end lies within 7 days of the period of report of an annual report. A period
  -- of report from a Notes file is the nearest month end, so it can differ from the exact end of a
  -- 52-53 week year by a few days.
  candidates AS (
    SELECT flows.cik, 'annual' AS block, flows.concept, flows.period_end, MAX(flows.days) AS days
    FROM flows
    JOIN annual_reports
      ON annual_reports.cik = flows.cik
      AND ABS(DATE_DIFF(flows.period_end, annual_reports.period_of_report, DAY)) <= 7
    WHERE flows.quarters = 4
    GROUP BY flows.cik, flows.concept, flows.period_end
    UNION ALL
    SELECT cik, 'quarterly' AS block, concept, period_end, MAX(days) AS days
    FROM flows
    WHERE quarters = 1
    GROUP BY cik, concept, period_end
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
  net_income_ends AS (
    -- The NetIncome period ends at least 75 days from the nearest Revenue period end on each side that has
    -- one. The shortest quarter spans 84 days, so a nearer end is no quarter of its own. If two such ends lie
    -- less than 75 days apart, this query does not decide which one is right, so neither counts.
    -- Before the first or after the latest Revenue period end, the NetIncome must also span 75 days. So the
    -- first weeks of a new company, such as a shell company before a merger, are no quarter.
    SELECT cik, block, period_end
    FROM neighbors
    WHERE concept = 'NetIncome'
      AND (days >= 75 OR (previous_revenue_end IS NOT NULL AND next_revenue_end IS NOT NULL))
      AND IFNULL(DATE_DIFF(period_end, previous_revenue_end, DAY) >= 75, TRUE)
      AND IFNULL(DATE_DIFF(next_revenue_end, period_end, DAY) >= 75, TRUE)
    QUALIFY
      IFNULL(DATE_DIFF(period_end, LAG(period_end) OVER ends, DAY) >= 75, TRUE)
      AND IFNULL(DATE_DIFF(LEAD(period_end) OVER ends, period_end, DAY) >= 75, TRUE)
    WINDOW ends AS (PARTITION BY cik, block ORDER BY period_end)
  ),
  -- The quarter ends that only two year-to-date values of NetIncome give, such as the last quarter of a transition
  -- period. Both values start on the same day, and the later one ends 75 to 100 days after the one that is one quarter
  -- shorter. So the difference covers a full quarter.
  year_to_date_ends AS (
    SELECT DISTINCT later.cik, later.period_end
    FROM `${gold}.mirror_standardized_facts` AS later
    JOIN `${gold}.mirror_standardized_facts` AS earlier
      ON earlier.cik = later.cik
      AND earlier.concept = later.concept
      AND earlier.unit = later.unit
      AND earlier.period_start = later.period_start
      AND earlier.quarters = later.quarters - 1
    WHERE later.concept = 'NetIncome'
      AND earlier.concept = 'NetIncome'
      AND later.quarters BETWEEN 2 AND 4
      AND ARRAY_LENGTH(later.dimensions) = 0
      AND ARRAY_LENGTH(earlier.dimensions) = 0
      AND later.value IS NOT NULL
      AND earlier.value IS NOT NULL
      AND DATE_DIFF(later.period_end, earlier.period_end, DAY) BETWEEN 75 AND 100
  ),
  reported_ends AS (
    -- The Revenue values set the period ends of a block, and the NetIncome values add the ends without Revenue.
    -- In two cases, each NetIncome period end after the latest Revenue period end counts, also one less than 75
    -- days from another. The company has no Revenue in the block, or its latest NetIncome period end lies more
    -- than 400 days after its latest Revenue period end.
    -- `has_revenue` is true if a Revenue value sets the period end.
    SELECT cik, block, period_end, LOGICAL_OR(concept = 'Revenue') AS has_revenue
    FROM (
      SELECT cik, block, period_end, concept
      FROM neighbors
      WHERE concept = 'Revenue'
        OR latest_revenue_end IS NULL
        OR (
          period_end > latest_revenue_end
          AND DATE_DIFF(latest_net_income_end, latest_revenue_end, DAY) > 400
        )
      UNION ALL
      SELECT cik, block, period_end, 'NetIncome' AS concept
      FROM net_income_ends
    )
    GROUP BY cik, block, period_end
  ),
  separate_year_to_date_ends AS (
    -- The ends of `year_to_date_ends` at least 75 days from each quarter end of `reported_ends`. If two such ends lie less
    -- than 75 days apart, neither counts.
    SELECT cik, period_end
    FROM year_to_date_ends AS added
    WHERE NOT EXISTS (
      SELECT 1
      FROM reported_ends
      WHERE reported_ends.cik = added.cik
        AND reported_ends.block = 'quarterly'
        AND ABS(DATE_DIFF(reported_ends.period_end, added.period_end, DAY)) < 75
    )
    QUALIFY
      IFNULL(DATE_DIFF(period_end, LAG(period_end) OVER ends, DAY) >= 75, TRUE)
      AND IFNULL(DATE_DIFF(LEAD(period_end) OVER ends, period_end, DAY) >= 75, TRUE)
    WINDOW ends AS (PARTITION BY cik ORDER BY period_end)
  )
SELECT cik, block, period_end, has_revenue
FROM reported_ends
UNION ALL
-- If an end has a one-quarter value that the other rules drop, the year-to-date values do not add it.
SELECT cik, 'quarterly' AS block, period_end, FALSE AS has_revenue
FROM separate_year_to_date_ends AS added
WHERE NOT EXISTS (
  SELECT 1
  FROM candidates
  WHERE candidates.cik = added.cik
    AND candidates.block = 'quarterly'
    AND candidates.period_end = added.period_end
)

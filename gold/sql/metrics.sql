-- Table: metrics. Inputs: gold.statement_lines, gold.statement_periods, gold.companies, gold.mirror_standardized_facts.
-- Tickets: STA-711, STA-850, STA-877.
-- One row per value of a metric: per CIK, block, period end, and metric.
-- `gold/DESIGN.md`, "financials", defines each metric. A ratio sets `value`, an amount sets
-- `amount`. A metric without a value has no row.
WITH
  period_lines AS (
    SELECT
      period.cik,
      period.block,
      period.period_end,
      MAX(IF(line.concept = 'Revenue', line.value, NULL)) AS revenue,
      MAX(IF(line.concept = 'GrossProfit', line.value, NULL)) AS gross_profit,
      MAX(IF(line.concept = 'OperatingIncome', line.value, NULL)) AS operating_income,
      MAX(IF(line.concept = 'NetIncome', line.value, NULL)) AS net_income,
      MAX(IF(line.concept = 'ResearchDevelopment', line.value, NULL)) AS research_development,
      MAX(IF(line.concept = 'OperatingCashFlow', line.value, NULL)) AS operating_cash_flow,
      MAX(IF(line.concept = 'CapitalExpenditures', line.value, NULL)) AS capital_expenditures,
      MAX(IF(line.concept = 'ShareRepurchases', line.value, NULL)) AS share_repurchases,
      MAX(IF(line.concept = 'DividendsPaid', line.value, NULL)) AS dividends_paid,
      MAX(IF(line.concept = 'CashAndEquivalents', line.value, NULL)) AS cash_and_equivalents,
      MAX(IF(line.concept = 'ShortTermInvestments', line.value, NULL)) AS short_term_investments
    FROM `${gold}.statement_periods` AS period
    LEFT JOIN `${gold}.statement_lines` AS line
      ON line.cik = period.cik
      AND line.block = period.block
      AND line.period_end = period.period_end
    GROUP BY period.cik, period.block, period.period_end
  ),
  -- The days of the period behind each revenue. A quarter that `statement_lines` derives has no fact, so its days run from the
  -- previous period end of the block, as `statement_lines` counts them. If a filing gives the value for two starts, the fact
  -- that `statement_lines` picks counts.
  revenue_periods AS (
    SELECT
      line.cik,
      line.block,
      line.period_end,
      ANY_VALUE(line.value) AS revenue,
      IFNULL(
        ARRAY_AGG(
          DATE_DIFF(fact.period_end, fact.period_start, DAY) + 1 IGNORE NULLS
          ORDER BY fact.computed_at DESC, fact.period_start DESC
          LIMIT 1
        )[SAFE_OFFSET(0)],
        ANY_VALUE(IF(line.derived, line.days_since_previous_end, NULL))
      ) AS days
    FROM (
      SELECT
        period.cik,
        period.block,
        period.period_end,
        revenue_line.value,
        revenue_line.derived,
        revenue_line.filing_id,
        DATE_DIFF(
          period.period_end,
          LAG(period.period_end) OVER (PARTITION BY period.cik, period.block ORDER BY period.period_end),
          DAY
        ) AS days_since_previous_end
      FROM `${gold}.statement_periods` AS period
      LEFT JOIN `${gold}.statement_lines` AS revenue_line
        ON revenue_line.cik = period.cik
        AND revenue_line.block = period.block
        AND revenue_line.period_end = period.period_end
        AND revenue_line.concept = 'Revenue'
    ) AS line
    LEFT JOIN `${gold}.mirror_standardized_facts` AS fact
      ON fact.concept = 'Revenue'
      AND fact.cik = line.cik
      AND fact.period_end = line.period_end
      AND fact.quarters = IF(line.block = 'annual', 4, 1)
      AND fact.filing_id = line.filing_id
      AND fact.value = line.value
      AND ARRAY_LENGTH(fact.dimensions) = 0
    WHERE line.value IS NOT NULL
    GROUP BY line.cik, line.block, line.period_end
  ),
  -- The revenue of the period that ends 355 to 375 days earlier in the same block. If more than
  -- one period ends in that window, the period nearest to 365 days counts, then the later one.
  -- The lengths of the two periods differ by at most 10 days, so a transition period of 11 months has no growth against a year. A year of 53
  -- weeks is 7 days longer than one of 52 weeks. If a length is not known, the query does not compare the lengths.
  prior_revenue AS (
    SELECT
      current_period.cik,
      current_period.block,
      current_period.period_end,
      ARRAY_AGG(
        prior_period.revenue
        ORDER BY
          ABS(DATE_DIFF(current_period.period_end, prior_period.period_end, DAY) - 365),
          prior_period.period_end DESC
        LIMIT 1
      )[OFFSET(0)] AS revenue
    FROM revenue_periods AS current_period
    JOIN revenue_periods AS prior_period
      ON prior_period.cik = current_period.cik
      AND prior_period.block = current_period.block
      AND DATE_DIFF(current_period.period_end, prior_period.period_end, DAY) BETWEEN 355 AND 375
      AND IFNULL(ABS(current_period.days - prior_period.days) <= 10, TRUE)
    GROUP BY current_period.cik, current_period.block, current_period.period_end
  ),
  -- A bank has no gross margin and no operating margin, even if silver holds a value of the line.
  period_amounts AS (
    SELECT
      period_lines.* REPLACE (
        IF(companies.template = 'bank', NULL, period_lines.gross_profit) AS gross_profit,
        IF(companies.template = 'bank', NULL, period_lines.operating_income) AS operating_income
      ),
      period_lines.operating_cash_flow - period_lines.capital_expenditures AS free_cash_flow,
      NULLIF(period_lines.revenue, 0) AS revenue_divisor,
      NULLIF(prior_revenue.revenue, 0) AS prior_revenue_divisor
    FROM period_lines
    LEFT JOIN prior_revenue USING (cik, block, period_end)
    LEFT JOIN `${gold}.companies` AS companies ON companies.cik = period_lines.cik
  ),
  period_metrics AS (
    SELECT
      cik,
      block,
      period_end,
      [
        STRUCT(
          'gross_margin' AS metric,
          CAST(ROUND(gross_profit / revenue_divisor, 6) AS FLOAT64) AS value,
          CAST(NULL AS BIGNUMERIC) AS amount
        ),
        ('operating_margin', CAST(ROUND(operating_income / revenue_divisor, 6) AS FLOAT64), NULL),
        ('net_margin', CAST(ROUND(net_income / revenue_divisor, 6) AS FLOAT64), NULL),
        ('research_development_share', CAST(ROUND(research_development / revenue_divisor, 6) AS FLOAT64), NULL),
        ('free_cash_flow', NULL, free_cash_flow),
        ('free_cash_flow_margin', CAST(ROUND(free_cash_flow / revenue_divisor, 6) AS FLOAT64), NULL),
        (
          'shareholder_returns',
          NULL,
          IF(
            share_repurchases IS NULL AND dividends_paid IS NULL,
            NULL,
            COALESCE(share_repurchases, 0) + COALESCE(dividends_paid, 0)
          )
        ),
        ('cash_and_investments', NULL, cash_and_equivalents + COALESCE(short_term_investments, 0)),
        ('revenue_growth', CAST(ROUND(revenue / prior_revenue_divisor - 1, 6) AS FLOAT64), NULL)
      ] AS metrics
    FROM period_amounts
  )
SELECT
  cik,
  block,
  period_end,
  metric.metric,
  metric.value,
  metric.amount
FROM period_metrics, UNNEST(period_metrics.metrics) AS metric
WHERE metric.value IS NOT NULL OR metric.amount IS NOT NULL

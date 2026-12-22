-- Table: metrics. Inputs: gold.statement_lines, gold.statement_periods, gold.companies. Tickets: STA-711, STA-877.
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
  -- The revenue of the period that ends 355 to 375 days earlier in the same block. If more than
  -- one period ends in that window, the period nearest to 365 days counts, then the later one.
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
    FROM period_lines AS current_period
    JOIN period_lines AS prior_period
      ON prior_period.cik = current_period.cik
      AND prior_period.block = current_period.block
      AND DATE_DIFF(current_period.period_end, prior_period.period_end, DAY) BETWEEN 355 AND 375
    WHERE prior_period.revenue IS NOT NULL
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

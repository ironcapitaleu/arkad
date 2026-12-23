-- Table: screener. Inputs: gold.statement_lines, gold.statement_periods, gold.shares, gold.companies. Tickets: STA-711, STA-877.
-- One row per company of the file `screener.json`.
-- `gold/DESIGN.md`, "screener.json", defines each column. The trailing twelve months (TTM) are
-- the latest four quarters of the quarterly block. If they end at a fiscal year end, the value of the
-- year counts, because a later filing can restate the year and not its quarters.
WITH
  quarter_lines AS (
    SELECT
      period.cik,
      period.period_end,
      MAX(IF(line.concept = 'Revenue', line.value, NULL)) AS revenue,
      MAX(IF(line.concept = 'GrossProfit', line.value, NULL)) AS gross_profit,
      MAX(IF(line.concept = 'OperatingIncome', line.value, NULL)) AS operating_income,
      MAX(IF(line.concept = 'PretaxIncome', line.value, NULL)) AS pretax_income,
      MAX(IF(line.concept = 'NetIncome', line.value, NULL)) AS net_income,
      MAX(IF(line.concept = 'ResearchDevelopment', line.value, NULL)) AS research_development,
      MAX(IF(line.concept = 'OperatingCashFlow', line.value, NULL)) AS operating_cash_flow,
      MAX(IF(line.concept = 'CapitalExpenditures', line.value, NULL)) AS capital_expenditures,
      MAX(IF(line.concept = 'CashAndEquivalents', line.value, NULL)) AS cash_and_equivalents,
      MAX(IF(line.concept = 'ShortTermInvestments', line.value, NULL)) AS short_term_investments,
      MAX(IF(line.concept = 'LongTermDebt', line.value, NULL)) AS long_term_debt,
      MAX(IF(line.concept = 'Equity', line.value, NULL)) AS equity
    FROM `${gold}.statement_periods` AS period
    LEFT JOIN `${gold}.statement_lines` AS line
      ON line.cik = period.cik
      AND line.block = period.block
      AND line.period_end = period.period_end
    WHERE period.block = 'quarterly'
    GROUP BY period.cik, period.period_end
  ),
  -- The values of each fiscal year.
  year_lines AS (
    SELECT
      cik,
      period_end,
      MAX(IF(concept = 'Revenue', value, NULL)) AS year_revenue,
      MAX(IF(concept = 'GrossProfit', value, NULL)) AS year_gross_profit,
      MAX(IF(concept = 'OperatingIncome', value, NULL)) AS year_operating_income,
      MAX(IF(concept = 'PretaxIncome', value, NULL)) AS year_pretax_income,
      MAX(IF(concept = 'NetIncome', value, NULL)) AS year_net_income,
      MAX(IF(concept = 'ResearchDevelopment', value, NULL)) AS year_research_development,
      MAX(IF(concept = 'OperatingCashFlow', value, NULL)) AS year_operating_cash_flow,
      MAX(IF(concept = 'CapitalExpenditures', value, NULL)) AS year_capital_expenditures
    FROM `${gold}.statement_lines`
    WHERE block = 'annual'
    GROUP BY cik, period_end
  ),
  -- The sums over each quarter and the three quarters before it, with the counts that tell
  -- whether all four values exist.
  quarter_windows AS (
    SELECT
      *,
      COUNT(*) OVER four_quarters AS quarter_count,
      DATE_DIFF(period_end, MIN(period_end) OVER four_quarters, DAY) AS span_days,
      COUNT(revenue) OVER four_quarters AS revenue_count,
      SUM(revenue) OVER four_quarters AS revenue_sum,
      COUNT(gross_profit) OVER four_quarters AS gross_profit_count,
      SUM(gross_profit) OVER four_quarters AS gross_profit_sum,
      COUNT(operating_income) OVER four_quarters AS operating_income_count,
      SUM(operating_income) OVER four_quarters AS operating_income_sum,
      COUNT(pretax_income) OVER four_quarters AS pretax_income_count,
      SUM(pretax_income) OVER four_quarters AS pretax_income_sum,
      COUNT(net_income) OVER four_quarters AS net_income_count,
      SUM(net_income) OVER four_quarters AS net_income_sum,
      COUNT(research_development) OVER four_quarters AS research_development_count,
      SUM(research_development) OVER four_quarters AS research_development_sum,
      COUNT(operating_cash_flow) OVER four_quarters AS operating_cash_flow_count,
      SUM(operating_cash_flow) OVER four_quarters AS operating_cash_flow_sum,
      COUNT(capital_expenditures) OVER four_quarters AS capital_expenditures_count,
      SUM(capital_expenditures) OVER four_quarters AS capital_expenditures_sum,
      ROW_NUMBER() OVER (PARTITION BY cik ORDER BY period_end DESC) AS recency
    FROM quarter_lines
    WINDOW four_quarters AS (PARTITION BY cik ORDER BY period_end ROWS BETWEEN 3 PRECEDING AND CURRENT ROW)
  ),
  -- A TTM value needs four quarters whose first and last ends lie 260 to 290 days apart, and a
  -- value in each of them. The value of the fiscal year then replaces the sum, if the year has one.
  quarter_ttm AS (
    SELECT
      cik,
      period_end,
      recency,
      cash_and_equivalents,
      short_term_investments,
      long_term_debt,
      equity,
      IF(four_quarters AND revenue_count = 4, COALESCE(year_revenue, revenue_sum), NULL) AS revenue,
      IF(four_quarters AND gross_profit_count = 4, COALESCE(year_gross_profit, gross_profit_sum), NULL) AS gross_profit,
      IF(four_quarters AND operating_income_count = 4, COALESCE(year_operating_income, operating_income_sum), NULL) AS operating_income,
      IF(four_quarters AND pretax_income_count = 4, COALESCE(year_pretax_income, pretax_income_sum), NULL) AS pretax_income,
      IF(four_quarters AND net_income_count = 4, COALESCE(year_net_income, net_income_sum), NULL) AS net_income,
      IF(four_quarters AND research_development_count = 4, COALESCE(year_research_development, research_development_sum), NULL) AS research_development,
      IF(four_quarters AND operating_cash_flow_count = 4, COALESCE(year_operating_cash_flow, operating_cash_flow_sum), NULL) AS operating_cash_flow,
      IF(four_quarters AND capital_expenditures_count = 4, COALESCE(year_capital_expenditures, capital_expenditures_sum), NULL) AS capital_expenditures
    FROM (
      SELECT *, quarter_count = 4 AND span_days BETWEEN 260 AND 290 AS four_quarters
      FROM quarter_windows
      LEFT JOIN year_lines USING (cik, period_end)
    )
  ),
  latest_quarter AS (
    SELECT * EXCEPT (recency)
    FROM quarter_ttm
    WHERE recency = 1
  ),
  -- The TTM revenue that ends 355 to 375 days before the latest quarter. If more than one quarter
  -- ends in that window, the quarter nearest to 365 days counts, then the later one.
  prior_revenue AS (
    SELECT
      latest.cik,
      ARRAY_AGG(
        prior.revenue
        ORDER BY ABS(DATE_DIFF(latest.period_end, prior.period_end, DAY) - 365), prior.period_end DESC
        LIMIT 1
      )[OFFSET(0)] AS revenue
    FROM latest_quarter AS latest
    JOIN quarter_ttm AS prior
      ON prior.cik = latest.cik
      AND DATE_DIFF(latest.period_end, prior.period_end, DAY) BETWEEN 355 AND 375
    WHERE prior.revenue IS NOT NULL
    GROUP BY latest.cik
  ),
  latest_shares AS (
    SELECT cik, period_end, shares_outstanding
    FROM `${gold}.shares`
    WHERE shares_outstanding IS NOT NULL
    QUALIFY ROW_NUMBER() OVER (PARTITION BY cik ORDER BY period_end DESC) = 1
  ),
  -- The count of shares 320 to 410 days before the latest count, nearest to 365 days, then the
  -- later one.
  prior_shares AS (
    SELECT
      latest.cik,
      ARRAY_AGG(
        prior.shares_outstanding
        ORDER BY ABS(DATE_DIFF(latest.period_end, prior.period_end, DAY) - 365), prior.period_end DESC
        LIMIT 1
      )[OFFSET(0)] AS shares_outstanding
    FROM latest_shares AS latest
    JOIN `${gold}.shares` AS prior
      ON prior.cik = latest.cik
      AND DATE_DIFF(latest.period_end, prior.period_end, DAY) BETWEEN 320 AND 410
    WHERE prior.shares_outstanding IS NOT NULL
    GROUP BY latest.cik
  ),
  company_values AS (
    SELECT
      company.cik,
      latest.period_end AS latest_quarter_end,
      latest.revenue AS revenue_ttm,
      NULLIF(latest.revenue, 0) AS revenue_divisor,
      NULLIF(prior_revenue.revenue, 0) AS prior_revenue_divisor,
      -- A bank has no gross margin and no operating margin, as in `metrics.sql`.
      IF(company.template = 'bank', NULL, latest.gross_profit) AS gross_profit,
      IF(company.template = 'bank', NULL, latest.operating_income) AS operating_income,
      latest.pretax_income,
      latest.net_income,
      latest.research_development,
      latest.operating_cash_flow - latest.capital_expenditures AS free_cash_flow,
      latest.cash_and_equivalents + COALESCE(latest.short_term_investments, 0) AS cash_and_investments,
      latest.long_term_debt,
      latest.equity,
      latest_shares.shares_outstanding,
      NULLIF(prior_shares.shares_outstanding, 0) AS prior_shares_divisor
    FROM `${gold}.companies` AS company
    LEFT JOIN latest_quarter AS latest ON latest.cik = company.cik
    LEFT JOIN prior_revenue ON prior_revenue.cik = company.cik
    -- A share count dated more than 100 days before the latest quarter end stays out. A company that
    -- now counts its shares only per class keeps such an old total in `shares`.
    LEFT JOIN latest_shares
      ON latest_shares.cik = company.cik
      AND (
        latest.period_end IS NULL
        OR DATE_DIFF(latest.period_end, latest_shares.period_end, DAY) <= 100
      )
    LEFT JOIN prior_shares ON prior_shares.cik = company.cik
  )
SELECT
  cik,
  latest_quarter_end,
  revenue_ttm,
  CAST(ROUND(revenue_ttm / prior_revenue_divisor - 1, 6) AS FLOAT64) AS revenue_growth_ttm,
  CAST(ROUND(gross_profit / revenue_divisor, 6) AS FLOAT64) AS gross_margin_ttm,
  CAST(ROUND(operating_income / revenue_divisor, 6) AS FLOAT64) AS operating_margin_ttm,
  net_income AS net_income_ttm,
  CAST(ROUND(net_income / revenue_divisor, 6) AS FLOAT64) AS net_margin_ttm,
  CAST(ROUND(research_development / revenue_divisor, 6) AS FLOAT64) AS research_development_share_ttm,
  free_cash_flow AS free_cash_flow_ttm,
  CAST(ROUND(free_cash_flow / revenue_divisor, 6) AS FLOAT64) AS free_cash_flow_margin_ttm,
  cash_and_investments,
  long_term_debt,
  long_term_debt - cash_and_investments AS net_debt,
  equity,
  shares_outstanding,
  CAST(ROUND(CAST(shares_outstanding AS BIGNUMERIC) / prior_shares_divisor - 1, 6) AS FLOAT64) AS shares_change_1y,
  CAST(ROUND(pretax_income / revenue_divisor, 6) AS FLOAT64) AS pretax_margin_ttm
FROM company_values

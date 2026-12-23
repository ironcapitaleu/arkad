-- Table: screener. Inputs: gold.statement_lines, gold.statement_periods, gold.shares, gold.companies, gold.mirror_standardized_facts. Tickets: STA-711, STA-877.
-- One row per company of the file `screener.json`.
-- `gold/DESIGN.md`, "screener.json", defines each column. The trailing twelve months (TTM) are
-- the latest four quarters of the quarterly block. `gold/DESIGN.md` says which value of a fourth
-- quarter they take.
WITH
  flows AS (
    SELECT facts.cik, facts.concept, facts.period_start, facts.period_end, facts.quarters, facts.value, facts.rule, facts.computed_at,
      -- A narrow part or a line total can be lower than the total that a filing reports.
      IFNULL(SPLIT(facts.rule, '/')[SAFE_OFFSET(1)] IN ('narrow-part', 'total'), FALSE) AS by_weaker_rule
    FROM `${gold}.mirror_standardized_facts` AS facts
    JOIN `${gold}.companies` AS company
      ON company.cik = facts.cik
      AND company.currency = facts.unit
    WHERE ARRAY_LENGTH(facts.dimensions) = 0
      AND facts.quarters IN (1, 3, 4)
      AND facts.value IS NOT NULL
  ),
  -- What the newest year less the newest nine months adds to a fourth quarter that silver derived,
  -- with a period identity or from a closed group of such quarters.
  -- Silver can take the year as originally filed, so the two can differ. If only one of the newest two
  -- values has a weaker rule, they are of two kinds. The difference is then NULL, so the quarter and
  -- the TTM have no value.
  newest_year_differences AS (
    SELECT
      fourth.cik,
      fourth.period_end,
      fourth.concept,
      IF(
        year.by_weaker_rule = nine_months.by_weaker_rule,
        year.value - nine_months.value - fourth.value,
        NULL
      ) AS difference
    FROM flows AS fourth
    JOIN flows AS nine_months
      ON nine_months.cik = fourth.cik
      AND nine_months.concept = fourth.concept
      AND nine_months.quarters = 3
      AND nine_months.period_end = DATE_SUB(fourth.period_start, INTERVAL 1 DAY)
    JOIN flows AS year
      ON year.cik = fourth.cik
      AND year.concept = fourth.concept
      AND year.quarters = 4
      AND year.period_start = nine_months.period_start
      AND year.period_end = fourth.period_end
    WHERE fourth.quarters = 1
      AND (fourth.rule LIKE 'core/period/%' OR fourth.rule LIKE 'core/roll-up/%')
    QUALIFY ROW_NUMBER() OVER (
      PARTITION BY fourth.cik, fourth.period_end, fourth.concept
      ORDER BY fourth.computed_at DESC, fourth.period_start DESC, year.period_start DESC
    ) = 1
  ),
  -- Gold derives a gross profit from the revenue and the cost of the quarter, so it takes the
  -- differences of both.
  gross_profit_differences AS (
    SELECT
      gross.cik,
      gross.period_end,
      'GrossProfit' AS concept,
      IF(revenue_difference.cik IS NULL, 0, revenue_difference.difference)
        - IF(cost_difference.cik IS NULL, 0, cost_difference.difference) AS difference
    FROM `${gold}.statement_lines` AS gross
    JOIN `${gold}.statement_lines` AS revenue
      ON revenue.cik = gross.cik
      AND revenue.block = gross.block
      AND revenue.period_end = gross.period_end
      AND revenue.concept = 'Revenue'
    JOIN `${gold}.statement_lines` AS cost
      ON cost.cik = gross.cik
      AND cost.block = gross.block
      AND cost.period_end = gross.period_end
      AND cost.concept = 'CostOfRevenue'
    LEFT JOIN newest_year_differences AS revenue_difference
      ON revenue_difference.cik = gross.cik
      AND revenue_difference.period_end = gross.period_end
      AND revenue_difference.concept = 'Revenue'
    LEFT JOIN newest_year_differences AS cost_difference
      ON cost_difference.cik = gross.cik
      AND cost_difference.period_end = gross.period_end
      AND cost_difference.concept = 'CostOfRevenue'
    LEFT JOIN newest_year_differences AS own_difference
      ON own_difference.cik = gross.cik
      AND own_difference.period_end = gross.period_end
      AND own_difference.concept = 'GrossProfit'
    WHERE gross.block = 'quarterly'
      AND gross.concept = 'GrossProfit'
      AND gross.derived
      AND gross.value = revenue.value - cost.value
      AND own_difference.cik IS NULL
  ),
  differences AS (
    SELECT cik, period_end, concept, difference FROM newest_year_differences
    UNION ALL
    SELECT cik, period_end, concept, difference FROM gross_profit_differences
  ),
  -- A line without a row in `differences` keeps its value. A NULL difference makes the line NULL.
  quarter_lines AS (
    SELECT
      period.cik,
      period.period_end,
      MAX(IF(line.concept = 'Revenue', line.value + IF(differences.cik IS NULL, 0, differences.difference), NULL)) AS revenue,
      MAX(IF(line.concept = 'GrossProfit', line.value + IF(differences.cik IS NULL, 0, differences.difference), NULL)) AS gross_profit,
      MAX(IF(line.concept = 'OperatingIncome', line.value + IF(differences.cik IS NULL, 0, differences.difference), NULL)) AS operating_income,
      MAX(IF(line.concept = 'PretaxIncome', line.value + IF(differences.cik IS NULL, 0, differences.difference), NULL)) AS pretax_income,
      MAX(IF(line.concept = 'NetIncome', line.value + IF(differences.cik IS NULL, 0, differences.difference), NULL)) AS net_income,
      MAX(IF(line.concept = 'ResearchDevelopment', line.value + IF(differences.cik IS NULL, 0, differences.difference), NULL)) AS research_development,
      MAX(IF(line.concept = 'OperatingCashFlow', line.value + IF(differences.cik IS NULL, 0, differences.difference), NULL)) AS operating_cash_flow,
      MAX(IF(line.concept = 'CapitalExpenditures', line.value + IF(differences.cik IS NULL, 0, differences.difference), NULL)) AS capital_expenditures,
      MAX(IF(line.concept = 'CashAndEquivalents', line.value, NULL)) AS cash_and_equivalents,
      MAX(IF(line.concept = 'ShortTermInvestments', line.value, NULL)) AS short_term_investments,
      MAX(IF(line.concept = 'LongTermDebt', line.value, NULL)) AS long_term_debt,
      MAX(IF(line.concept = 'Equity', line.value, NULL)) AS equity
    FROM `${gold}.statement_periods` AS period
    LEFT JOIN `${gold}.statement_lines` AS line
      ON line.cik = period.cik
      AND line.block = period.block
      AND line.period_end = period.period_end
    LEFT JOIN differences
      ON differences.cik = line.cik
      AND differences.period_end = line.period_end
      AND differences.concept = line.concept
    WHERE period.block = 'quarterly'
    GROUP BY period.cik, period.period_end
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
  -- value in each of them.
  quarter_ttm AS (
    SELECT
      cik,
      period_end,
      recency,
      cash_and_equivalents,
      short_term_investments,
      long_term_debt,
      equity,
      IF(four_quarters AND revenue_count = 4, revenue_sum, NULL) AS revenue,
      IF(four_quarters AND gross_profit_count = 4, gross_profit_sum, NULL) AS gross_profit,
      IF(four_quarters AND operating_income_count = 4, operating_income_sum, NULL) AS operating_income,
      IF(four_quarters AND pretax_income_count = 4, pretax_income_sum, NULL) AS pretax_income,
      IF(four_quarters AND net_income_count = 4, net_income_sum, NULL) AS net_income,
      IF(four_quarters AND research_development_count = 4, research_development_sum, NULL) AS research_development,
      IF(four_quarters AND operating_cash_flow_count = 4, operating_cash_flow_sum, NULL) AS operating_cash_flow,
      IF(four_quarters AND capital_expenditures_count = 4, capital_expenditures_sum, NULL) AS capital_expenditures
    FROM (
      SELECT *, quarter_count = 4 AND span_days BETWEEN 260 AND 290 AS four_quarters
      FROM quarter_windows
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

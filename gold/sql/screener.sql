-- Table: screener. Inputs: gold.statement_lines, gold.statement_periods, gold.shares, gold.companies, gold.filings, gold.mirror_standardized_facts. Tickets: STA-711, STA-877, STA-999, STA-1140, STA-1185, STA-850.
-- One row per company of the file `screener.json`.
-- `gold/DESIGN.md`, "screener.json", defines each column. The trailing twelve months (TTM) are
-- the four quarters up to the latest quarter. They sum the `trailing_value` of each line, which
-- `statement_lines.sql` computes. For a balance, it is the value of the line. The block `trailing` of
-- `statement_lines` gives the TTM value in two cases. The four quarters give no sum, or only year-to-date values give one
-- of their ends. In the second case, the sum counts if `trailing` has no value. For a company of `annual_companies`, the
-- latest fiscal year is the TTM.
WITH
  quarter_lines AS (
    SELECT
      period.cik,
      period.period_end,
      MAX(IF(line.concept = 'Revenue', line.trailing_value, NULL)) AS revenue,
      MAX(IF(line.concept = 'GrossProfit', line.trailing_value, NULL)) AS gross_profit,
      MAX(IF(line.concept = 'OperatingIncome', line.trailing_value, NULL)) AS operating_income,
      MAX(IF(line.concept = 'PretaxIncome', line.trailing_value, NULL)) AS pretax_income,
      MAX(IF(line.concept = 'NetIncome', line.trailing_value, NULL)) AS net_income,
      MAX(IF(line.concept = 'ResearchDevelopment', line.trailing_value, NULL)) AS research_development,
      MAX(IF(line.concept = 'OperatingCashFlow', line.trailing_value, NULL)) AS operating_cash_flow,
      MAX(IF(line.concept = 'CapitalExpenditures', line.trailing_value, NULL)) AS capital_expenditures,
      MAX(IF(line.concept = 'CashAndEquivalents', line.trailing_value, NULL)) AS cash_and_equivalents,
      MAX(IF(line.concept = 'ShortTermInvestments', line.trailing_value, NULL)) AS short_term_investments,
      MAX(IF(line.concept = 'LongTermDebt', line.trailing_value, NULL)) AS long_term_debt,
      MAX(IF(line.concept = 'Equity', line.trailing_value, NULL)) AS equity,
      -- Only the year-to-date values give this quarter end, as `statement_periods.sql` says. An end that a one-quarter
      -- NetIncome sets has a NetIncome line that is no difference of two year-to-date values. A NetIncome in another currency
      -- gives no line, so such an end counts here too.
      NOT IFNULL(ANY_VALUE(period.has_revenue), TRUE)
        AND COUNTIF(
          line.concept = 'NetIncome'
          AND NOT EXISTS (SELECT 1 FROM UNNEST(line.sources) AS source WHERE source.year_to_date_difference)
        ) = 0 AS is_year_to_date_end
    FROM `${gold}.statement_periods` AS period
    LEFT JOIN `${gold}.statement_lines` AS line
      ON line.cik = period.cik
      AND line.block = period.block
      AND line.period_end = period.period_end
    WHERE period.block = 'quarterly'
    GROUP BY period.cik, period.period_end
  ),
  -- The twelve months from the values of a year and of the year to date.
  year_values AS (
    SELECT
      cik,
      period_end,
      MAX(IF(concept = 'Revenue', value, NULL)) AS revenue,
      MAX(IF(concept = 'GrossProfit', value, NULL)) AS gross_profit,
      MAX(IF(concept = 'OperatingIncome', value, NULL)) AS operating_income,
      MAX(IF(concept = 'PretaxIncome', value, NULL)) AS pretax_income,
      MAX(IF(concept = 'NetIncome', value, NULL)) AS net_income,
      MAX(IF(concept = 'ResearchDevelopment', value, NULL)) AS research_development,
      MAX(IF(concept = 'OperatingCashFlow', value, NULL)) AS operating_cash_flow,
      MAX(IF(concept = 'CapitalExpenditures', value, NULL)) AS capital_expenditures
    FROM `${gold}.statement_lines`
    WHERE block = 'trailing'
    GROUP BY cik, period_end
  ),
  -- The sums over each quarter and the three quarters before it, with the counts that tell
  -- whether all four values exist.
  quarter_windows AS (
    SELECT
      *,
      COUNT(*) OVER four_quarters AS quarter_count,
      DATE_DIFF(period_end, MIN(period_end) OVER four_quarters, DAY) AS span_days,
      LOGICAL_OR(is_year_to_date_end) OVER four_quarters AS has_year_to_date_end,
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
      SUM(capital_expenditures) OVER four_quarters AS capital_expenditures_sum
    FROM quarter_lines
    WINDOW four_quarters AS (PARTITION BY cik ORDER BY period_end ROWS BETWEEN 3 PRECEDING AND CURRENT ROW)
  ),
  -- A TTM value needs four quarters whose first and last ends lie 250 to 290 days apart, and a
  -- value in each of them. Three quarters of twelve weeks span 252 days. Without such a sum, the value comes from
  -- `year_values`. If only the year-to-date values give one of the four quarter ends, `year_values` comes first. Filed
  -- quarters can differ from the year to date after a correction, and the filed twelve months hold the correction.
  quarter_ttm AS (
    SELECT
      quarters.cik,
      quarters.period_end,
      quarters.cash_and_equivalents,
      quarters.short_term_investments,
      quarters.long_term_debt,
      quarters.equity,
      COALESCE(
        IF(has_year_to_date_end, year_values.revenue, NULL),
        IF(four_quarters AND revenue_count = 4, revenue_sum, year_values.revenue)
      ) AS revenue,
      COALESCE(
        IF(has_year_to_date_end, year_values.gross_profit, NULL),
        IF(four_quarters AND gross_profit_count = 4, gross_profit_sum, year_values.gross_profit)
      ) AS gross_profit,
      COALESCE(
        IF(has_year_to_date_end, year_values.operating_income, NULL),
        IF(four_quarters AND operating_income_count = 4, operating_income_sum, year_values.operating_income)
      ) AS operating_income,
      COALESCE(
        IF(has_year_to_date_end, year_values.pretax_income, NULL),
        IF(four_quarters AND pretax_income_count = 4, pretax_income_sum, year_values.pretax_income)
      ) AS pretax_income,
      COALESCE(
        IF(has_year_to_date_end, year_values.net_income, NULL),
        IF(four_quarters AND net_income_count = 4, net_income_sum, year_values.net_income)
      ) AS net_income,
      COALESCE(
        IF(has_year_to_date_end, year_values.research_development, NULL),
        IF(four_quarters AND research_development_count = 4, research_development_sum, year_values.research_development)
      ) AS research_development,
      COALESCE(
        IF(has_year_to_date_end, year_values.operating_cash_flow, NULL),
        IF(four_quarters AND operating_cash_flow_count = 4, operating_cash_flow_sum, year_values.operating_cash_flow)
      ) AS operating_cash_flow,
      COALESCE(
        IF(has_year_to_date_end, year_values.capital_expenditures, NULL),
        IF(four_quarters AND capital_expenditures_count = 4, capital_expenditures_sum, year_values.capital_expenditures)
      ) AS capital_expenditures
    FROM (
      SELECT *, quarter_count = 4 AND span_days BETWEEN 250 AND 290 AS four_quarters
      FROM quarter_windows
    ) AS quarters
    LEFT JOIN year_values
      ON year_values.cik = quarters.cik
      AND year_values.period_end = quarters.period_end
  ),
  -- The companies whose latest report gives a fiscal year, and that have no quarter after that year. The reports of a
  -- company with a 20-F or a 40-F give years only. If a company with a 10-K has a quarter that ends with the year, the
  -- quarter counts. If not, the year counts. It also counts if a Revenue value sets the year and none sets that quarter,
  -- because `latest_ends` then picks an earlier quarter. A company whose latest report is a 10-Q, a 10-KT, or a 10-QT is
  -- not one of them, so without quarters its values stay null. The latest report is the one with the latest period, so a
  -- late amendment of an older quarter does not hide the year.
  -- The latest fiscal year must reach the latest period of report of the company. A company that changes to IFRS keeps old
  -- years only, and an old year is no trailing twelve months. A Notes file gives the nearest month end as the
  -- period of report, so the two dates can differ by up to 15 days.
  annual_companies AS (
    SELECT ends.cik, ends.year_end
    FROM (
      SELECT
        cik,
        MAX(IF(block = 'annual', period_end, NULL)) AS year_end,
        MAX(IF(block = 'quarterly', period_end, NULL)) AS quarter_end,
        MAX(IF(block = 'annual' AND has_revenue, period_end, NULL)) AS revenue_year_end,
        MAX(IF(block = 'quarterly' AND has_revenue, period_end, NULL)) AS revenue_quarter_end
      FROM `${gold}.statement_periods`
      GROUP BY cik
    ) AS ends
    JOIN (
      SELECT cik, form, period_of_report
      FROM `${gold}.filings`
      QUALIFY ROW_NUMBER() OVER (
        PARTITION BY cik ORDER BY period_of_report DESC, filed DESC, accession_number DESC
      ) = 1
    ) AS latest_report
      ON latest_report.cik = ends.cik
      AND latest_report.form IN ('10-K', '10-K/A', '20-F', '20-F/A', '40-F', '40-F/A')
      AND ends.year_end >= DATE_SUB(latest_report.period_of_report, INTERVAL 15 DAY)
    WHERE ends.quarter_end IS NULL
      OR ends.quarter_end < ends.year_end
      OR (
        ends.quarter_end = ends.year_end
        AND (
          latest_report.form NOT IN ('10-K', '10-K/A')
          OR (
            ends.revenue_year_end = ends.year_end
            AND ends.revenue_quarter_end < ends.year_end
            AND DATE_DIFF(ends.quarter_end, ends.revenue_quarter_end, DAY) <= 400
          )
        )
      )
  ),
  -- The fiscal years of about twelve months, with their days. A period of eleven months also has four quarters in
  -- silver, so the days decide, by the limits of `filed_years` in `statement_lines.sql`. The days are those of the
  -- fact behind the Revenue, or else behind the NetIncome.
  full_years AS (
    SELECT cik, period_end, days
    FROM (
      SELECT
        line.cik,
        line.period_end,
        ARRAY_AGG(
          DATE_DIFF(fact.period_end, fact.period_start, DAY)
          ORDER BY line.concept = 'Revenue' DESC, fact.computed_at DESC, fact.period_start DESC
          LIMIT 1
        )[OFFSET(0)] AS days
      FROM annual_companies
      JOIN `${gold}.statement_lines` AS line
        ON line.cik = annual_companies.cik
        AND line.block = 'annual'
        AND line.concept IN ('Revenue', 'NetIncome')
      JOIN `${gold}.mirror_standardized_facts` AS fact
        -- The table is clustered by the concept, so this constant filter limits the bytes.
        ON fact.concept IN ('Revenue', 'NetIncome')
        AND fact.cik = line.cik
        AND fact.concept = line.concept
        AND fact.period_end = line.period_end
        AND fact.quarters = 4
        AND fact.filing_id = line.filing_id
        AND fact.value = line.value
        AND ARRAY_LENGTH(fact.dimensions) = 0
      GROUP BY line.cik, line.period_end
    )
    WHERE days BETWEEN 350 AND 380
  ),
  -- The balances of each fiscal year, and the flows of each full one.
  year_ttm AS (
    SELECT
      period.cik,
      period.period_end,
      MAX(IF(line.concept = 'CashAndEquivalents', line.value, NULL)) AS cash_and_equivalents,
      MAX(IF(line.concept = 'ShortTermInvestments', line.value, NULL)) AS short_term_investments,
      MAX(IF(line.concept = 'LongTermDebt', line.value, NULL)) AS long_term_debt,
      MAX(IF(line.concept = 'Equity', line.value, NULL)) AS equity,
      MAX(IF(line.concept = 'Revenue', line.value, NULL)) AS revenue,
      MAX(IF(line.concept = 'GrossProfit', line.value, NULL)) AS gross_profit,
      MAX(IF(line.concept = 'OperatingIncome', line.value, NULL)) AS operating_income,
      MAX(IF(line.concept = 'PretaxIncome', line.value, NULL)) AS pretax_income,
      MAX(IF(line.concept = 'NetIncome', line.value, NULL)) AS net_income,
      MAX(IF(line.concept = 'ResearchDevelopment', line.value, NULL)) AS research_development,
      MAX(IF(line.concept = 'OperatingCashFlow', line.value, NULL)) AS operating_cash_flow,
      MAX(IF(line.concept = 'CapitalExpenditures', line.value, NULL)) AS capital_expenditures,
      MAX(full_years.days) AS year_days
    FROM annual_companies
    JOIN `${gold}.statement_periods` AS period
      ON period.cik = annual_companies.cik
    LEFT JOIN full_years
      ON full_years.cik = period.cik
      AND full_years.period_end = period.period_end
    LEFT JOIN `${gold}.statement_lines` AS line
      ON line.cik = period.cik
      AND line.block = period.block
      AND line.period_end = period.period_end
      AND (
        full_years.cik IS NOT NULL
        OR line.concept IN ('CashAndEquivalents', 'ShortTermInvestments', 'LongTermDebt', 'Equity')
      )
    WHERE period.block = 'annual'
    GROUP BY period.cik, period.period_end
  ),
  period_ttm AS (
    SELECT *, CAST(NULL AS INT64) AS year_days
    FROM quarter_ttm
    WHERE cik NOT IN (SELECT cik FROM annual_companies)
    UNION ALL
    SELECT * FROM year_ttm
  ),
  -- The latest quarter that a Revenue value sets, so a quarter whose Revenue is late does not empty the TTM
  -- values. If no Revenue sets a quarter, or the latest one lies more than 400 days before the latest quarter
  -- of the company, that quarter counts. For a company of `annual_companies`, the latest fiscal year counts.
  latest_ends AS (
    SELECT cik, IF(DATE_DIFF(period_end, revenue_end, DAY) <= 400, revenue_end, period_end) AS period_end
    FROM (
      SELECT cik, MAX(period_end) AS period_end, MAX(IF(has_revenue, period_end, NULL)) AS revenue_end
      FROM `${gold}.statement_periods`
      WHERE block = 'quarterly'
        AND cik NOT IN (SELECT cik FROM annual_companies)
      GROUP BY cik
    )
    UNION ALL
    SELECT cik, year_end FROM annual_companies
  ),
  latest_period AS (
    SELECT period_ttm.*
    FROM period_ttm
    JOIN latest_ends
      ON latest_ends.cik = period_ttm.cik
      AND latest_ends.period_end = period_ttm.period_end
  ),
  -- The TTM revenue that ends 355 to 375 days before the latest period. If more than one period
  -- ends in that window, the one nearest to 365 days counts, then the later one. The lengths of two fiscal years
  -- differ by at most 10 days, as in `metrics.sql`.
  prior_revenue AS (
    SELECT
      latest.cik,
      ARRAY_AGG(
        prior.revenue
        ORDER BY ABS(DATE_DIFF(latest.period_end, prior.period_end, DAY) - 365), prior.period_end DESC
        LIMIT 1
      )[OFFSET(0)] AS revenue
    FROM latest_period AS latest
    JOIN period_ttm AS prior
      ON prior.cik = latest.cik
      AND DATE_DIFF(latest.period_end, prior.period_end, DAY) BETWEEN 355 AND 375
      AND IFNULL(ABS(latest.year_days - prior.year_days) <= 10, TRUE)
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
    LEFT JOIN latest_period AS latest ON latest.cik = company.cik
    LEFT JOIN prior_revenue ON prior_revenue.cik = company.cik
    -- A share count dated more than 100 days before the latest period end stays out. A company that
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

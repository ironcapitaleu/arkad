-- Table: screener. Inputs: gold.statement_lines, gold.statement_periods, gold.shares, gold.companies. Ticket: STA-711.
-- One row per company of the file `screener.json`.
-- Stub: it reads no table and returns no rows, with the columns and types of the table.
SELECT
  CAST(NULL AS STRING) AS cik,
  CAST(NULL AS DATE) AS latest_quarter_end,
  CAST(NULL AS BIGNUMERIC) AS revenue_ttm,
  CAST(NULL AS FLOAT64) AS revenue_growth_ttm,
  CAST(NULL AS FLOAT64) AS gross_margin_ttm,
  CAST(NULL AS FLOAT64) AS operating_margin_ttm,
  CAST(NULL AS BIGNUMERIC) AS net_income_ttm,
  CAST(NULL AS FLOAT64) AS net_margin_ttm,
  CAST(NULL AS FLOAT64) AS research_development_share_ttm,
  CAST(NULL AS BIGNUMERIC) AS free_cash_flow_ttm,
  CAST(NULL AS FLOAT64) AS free_cash_flow_margin_ttm,
  CAST(NULL AS BIGNUMERIC) AS cash_and_investments,
  CAST(NULL AS BIGNUMERIC) AS long_term_debt,
  CAST(NULL AS BIGNUMERIC) AS net_debt,
  CAST(NULL AS BIGNUMERIC) AS equity,
  CAST(NULL AS INT64) AS shares_outstanding,
  CAST(NULL AS FLOAT64) AS shares_change_1y
FROM UNNEST(ARRAY<INT64>[])

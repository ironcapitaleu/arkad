-- Table: companies. Inputs: gold.mirror_filings, gold.tickers, gold.mirror_standardized_facts, gold.mirror_filing_templates. Tickets: STA-718, STA-850, STA-877, STA-1187.
-- One row per company with a 10-K, 10-Q, 10-KT, or 10-QT, or an amendment of one. A company that files
-- only 20-F, 40-F, and their amendments has a row only if it has a `Revenue` or `NetIncome` for one
-- year or one quarter, in its currency. `mirror_filings` holds only these forms and their amendments.
-- The latest filing has the latest filing date, then the latest acceptance time, then the highest
-- accession number.
WITH
  latest_filings AS (
    SELECT
      cik,
      ARRAY_AGG(
        company_name IGNORE NULLS
        ORDER BY filed DESC, accepted DESC, accession_number DESC LIMIT 1
      )[SAFE_OFFSET(0)] AS company_name,
      ARRAY_AGG(
        fiscal_year_end_month IGNORE NULLS
        ORDER BY filed DESC, accepted DESC, accession_number DESC LIMIT 1
      )[SAFE_OFFSET(0)] AS fiscal_year_end_month,
      ARRAY_AGG(
        sic IGNORE NULLS
        ORDER BY filed DESC, accepted DESC, accession_number DESC LIMIT 1
      )[SAFE_OFFSET(0)] AS sic,
      MAX(filed) AS latest_filed,
      LOGICAL_AND(form IN ('20-F', '20-F/A', '40-F', '40-F/A')) AS files_only_foreign_forms
    FROM `${gold}.mirror_filings`
    WHERE cik IS NOT NULL
    GROUP BY cik
  ),
  -- The unit of the Revenue value with the latest period end. On a tie, the unit with the
  -- latest value of Assets counts first, then the first unit in alphabetical order. Without a Revenue value,
  -- the unit with the latest value of Assets counts. On a tie, USD counts first, then the first unit in
  -- alphabetical order. A company without both values has the currency USD.
  -- `statement_lines.sql` must pick the unit of the lines by the same rule.
  currencies AS (
    SELECT
      cik,
      ARRAY_AGG(
        unit
        ORDER BY latest_end DESC, latest_assets_end DESC, latest_end IS NULL AND unit = 'USD' DESC, unit
        LIMIT 1
      )[OFFSET(0)] AS currency
    FROM (
      SELECT
        cik,
        unit,
        MAX(IF(concept = 'Revenue', period_end, NULL)) AS latest_end,
        MAX(IF(concept = 'Assets', period_end, NULL)) AS latest_assets_end
      FROM `${gold}.mirror_standardized_facts`
      WHERE concept IN ('Revenue', 'Assets') AND ARRAY_LENGTH(dimensions) = 0 AND value IS NOT NULL
      GROUP BY cik, unit
    ) AS units
    GROUP BY cik
  ),
  -- The industry template of the latest annual filing that has one, else of the latest quarterly
  -- filing that has one. The latest filing has the latest period of report, and the one filed later
  -- wins a tie. A company without such a filing has no template. `segments.sql` must order the
  -- filings by the same rule.
  templates AS (
    SELECT filings.cik, filing_templates.template, filing_templates.rule
    FROM `${gold}.mirror_filing_templates` AS filing_templates
    JOIN `${gold}.mirror_filings` AS filings USING (filing_id)
    WHERE filing_templates.member IS NULL
    QUALIFY ROW_NUMBER() OVER (
      PARTITION BY filings.cik
      ORDER BY
        filings.form IN ('10-K', '10-K/A', '10-KT', '10-KT/A', '20-F', '20-F/A', '40-F', '40-F/A') DESC,
        filings.period_of_report DESC,
        filings.filed DESC,
        filings.accepted DESC,
        filings.accession_number DESC
    ) = 1
  )
SELECT
  latest_filings.cik,
  IFNULL(tickers.name, latest_filings.company_name) AS name,
  IFNULL(tickers.tickers, []) AS tickers,
  IFNULL(currencies.currency, 'USD') AS currency,
  latest_filings.fiscal_year_end_month,
  latest_filings.sic,
  latest_filings.latest_filed,
  templates.template,
  templates.rule AS template_rule
FROM latest_filings
LEFT JOIN `${gold}.tickers` AS tickers USING (cik)
LEFT JOIN currencies USING (cik)
LEFT JOIN templates USING (cik)
WHERE NOT latest_filings.files_only_foreign_forms
  -- `statement_periods.sql` takes the period ends from these two concepts, and `statement_lines.sql`
  -- shows only values in the currency of the company. Without such a value, the file has no revenue and
  -- no net income.
  OR latest_filings.cik IN (
    SELECT facts.cik
    FROM `${gold}.mirror_standardized_facts` AS facts
    LEFT JOIN currencies USING (cik)
    WHERE facts.concept IN ('Revenue', 'NetIncome')
      AND facts.quarters IN (1, 4)
      AND facts.value IS NOT NULL
      AND ARRAY_LENGTH(facts.dimensions) = 0
      AND facts.unit = IFNULL(currencies.currency, 'USD')
  )

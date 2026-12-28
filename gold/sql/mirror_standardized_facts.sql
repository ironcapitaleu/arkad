-- Table: mirror_standardized_facts. Inputs: silver.standardized_facts_all_units, silver.findings_all_units_of_series. Tickets: STA-713, STA-824, STA-1015, STA-1077, STA-1078, STA-1143, STA-1144.
-- One row per current standardized fact: per CIK, concept, period, unit, and dimensions. A fact with
-- dimensions enters only as a one-year `Revenue` or `OperatingIncome`.
-- The rule of the current row is in `gold/DESIGN.md`, "Current Rows". A fact with the key and the
-- filing of an open `ProductTotal` finding stays out: it sums other product values of that filing.
-- The build procedure sets `current_unit_keys` and `current_paths`, the unit keys and the files of
-- the current units. The two filters let BigQuery skip every other folder and file.
WITH
  -- The open `ProductTotal` findings: the latest series row of each key is not `resolved`.
  product_totals AS (
    SELECT
      LPAD(entity_id, 10, '0') AS cik,
      concepts[SAFE_OFFSET(0)].item AS concept,
      periods[SAFE_OFFSET(0)].item.period_end AS period_end,
      periods[SAFE_OFFSET(0)].item.quarters AS quarters,
      unit,
      TO_JSON_STRING(dimensions) AS dimensions_key,
      filing_id
    FROM `${silver}.findings_all_units_of_series`
    WHERE unit_key IN UNNEST(current_unit_keys)
      AND REGEXP_REPLACE(_FILE_NAME, r'^gs://[^/]+/', '') IN UNNEST(current_paths)
      AND kind = 'ProductTotal'
      AND step = 'series'
    QUALIFY ROW_NUMBER() OVER (
      PARTITION BY entity_id, TO_JSON_STRING(concepts), TO_JSON_STRING(periods), unit,
        TO_JSON_STRING(dimensions), filing_id
      ORDER BY computed_at DESC, loaded_at DESC
    ) = 1
      AND change IS DISTINCT FROM 'resolved'
  ),
  current_facts AS (
SELECT
  cik,
  concept,
  period_start,
  period_end,
  quarters,
  unit,
  dimensions,
  value,
  rule,
  restated,
  filing_id,
  computed_at,
  inputs
FROM (
  SELECT
    LPAD(entity_id, 10, '0') AS cik,
    concept,
    period_start,
    period_end,
    quarters,
    unit,
    dimensions,
    value,
    rule,
    restated,
    inputs[SAFE_OFFSET(0)].item.filing_id AS filing_id,
    computed_at,
    -- The filed facts behind the value, in the order of silver. `line_facts` reads those of a line, and
    -- `segments` those of a value with dimensions. Every other concept has an empty list.
    IF(
      concept IN (
        'OperatingCashFlow', 'CapitalExpenditures', 'Revenue', 'CostOfRevenue', 'GrossProfit',
        'ResearchDevelopment', 'OperatingIncome', 'PretaxIncome', 'NetIncome', 'ShareRepurchases',
        'DividendsPaid', 'CashAndEquivalents', 'ShortTermInvestments', 'Assets', 'Liabilities', 'Equity',
        'LongTermDebt', 'ShareBasedCompensation', 'InterestExpense', 'LongTermDebtIncludingCurrentMaturities',
        'DebtDueInYearOne', 'DebtDueInYearTwo', 'DebtDueInYearThree', 'DebtDueInYearFour', 'DebtDueInYearFive',
        'DebtDueAfterYearFive'
      ),
      ARRAY(
        SELECT AS STRUCT
          input.item.filing_id,
          input.item.concept_name AS element,
          input.item.period_end,
          input.item.quarters,
          input.item.copy_rank
        FROM UNNEST(inputs) AS input WITH OFFSET AS position
        ORDER BY position
      ),
      []
    ) AS inputs,
    change
  FROM `${silver}.standardized_facts_all_units`
  WHERE unit_key IN UNNEST(current_unit_keys)
    AND REGEXP_REPLACE(_FILE_NAME, r'^gs://[^/]+/', '') IN UNNEST(current_paths)
    AND (
      ARRAY_LENGTH(dimensions) = 0
      OR (concept IN ('Revenue', 'OperatingIncome') AND quarters = 4)
    )
    AND (
      scope IS NULL
      OR scope IN (
        'IncludesFinanceLeases', 'CostOfTreasuryShares', 'IncludesUnpaidClaims', 'CanIncludeRestrictedCash',
        'PerShareClass'
      )
    )
    AND period_end >= DATE '2014-01-01'
  QUALIFY ROW_NUMBER() OVER (
    PARTITION BY LPAD(entity_id, 10, '0'), concept, period_start, period_end, unit, TO_JSON_STRING(dimensions)
    ORDER BY computed_at DESC, loaded_at DESC
  ) = 1
)
-- A key whose current row is removed has no value. An older row of the key does not count.
WHERE change IS DISTINCT FROM 'removed'
  )
SELECT current_facts.*
FROM current_facts
WHERE NOT EXISTS (
  SELECT 1
  FROM product_totals
  WHERE product_totals.cik = current_facts.cik
    AND product_totals.concept = current_facts.concept
    AND product_totals.period_end = current_facts.period_end
    AND product_totals.quarters = current_facts.quarters
    AND product_totals.unit = current_facts.unit
    AND product_totals.dimensions_key = TO_JSON_STRING(current_facts.dimensions)
    AND product_totals.filing_id = current_facts.filing_id
)

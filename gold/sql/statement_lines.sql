-- Table: statement_lines. Inputs: gold.mirror_standardized_facts, gold.mirror_filings, gold.statement_periods. Tickets: STA-710, STA-999.
-- One row per value of a statement line: per CIK, block, period end, and concept.
-- gold/DESIGN.md, "`financials`" and "Derived Subtotals", defines the lines and the derived values.
-- `trailing_value` is what a quarter adds to a sum of four quarters. "`screener.json`" of the same file
-- defines it. This query computes it for the screener, because it already reads each fact.
WITH
  currencies AS (
    -- The unit of the Revenue value with the latest period end. If two units share that end, the
    -- first unit in alphabetical order counts. A company without a Revenue value has the currency
    -- USD.
    SELECT cik, ARRAY_AGG(unit ORDER BY period_end DESC, unit LIMIT 1)[OFFSET(0)] AS currency
    FROM `${gold}.mirror_standardized_facts`
    WHERE concept = 'Revenue' AND ARRAY_LENGTH(dimensions) = 0 AND value IS NOT NULL
    GROUP BY cik
  ),
  facts AS (
    -- The values in the currency, and the per-share values in the currency per share.
    SELECT tagged.* EXCEPT (unit, currency)
    FROM (
      SELECT
        facts.cik,
        facts.concept,
        facts.period_start,
        facts.period_end,
        facts.quarters,
        facts.value,
        facts.computed_at,
        facts.filing_id,
        filings.filed,
        IFNULL(facts.rule LIKE 'core/period/%', FALSE) AS by_period_rule,
        IFNULL(facts.rule LIKE 'core/roll-up/%', FALSE) AS by_roll_up_rule,
        -- A narrow part or a line total can be lower than the total that a filing reports.
        IFNULL(SPLIT(facts.rule, '/')[SAFE_OFFSET(1)] IN ('narrow-part', 'total'), FALSE) AS by_weaker_rule,
        facts.concept IN ('EarningsPerShareBasic', 'EarningsPerShareDiluted') AS per_share,
        facts.unit,
        IFNULL(currencies.currency, 'USD') AS currency
      FROM `${gold}.mirror_standardized_facts` AS facts
      LEFT JOIN currencies ON currencies.cik = facts.cik
      LEFT JOIN `${gold}.mirror_filings` AS filings ON filings.filing_id = facts.filing_id
      WHERE ARRAY_LENGTH(facts.dimensions) = 0 AND facts.value IS NOT NULL
    ) AS tagged
    WHERE tagged.unit = IF(tagged.per_share, CONCAT(tagged.currency, '/shares'), tagged.currency)
  ),
  periods AS (
    SELECT cik, block, period_end, IF(block = 'annual', 4, 1) AS quarters
    FROM `${gold}.statement_periods`
  ),
  filed_lines AS (
    -- A flow covers the period of the block. A balance is an instant at the period end. Silver
    -- derives the fourth quarters with a rule `core/period/...`, so such a quarter is derived.
    -- A per-share value does not add over periods, so a derived per-share quarter stays out.
    SELECT
      periods.cik,
      periods.block,
      periods.period_end,
      facts.concept,
      facts.value,
      facts.by_period_rule AS derived,
      facts.filing_id,
      facts.filed
    FROM periods
    JOIN facts
      ON facts.cik = periods.cik
      AND facts.period_end = periods.period_end
      AND (facts.period_start IS NULL OR facts.quarters = periods.quarters)
    WHERE NOT (facts.per_share AND facts.by_period_rule)
    -- If two values of one line differ only in their period start, such as a quarter of 13 and
    -- one of 14 weeks, the latest computed value wins, then the shorter period.
    QUALIFY ROW_NUMBER() OVER (
      PARTITION BY periods.cik, periods.block, periods.period_end, facts.concept
      ORDER BY facts.computed_at DESC, facts.period_start DESC, facts.filing_id DESC
    ) = 1
  ),
  quarter_ends AS (
    SELECT
      cik,
      period_end,
      LAG(period_end) OVER (PARTITION BY cik ORDER BY period_end) AS previous_end
    FROM `${gold}.statement_periods`
    WHERE block = 'quarterly'
  ),
  cumulative AS (
    SELECT cik, concept, period_start, period_end, quarters, value, by_weaker_rule, filing_id, filed
    FROM facts
    WHERE quarters BETWEEN 1 AND 4 AND period_start IS NOT NULL AND NOT per_share
  ),
  year_to_date_lines AS (
    -- A quarter that no filing reports: the year-to-date value that ends at the quarter end,
    -- minus the year-to-date value of the same start that ends at the previous quarter end. The
    -- shortest year-to-date value wins. Both values are filed totals, or both have a weaker rule: the
    -- difference of a total and a part is no quarter. The quarter takes the filing of the value that ends at the
    -- quarter end.
    SELECT
      quarter_ends.cik,
      'quarterly' AS block,
      quarter_ends.period_end,
      later.concept,
      later.value - earlier.value AS value,
      TRUE AS derived,
      later.filing_id,
      later.filed
    FROM quarter_ends
    JOIN cumulative AS later
      ON later.cik = quarter_ends.cik
      AND later.period_end = quarter_ends.period_end
      AND later.quarters BETWEEN 2 AND 4
    JOIN cumulative AS earlier
      ON earlier.cik = later.cik
      AND earlier.concept = later.concept
      AND earlier.period_start = later.period_start
      AND earlier.period_end = quarter_ends.previous_end
      AND earlier.quarters = later.quarters - 1
      AND earlier.by_weaker_rule = later.by_weaker_rule
    LEFT JOIN filed_lines
      ON filed_lines.cik = quarter_ends.cik
      AND filed_lines.block = 'quarterly'
      AND filed_lines.period_end = quarter_ends.period_end
      AND filed_lines.concept = later.concept
    WHERE filed_lines.cik IS NULL
    QUALIFY ROW_NUMBER() OVER (
      PARTITION BY quarter_ends.cik, quarter_ends.period_end, later.concept
      ORDER BY later.quarters, later.period_start DESC
    ) = 1
  ),
  -- What the newest year less the newest nine months adds to a fourth quarter that silver derived,
  -- with a period identity or from a closed group of such quarters.
  -- Silver can take the year as originally filed, so the two can differ. If only one of the newest two
  -- values has a weaker rule, they are of two kinds. The difference is then NULL.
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
    FROM facts AS fourth
    JOIN facts AS nine_months
      ON nine_months.cik = fourth.cik
      AND nine_months.concept = fourth.concept
      AND nine_months.quarters = 3
      AND nine_months.period_end = DATE_SUB(fourth.period_start, INTERVAL 1 DAY)
    JOIN facts AS year
      ON year.cik = fourth.cik
      AND year.concept = fourth.concept
      AND year.quarters = 4
      AND year.period_start = nine_months.period_start
      AND year.period_end = fourth.period_end
    WHERE fourth.quarters = 1
      AND NOT fourth.per_share
      AND (fourth.by_period_rule OR fourth.by_roll_up_rule)
    QUALIFY ROW_NUMBER() OVER (
      PARTITION BY fourth.cik, fourth.period_end, fourth.concept
      ORDER BY fourth.computed_at DESC, fourth.period_start DESC, year.period_start DESC
    ) = 1
  ),
  reported_lines AS (
    -- A quarterly line without a row in `newest_year_differences` keeps its value as the
    -- `trailing_value`. A NULL difference makes it NULL. An annual line has none.
    SELECT
      line.*,
      CASE
        WHEN line.block = 'annual' THEN NULL
        WHEN differences.cik IS NULL THEN line.value
        ELSE line.value + differences.difference
      END AS trailing_value
    FROM (
      SELECT * FROM filed_lines
      UNION ALL
      SELECT * FROM year_to_date_lines
    ) AS line
    LEFT JOIN newest_year_differences AS differences
      ON differences.cik = line.cik
      AND differences.period_end = line.period_end
      AND differences.concept = line.concept
  ),
  gross_profit AS (
    -- GrossProfit is Revenue minus CostOfRevenue where the line has no value. The value takes the
    -- filing of the input with the later filing date.
    SELECT
      revenue.cik,
      revenue.block,
      revenue.period_end,
      'GrossProfit' AS concept,
      revenue.value - cost.value AS value,
      TRUE AS derived,
      source.filing_id,
      source.filed,
      revenue.trailing_value - cost.trailing_value AS trailing_value
    FROM reported_lines AS revenue
    JOIN reported_lines AS cost
      ON cost.cik = revenue.cik
      AND cost.block = revenue.block
      AND cost.period_end = revenue.period_end
      AND cost.concept = 'CostOfRevenue'
    LEFT JOIN reported_lines AS reported
      ON reported.cik = revenue.cik
      AND reported.block = revenue.block
      AND reported.period_end = revenue.period_end
      AND reported.concept = 'GrossProfit'
    CROSS JOIN UNNEST([
      (
        SELECT AS STRUCT input.filing_id, input.filed
        FROM UNNEST([
          STRUCT(revenue.filing_id AS filing_id, revenue.filed AS filed),
          STRUCT(cost.filing_id AS filing_id, cost.filed AS filed)
        ]) AS input
        ORDER BY input.filed DESC, input.filing_id DESC
        LIMIT 1
      )
    ]) AS source
    WHERE revenue.concept = 'Revenue' AND reported.cik IS NULL
  ),
  with_gross_profit AS (
    SELECT * FROM reported_lines
    UNION ALL
    SELECT * FROM gross_profit
  ),
  operating_expenses AS (
    -- OperatingExpenses is GrossProfit minus OperatingIncome where the line has no value.
    -- GrossProfit can be a derived value.
    SELECT
      gross.cik,
      gross.block,
      gross.period_end,
      'OperatingExpenses' AS concept,
      gross.value - income.value AS value,
      TRUE AS derived,
      source.filing_id,
      source.filed,
      gross.trailing_value - income.trailing_value AS trailing_value
    FROM with_gross_profit AS gross
    JOIN with_gross_profit AS income
      ON income.cik = gross.cik
      AND income.block = gross.block
      AND income.period_end = gross.period_end
      AND income.concept = 'OperatingIncome'
    LEFT JOIN with_gross_profit AS reported
      ON reported.cik = gross.cik
      AND reported.block = gross.block
      AND reported.period_end = gross.period_end
      AND reported.concept = 'OperatingExpenses'
    CROSS JOIN UNNEST([
      (
        SELECT AS STRUCT input.filing_id, input.filed
        FROM UNNEST([
          STRUCT(gross.filing_id AS filing_id, gross.filed AS filed),
          STRUCT(income.filing_id AS filing_id, income.filed AS filed)
        ]) AS input
        ORDER BY input.filed DESC, input.filing_id DESC
        LIMIT 1
      )
    ]) AS source
    WHERE gross.concept = 'GrossProfit' AND reported.cik IS NULL
  )
SELECT cik, block, period_end, concept, value, derived, filing_id, filed, trailing_value
FROM with_gross_profit
UNION ALL
SELECT cik, block, period_end, concept, value, derived, filing_id, filed, trailing_value
FROM operating_expenses

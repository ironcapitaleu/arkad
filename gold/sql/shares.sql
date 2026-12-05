-- Table: shares. Inputs: gold.mirror_as_is_facts, gold.mirror_filings, gold.split_events. Ticket: STA-709.
-- One row per count of shares outstanding of a company: per CIK and period end.
-- gold/DESIGN.md, "`shares`", holds the rule. The CTEs from `facts` to `scaled` are the same in
-- `split_events.sql`: a change to one file needs the same change in the other.
WITH
  -- One value per filing, date, and member. A filing can sit in an instance unit and in a Notes
  -- file. The row of the instance unit wins, then the row of the latest unit. An amendment counts
  -- for nothing: it can refile a count from before a later split.
  facts AS (
    SELECT
      fact.cik,
      fact.filing_id,
      fact.filed,
      fact.accepted,
      fact.period_end,
      dimension.item.axis AS axis,
      dimension.item.member AS member,
      fact.value_numeric AS value
    FROM `${gold}.mirror_as_is_facts` AS fact
    LEFT JOIN UNNEST(fact.dimensions) AS dimension
    WHERE fact.concept_name = 'CommonStockSharesOutstanding'
      AND fact.copy_rank = 0
      AND IFNULL(fact.quarters, 0) = 0
      AND ARRAY_LENGTH(fact.dimensions) <= 1
      AND fact.value_numeric IS NOT NULL
      AND NOT EXISTS (
        SELECT 1
        FROM `${gold}.mirror_filings` AS filing
        WHERE filing.filing_id = fact.filing_id
          AND filing.is_amendment
      )
    QUALIFY ROW_NUMBER() OVER (
      PARTITION BY fact.cik, fact.filing_id, fact.period_end, dimension.item.axis, dimension.item.member
      ORDER BY IF(fact.source = 'instance', 0, 1), fact.unit_key DESC
    ) = 1
  ),
  -- If a filing reports both `CommonClassC` and `CapitalClassC` for a date, only `CommonClassC`
  -- counts.
  classes AS (
    SELECT
      *,
      IFNULL(axis = 'ClassOfStock', FALSE)
        AND NOT (
          member = 'CapitalClassC'
          AND LOGICAL_OR(IFNULL(axis = 'ClassOfStock' AND member = 'CommonClassC', FALSE))
            OVER (PARTITION BY cik, filing_id, period_end)
        ) AS is_counted_class
    FROM facts
  ),
  reported AS (
    SELECT
      cik,
      filing_id,
      period_end,
      MAX(filed) AS filed,
      MAX(accepted) AS accepted,
      MAX(IF(axis IS NULL, value, NULL)) AS plain_value,
      SUM(IF(is_counted_class, value, NULL)) AS class_value,
      STRING_AGG(IF(is_counted_class, member, NULL), '+' ORDER BY member) AS class_members,
      MAX(IF(axis = 'EquityComponents' AND member = 'CommonStock', value, NULL)) AS common_stock_value,
      MAX(
        IF(axis = 'EquityComponents' AND member = 'CommonStockIncludingAdditionalPaidInCapital', value, NULL)
      ) AS common_stock_with_capital_value
    FROM classes
    GROUP BY cik, filing_id, period_end
  ),
  -- The total of one filing for one date, and the rule it comes from. Two totals of one rule
  -- have the same `basis`.
  totals AS (
    SELECT
      cik,
      filing_id,
      filed,
      accepted,
      period_end,
      CASE
        WHEN plain_value IS NOT NULL THEN plain_value
        WHEN class_value IS NOT NULL THEN class_value
        ELSE IFNULL(common_stock_value, common_stock_with_capital_value)
      END AS total,
      CASE
        WHEN plain_value IS NOT NULL THEN ''
        WHEN class_value IS NOT NULL THEN CONCAT('ClassOfStock=', class_members)
        WHEN common_stock_value IS NOT NULL THEN 'EquityComponents=CommonStock'
        ELSE 'EquityComponents=CommonStockIncludingAdditionalPaidInCapital'
      END AS basis
    FROM reported
  ),
  -- The total of the latest filing for each date.
  latest AS (
    SELECT cik, period_end, total
    FROM totals
    WHERE total > 0
    QUALIFY ROW_NUMBER() OVER (
      PARTITION BY cik, period_end
      ORDER BY filed DESC, accepted DESC, filing_id DESC
    ) = 1
  ),
  -- The median of the latest totals within 365 days before and after each date.
  medians AS (
    SELECT
      center.cik,
      center.period_end,
      PERCENTILE_CONT(CAST(nearby.total AS FLOAT64), 0.5)
        OVER (PARTITION BY center.cik, center.period_end) AS median
    FROM latest AS center
    JOIN latest AS nearby
      ON nearby.cik = center.cik
      AND ABS(DATE_DIFF(nearby.period_end, center.period_end, DAY)) <= 365
    QUALIFY ROW_NUMBER() OVER (PARTITION BY center.cik, center.period_end) = 1
  ),
  -- The totals at the right scale: less than 500 times smaller or larger than the median.
  scaled AS (
    SELECT totals.*
    FROM totals
    JOIN medians USING (cik, period_end)
    WHERE totals.total > 0
      AND CAST(totals.total AS FLOAT64) / medians.median > 1 / 500
      AND CAST(totals.total AS FLOAT64) / medians.median < 500
  ),
  -- The product of the splits filed after each filing date. EXP and LN run on BIGNUMERIC, so a
  -- product such as 4 times 10 casts to the FLOAT64 40, not 40.000000000000014.
  factors AS (
    SELECT
      filings.cik,
      filings.filed,
      EXP(IFNULL(SUM(LN(CAST(split_events.ratio AS BIGNUMERIC))), 0)) AS factor
    FROM (SELECT DISTINCT cik, filed FROM scaled) AS filings
    LEFT JOIN `${gold}.split_events` AS split_events
      ON split_events.cik = filings.cik
      AND split_events.filed > filings.filed
    GROUP BY filings.cik, filings.filed
  ),
  -- For each date: the total and the filing date of the latest filing, and the first filing date.
  dates AS (
    SELECT
      cik,
      period_end,
      ARRAY_AGG(
        STRUCT(total, filed)
        ORDER BY filed DESC, accepted DESC, filing_id DESC
        LIMIT 1
      )[OFFSET(0)] AS latest,
      MIN(filed) AS first_filed
    FROM scaled
    WHERE period_end >= '2014-01-01'
    GROUP BY cik, period_end
  ),
  adjusted AS (
    SELECT
      dates.cik,
      dates.period_end,
      dates.latest.total * latest_factors.factor AS shares,
      CAST(first_factors.factor AS FLOAT64) AS split_factor
    FROM dates
    JOIN factors AS latest_factors
      ON latest_factors.cik = dates.cik
      AND latest_factors.filed = dates.latest.filed
    JOIN factors AS first_factors
      ON first_factors.cik = dates.cik
      AND first_factors.filed = dates.first_filed
  ),
  neighbors AS (
    SELECT
      *,
      LAG(shares) OVER by_date AS previous_shares,
      LEAD(shares) OVER by_date AS next_shares
    FROM adjusted
    WINDOW by_date AS (PARTITION BY cik ORDER BY period_end)
  )
SELECT
  cik,
  period_end,
  CAST(ROUND(shares) AS INT64) AS shares_outstanding,
  split_factor
FROM neighbors
-- An incomplete total: more than 25% below the value at each neighboring date.
WHERE NOT (
  (previous_shares IS NOT NULL OR next_shares IS NOT NULL)
  AND (previous_shares IS NULL OR shares < previous_shares * 0.75)
  AND (next_shares IS NULL OR shares < next_shares * 0.75)
)

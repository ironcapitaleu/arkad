-- Table: split_events. Inputs: gold.mirror_as_is_facts, gold.mirror_filings. Ticket: STA-709.
-- One row per stock split of a company: per CIK and filing.
-- gold/DESIGN.md, "`shares`", holds the rule. The CTEs from `facts` to `scaled` are the same in
-- `shares.sql`: a change to one file needs the same change in the other.
WITH RECURSIVE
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
  -- Each total with the total of the filing before it for the same date.
  restatements AS (
    SELECT
      cik,
      filing_id,
      filed,
      accepted,
      basis,
      LAG(basis) OVER by_filing AS previous_basis,
      CAST(total AS FLOAT64) / CAST(LAG(total) OVER by_filing AS FLOAT64) AS ratio
    FROM scaled
    WINDOW by_filing AS (PARTITION BY cik, period_end ORDER BY filed, accepted, filing_id)
  ),
  -- A ratio within 0.5% of n, 1/n, 3/2, or 2/3, for n from 2 to 100, as the fraction
  -- `numerator` / `denominator`.
  candidates AS (
    SELECT
      cik,
      filing_id,
      filed,
      accepted,
      CASE
        WHEN ABS(ratio / 1.5 - 1) < 0.005 THEN STRUCT(3 AS numerator, 2 AS denominator)
        WHEN ABS(ratio * 1.5 - 1) < 0.005 THEN STRUCT(2, 3)
        WHEN ROUND(ratio) BETWEEN 2 AND 100 AND ABS(ratio / ROUND(ratio) - 1) < 0.005
          THEN STRUCT(CAST(ROUND(ratio) AS INT64), 1)
        WHEN ROUND(1 / ratio) BETWEEN 2 AND 100 AND ABS(ratio * ROUND(1 / ratio) - 1) < 0.005
          THEN STRUCT(1, CAST(ROUND(1 / ratio) AS INT64))
      END AS split
    FROM restatements
    WHERE basis = previous_basis
  ),
  -- Each filing that shows a split, numbered per company and ratio in the order of filing.
  events AS (
    SELECT
      cik,
      filing_id,
      filed,
      numerator,
      denominator,
      ROW_NUMBER() OVER (
        PARTITION BY cik, numerator, denominator
        ORDER BY filed, accepted, filing_id
      ) AS position
    FROM (
      SELECT DISTINCT cik, filing_id, filed, accepted, split.numerator, split.denominator
      FROM candidates
      WHERE split IS NOT NULL
    )
  ),
  -- For each event, the first later event of the same ratio filed nine or more months later.
  successors AS (
    SELECT
      event.cik,
      event.numerator,
      event.denominator,
      event.position,
      MIN(later.position) AS next_position
    FROM events AS event
    JOIN events AS later
      ON later.cik = event.cik
      AND later.numerator = event.numerator
      AND later.denominator = event.denominator
      AND DATE_DIFF(later.filed, event.filed, MONTH) >= 9
    GROUP BY event.cik, event.numerator, event.denominator, event.position
  ),
  -- The first event of a ratio counts. An event of the same ratio within nine months of the last
  -- counted event shows the same split.
  counted AS (
    SELECT cik, numerator, denominator, position
    FROM events
    WHERE position = 1
    UNION ALL
    SELECT successors.cik, successors.numerator, successors.denominator, successors.next_position
    FROM counted
    JOIN successors USING (cik, numerator, denominator, position)
  )
SELECT
  events.cik,
  events.filing_id,
  events.filed,
  events.numerator / events.denominator AS ratio
FROM counted
JOIN events USING (cik, numerator, denominator, position)

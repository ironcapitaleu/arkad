-- Table: split_events. Inputs: gold.mirror_share_totals, gold.mirror_filings. Tickets: STA-709, STA-772.
-- One row per stock split of a company: per CIK and filing.
-- gold/DESIGN.md, "`shares`", holds the rule. The CTEs from `facts` to `scaled` are the same in
-- `shares.sql`: a change to one file needs the same change in the other.
WITH RECURSIVE
  -- One total per filing and date. A filing can sit in an instance unit and in a Notes file. The
  -- total of the instance unit wins, then the total of the latest unit. A blocked total has no
  -- value. An amendment counts for nothing: it can refile a count from before a later split.
  facts AS (
    SELECT
      share_total.cik,
      share_total.filing_id,
      share_total.filed,
      share_total.accepted,
      share_total.period_end,
      share_total.value AS total,
      share_total.classes,
      -- Two totals of one rule over the same members have the same `basis`, in any order of the
      -- members.
      CONCAT(
        share_total.rule,
        ' ',
        TO_JSON_STRING(
          ARRAY(
            SELECT member.item
            FROM UNNEST(share_total.input_members) AS member
            ORDER BY member.item.axis, member.item.member
          )
        )
      ) AS basis
    FROM `${gold}.mirror_share_totals` AS share_total
    WHERE NOT EXISTS (
      SELECT 1
      FROM `${gold}.mirror_filings` AS filing
      WHERE filing.filing_id = share_total.filing_id
        AND filing.is_amendment
    )
    QUALIFY ROW_NUMBER() OVER (
      PARTITION BY share_total.cik, share_total.filing_id, share_total.period_end
      ORDER BY IF(share_total.source = 'instance', 0, 1), share_total.unit_key DESC
    ) = 1
  ),
  totals AS (
    SELECT *
    FROM facts
    WHERE total IS NOT NULL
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

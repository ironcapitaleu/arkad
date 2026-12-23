-- Table: shares. Inputs: gold.mirror_share_totals, gold.mirror_filings, gold.split_events, gold.mirror_member_labels. Tickets: STA-709, STA-772, STA-848, STA-904, STA-992.
-- One row per count of shares outstanding of a company: per CIK and period end.
-- gold/DESIGN.md, "`shares`", holds the rule. The CTEs from `facts` to `scaled` are the same in
-- `split_events.sql`: a change to one file needs the same change in the other.
WITH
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
      -- members. The version of the rule does not count.
      CONCAT(
        REGEXP_REPLACE(share_total.rule, r'@[0-9]+$', ''),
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
  -- The median of the totals of all filings within 365 days before and after each date. A filing in a
  -- wrong scale can be the latest one for several dates in a row, so the latest totals are not enough.
  medians AS (
    SELECT
      center.cik,
      center.period_end,
      PERCENTILE_CONT(CAST(nearby.total AS FLOAT64), 0.5)
        OVER (PARTITION BY center.cik, center.period_end) AS median
    FROM latest AS center
    JOIN totals AS nearby
      ON nearby.cik = center.cik
      AND nearby.total > 0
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
  -- For each date: the total and the filing date of the latest filing, the same for the latest
  -- filing with a class count, and the first filing date. A filing often repeats the total of an
  -- earlier date without its classes, so the classes can come from an earlier filing.
  dates AS (
    SELECT
      cik,
      period_end,
      ARRAY_AGG(
        STRUCT(total, filed)
        ORDER BY filed DESC, accepted DESC, filing_id DESC
        LIMIT 1
      )[OFFSET(0)] AS latest,
      ARRAY_AGG(
        IF(
          EXISTS (SELECT 1 FROM UNNEST(classes) AS class WHERE class.value IS NOT NULL),
          STRUCT(total, classes, filed),
          NULL
        )
        IGNORE NULLS
        ORDER BY filed DESC, accepted DESC, filing_id DESC
        LIMIT 1
      )[SAFE_OFFSET(0)] AS latest_with_classes,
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
      CAST(first_factors.factor AS FLOAT64) AS split_factor,
      -- The classes count only if the total of their filing, after splits, is within 1% of the
      -- total of the date. A later filing can restate a total by a small amount. A blocked class has
      -- no value and drops out.
      IF(
        ABS(
          dates.latest_with_classes.total * class_factors.factor
            - dates.latest.total * latest_factors.factor
        ) < 0.01 * dates.latest.total * latest_factors.factor,
        ARRAY(
          SELECT AS STRUCT class.axis, class.member, class.value * class_factors.factor AS shares
          FROM UNNEST(dates.latest_with_classes.classes) AS class
          WHERE class.value IS NOT NULL
        ),
        []
      ) AS classes
    FROM dates
    JOIN factors AS latest_factors
      ON latest_factors.cik = dates.cik
      AND latest_factors.filed = dates.latest.filed
    LEFT JOIN factors AS class_factors
      ON class_factors.cik = dates.cik
      AND class_factors.filed = dates.latest_with_classes.filed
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
  ),
  -- An incomplete total: more than 25% below the value at each neighboring date.
  complete AS (
    SELECT *
    FROM neighbors
    WHERE NOT (
      (previous_shares IS NOT NULL OR next_shares IS NOT NULL)
      AND (previous_shares IS NULL OR shares < previous_shares * 0.75)
      AND (next_shares IS NULL OR shares < next_shares * 0.75)
    )
  ),
  -- One class per member and date. A member on two axes keeps the axis that sorts first.
  class_counts AS (
    SELECT complete.cik, complete.period_end, class.member, class.shares
    FROM complete, UNNEST(complete.classes) AS class
    QUALIFY ROW_NUMBER() OVER (
      PARTITION BY complete.cik, complete.period_end, class.member
      ORDER BY class.axis
    ) = 1
  ),
  -- The label of each class: the label of the latest filing that reports the class and gives the
  -- member a label. In that filing, `terseLabel` wins over `label`. A final ` [Member]` or
  -- ` [Domain]` is dropped.
  filed_labels AS (
    SELECT cik, member, label
    FROM (
      SELECT
        scaled.cik,
        class.member,
        scaled.filed,
        scaled.accepted,
        scaled.filing_id,
        labels.role,
        NULLIF(TRIM(REGEXP_REPLACE(labels.label, r'\s*\[(Member|Domain)\]$', '')), '') AS label
      FROM scaled, UNNEST(scaled.classes) AS class
      JOIN `${gold}.mirror_member_labels` AS labels
        ON labels.filing_id = scaled.filing_id
        AND labels.member = class.member
    )
    WHERE label IS NOT NULL
    QUALIFY ROW_NUMBER() OVER (
      PARTITION BY cik, member
      ORDER BY filed DESC, accepted DESC, filing_id DESC, role = 'terseLabel' DESC
    ) = 1
  ),
  -- The name of each class: its filed label, else the words of the member. A space goes before an
  -- uppercase letter that follows a lowercase letter, and before a word that follows a capital, so
  -- `SeriesAPreferred` gives `Series A Preferred`. The segment rule needs two capitals there, but a
  -- class member often names a one-letter class.
  named_classes AS (
    SELECT
      class_counts.cik,
      class_counts.period_end,
      ARRAY_AGG(
        STRUCT(
          class_counts.member,
          COALESCE(
            filed_labels.label,
            REGEXP_REPLACE(
              REGEXP_REPLACE(
                REGEXP_REPLACE(
                  class_counts.member,
                  r'([a-z])([A-Z])',
                  r'\1 \2'
                ),
                r'([A-Z])([A-Z][a-z])',
                r'\1 \2'
              ),
              r'([A-Za-z])([0-9])',
              r'\1 \2'
            )
          ) AS name,
          CAST(ROUND(class_counts.shares) AS INT64) AS shares
        )
        ORDER BY class_counts.member
      ) AS classes
    FROM class_counts
    LEFT JOIN filed_labels USING (cik, member)
    GROUP BY class_counts.cik, class_counts.period_end
  )
SELECT
  complete.cik,
  complete.period_end,
  CAST(ROUND(complete.shares) AS INT64) AS shares_outstanding,
  complete.split_factor,
  IFNULL(named_classes.classes, []) AS classes
FROM complete
LEFT JOIN named_classes USING (cik, period_end)

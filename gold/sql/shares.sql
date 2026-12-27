-- Table: shares. Inputs: gold.mirror_share_totals, gold.mirror_average_shares, gold.mirror_filings, gold.mirror_standardized_facts, gold.statement_periods, gold.split_events, gold.mirror_member_labels. Tickets: STA-709, STA-772, STA-848, STA-904, STA-970, STA-972, STA-992, STA-1145.
-- One row per count of shares outstanding of a company: per CIK and balance sheet date.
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
      share_total.rule,
      share_total.element,
      share_total.input_members,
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
  -- The dates with a total above zero.
  total_dates AS (
    SELECT DISTINCT cik, period_end
    FROM totals
    WHERE total > 0
  ),
  -- The median of the totals of all filings within 365 days before and after each date. A filing in a
  -- wrong scale can be the latest one for several dates in a row, so the latest totals are not enough.
  medians AS (
    SELECT
      center.cik,
      center.period_end,
      PERCENTILE_CONT(CAST(nearby.total AS FLOAT64), 0.5)
        OVER (PARTITION BY center.cik, center.period_end) AS median
    FROM total_dates AS center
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
  -- For each date: the total and the filing date of the latest filing, the same for the latest
  -- filing with a class count, and the same for the first filing. A filing often repeats the total of an
  -- earlier date without its classes, so the classes can come from an earlier filing.
  dates AS (
    SELECT
      cik,
      period_end,
      ARRAY_AGG(
        STRUCT(total, filed, filing_id, rule, element, input_members)
        ORDER BY filed DESC, accepted DESC, filing_id DESC
        LIMIT 1
      )[OFFSET(0)] AS latest,
      ARRAY_AGG(
        IF(
          EXISTS (SELECT 1 FROM UNNEST(classes) AS class WHERE class.value IS NOT NULL),
          STRUCT(total, classes, filed, filing_id),
          NULL
        )
        IGNORE NULLS
        ORDER BY filed DESC, accepted DESC, filing_id DESC
        LIMIT 1
      )[SAFE_OFFSET(0)] AS latest_with_classes,
      ARRAY_AGG(
        STRUCT(total, filed)
        ORDER BY filed, accepted, filing_id
        LIMIT 1
      )[OFFSET(0)] AS first,
      ARRAY_AGG(STRUCT(total, filed, accepted, filing_id)) AS filed_totals
    FROM scaled
    WHERE period_end >= '2014-01-01'
    GROUP BY cik, period_end
  ),
  -- The newest total of the filing of each split. One filing can show two splits. A count holds both or
  -- none, so their product counts. A product of 1 changes no count.
  splits AS (
    SELECT
      split.cik,
      split.filing_id,
      split.filed,
      split.ratio,
      scaled.period_end,
      scaled.total
    FROM (
      SELECT
        cik,
        filing_id,
        filed,
        CAST(EXP(SUM(LN(CAST(event.ratio AS BIGNUMERIC)))) AS FLOAT64) AS ratio
      FROM `${gold}.split_events` AS event
      GROUP BY cik, filing_id, filed
      HAVING ABS(SUM(LN(event.ratio))) > 0.001
    ) AS split
    LEFT JOIN scaled USING (cik, filing_id)
    QUALIFY ROW_NUMBER() OVER (
      PARTITION BY split.cik, split.filing_id
      ORDER BY scaled.period_end DESC
    ) = 1
  ),
  -- For each split, the last date whose average shares are restated by the ratio, and the last one
  -- whose average shares are repeated. The average of the shortest period that ends at a date counts.
  average_steps AS (
    SELECT
      cik,
      filing_id,
      MAX(IF(ABS(step - 1) < 0.2, period_end, NULL)) AS last_restated,
      MAX(IF(ABS(step) < 0.2, period_end, NULL)) AS last_repeated
    FROM (
      SELECT
        splits.cik,
        splits.filing_id,
        averages.period_end,
        LN(
          ARRAY_AGG(
            IF(averages.filed >= splits.filed, averages.shares, NULL)
            IGNORE NULLS
            ORDER BY averages.filed, averages.accepted, averages.filing_id
            LIMIT 1
          )[SAFE_OFFSET(0)]
          / ARRAY_AGG(
            IF(averages.filed < splits.filed, averages.shares, NULL)
            IGNORE NULLS
            ORDER BY averages.filed DESC, averages.accepted DESC, averages.filing_id DESC
            LIMIT 1
          )[SAFE_OFFSET(0)]
        ) / LN(splits.ratio) AS step
      FROM splits
      JOIN (
        SELECT
          average.cik,
          average.period_end,
          average.filing_id,
          average.filed,
          average.accepted,
          CAST(average.shares AS FLOAT64) AS shares
        FROM `${gold}.mirror_average_shares` AS average
        WHERE average.shares > 0
          AND NOT EXISTS (
            SELECT 1
            FROM `${gold}.mirror_filings` AS filing
            WHERE filing.filing_id = average.filing_id
              AND filing.is_amendment
          )
        QUALIFY ROW_NUMBER() OVER (
          PARTITION BY average.cik, average.filing_id, average.period_end
          ORDER BY
            average.period_start DESC,
            IF(average.source = 'instance', 0, 1),
            average.unit_key DESC
        ) = 1
      ) AS averages
        ON averages.cik = splits.cik
        AND averages.period_end <= splits.period_end
      GROUP BY splits.cik, splits.filing_id, splits.ratio, averages.period_end
    )
    GROUP BY cik, filing_id
  ),
  -- The dates before the newest date of the filing of a split. `step` is the change to the total of
  -- the next date, as a part of the split on a log scale: 1 is the full split, 0 is no change.
  -- `old_step` starts at the last total from before the split instead of the latest total.
  steps AS (
    SELECT
      cik,
      filing_id,
      filed,
      period_end,
      latest_filed,
      ABS(LN(next_total / total) / LN(ratio)) AS step,
      ABS(LN(next_total / old_total) / LN(ratio)) AS old_step
    FROM (
      SELECT
        splits.cik,
        splits.filing_id,
        splits.ratio,
        splits.filed,
        dates.period_end,
        dates.latest.filed AS latest_filed,
        CAST(dates.latest.total AS FLOAT64) AS total,
        CAST(
          (
            SELECT total
            FROM UNNEST(dates.filed_totals)
            WHERE filed < splits.filed
            ORDER BY filed DESC, accepted DESC, filing_id DESC
            LIMIT 1
          ) AS FLOAT64
        ) AS old_total,
        CAST(
          IFNULL(
            LEAD(dates.latest.total) OVER (
              PARTITION BY splits.cik, splits.filing_id
              ORDER BY dates.period_end
            ),
            splits.total
          ) AS FLOAT64
        ) AS next_total
      FROM splits
      JOIN dates
        ON dates.cik = splits.cik
        AND dates.period_end < splits.period_end
    )
  ),
  -- The last step of 0.25 or more before the filing of a split. If that filing or a later one
  -- restates the total of the date, and the next total follows the one from before the split, the
  -- next total is from before the split too.
  last_steps AS (
    SELECT
      cik,
      filing_id,
      MAX(period_end) AS period_end,
      MAX_BY(latest_filed >= filed AND IFNULL(old_step < 0.25, FALSE), period_end) AS is_restated
    FROM steps
    WHERE step >= 0.25
    GROUP BY cik, filing_id
  ),
  -- The dates after that last step. Their totals from before the split lead to the total of the split
  -- without a change, so they hold the split already. The average shares of these dates decide first:
  -- if one is restated by the ratio, no date holds the split. If one is repeated, a restated total at
  -- the last step does not count.
  held_splits AS (
    SELECT cik, filing_id, period_end
    FROM (
      SELECT
        steps.cik,
        steps.filing_id,
        steps.period_end,
        IFNULL(last_steps.is_restated, FALSE) AS is_restated,
        average_steps.last_restated,
        average_steps.last_repeated,
        MIN(steps.period_end) OVER (PARTITION BY steps.cik, steps.filing_id) AS first_date
      FROM steps
      LEFT JOIN last_steps USING (cik, filing_id)
      LEFT JOIN average_steps USING (cik, filing_id)
      WHERE steps.period_end > IFNULL(last_steps.period_end, '0001-01-01')
        AND steps.old_step < 0.25
    )
    WHERE IFNULL(last_restated < first_date, TRUE)
      AND (NOT is_restated OR IFNULL(last_repeated >= first_date, FALSE))
  ),
  -- The latest totals from before a split that a filing since the split repeats. A filing before the
  -- split has the same total, or a filing since the split has the total after the split.
  repeated_totals AS (
    SELECT DISTINCT dates.cik, splits.filing_id, dates.period_end
    FROM dates
    CROSS JOIN UNNEST(dates.filed_totals) AS earlier
    JOIN splits
      ON splits.cik = dates.cik
      AND splits.filed <= dates.latest.filed
    WHERE earlier.filed < dates.latest.filed
      AND IF(
        earlier.filed < splits.filed,
        earlier.total = dates.latest.total,
        ABS(LN(CAST(earlier.total / dates.latest.total AS FLOAT64)) / LN(splits.ratio) - 1) < 0.05
      )
  ),
  -- The splits that each count of a date does not hold yet, as a product. EXP and LN run on
  -- BIGNUMERIC, so a product such as 4 times 10 casts to the FLOAT64 40, not 40.000000000000014.
  factors AS (
    SELECT
      cik,
      period_end,
      EXP(IFNULL(SUM(IF(filed > latest_filed, log_ratio, 0)), 0)) AS latest,
      EXP(IFNULL(SUM(IF(filed > latest_filed OR is_repeated, log_ratio, 0)), 0)) AS repeated,
      EXP(IFNULL(SUM(IF(filed > class_filed, log_ratio, 0)), 0)) AS class,
      EXP(IFNULL(SUM(IF(filed > first_filed, log_ratio, 0)), 0)) AS first
    FROM (
      SELECT
        dates.cik,
        dates.period_end,
        dates.latest.filed AS latest_filed,
        dates.latest_with_classes.filed AS class_filed,
        dates.first.filed AS first_filed,
        splits.filed,
        repeated_totals.cik IS NOT NULL AS is_repeated,
        IF(held_splits.cik IS NULL, LN(CAST(splits.ratio AS BIGNUMERIC)), 0) AS log_ratio
      FROM dates
      LEFT JOIN splits USING (cik)
      LEFT JOIN held_splits
        ON held_splits.cik = dates.cik
        AND held_splits.filing_id = splits.filing_id
        AND held_splits.period_end = dates.period_end
      LEFT JOIN repeated_totals
        ON repeated_totals.cik = dates.cik
        AND repeated_totals.filing_id = splits.filing_id
        AND repeated_totals.period_end = dates.period_end
    )
    GROUP BY cik, period_end
  ),
  -- A repeated total takes its splits only if its value then lies closer, on a log scale, to the last
  -- value before it that repeats no total. Else the split can be a false one.
  date_factors AS (
    SELECT
      cik,
      period_end,
      IF(
        ABS(LN(CAST(total * repeated / previous AS FLOAT64)))
          < ABS(LN(CAST(total * latest / previous AS FLOAT64))),
        repeated,
        latest
      ) AS latest,
      class,
      first
    FROM (
      SELECT
        factors.*,
        dates.latest.total AS total,
        LAST_VALUE(
          IF(factors.repeated = factors.latest, dates.latest.total * factors.latest, NULL)
          IGNORE NULLS
        ) OVER (
          PARTITION BY dates.cik
          ORDER BY dates.period_end
          ROWS BETWEEN UNBOUNDED PRECEDING AND 1 PRECEDING
        ) AS previous
      FROM factors
      JOIN dates USING (cik, period_end)
    )
  ),
  -- The dates with a balance sheet, the ends of the statement periods, and the ends of the reports.
  -- The same day of each earlier year counts too: a report can give the counts of older year ends
  -- without their balance sheets. The last day of a month stays the last day. A period of report from a
  -- Notes file is the nearest month end, so it can differ from the balance sheet date by a few days.
  balance_sheet_dates AS (
    SELECT DISTINCT
      cik,
      IF(
        period_end = LAST_DAY(period_end),
        LAST_DAY(DATE_SUB(period_end, INTERVAL years YEAR)),
        DATE_SUB(period_end, INTERVAL years YEAR)
      ) AS period_end
    FROM (
      SELECT cik, period_end
      FROM `${gold}.mirror_standardized_facts`
      WHERE concept IN ('Assets', 'LiabilitiesAndEquity')
      UNION DISTINCT
      SELECT cik, period_end
      FROM `${gold}.statement_periods`
      UNION DISTINCT
      SELECT cik, period_of_report
      FROM `${gold}.mirror_filings`
      WHERE period_of_report IS NOT NULL
    )
    CROSS JOIN UNNEST(GENERATE_ARRAY(0, EXTRACT(YEAR FROM period_end) - 2014)) AS years
  ),
  -- The counts on the basis of the latest split. A count from a note, such as the count on the day of a
  -- split, has a date of its own. It helps to find the basis of the other counts, but it drops out here.
  adjusted AS (
    SELECT
      cik,
      period_end,
      latest.total * latest_factor AS shares,
      -- The filed fact that the count copies, and the splits that the fact does not hold yet.
      IF(
        latest.element IS NULL,
        NULL,
        STRUCT(
          latest.filing_id,
          latest.rule,
          latest.element,
          latest.total AS value,
          CAST(latest_factor AS FLOAT64) AS later_splits,
          latest.input_members AS dimensions
        )
      ) AS fact,
      CAST(first_factor AS FLOAT64) AS split_factor,
      -- The classes count only if the total of their filing, after splits, is within 1% of the
      -- total of the date. A later filing can restate a total by a small amount. A blocked class has
      -- no value and drops out.
      IF(
        ABS(latest_with_classes.total * class_factor - latest.total * latest_factor)
          < 0.01 * latest.total * latest_factor,
        ARRAY(
          SELECT AS STRUCT
            class.axis,
            class.member,
            class.value * class_factor AS shares,
            IF(
              class.element IS NULL,
              NULL,
              STRUCT(
                latest_with_classes.filing_id,
                class.axis,
                class.element,
                class.value,
                CAST(class_factor AS FLOAT64) AS later_splits
              )
            ) AS fact
          FROM UNNEST(latest_with_classes.classes) AS class
          WHERE class.value IS NOT NULL
        ),
        []
      ) AS classes
    FROM (
      SELECT
        dates.*,
        date_factors.latest AS latest_factor,
        -- A filing with the total of the latest filing counts on the same basis.
        IF(dates.first.total = dates.latest.total, date_factors.latest, date_factors.first)
          AS first_factor,
        IF(
          dates.latest_with_classes.total = dates.latest.total,
          date_factors.latest,
          date_factors.class
        ) AS class_factor
      FROM dates
      JOIN date_factors USING (cik, period_end)
      JOIN balance_sheet_dates USING (cik, period_end)
    )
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
    SELECT complete.cik, complete.period_end, class.member, class.shares, class.fact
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
          CAST(ROUND(class_counts.shares) AS INT64) AS shares,
          class_counts.fact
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
  IFNULL(named_classes.classes, []) AS classes,
  complete.fact
FROM complete
LEFT JOIN named_classes USING (cik, period_end)

-- Table: split_events. Inputs: gold.mirror_share_totals, gold.mirror_share_counts, gold.mirror_average_shares, gold.mirror_filings. Tickets: STA-709, STA-772, STA-904, STA-912, STA-979, STA-992, STA-1000, STA-1011, STA-973, STA-1145.
-- One row per stock split of a company: per CIK and filing.
-- gold/DESIGN.md, "`shares`" and "`share_counts`", holds the rules. The CTEs from `facts` to `scaled` are the same in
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
  -- The classes of each filing and date, from one silver unit, picked as in `facts`. The member names
  -- the class. A member on two axes keeps the axis that sorts first. A count of zero does not count.
  class_facts AS (
    SELECT
      class.cik,
      class.filing_id,
      class.filed,
      class.accepted,
      class.period_end,
      class.member,
      class.value
    FROM `${gold}.mirror_share_counts` AS class
    WHERE class.concept = 'SharesOutstanding'
      AND class.place = 'class'
      AND NOT EXISTS (
        SELECT 1
        FROM `${gold}.mirror_filings` AS filing
        WHERE filing.filing_id = class.filing_id
          AND filing.is_amendment
      )
    QUALIFY RANK() OVER (
        PARTITION BY class.cik, class.filing_id, class.period_end
        ORDER BY IF(class.source = 'instance', 0, 1), class.unit_key DESC
      ) = 1
      AND ROW_NUMBER() OVER (
        PARTITION BY
          class.cik, class.filing_id, class.period_end, class.source, class.unit_key, class.member
        ORDER BY class.axis
      ) = 1
  ),
  -- The dates of each class with a count above zero.
  class_dates AS (
    SELECT DISTINCT cik, member, period_end
    FROM class_facts
    WHERE value > 0
  ),
  -- The median of each class, by the rule of `medians`.
  class_medians AS (
    SELECT
      center.cik,
      center.member,
      center.period_end,
      PERCENTILE_CONT(CAST(nearby.value AS FLOAT64), 0.5)
        OVER (PARTITION BY center.cik, center.member, center.period_end) AS median
    FROM class_dates AS center
    JOIN class_facts AS nearby
      ON nearby.cik = center.cik
      AND nearby.member = center.member
      AND nearby.value > 0
      AND ABS(DATE_DIFF(nearby.period_end, center.period_end, DAY)) <= 365
    QUALIFY ROW_NUMBER() OVER (PARTITION BY center.cik, center.member, center.period_end) = 1
  ),
  -- The filings with classes to compare: at least one class above zero, and no class that is blocked
  -- or at a wrong scale.
  class_lists AS (
    SELECT
      class_facts.cik,
      class_facts.period_end,
      class_facts.filing_id,
      class_facts.filed,
      class_facts.accepted,
      ARRAY_AGG(
        IF(class_facts.value > 0, STRUCT(class_facts.member, class_facts.value), NULL)
        IGNORE NULLS
        ORDER BY class_facts.member
      ) AS classes
    FROM class_facts
    LEFT JOIN class_medians USING (cik, member, period_end)
    GROUP BY
      class_facts.cik, class_facts.period_end, class_facts.filing_id, class_facts.filed,
      class_facts.accepted
    HAVING COUNTIF(class_facts.value > 0) > 0
      AND COUNTIF(class_facts.value IS NULL) = 0
      AND COUNTIF(
        class_facts.value > 0
        AND NOT (
          CAST(class_facts.value AS FLOAT64) / class_medians.median > 1 / 500
          AND CAST(class_facts.value AS FLOAT64) / class_medians.median < 500
        )
      ) = 0
  ),
  -- Each filing with a total or with classes to compare, numbered per date in the order of filing. A
  -- filing with both takes the times of its total: the classes can come from another silver unit, and
  -- `accepted` has no value in an instance unit.
  filings AS (
    SELECT
      *,
      ROW_NUMBER() OVER (
        PARTITION BY cik, period_end
        ORDER BY filed, accepted, filing_id
      ) AS position
    FROM (
      SELECT cik, period_end, filing_id, filed, accepted FROM scaled
      UNION ALL
      SELECT cik, period_end, filing_id, class_lists.filed, class_lists.accepted
      FROM class_lists
      LEFT JOIN scaled USING (cik, period_end, filing_id)
      WHERE scaled.cik IS NULL
    )
  ),
  -- Each total with the total of the latest earlier filing that has one, for the same date.
  total_pairs AS (
    SELECT
      filings.cik,
      filings.period_end,
      filings.position,
      LAG(filings.position) OVER by_filing AS previous_position,
      scaled.basis = LAG(scaled.basis) OVER by_filing AS is_same_basis,
      CAST(scaled.total AS FLOAT64) / CAST(LAG(scaled.total) OVER by_filing AS FLOAT64) AS ratio
    FROM scaled
    JOIN filings USING (cik, period_end, filing_id)
    WINDOW by_filing AS (PARTITION BY filings.cik, filings.period_end ORDER BY filings.position)
  ),
  -- Each filing with a total of the same basis as the total before it. `first_position` is the first
  -- filing of the unbroken row of totals on that basis. `shown_position` is the first filing of the
  -- last part of the row in which no total changes by 1% or more.
  total_runs AS (
    SELECT
      cik,
      period_end,
      position,
      MAX(IF(is_same_basis, NULL, position)) OVER (
        PARTITION BY cik, period_end ORDER BY position
      ) AS first_position,
      MAX(IF(is_same_basis AND ABS(ratio - 1) < 0.01, NULL, position)) OVER (
        PARTITION BY cik, period_end ORDER BY position
      ) AS shown_position
    FROM total_pairs
    QUALIFY is_same_basis
  ),
  -- The same as `total_pairs`, for the classes.
  class_pairs AS (
    SELECT
      filings.cik,
      filings.period_end,
      filings.position,
      LAG(filings.position) OVER by_filing AS previous_position,
      class_lists.classes,
      LAG(class_lists.classes) OVER by_filing AS previous_classes
    FROM class_lists
    JOIN filings USING (cik, period_end, filing_id)
    WINDOW by_filing AS (PARTITION BY filings.cik, filings.period_end ORDER BY filings.position)
  ),
  -- The ratios that decide for a filing and date. The total decides if both totals have the same
  -- basis. The classes decide if both filings count the same classes, and no unbroken row of totals
  -- on one basis covers the time between the two filings: one ratio per class. `shown_position` is
  -- the filing that shows the split. The totals before the later filing can count its shares already,
  -- so the classes take the first filing with the same total from `total_runs`, if there is one.
  ratios AS (
    SELECT cik, period_end, position, previous_position, position AS shown_position, ratio
    FROM total_pairs
    WHERE is_same_basis
    UNION ALL
    SELECT
      pair.cik,
      pair.period_end,
      pair.position,
      pair.previous_position,
      IFNULL(total_runs.shown_position, pair.position) AS shown_position,
      CAST(class.value AS FLOAT64) / CAST(previous_class.value AS FLOAT64) AS ratio
    FROM class_pairs AS pair
    LEFT JOIN total_runs
      ON total_runs.cik = pair.cik
      AND total_runs.period_end = pair.period_end
      AND total_runs.position = pair.position
    CROSS JOIN UNNEST(pair.classes) AS class
    LEFT JOIN UNNEST(pair.previous_classes) AS previous_class
      ON previous_class.member = class.member
    WHERE ARRAY_LENGTH(pair.classes) = ARRAY_LENGTH(pair.previous_classes)
      AND IFNULL(total_runs.first_position > pair.previous_position, TRUE)
  ),
  -- A ratio within 0.5% of n, 1/n, 3/2, or 2/3, for n from 2 to 100, as the fraction
  -- `numerator` / `denominator`. `shown` and `listed_pairs` repeat this list of ratios, so change
  -- all of them together.
  fractions AS (
    SELECT
      cik,
      period_end,
      position,
      previous_position,
      shown_position,
      CASE
        WHEN ABS(ratio / 1.5 - 1) < 0.005 THEN STRUCT(3 AS numerator, 2 AS denominator)
        WHEN ABS(ratio * 1.5 - 1) < 0.005 THEN STRUCT(2, 3)
        WHEN ROUND(ratio) BETWEEN 2 AND 100 AND ABS(ratio / ROUND(ratio) - 1) < 0.005
          THEN STRUCT(CAST(ROUND(ratio) AS INT64), 1)
        WHEN ROUND(1 / ratio) BETWEEN 2 AND 100 AND ABS(ratio * ROUND(1 / ratio) - 1) < 0.005
          THEN STRUCT(1, CAST(ROUND(1 / ratio) AS INT64))
      END AS split
    FROM ratios
  ),
  -- The pairs of filings whose ratios are all the same split, numbered per date. If a filing has a
  -- pair of totals and a pair of classes, the pair with the shorter time comes first.
  split_pairs AS (
    SELECT
      cik,
      period_end,
      position,
      previous_position,
      shown_position,
      ANY_VALUE(split.numerator) AS numerator,
      ANY_VALUE(split.denominator) AS denominator,
      ROW_NUMBER() OVER (
        PARTITION BY cik, period_end
        ORDER BY position, previous_position DESC
      ) AS step
    FROM fractions
    GROUP BY cik, period_end, position, previous_position, shown_position
    HAVING COUNTIF(split IS NULL) = 0
      AND COUNT(DISTINCT TO_JSON_STRING(split)) = 1
  ),
  -- The splits that the filings of a date show, one pair after the other. If a filing between the
  -- two filings of a pair already shows a split, the ratio of the pair is divided by it. `rest` is
  -- what is left. The list of split ratios is the one of `fractions`.
  shown AS (
    SELECT
      cik,
      period_end,
      step,
      [STRUCT(shown_position AS position, previous_position, numerator, denominator)] AS splits
    FROM split_pairs
    WHERE step = 1
    UNION ALL
    SELECT
      cik,
      period_end,
      step,
      ARRAY_CONCAT(
        splits,
        ARRAY(
          SELECT AS STRUCT
            shown_position AS position,
            previous_position,
            CASE
              WHEN 2 * rest.numerator = 3 * rest.denominator THEN 3
              WHEN 3 * rest.numerator = 2 * rest.denominator THEN 2
              WHEN MOD(rest.numerator, rest.denominator) = 0
                THEN DIV(rest.numerator, rest.denominator)
              ELSE 1
            END AS numerator,
            CASE
              WHEN 2 * rest.numerator = 3 * rest.denominator THEN 2
              WHEN 3 * rest.numerator = 2 * rest.denominator THEN 3
              WHEN MOD(rest.numerator, rest.denominator) = 0 THEN 1
              ELSE DIV(rest.denominator, rest.numerator)
            END AS denominator
          FROM UNNEST([rest]) AS rest
          WHERE 2 * rest.numerator = 3 * rest.denominator
            OR 3 * rest.numerator = 2 * rest.denominator
            OR (
              MOD(rest.numerator, rest.denominator) = 0
              AND DIV(rest.numerator, rest.denominator) BETWEEN 2 AND 100
            )
            OR (
              MOD(rest.denominator, rest.numerator) = 0
              AND DIV(rest.denominator, rest.numerator) BETWEEN 2 AND 100
            )
        )
      ) AS splits
    FROM (
      SELECT
        pair.cik,
        pair.period_end,
        pair.step,
        pair.shown_position,
        pair.previous_position,
        shown.splits,
        -- EXP and LN give the product of the splits between the two filings.
        STRUCT(
          pair.numerator * (
            SELECT CAST(ROUND(EXP(IFNULL(SUM(LN(split.denominator)), 0))) AS INT64)
            FROM UNNEST(shown.splits) AS split
            WHERE split.position > pair.previous_position
          ) AS numerator,
          pair.denominator * (
            SELECT CAST(ROUND(EXP(IFNULL(SUM(LN(split.numerator)), 0))) AS INT64)
            FROM UNNEST(shown.splits) AS split
            WHERE split.position > pair.previous_position
          ) AS denominator
        ) AS rest
      FROM shown
      JOIN split_pairs AS pair
        ON pair.cik = shown.cik
        AND pair.period_end = shown.period_end
        AND pair.step = shown.step + 1
    )
  ),
  -- `previous_filed` is the date of the latest filing that a date compares the filing with. Each date
  -- says that the split came after its own earlier filing, so the split came after all of them. Two
  -- dates of one filing can come from two units, and only one of them can give `accepted`.
  candidates AS (
    SELECT
      filings.cik,
      filings.filing_id,
      filings.filed,
      MAX(filings.accepted) AS accepted,
      split.numerator,
      split.denominator,
      MAX(previous.filed) AS previous_filed,
      ARRAY_AGG(shown.period_end) AS dates,
      COUNT(DISTINCT shown.period_end) AS date_count
    FROM shown, UNNEST(shown.splits) AS split
    JOIN filings
      ON filings.cik = shown.cik
      AND filings.period_end = shown.period_end
      AND filings.position = split.position
    JOIN filings AS previous
      ON previous.cik = shown.cik
      AND previous.period_end = shown.period_end
      AND previous.position = split.previous_position
    GROUP BY filings.cik, filings.filing_id, filings.filed, split.numerator, split.denominator
  ),
  -- If one earlier filing gives a ratio and its reverse, such as 7 for 1 and 1 for 7, the values of
  -- two dates are swapped, so the two show no split.
  unswapped_candidates AS (
    SELECT *
    FROM candidates
    QUALIFY COUNT(DISTINCT numerator > denominator) OVER (
        PARTITION BY
          cik, filing_id, previous_filed, GREATEST(numerator, denominator),
          LEAST(numerator, denominator)
      ) = 1
  ),
  -- A ratio can hold a split of the earlier filing. Example: the earlier filing shows 1 for 5, but not
  -- for all dates. So this filing shows 1 for 20 and 1 for 100, and 1 for 100 holds the 1 for 5. Such a
  -- ratio does not count. If a company files twice on one day, `previous_filed` is also the date of
  -- the filing itself, so `older` must be another filing. The window reads `candidates` once, and a
  -- self-join computes it again.
  single_splits AS (
    SELECT * EXCEPT (company_ratios)
    FROM (
      SELECT
        *,
        ARRAY_AGG(STRUCT(filing_id, filed, previous_filed, numerator, denominator)) OVER (
          PARTITION BY cik
        ) AS company_ratios
      FROM unswapped_candidates
    ) AS ratio
    WHERE NOT EXISTS (
      SELECT 1
      FROM UNNEST(ratio.company_ratios) AS part, UNNEST(ratio.company_ratios) AS older
      WHERE part.filing_id = ratio.filing_id
        AND part.previous_filed = ratio.previous_filed
        AND older.filed = ratio.previous_filed
        AND older.filing_id != ratio.filing_id
        AND older.numerator * part.numerator * ratio.denominator
          = older.denominator * part.denominator * ratio.numerator
    )
  ),
  -- Two dates of one filing can show different ratios. The one with the latest earlier filing counts,
  -- as in `average_splits`, then the one that more dates show, then the smallest change: a larger one
  -- can hold an older split that no filing shows. A second ratio counts only if one date shows both: `shown` divided the second one by the first, so they are two splits.
  filing_splits AS (
    SELECT *
    FROM (
      SELECT
        *,
        FIRST_VALUE(dates) OVER (
          PARTITION BY cik, filing_id
          ORDER BY
            previous_filed DESC,
            date_count DESC,
            ABS(LN(numerator / denominator)),
            numerator / denominator
        ) AS first_dates
      FROM single_splits
    )
    WHERE EXISTS (SELECT 1 FROM UNNEST(dates) AS date WHERE date IN UNNEST(first_dates))
  ),
  -- The newest total of each filing, per company, numbered in the order of filing. A newest total can
  -- be wrong in one filing. It does not count if three facts hold. The totals before and after it
  -- differ by less than 10%. It differs from the total before it by a factor of 1.4 or more, because
  -- the smallest split ratio is 1.5. The total after the next one, if there is one, does not lie closer
  -- to it than to the total before it.
  company_totals AS (
    SELECT
      cik,
      ARRAY_AGG(
        STRUCT(
          position,
          filing_id,
          filed,
          total,
          IFNULL(
            ABS(LN(next_total / previous_total)) < LN(1.1)
            AND ABS(LN(total / previous_total)) >= LN(1.4)
            AND IFNULL(
              ABS(LN(second_next_total / total)) >= ABS(LN(second_next_total / previous_total)),
              TRUE
            ),
            FALSE
          ) AS is_wrong
        )
      ) AS totals
    FROM (
      SELECT
        *,
        ROW_NUMBER() OVER by_filing AS position,
        LAG(total) OVER by_filing AS previous_total,
        LEAD(total) OVER by_filing AS next_total,
        LEAD(total, 2) OVER by_filing AS second_next_total
      FROM (
        SELECT cik, filing_id, filed, accepted, CAST(total AS FLOAT64) AS total
        FROM scaled
        QUALIFY ROW_NUMBER() OVER (PARTITION BY cik, filing_id ORDER BY period_end DESC) = 1
      )
      WINDOW by_filing AS (PARTITION BY cik ORDER BY filed, accepted, filing_id)
    )
    GROUP BY cik
  ),
  -- A split changes the newest total of a filing too. A wrong total of an old date does not. If a
  -- company shows a ratio and its reverse within three years, one of them can come from such a wrong
  -- total. So each of them counts only if the newest total moves with it: on a log scale, its change
  -- since the earlier filing lies closer to the ratio than to no change. If there are no two totals to
  -- compare, the ratio counts.
  moved_splits AS (
    SELECT * EXCEPT (has_reverse, new_total, old_total)
    FROM (
      SELECT
        split.* EXCEPT (position, totals),
        LOGICAL_OR(numerator > denominator) OVER by_ratio
          AND LOGICAL_OR(numerator < denominator) OVER by_ratio AS has_reverse,
        (
          SELECT company.total
          FROM UNNEST(split.totals) AS company
          WHERE company.position >= split.position
            AND NOT company.is_wrong
          ORDER BY company.position
          LIMIT 1
        ) AS new_total,
        (
          SELECT company.total
          FROM UNNEST(split.totals) AS company
          WHERE company.position < split.position
            AND company.filed <= split.previous_filed
            AND NOT company.is_wrong
          ORDER BY company.position DESC
          LIMIT 1
        ) AS old_total
      FROM (
        SELECT
          filing_splits.*,
          company_totals.totals,
          (
            SELECT company.position
            FROM UNNEST(company_totals.totals) AS company
            WHERE company.filing_id = filing_splits.filing_id
          ) AS position
        FROM filing_splits
        LEFT JOIN company_totals USING (cik)
      ) AS split
      WINDOW by_ratio AS (
        PARTITION BY cik, GREATEST(numerator, denominator), LEAST(numerator, denominator)
        ORDER BY UNIX_DATE(filed)
        RANGE BETWEEN 1095 PRECEDING AND 1095 FOLLOWING
      )
    )
    WHERE NOT has_reverse
      OR IFNULL(LN(new_total / old_total) / LN(numerator / denominator) > 0.5, TRUE)
  ),
  -- Each filing that shows a split, numbered per company and ratio in the order of filing.
  events AS (
    SELECT
      cik,
      filing_id,
      filed,
      previous_filed,
      numerator,
      denominator,
      ROW_NUMBER() OVER (
        PARTITION BY cik, numerator, denominator
        ORDER BY filed, accepted, filing_id
      ) AS position
    FROM moved_splits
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
  ),
  counted_events AS (
    SELECT events.*
    FROM counted
    JOIN events USING (cik, numerator, denominator, position)
  ),
  -- The weighted average shares of each filing and period, from one silver unit, picked as in
  -- `facts`. A filing without an average above zero for the period does not count.
  averages AS (
    SELECT *
    FROM (
      SELECT
        average.cik,
        average.filing_id,
        average.filed,
        average.accepted,
        average.period_start,
        average.period_end,
        CAST(average.shares AS FLOAT64) AS shares,
        CAST(average.earnings_per_share AS FLOAT64) AS earnings,
        average.net_income,
        average.net_income_to_parent,
        average.net_income_unit
      FROM `${gold}.mirror_average_shares` AS average
      WHERE NOT EXISTS (
        SELECT 1
        FROM `${gold}.mirror_filings` AS filing
        WHERE filing.filing_id = average.filing_id
          AND filing.is_amendment
      )
      QUALIFY ROW_NUMBER() OVER (
        PARTITION BY average.cik, average.filing_id, average.period_start, average.period_end
        ORDER BY IF(average.source = 'instance', 0, 1), average.unit_key DESC
      ) = 1
    )
    WHERE shares > 0
  ),
  -- Each average with the average of the latest earlier filing for the same period, if the two show a
  -- split. The list of split ratios is the one of `fractions`.
  listed_pairs AS (
    SELECT
      *,
      CASE
        WHEN ABS(ratio / 1.5 - 1) < 0.005 THEN STRUCT(3 AS numerator, 2 AS denominator)
        WHEN ABS(ratio * 1.5 - 1) < 0.005 THEN STRUCT(2, 3)
        WHEN ROUND(ratio) BETWEEN 2 AND 100 AND ABS(ratio / ROUND(ratio) - 1) < 0.005
          THEN STRUCT(CAST(ROUND(ratio) AS INT64), 1)
        WHEN ROUND(1 / ratio) BETWEEN 2 AND 100 AND ABS(ratio * ROUND(1 / ratio) - 1) < 0.005
          THEN STRUCT(1, CAST(ROUND(1 / ratio) AS INT64))
      END AS split
    FROM (
      SELECT
        cik,
        filing_id,
        filed,
        accepted,
        period_start,
        period_end,
        LAG(filed) OVER by_filing AS previous_filed,
        LAG(filing_id) OVER by_filing AS previous_filing_id,
        shares / LAG(shares) OVER by_filing AS ratio,
        earnings IS NOT NULL AND LAG(earnings) OVER by_filing IS NOT NULL AS has_earnings,
        SAFE_DIVIDE(earnings, LAG(earnings) OVER by_filing) AS earnings_ratio,
        IF(
          net_income_unit = LAG(net_income_unit) OVER by_filing,
          ABS(ABS(net_income) - ABS(LAG(net_income) OVER by_filing))
            <= 0.1 * GREATEST(ABS(net_income), ABS(LAG(net_income) OVER by_filing)),
          NULL
        ) AS is_same_income,
        IF(
          net_income_unit = LAG(net_income_unit) OVER by_filing,
          ABS(ABS(net_income_to_parent) - ABS(LAG(net_income_to_parent) OVER by_filing))
            <= 0.1 * GREATEST(
              ABS(net_income_to_parent),
              ABS(LAG(net_income_to_parent) OVER by_filing)
            ),
          NULL
        ) AS is_same_income_to_parent
      FROM averages
      WINDOW by_filing AS (
        PARTITION BY cik, period_start, period_end
        ORDER BY filed, accepted, filing_id
      )
    )
  ),
  -- The pairs whose average falls to less than 2/3 by a ratio that is not on the list. Examples are 1
  -- for 2.5, 1 for 150, and 1 for 16.91, which has rounded fractions of shares. The net income and the earnings per share
  -- must confirm the ratio, as in `confirmed_pairs`. Here a missing value confirms nothing.
  unlisted_pairs AS (
    SELECT *
    FROM listed_pairs
    WHERE split IS NULL
      AND ratio < 1 / 1.5
      AND (is_same_income OR is_same_income_to_parent)
      AND ABS(SAFE.LN(ABS(earnings_ratio)) + LN(ratio)) < ABS(LN(ratio)) / 2
  ),
  -- The total of the latest date of each filing, at any scale: a split of 1 for 1,000 looks like a wrong
  -- scale in `scaled`.
  newest_totals AS (
    SELECT cik, filing_id, CAST(total AS FLOAT64) AS total
    FROM totals
    WHERE total > 0
    QUALIFY ROW_NUMBER() OVER (PARTITION BY cik, filing_id ORDER BY period_end DESC) = 1
  ),
  -- The ratios of the totals that both filings of a pair give for one date.
  shared_totals AS (
    SELECT
      pair.cik,
      pair.filing_id,
      pair.period_start,
      pair.period_end,
      LOGICAL_OR(
        ABS(LN(CAST(total.total AS FLOAT64) / CAST(previous.total AS FLOAT64) / pair.ratio)) < 0.03
      ) AS shows_ratio
    FROM unlisted_pairs AS pair
    JOIN totals AS total
      ON total.cik = pair.cik
      AND total.filing_id = pair.filing_id
      AND total.total > 0
    JOIN totals AS previous
      ON previous.cik = pair.cik
      AND previous.filing_id = pair.previous_filing_id
      AND previous.period_end = total.period_end
      AND previous.total > 0
    GROUP BY pair.cik, pair.filing_id, pair.period_start, pair.period_end
  ),
  -- The unlisted pairs that show a reverse split. If the two filings share
  -- dates, the total of one of them must fall by the same ratio. If they share none, another period of
  -- the two filings must show the ratio. Two periods alone are weaker: up to 1 for 100, the newest
  -- total must then fall, if both filings give one. Above 1 for 100, both filings must give a total,
  -- but its change does not count. After such a split, a company can sell many new shares.
  restated_pairs AS (
    SELECT
      pair.cik,
      pair.filing_id,
      pair.period_start,
      pair.period_end,
      IF(pair.ratio < 1 / 100, ROUND(1 / pair.ratio), 1 / pair.ratio) AS denominator
    FROM unlisted_pairs AS pair
    LEFT JOIN shared_totals AS shared USING (cik, filing_id, period_start, period_end)
    LEFT JOIN newest_totals AS newest
      ON newest.cik = pair.cik
      AND newest.filing_id = pair.filing_id
    LEFT JOIN newest_totals AS previous
      ON previous.cik = pair.cik
      AND previous.filing_id = pair.previous_filing_id
    WHERE IF(
        pair.ratio < 1 / 100,
        newest.total IS NOT NULL AND previous.total IS NOT NULL,
        shared.shows_ratio IS TRUE OR IFNULL(newest.total < previous.total, TRUE)
      )
      AND (
        shared.shows_ratio IS TRUE
        OR (
          shared.shows_ratio IS NULL
          AND EXISTS (
            SELECT 1
            FROM unlisted_pairs AS other
            WHERE other.cik = pair.cik
              AND other.filing_id = pair.filing_id
              AND other.previous_filing_id = pair.previous_filing_id
              AND (other.period_start != pair.period_start OR other.period_end != pair.period_end)
              AND ABS(LN(other.ratio / pair.ratio)) < 0.005
          )
        )
      )
  ),
  average_pairs AS (
    SELECT
      listed_pairs.* REPLACE (
        CASE
          WHEN split IS NOT NULL
            THEN STRUCT(CAST(split.numerator AS FLOAT64) AS numerator, CAST(split.denominator AS FLOAT64) AS denominator)
          WHEN restated_pairs.denominator IS NOT NULL
            THEN STRUCT(1.0, restated_pairs.denominator)
        END AS split
      ),
      split IS NOT NULL AS is_listed
    FROM listed_pairs
    LEFT JOIN restated_pairs USING (cik, filing_id, period_start, period_end)
  ),
  -- The filings that show one split ratio, with the same net income, for two or more periods. A pair
  -- without earnings per share needs such a filing: one period alone can hold a value in a wrong scale.
  -- If the earnings of one period contradict the ratio or are zero, the filing confirms no split of
  -- that ratio. For earnings of zero, the comparison gives null, and COALESCE makes it false. If
  -- only one filing gives a value, the earnings count as missing, even if the value is zero. A
  -- period without a net income in both filings confirms nothing.
  repeated_ratios AS (
    SELECT cik, filing_id, split.numerator, split.denominator
    FROM average_pairs
    WHERE split IS NOT NULL
    GROUP BY cik, filing_id, split.numerator, split.denominator
    HAVING COUNTIF(is_same_income OR is_same_income_to_parent) >= 2
      AND COUNTIF(
        has_earnings
        AND NOT COALESCE(
          ABS(SAFE.LN(ABS(earnings_ratio)) + LN(ratio)) < ABS(LN(ratio)) / 2,
          FALSE
        )
      ) = 0
  ),
  -- The pairs that show a split of their own, numbered per company in the order of filing. The
  -- earnings per share confirm a split: they change by the inverse of its ratio, within half of the
  -- change on a log scale, because a company rounds them. A value in a wrong scale fails this. The
  -- sign does not count. SAFE.LN gives null for earnings of zero, so the pair drops out. If one of the
  -- two filings gives no earnings per share, `repeated_ratios` confirms the split in their place.
  -- A split changes no amount of money, so the net income of the period must be the same. A correction
  -- of up to 10% of the larger value is allowed. The sign of the income does not count either. After a
  -- merger, a filing can show the past of the other company, with another income. One of the two
  -- incomes is enough. If the filings share no income in one currency, the pair stays. A pair shows no
  -- split of its own in four cases:
  -- 1. A counted event lies between its two filings.
  -- 2. A counted event of the same ratio is in the first filing, which left the average as it was.
  --    Two ratios are the same if they differ by less than 3%, because a company rounds its counts:
  --    1 for 95 and 1 for 97 are one split. Case 3, `repeated_events`, and the final SELECT repeat
  --    this limit, so change all four together. For a pair whose ratio is not on the list, the limit
  --    is 13%, because its average can lie further from the split. `repeated_events` repeats it.
  -- 3. A counted event of a larger ratio in the same direction compares a filing from before the pair
  --    shows its split with one from after it. Its ratio holds the split of the pair already. The
  --    dates must differ: two filings in a row that show different ratios show two splits.
  -- 4. Its ratio is not on the list, and a counted event or a pair with a listed ratio overlaps it. The
  --    listed ratio is the more exact one. `average_splits` handles the pairs.
  -- If two periods of one filing show different ratios, the one with the latest earlier filing comes
  -- first, then the shortest one, then the latest one. Fewer changes of the share count fall into a
  -- short period, so its average is more exact. The unit of the length is a quarter, so a leap day or
  -- a 53rd week makes no difference.
  confirmed_pairs AS (
    SELECT pair.*
    FROM average_pairs AS pair
    LEFT JOIN repeated_ratios AS repeated
      ON repeated.cik = pair.cik
      AND repeated.filing_id = pair.filing_id
      AND repeated.numerator = pair.split.numerator
      AND repeated.denominator = pair.split.denominator
    LEFT JOIN counted_events AS event
      ON event.cik = pair.cik
      AND (
        (event.filed > pair.previous_filed AND event.filed <= pair.filed)
        OR (
          event.filed = pair.previous_filed
          AND ABS(
            (pair.split.numerator * event.denominator) / (pair.split.denominator * event.numerator) - 1
          ) < IF(pair.is_listed, 0.03, 0.13)
        )
        OR (
          event.previous_filed < pair.filed
          AND event.filed > pair.filed
          AND ABS(
            (pair.split.numerator * event.denominator)
            / (pair.split.denominator * event.numerator) - 1
          ) >= 0.03
          AND SAFE_DIVIDE(
            LN(event.numerator / event.denominator),
            LN(pair.split.numerator / pair.split.denominator)
          ) > 1
        )
        OR (
          NOT pair.is_listed
          AND event.previous_filed < pair.filed
          AND event.filed > pair.previous_filed
        )
      )
    WHERE pair.split IS NOT NULL
      AND IF(
        pair.has_earnings,
        ABS(SAFE.LN(ABS(pair.earnings_ratio)) + LN(pair.ratio)) < ABS(LN(pair.ratio)) / 2,
        repeated.cik IS NOT NULL
      )
      AND COALESCE(
        pair.is_same_income OR pair.is_same_income_to_parent,
        pair.is_same_income,
        pair.is_same_income_to_parent,
        TRUE
      )
      AND event.cik IS NULL
  ),
  average_splits AS (
    SELECT
      cik,
      filing_id,
      filed,
      previous_filed,
      split.numerator,
      split.denominator,
      is_listed,
      ROW_NUMBER() OVER (
        PARTITION BY cik
        ORDER BY
          filed,
          previous_filed DESC,
          accepted,
          filing_id,
          ROUND(DATE_DIFF(period_end, period_start, DAY) / 91),
          period_end DESC,
          period_start DESC
      ) AS position
    FROM confirmed_pairs AS pair
    WHERE is_listed
      OR NOT EXISTS (
        SELECT 1
        FROM confirmed_pairs AS listed
        WHERE listed.cik = pair.cik
          AND listed.is_listed
          AND listed.previous_filed < pair.filed
          AND listed.filed > pair.previous_filed
      )
  ),
  -- For each such pair, the first later pair whose first filing is not older than the filing that
  -- shows the split. Each pair before that one spans the same split again.
  average_successors AS (
    SELECT pair.cik, pair.position, MIN(later.position) AS next_position
    FROM average_splits AS pair
    JOIN average_splits AS later
      ON later.cik = pair.cik
      AND later.position > pair.position
      AND later.previous_filed >= pair.filed
    GROUP BY pair.cik, pair.position
  ),
  counted_averages AS (
    SELECT cik, position
    FROM average_splits
    WHERE position = 1
    UNION ALL
    SELECT average_successors.cik, average_successors.next_position
    FROM counted_averages
    JOIN average_successors USING (cik, position)
  ),
  average_events AS (
    SELECT average_splits.*
    FROM counted_averages
    JOIN average_splits USING (cik, position)
  ),
  -- An event from totals or classes that shows the same split as an average of an earlier filing. That
  -- filing can be the one the event compares with: it restates the average and leaves the total. An
  -- average from before that filing shows the same split if it is less than nine months older than the
  -- event, as in `successors`. Otherwise it shows an earlier split, so the event stays.
  repeated_events AS (
    SELECT
      average.position AS average_position,
      average.is_listed,
      event.*
    FROM average_events AS average
    JOIN counted_events AS event
      ON event.cik = average.cik
      AND ABS(
        (average.numerator * event.denominator) / (average.denominator * event.numerator) - 1
      ) < IF(average.is_listed, 0.03, 0.13)
      AND (
        average.filed >= event.previous_filed
        OR DATE_DIFF(event.filed, average.filed, MONTH) < 9
      )
      AND average.filed < event.filed
  ),
  -- The average keeps the split, and the event drops out. An average whose ratio is not on the list
  -- takes the ratio of the event, because that one is more exact.
  found_events AS (
    SELECT
      event.cik,
      event.filing_id,
      event.filed,
      event.previous_filed,
      event.numerator,
      event.denominator
    FROM counted_events AS event
    LEFT JOIN repeated_events AS repeated
      ON repeated.cik = event.cik
      AND repeated.filing_id = event.filing_id
      AND repeated.numerator = event.numerator
      AND repeated.denominator = event.denominator
    WHERE repeated.cik IS NULL
    UNION ALL
    SELECT
      average.cik,
      average.filing_id,
      average.filed,
      average.previous_filed,
      IFNULL(repeated.numerator, average.numerator) AS numerator,
      IFNULL(repeated.denominator, average.denominator) AS denominator
    FROM average_events AS average
    LEFT JOIN repeated_events AS repeated
      ON NOT repeated.is_listed
      AND repeated.cik = average.cik
      AND repeated.average_position = average.position
    QUALIFY ROW_NUMBER() OVER (
      PARTITION BY average.cik, average.position
      ORDER BY repeated.filed, repeated.filing_id
    ) = 1
  ),
  -- The averages of each company. `is_newest` marks the average of the newest period of a filing, and
  -- of the shortest one that ends then. It shows a change of the share count the most.
  company_averages AS (
    SELECT
      cik,
      ARRAY_AGG(
        STRUCT(filing_id, filed, accepted, period_start, period_end, shares, is_newest)
      ) AS averages
    FROM (
      SELECT
        *,
        ROW_NUMBER() OVER (
          PARTITION BY cik, filing_id
          ORDER BY period_end DESC, period_start DESC
        ) = 1 AS is_newest
      FROM averages
    )
    GROUP BY cik
  ),
  -- Each event with the newest average from before its split.
  sized_events AS (
    SELECT
      event.*,
      company.averages,
      (
        SELECT shares
        FROM UNNEST(company.averages)
        WHERE is_newest
          AND filed <= event.previous_filed
        ORDER BY filed DESC, accepted DESC, filing_id DESC
        LIMIT 1
      ) AS old_shares
    FROM found_events AS event
    LEFT JOIN company_averages AS company USING (cik)
  ),
  -- `last_old_filed` is the date of the last filing before the event that still has the old size: on a
  -- log scale, its newest average lies closer to `old_shares` than to the shares after the split.
  bounded_events AS (
    SELECT
      *,
      (
        SELECT IFNULL(MAX(filed), event.previous_filed)
        FROM UNNEST(event.averages)
        WHERE is_newest
          AND filed > event.previous_filed
          AND filed < event.filed
          AND LN(shares / event.old_shares) / LN(event.numerator / event.denominator) <= 0.5
      ) AS last_old_filed
    FROM sized_events AS event
  ),
  -- `first_filing` is the first filing before the event that already has the new shares. The first
  -- filing from the event on that gives one of its periods again repeats the average within 1%, so no
  -- split lies between the two. A company can also copy an old average by mistake, so the size must
  -- agree too, in this filing and in each one up to the event.
  dated_events AS (
    SELECT
      * EXCEPT (averages),
      (
        SELECT AS STRUCT filing_id, filed
        FROM (
          SELECT
            average.filing_id,
            average.filed,
            average.accepted,
            average.shares,
            ARRAY_AGG(
              later.shares
              ORDER BY later.filed, later.accepted, later.filing_id
              LIMIT 1
            )[OFFSET(0)] AS later_shares
          FROM UNNEST(event.averages) AS average
          JOIN UNNEST(event.averages) AS later
            ON later.period_start = average.period_start
            AND later.period_end = average.period_end
          WHERE average.filed > event.last_old_filed
            AND average.filed < event.filed
            AND later.filed >= event.filed
          GROUP BY
            average.filing_id, average.filed, average.accepted, average.period_start,
            average.period_end, average.shares
        )
        WHERE event.old_shares IS NOT NULL
          AND ABS(later_shares / shares - 1) < 0.01
        ORDER BY filed, accepted, filing_id
        LIMIT 1
      ) AS first_filing
    FROM bounded_events AS event
  ),
  -- `split_filed` is the date of the split. `others` holds the events of the company, to find a split
  -- that two events show.
  company_events AS (
    SELECT
      *,
      ARRAY_AGG(STRUCT(filed, previous_filed, split_filed, numerator, denominator))
        OVER (PARTITION BY cik) AS others
    FROM (
      SELECT
        *,
        COALESCE(first_filing.filed, filed) AS split_filed
      FROM dated_events
    )
  )
-- An event belongs to the first filing on the new share basis. A filing without a period from before
-- the split does not show the split itself, so an event can lie on a later filing at first. The
-- window of an event starts the day after its earlier filing and ends on the day of its later filing.
-- Two events of one ratio show one split if the date of one lies in the window of the other. Two
-- splits in one window would show the ratio twice over. The earlier date counts.
SELECT
  cik,
  COALESCE(first_filing.filing_id, filing_id) AS filing_id,
  split_filed AS filed,
  numerator / denominator AS ratio
FROM company_events AS event
WHERE NOT EXISTS (
  SELECT 1
  FROM UNNEST(event.others) AS other
  WHERE (
      other.split_filed < event.split_filed
      OR (other.split_filed = event.split_filed AND other.filed < event.filed)
    )
    AND (
      other.split_filed > event.previous_filed
      OR (event.split_filed > other.previous_filed AND event.split_filed <= other.filed)
    )
    AND ABS(
      (other.numerator * event.denominator) / (other.denominator * event.numerator) - 1
    ) < 0.03
)

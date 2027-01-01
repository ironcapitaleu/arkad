-- Table: statement_lines. Inputs: gold.mirror_standardized_facts, gold.mirror_filings, gold.statement_periods. Tickets: STA-710, STA-850, STA-999, STA-1015, STA-1077, STA-1141, STA-1155, STA-1162.
-- One row per value of a statement line: per CIK, block, period end, and concept.
-- A derived quarter of `CapitalExpenditures` below zero also has a row, but no value.
-- The block `trailing` holds the twelve months that end at a quarter end, from the values of a year and of the
-- year to date. Only `screener` reads it.
-- gold/DESIGN.md, "`financials`" and "Derived Subtotals", defines the lines and the derived values.
-- `trailing_value` is what a flow of a quarter adds to a sum of four quarters. "`screener.json`" of the
-- same file defines it. A balance and a per-share value keep their value. This query computes it for the screener, because it already reads each fact.
-- `sources` names the standardized facts behind a value: one fact, the two year-to-date facts of a derived
-- quarter, or the facts of both lines of a derived gross profit. `line_facts` reads it. A zero that
-- stands for no reported line has a source without inputs, and `files` reads its rule.
WITH
  currencies AS (
    -- The unit of the Revenue value with the latest period end. If two units share that end, the
    -- unit with the latest value of Assets counts first, then the first unit in alphabetical order.
    -- Without a Revenue value, the unit with the latest value of Assets counts. On a tie, USD counts first, then
    -- the first unit in alphabetical order. A company without both values has the currency USD.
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
  facts AS (
    -- The values in the currency, and the per-share values in the currency per share.
    SELECT
      tagged.* EXCEPT (unit, currency),
      -- A zero whose shorter values with the same start are zero too. A year of 0 below its first quarter misses an amount.
      MAX(ABS(tagged.value)) OVER (
        PARTITION BY tagged.cik, tagged.concept, tagged.period_start
        ORDER BY tagged.quarters
        RANGE BETWEEN UNBOUNDED PRECEDING AND CURRENT ROW
      ) = 0 AS is_zero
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
        facts.rule,
        facts.inputs,
        -- The filed lines behind capital expenditures. If they differ and a shorter value exceeds a longer one, the two
        -- values count different payments, also if both are confirmed. With the same lines, it can be a refund.
        IF(
          facts.concept = 'CapitalExpenditures',
          (SELECT STRING_AGG(DISTINCT input.element, ',' ORDER BY input.element) FROM UNNEST(facts.inputs) AS input),
          NULL
        ) AS payment_elements,
        IFNULL(facts.rule LIKE 'core/period/%', FALSE) AS by_period_rule,
        IFNULL(facts.rule LIKE 'core/roll-up/%', FALSE) AS by_roll_up_rule,
        -- A quarter that silver derived from a year. A roll-up of such quarters names only the roll-up, so its inputs decide.
        IFNULL(facts.rule LIKE 'core/period/%', FALSE)
          OR (
            facts.quarters = 1
            AND EXISTS (SELECT 1 FROM UNNEST(facts.inputs) AS input WHERE input.quarters = 4)
          ) AS is_derived_fourth_quarter,
        -- What the value covers. A narrow part, a line total, or a parts total can be lower than the total
        -- that a filing reports. The difference of two values of two kinds is no quarter. A zero that stands for
        -- no reported line fits every kind as the earlier value. Two zeros also fit, whatever their kinds, see
        -- `is_zero`. The exceptions are a pretax income and a net income of the parent, see `basis`.
        CASE REGEXP_REPLACE(SPLIT(facts.rule, '/')[SAFE_OFFSET(1)], '^confirmed-', '')
          WHEN 'narrow-part' THEN 'part_or_lines'
          WHEN 'total' THEN 'part_or_lines'
          WHEN 'parts-total' THEN 'parts_total'
          WHEN 'filed-sum' THEN 'filed_sum'
          WHEN 'none-reported' THEN 'none_reported'
          ELSE 'filed_total'
        END AS value_kind,
        -- The calculation linkbase of the filer proves the sum of the counted lines. Two such values fit, also if
        -- they are of two kinds. `payment_elements` names the one exception.
        IFNULL(REGEXP_CONTAINS(facts.rule, r'^[^/]+/(confirmed-|filed-sum/)'), FALSE) AS is_confirmed,
        -- Which figure the value can hold. A filed pretax income can hold the income of equity method investments. The part
        -- that the calculation of the filer proves leaves it out, unless the filer names the line itself or a label
        -- names a standard element. A filed net income of the parent can hold the net income of all owners. A value
        -- that replaces such a total does not. Two values of two bases do not fit.
        CASE
          WHEN facts.rule LIKE '%/alias/pretax-income@%' THEN 'filed_total'
          WHEN facts.rule LIKE '%/reversed-sign/pretax-income@1' THEN 'filed_total'
          WHEN facts.rule LIKE '%/proven-part/pretax-income@%' THEN 'proven_part'
          WHEN facts.rule LIKE '%/alias/net-income-attributable-to-parent@%' THEN 'filed_total'
          WHEN facts.rule LIKE '%/replaced-total/net-income-attributable-to-parent@%' THEN 'proven_part'
        END AS basis,
        -- A zero without inputs that stands for no reported line. A fourth quarter is one if the year and the
        -- nine months are.
        facts.concept = 'CapitalExpenditures'
          AND facts.value = 0
          AND ARRAY_LENGTH(facts.inputs) = 0
          AND IFNULL(
            facts.rule IN ('us-gaap/none-reported/capital-expenditures@1', 'core/period/q4-from-fy@2'),
            FALSE
          ) AS zero_without_facts,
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
      facts.filed,
      IF(
        ARRAY_LENGTH(facts.inputs) = 0 AND NOT facts.zero_without_facts,
        [],
        [STRUCT(1 AS sign, facts.rule, facts.inputs, facts.concept, FALSE AS year_to_date_difference)]
      ) AS sources,
      FALSE AS has_other_lines_above,
      IF(facts.per_share, NULL, DATE_DIFF(facts.period_end, facts.period_start, DAY) + 1) AS days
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
    SELECT
      cik, concept, period_start, period_end, quarters, value, value_kind, is_confirmed, basis, filing_id, filed, rule, inputs,
      payment_elements, zero_without_facts, is_zero, is_derived_fourth_quarter, computed_at
    FROM facts
    WHERE quarters BETWEEN 1 AND 4 AND period_start IS NOT NULL AND NOT per_share
  ),
  year_to_date_lines AS (
    -- A quarter that no filing reports: the year-to-date value that ends at the quarter end, minus the one that
    -- ends at the previous quarter end. Their starts lie at most 4 days apart, because a filer can give the start
    -- of one fiscal year differently in two filings. A pair with the same start wins, then the shortest
    -- year-to-date value, then the nearest starts. Both values are of one kind, both are
    -- confirmed, both have `is_zero`, or the earlier one is `none_reported`. Two values of two bases
    -- do not fit, see `basis`. The quarter takes the filing of the value that ends at the quarter end.
    -- For GrossProfit and OperatingExpenses, only the same start counts. `gross_profit` and
    -- `operating_expenses` derive them, and a filed total of OperatingExpenses can hold the cost of revenue.
    SELECT
      quarter_ends.cik,
      'quarterly' AS block,
      quarter_ends.period_end,
      later.concept,
      later.value - earlier.value AS value,
      TRUE AS derived,
      later.filing_id,
      later.filed,
      IF(
        ARRAY_LENGTH(later.inputs) = 0 AND NOT later.zero_without_facts,
        [],
        [
          STRUCT(1 AS sign, later.rule, later.inputs, later.concept, TRUE AS year_to_date_difference),
          STRUCT(-1 AS sign, earlier.rule, earlier.inputs, earlier.concept, TRUE AS year_to_date_difference)
        ]
      ) AS sources,
      -- The earlier value exceeds the later one with other filed lines, so the difference mixes two bases.
      earlier.value > later.value
        AND earlier.payment_elements IS DISTINCT FROM later.payment_elements AS has_other_lines_above,
      DATE_DIFF(later.period_end, earlier.period_end, DAY) AS days
    FROM quarter_ends
    JOIN cumulative AS later
      ON later.cik = quarter_ends.cik
      AND later.period_end = quarter_ends.period_end
      AND later.quarters BETWEEN 2 AND 4
    JOIN cumulative AS earlier
      ON earlier.cik = later.cik
      AND earlier.concept = later.concept
      AND ABS(DATE_DIFF(earlier.period_start, later.period_start, DAY)) <= 4
      AND (earlier.period_start = later.period_start OR later.concept NOT IN ('GrossProfit', 'OperatingExpenses'))
      AND earlier.period_end = quarter_ends.previous_end
      AND earlier.quarters = later.quarters - 1
      AND (
        earlier.value_kind IN (later.value_kind, 'none_reported')
        OR (earlier.is_confirmed AND later.is_confirmed)
        OR (earlier.is_zero AND later.is_zero)
      )
      AND IFNULL(earlier.basis = later.basis, TRUE)
    LEFT JOIN filed_lines
      ON filed_lines.cik = quarter_ends.cik
      AND filed_lines.block = 'quarterly'
      AND filed_lines.period_end = quarter_ends.period_end
      AND filed_lines.concept = later.concept
    WHERE filed_lines.cik IS NULL
    QUALIFY ROW_NUMBER() OVER (
      PARTITION BY quarter_ends.cik, quarter_ends.period_end, later.concept
      ORDER BY
        earlier.period_start != later.period_start,
        later.quarters,
        ABS(DATE_DIFF(earlier.period_start, later.period_start, DAY)),
        later.period_start DESC,
        earlier.period_start DESC
    ) = 1
  ),
  -- The newest year less the newest nine months, for a fourth quarter that silver derived, with a period
  -- identity or from a closed group of such quarters.
  -- Silver can take the year as originally filed, so the value of the quarter can differ. If the
  -- newest two values are of two kinds, the trailing value is NULL, unless both are confirmed or both have `is_zero`. It is also NULL
  -- for two values of two bases, see `basis`, and for capital expenditures whose nine months exceed
  -- the year with other filed lines.
  newest_fourth_quarters AS (
    SELECT
      fourth.cik,
      fourth.period_end,
      fourth.concept,
      IF(
        (
          nine_months.value_kind IN (year.value_kind, 'none_reported')
          OR (nine_months.is_confirmed AND year.is_confirmed)
          OR (nine_months.is_zero AND year.is_zero)
        )
        AND IFNULL(nine_months.basis = year.basis, TRUE)
        AND (nine_months.value <= year.value OR nine_months.payment_elements IS NOT DISTINCT FROM year.payment_elements),
        year.value - nine_months.value,
        NULL
      ) AS trailing_value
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
    -- A quarterly line without a row in `newest_fourth_quarters` keeps its value as the
    -- `trailing_value`. An annual line has none.
    -- Capital expenditures below zero in a derived quarter come from two values on two bases, or from a refund. The filings
    -- do not say which, so the quarter has no value. Its `trailing_value` stays, because the quarters of a year add up to the
    -- year. If the earlier value has other filed lines, the two bases are certain, and it has none.
    -- `has_full_quarter` is false for a period that is no quarter, such as a transition period of two or four months, or the
    -- part of a quarter after a bankruptcy. It has no `trailing_value`, because a sum with it does not cover twelve months.
    SELECT
      line.* EXCEPT (is_on_two_bases, has_other_lines_above, days, has_full_quarter) REPLACE (
        IF(line.is_on_two_bases, NULL, line.value) AS value,
        IF(line.is_on_two_bases, [], line.sources) AS sources
      ),
      CASE
        WHEN line.block = 'annual' OR line.has_other_lines_above THEN NULL
        WHEN NOT line.has_full_quarter THEN NULL
        WHEN fourth.cik IS NULL THEN line.value
        ELSE fourth.trailing_value
      END AS trailing_value
    FROM (
      SELECT
        *,
        block = 'quarterly' AND derived AND concept = 'CapitalExpenditures' AND value < 0 AS is_on_two_bases,
        -- With both end dates counted, a quarter has 84 to 98 days. Only a company with quarters of 12 weeks, or 84 days,
        -- also has one of 16 or 17 weeks. A quarter of three calendar months has 89 days or more. In a year of 53 weeks, a
        -- quarter of 13 weeks can lie next to the long one, so three quarters on each side count.
        IFNULL(days BETWEEN 75 AND 100, TRUE)
          OR (
            days BETWEEN 101 AND 119
            AND COUNTIF(days BETWEEN 75 AND 88) OVER nearby_quarters > 0
          ) AS has_full_quarter
      FROM (
        SELECT * FROM filed_lines
        UNION ALL
        SELECT * FROM year_to_date_lines
      )
      WINDOW nearby_quarters AS (
        PARTITION BY cik, block, concept ORDER BY period_end ROWS BETWEEN 3 PRECEDING AND 3 FOLLOWING
      )
    ) AS line
    LEFT JOIN newest_fourth_quarters AS fourth
      ON fourth.cik = line.cik
      AND fourth.period_end = line.period_end
      AND fourth.concept = line.concept
  ),
  longest_parts AS (
    -- The longest value below one year for each start.
    SELECT *
    FROM cumulative
    WHERE quarters < 4
    QUALIFY ROW_NUMBER() OVER (
      PARTITION BY cik, concept, period_start
      ORDER BY quarters DESC, computed_at DESC, period_end DESC, filing_id DESC
    ) = 1
  ),
  exceeded_years AS (
    -- The years that are lower than a shorter value of another kind, so they miss an amount. `part_start` is the start
    -- of the shorter value, because a filer can give the start of one fiscal year differently in two filings.
    SELECT DISTINCT year.cik, year.concept, year.period_start, year.period_end, part.period_start AS part_start
    FROM cumulative AS year
    JOIN cumulative AS part
      ON part.cik = year.cik
      AND part.concept = year.concept
      AND ABS(DATE_DIFF(part.period_start, year.period_start, DAY)) <= 4
    WHERE year.quarters = 4
      AND part.quarters < 4
      AND part.value_kind != year.value_kind
      AND NOT (part.is_confirmed AND year.is_confirmed)
      AND ABS(part.value) > ABS(year.value)
  ),
  filed_years AS (
    -- The one-year values of the lines that the screener adds up. A transition period of eleven months also has
    -- four quarters, so the days decide. A year that does not fit its longest part, by the rule of
    -- `newest_fourth_quarters`, can miss an amount, so it stays out.
    SELECT year.*, FALSE AS has_transition_period
    FROM facts AS year
    LEFT JOIN longest_parts AS part
      ON part.cik = year.cik
      AND part.concept = year.concept
      AND part.period_start = year.period_start
    LEFT JOIN exceeded_years AS exceeded
      ON exceeded.cik = year.cik
      AND exceeded.concept = year.concept
      AND exceeded.period_start = year.period_start
      AND exceeded.period_end = year.period_end
      AND exceeded.part_start = year.period_start
    WHERE year.quarters = 4
      AND exceeded.cik IS NULL
      AND DATE_DIFF(year.period_end, year.period_start, DAY) BETWEEN 350 AND 380
      AND year.concept IN (
        'Revenue', 'GrossProfit', 'OperatingIncome', 'PretaxIncome', 'NetIncome', 'ResearchDevelopment',
        'OperatingCashFlow', 'CapitalExpenditures'
      )
      AND (
        part.cik IS NULL
        OR part.value_kind IN (year.value_kind, 'none_reported')
        OR (part.is_confirmed AND year.is_confirmed)
        OR (part.is_zero AND year.is_zero)
      )
      AND IFNULL(part.basis = year.basis, TRUE)
  ),
  transition_years AS (
    -- The twelve months that end with a transition period: the fiscal year before it, plus the transition period, less the
    -- same months one year earlier. All three values come from one 10-KT. An older report can hold them on another basis,
    -- such as with a business that the company sold since then. The new year is zero or confirmed only if all three
    -- values are. If they are of two kinds, the new year has the kind `mixed`, which no other value has. Then only
    -- `none_reported`, `is_confirmed`, or `is_zero` can make a value fit it.
    SELECT
      transition.* REPLACE (
        year.value + transition.value - same_months.value AS value,
        DATE_ADD(same_months.period_end, INTERVAL 1 DAY) AS period_start,
        4 AS quarters,
        IF(
          transition.value_kind = year.value_kind AND same_months.value_kind = year.value_kind, year.value_kind, 'mixed'
        ) AS value_kind,
        transition.is_confirmed AND year.is_confirmed AND same_months.is_confirmed AS is_confirmed,
        transition.is_zero AND year.is_zero AND same_months.is_zero AS is_zero,
        COALESCE(year.basis, transition.basis, same_months.basis) AS basis
      ),
      TRUE AS has_transition_period
    FROM facts AS transition
    JOIN `${gold}.mirror_filings` AS report
      ON report.filing_id = transition.filing_id
      AND report.form IN ('10-KT', '10-KT/A')
      AND ABS(DATE_DIFF(transition.period_end, report.period_of_report, DAY)) <= 7
    JOIN filed_years AS year
      ON year.cik = transition.cik
      AND year.concept = transition.concept
      AND year.filing_id = transition.filing_id
      AND transition.period_start = DATE_ADD(year.period_end, INTERVAL 1 DAY)
    JOIN cumulative AS same_months
      ON same_months.cik = year.cik
      AND same_months.concept = year.concept
      AND same_months.filing_id = transition.filing_id
      AND same_months.period_start = year.period_start
      AND same_months.quarters = transition.quarters
      AND DATE_DIFF(transition.period_end, same_months.period_end, DAY) BETWEEN 355 AND 375
    WHERE transition.quarters < 4
      AND (transition.value_kind = year.value_kind OR (transition.is_confirmed AND year.is_confirmed))
      AND (same_months.value_kind = year.value_kind OR (same_months.is_confirmed AND year.is_confirmed))
      AND IFNULL(transition.basis = year.basis, TRUE)
      AND IFNULL(same_months.basis = year.basis, TRUE)
      AND IFNULL(same_months.basis = transition.basis, TRUE)
      -- For capital expenditures, all three values count the same filed lines.
      AND transition.payment_elements IS NOT DISTINCT FROM year.payment_elements
      AND same_months.payment_elements IS NOT DISTINCT FROM year.payment_elements
    QUALIFY ROW_NUMBER() OVER (
      PARTITION BY transition.cik, transition.concept, transition.period_end
      ORDER BY
        transition.computed_at DESC, transition.period_start DESC, year.period_start DESC, same_months.period_end DESC,
        transition.filing_id DESC
    ) = 1
  ),
  full_years AS (
    SELECT * FROM filed_years
    UNION ALL
    -- A year of `transition_years` fits its longest part, as a filed year does. No shorter value of another kind that
    -- starts within 4 days exceeds it, unless both are confirmed. For a filed year, `trailing_years` checks these days
    -- only if the same months start on another day. `exceeded_years` holds only the filed years.
    SELECT year.*
    FROM transition_years AS year
    LEFT JOIN longest_parts AS longest
      ON longest.cik = year.cik
      AND longest.concept = year.concept
      AND longest.period_start = year.period_start
    WHERE NOT EXISTS (
      SELECT 1
      FROM cumulative AS part
      WHERE part.cik = year.cik
        AND part.concept = year.concept
        AND ABS(DATE_DIFF(part.period_start, year.period_start, DAY)) <= 4
        AND part.quarters < 4
        AND part.value_kind != year.value_kind
        AND NOT (part.is_confirmed AND year.is_confirmed)
        AND ABS(part.value) > ABS(year.value)
    )
      AND (
        longest.cik IS NULL
        OR longest.value_kind IN (year.value_kind, 'none_reported')
        OR (longest.is_confirmed AND year.is_confirmed)
        OR (longest.is_zero AND year.is_zero)
      )
      AND IFNULL(longest.basis = year.basis, TRUE)
  ),
  trailing_years AS (
    -- The twelve months that end at a quarter end. At the end of a fiscal year, they are the year. Later, they are
    -- the latest year, plus the year to date, less the same months of that year. Several values can cover these
    -- months. The one with the nearest starts counts. On a tie, the one that ends on the same day of the fiscal
    -- calendar counts, then the newest filing. An older value can be that of a shell company before a merger.
    -- The same months can start on another day than the year. The year must then also fit the longest part with that
    -- start, and no shorter value of another kind can exceed it. A derived fourth quarter with an inexact start belongs
    -- to another fiscal calendar, so it does not count. An example is a quarter of a company before a merger.
    -- A year of `transition_years` counts only if no filed year is a candidate, also if that candidate does not fit.
    -- If the chosen value of the same months counts other payments than the year, no older value takes its place.
    SELECT * EXCEPT (fits)
    FROM (
      SELECT cik, period_end, concept, value, filing_id, filed, has_transition_period, fits
      FROM (
        SELECT
          quarter_ends.cik, quarter_ends.period_end, year.concept, year.value, year.filing_id, year.filed,
          year.period_end AS year_end, year.computed_at, year.period_start AS year_start,
          year.has_transition_period,
          0 AS days_between_starts, CAST(NULL AS BOOL) AS ends_on_same_day, CAST(NULL AS DATE) AS last_year_filed,
          CAST(NULL AS DATE) AS last_year_end, CAST(NULL AS DATE) AS last_year_start,
          CAST(NULL AS DATE) AS this_year_start,
          TRUE AS fits
        FROM quarter_ends
        JOIN full_years AS year
          ON year.cik = quarter_ends.cik
          AND year.period_end = quarter_ends.period_end
        UNION ALL
        SELECT
          quarter_ends.cik, quarter_ends.period_end, year.concept,
          year.value + this_year.value - last_year.value AS value,
          this_year.filing_id, this_year.filed,
          year.period_end AS year_end, this_year.computed_at, year.period_start AS year_start,
          year.has_transition_period,
          ABS(DATE_DIFF(this_year.period_start, year.period_end, DAY) - 1)
            + ABS(DATE_DIFF(last_year.period_start, year.period_start, DAY)) AS days_between_starts,
          -- The same day of the fiscal calendar one year earlier: a month end for a month end, or the same weekday 52
          -- weeks earlier. If the later period ends at no month end, 53 weeks also fit. For a month end, such a value can
          -- be a part of the months, up to an IPO.
          IF(
            this_year.period_end = LAST_DAY(this_year.period_end),
            last_year.period_end = LAST_DAY(last_year.period_end)
              OR DATE_DIFF(this_year.period_end, last_year.period_end, DAY) = 364,
            DATE_DIFF(this_year.period_end, last_year.period_end, DAY) IN (364, 371)
          ) AS ends_on_same_day,
          last_year.filed AS last_year_filed, last_year.period_end AS last_year_end,
          last_year.period_start AS last_year_start, this_year.period_start AS this_year_start,
          -- With other filed lines, the same months do not fit if they exceed the year or the longest part, or if they
          -- have exactly the lines of the longest part and that part exceeds the year.
          last_year.payment_elements IS NOT DISTINCT FROM year.payment_elements
            OR (
              last_year.value <= year.value
              AND IFNULL(NOT (part.value > year.value AND last_year.payment_elements = part.payment_elements), TRUE)
              AND (
                last_year.value <= part.value
                OR last_year.payment_elements IS NOT DISTINCT FROM part.payment_elements
              )
            ) AS fits
        FROM quarter_ends
        JOIN cumulative AS this_year
          ON this_year.cik = quarter_ends.cik
          AND this_year.period_end = quarter_ends.period_end
          AND this_year.quarters BETWEEN 1 AND 3
        JOIN full_years AS year
          ON year.cik = this_year.cik
          AND year.concept = this_year.concept
          AND ABS(DATE_DIFF(this_year.period_start, year.period_end, DAY) - 1) <= 4
          AND (
            this_year.period_start = DATE_ADD(year.period_end, INTERVAL 1 DAY) OR NOT this_year.is_derived_fourth_quarter
          )
        JOIN cumulative AS last_year
          ON last_year.cik = year.cik
          AND last_year.concept = year.concept
          AND ABS(DATE_DIFF(last_year.period_start, year.period_start, DAY)) <= 4
          AND (last_year.period_start = year.period_start OR NOT last_year.is_derived_fourth_quarter)
          AND last_year.quarters = this_year.quarters
          AND DATE_DIFF(this_year.period_end, last_year.period_end, DAY) BETWEEN 355 AND 375
          AND (
            last_year.value_kind IN (year.value_kind, 'none_reported')
            OR (last_year.is_confirmed AND year.is_confirmed)
            OR (last_year.is_zero AND year.is_zero)
          )
          AND IFNULL(last_year.basis = year.basis, TRUE)
        JOIN longest_parts AS part
          ON part.cik = last_year.cik
          AND part.concept = last_year.concept
          AND part.period_start = last_year.period_start
          AND (
            part.value_kind IN (year.value_kind, 'none_reported')
            OR (part.is_confirmed AND year.is_confirmed)
            OR (part.is_zero AND year.is_zero)
          )
          AND IFNULL(part.basis = year.basis, TRUE)
        LEFT JOIN exceeded_years AS exceeded
          ON exceeded.cik = year.cik
          AND exceeded.concept = year.concept
          AND exceeded.period_start = year.period_start
          AND exceeded.period_end = year.period_end
          AND last_year.period_start != year.period_start
        WHERE exceeded.cik IS NULL
      )
      QUALIFY ROW_NUMBER() OVER (
        PARTITION BY cik, period_end, concept
        ORDER BY
          has_transition_period, days_between_starts, year_end DESC, computed_at DESC, year_start DESC, filing_id DESC,
          ends_on_same_day DESC, last_year_filed DESC, last_year_end DESC, last_year_start DESC, this_year_start DESC
      ) = 1
    )
    WHERE fits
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
      -- The sources of the revenue, then those of the cost with the opposite sign. If one line has no
      -- source, the list is empty, because the other line alone does not explain the value.
      IF(
        ARRAY_LENGTH(revenue.sources) = 0 OR ARRAY_LENGTH(cost.sources) = 0,
        [],
        ARRAY_CONCAT(revenue.sources, ARRAY(
          SELECT AS STRUCT
            -part.sign AS sign, part.rule, part.inputs, part.concept, part.year_to_date_difference
          FROM UNNEST(cost.sources) AS part WITH OFFSET AS position
          ORDER BY position
        ))
      ) AS sources,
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
  ),
  four_quarter_sums AS (
    -- The quarter ends where each of the last four quarter ends has a value of the concept, by the rule of `screener`.
    -- Only the lines of `transition_years` need them.
    SELECT ends.cik, years.concept, ends.period_end
    FROM quarter_ends AS ends
    JOIN (SELECT DISTINCT cik, concept FROM transition_years) AS years ON years.cik = ends.cik
    LEFT JOIN with_gross_profit AS line
      ON line.cik = ends.cik
      AND line.block = 'quarterly'
      AND line.period_end = ends.period_end
      AND line.concept = years.concept
    WHERE TRUE
    QUALIFY COUNT(line.trailing_value) OVER four_quarters = 4
      AND DATE_DIFF(ends.period_end, MIN(ends.period_end) OVER four_quarters, DAY) BETWEEN 250 AND 290
    WINDOW four_quarters AS (
      PARTITION BY ends.cik, years.concept ORDER BY ends.period_end ROWS BETWEEN 3 PRECEDING AND CURRENT ROW
    )
  )
SELECT cik, block, period_end, concept, value, derived, filing_id, filed, trailing_value, sources
FROM with_gross_profit
UNION ALL
-- `OperatingExpenses` is no line with facts.
SELECT cik, block, period_end, concept, value, derived, filing_id, filed, trailing_value, [] AS sources
FROM operating_expenses
UNION ALL
SELECT cik, 'trailing' AS block, period_end, concept, value, TRUE AS derived, filing_id, filed, NULL AS trailing_value, [] AS sources
FROM trailing_years
-- The twelve months from a transition period fill a gap only. They never take the place of a sum of four quarters.
WHERE NOT (
  has_transition_period
  AND EXISTS (
    SELECT 1
    FROM four_quarter_sums AS total
    WHERE total.cik = trailing_years.cik
      AND total.concept = trailing_years.concept
      AND total.period_end = trailing_years.period_end
  )
)

-- Table: segments. Inputs: gold.mirror_standardized_facts, gold.mirror_segment_axes, gold.mirror_filings, gold.statement_periods, gold.mirror_member_labels, gold.mirror_filing_templates. Tickets: STA-771, STA-824, STA-850, STA-877, STA-1019, STA-1144.
-- One row per segment value of a fiscal year: per CIK, axis, parent member, member, and fiscal year end.
-- `gold/DESIGN.md`, "`segments`", defines each rule of this query.
WITH
  -- The pairs of an axis and a member with the role `segment`, such as `OperatingSegments` of
  -- `ConsolidationItems`.
  segment_roles AS (
    SELECT IFNULL(ARRAY_AGG(STRUCT(axis, member)), []) AS pairs
    FROM `${gold}.mirror_segment_axes`
    WHERE member_role = 'segment'
  ),
  -- The kind of each segment axis, such as `product` of `ProductOrService`.
  axis_kinds AS (
    SELECT IFNULL(ARRAY_AGG(STRUCT(axis, axis_kind)), []) AS kinds
    FROM `${gold}.mirror_segment_axes`
    WHERE member IS NULL
  ),
  -- Each one-year `Revenue` or `OperatingIncome` value with its own pairs: the pairs of its
  -- dimensions that are not pairs of `segment_roles`, each with the kind of its axis. `fact` is the
  -- filed fact that the value copies. Silver copies the amount of the input under an alias rule and a
  -- part rule. No other rule that copies one fact gives a segment value, so only these two give a fact.
  own_pairs AS (
    SELECT
      facts.*,
      IF(
        ARRAY_LENGTH(facts.inputs) = 1
          AND REGEXP_CONTAINS(facts.rule, r'^us-gaap/(alias|part)/')
          AND facts.inputs[SAFE_OFFSET(0)].period_end = facts.period_end
          AND facts.inputs[SAFE_OFFSET(0)].quarters = facts.quarters,
        STRUCT(
          facts.filing_id,
          facts.rule,
          facts.inputs[OFFSET(0)].element,
          facts.period_start,
          facts.period_end,
          facts.dimensions
        ),
        NULL
      ) AS fact,
      ARRAY(
        SELECT AS STRUCT
          dimension.item.axis,
          dimension.item.member,
          (SELECT kind.axis_kind FROM UNNEST(axis_kinds.kinds) AS kind WHERE kind.axis = dimension.item.axis LIMIT 1)
            AS axis_kind
        FROM UNNEST(facts.dimensions) AS dimension
        WHERE dimension.item NOT IN UNNEST(segment_roles.pairs)
      ) AS pairs
    FROM `${gold}.mirror_standardized_facts` AS facts
    CROSS JOIN segment_roles
    CROSS JOIN axis_kinds
    WHERE facts.quarters = 4
      AND facts.value IS NOT NULL
      AND facts.concept IN ('Revenue', 'OperatingIncome')
  ),
  -- The segment facts. A value with one own pair of the kind `business_segment`, `geography`, or
  -- `product` is an entry of that axis with no parent. A value with two own pairs, one of the kind
  -- `product` or `subsegment` and one of the kind `business_segment`, is an entry of the first
  -- pair, and the member of the second pair is its parent. A `subsegment` value without a parent
  -- stays out.
  segment_facts AS (
    SELECT
      own_pairs.cik,
      own_pairs.filing_id,
      filings.filed,
      filings.accepted,
      own_pairs.period_end,
      own_pairs.value,
      own_pairs.fact,
      ARRAY_LENGTH(own_pairs.dimensions) AS dimension_count,
      IF(own_pairs.concept = 'OperatingIncome', 'operating_income', 'revenue') AS measure,
      CASE entry.axis_kind
        WHEN 'business_segment' THEN 'business'
        WHEN 'geography' THEN 'geographic'
        ELSE entry.axis_kind
      END AS axis,
      entry.axis AS filed_axis,
      entry.member,
      parent.member AS parent_member,
      -- The key of the parent: the key of step 4 of its member, so a renamed parent stays one parent.
      IFNULL(
        LOWER(REGEXP_REPLACE(REGEXP_REPLACE(parent.member, r'\.$', ''), r'(Segments|Segment|Member)$', '')),
        ''
      ) AS parent_key
    FROM own_pairs
    CROSS JOIN UNNEST(own_pairs.pairs) AS entry
    LEFT JOIN UNNEST(own_pairs.pairs) AS parent
      ON parent.axis_kind = 'business_segment'
      AND parent.axis != entry.axis
    LEFT JOIN `${gold}.mirror_filings` AS filings ON filings.filing_id = own_pairs.filing_id
    WHERE (
        ARRAY_LENGTH(own_pairs.pairs) = 1
        AND entry.axis_kind IN ('business_segment', 'geography', 'product')
      )
      OR (
        ARRAY_LENGTH(own_pairs.pairs) = 2
        AND entry.axis_kind IN ('product', 'subsegment')
        AND parent.member IS NOT NULL
      )
  ),
  -- The fiscal year of a segment date: the nearest annual period end of the company within
  -- 7 days, so each `fiscal_year_end` is a date of `financials.annual.period_ends`.
  fiscal_years AS (
    SELECT
      dates.cik,
      dates.period_end,
      periods.period_end AS fiscal_year_end
    FROM (SELECT DISTINCT cik, period_end FROM segment_facts) AS dates
    JOIN `${gold}.statement_periods` AS periods
      ON periods.cik = dates.cik
      AND periods.block = 'annual'
      AND ABS(DATE_DIFF(periods.period_end, dates.period_end, DAY)) <= 7
    WHERE periods.period_end >= DATE '2015-01-01'
    QUALIFY ROW_NUMBER() OVER (
      PARTITION BY dates.cik, dates.period_end
      ORDER BY ABS(DATE_DIFF(periods.period_end, dates.period_end, DAY)), periods.period_end DESC
    ) = 1
  ),
  dated_facts AS (
    SELECT
      segment_facts.*,
      fiscal_years.fiscal_year_end
    FROM segment_facts
    JOIN fiscal_years USING (cik, period_end)
  ),
  -- Per company, axis, and fiscal year, the latest filing that reports the axis for that year.
  -- All members of the year come from that filing, with every parent, so a recast year shows one
  -- set of segments. A filing with a revenue fact on the axis wins over a filing with only operating
  -- income facts, so a later filing that repeats only the operating income of a year does not drop
  -- its revenue. So a recast replaces the members only in the years for which the new filing
  -- reports revenue.
  latest_filings AS (
    SELECT cik, axis, fiscal_year_end, filing_id AS latest_filing_id
    FROM dated_facts
    GROUP BY cik, axis, fiscal_year_end, filing_id
    QUALIFY ROW_NUMBER() OVER (
      PARTITION BY cik, axis, fiscal_year_end
      ORDER BY LOGICAL_OR(measure = 'revenue') DESC, MAX(filed) DESC, MAX(accepted) DESC, filing_id DESC
    ) = 1
  ),
  -- If the filing reports two filed axes of one kind for one parent, the filed axis with a revenue
  -- fact wins, then the one whose name sorts first. Each parent picks its own filed axis, so the
  -- parts of two segments on two axes both count.
  latest_filings_axes AS (
    SELECT cik, axis, parent_key, fiscal_year_end, latest_filing_id, filed_axis
    FROM dated_facts
    JOIN latest_filings USING (cik, axis, fiscal_year_end)
    WHERE dated_facts.filing_id = latest_filings.latest_filing_id
    GROUP BY cik, axis, parent_key, fiscal_year_end, latest_filing_id, filed_axis
    QUALIFY ROW_NUMBER() OVER (
      PARTITION BY cik, axis, parent_key, fiscal_year_end
      ORDER BY LOGICAL_OR(measure = 'revenue') DESC, filed_axis
    ) = 1
  ),
  -- The members of the latest filing. Silver keeps one value per key, from the newest filing that
  -- reports it. So a value of such a member can come from any filing. `segment_values` picks one.
  latest_members AS (
    SELECT DISTINCT cik, axis, parent_key, fiscal_year_end, filed_axis, member, latest_filing_id
    FROM dated_facts
    JOIN latest_filings_axes AS latest_filings USING (cik, axis, parent_key, fiscal_year_end, filed_axis)
    WHERE dated_facts.filing_id = latest_filings.latest_filing_id
  ),
  latest_facts AS (
    SELECT
      dated_facts.*,
      latest_members.latest_filing_id,
      -- Members that differ only by a final `Segment`, `Segments`, or `Member`, a final period,
      -- or the case of letters name one renamed segment.
      LOWER(REGEXP_REPLACE(REGEXP_REPLACE(dated_facts.member, r'\.$', ''), r'(Segments|Segment|Member)$', ''))
        AS segment_key
    FROM dated_facts
    JOIN latest_members USING (cik, axis, parent_key, fiscal_year_end, filed_axis, member)
  ),
  -- A renamed segment shows the member of its earliest fiscal year, so the member of a segment
  -- stays the same when the company renames it.
  shown_members AS (
    SELECT cik, axis, parent_key, segment_key, member AS shown_member
    FROM latest_facts
    QUALIFY ROW_NUMBER() OVER (
      PARTITION BY cik, axis, parent_key, segment_key
      ORDER BY fiscal_year_end, filed, member
    ) = 1
  ),
  -- One value per segment, fiscal year, and measure. In order: the fact of the shown member, the
  -- fact of the latest filing, the fact with fewer dimensions, and the higher value win.
  segment_values AS (
    SELECT
      latest_facts.cik,
      latest_facts.axis,
      latest_facts.parent_key,
      latest_facts.parent_member,
      shown_members.shown_member AS member,
      latest_facts.fiscal_year_end,
      latest_facts.filed,
      latest_facts.measure,
      latest_facts.value,
      latest_facts.fact
    FROM latest_facts
    JOIN shown_members USING (cik, axis, parent_key, segment_key)
    QUALIFY ROW_NUMBER() OVER (
      PARTITION BY latest_facts.cik, latest_facts.axis, latest_facts.parent_key, shown_members.shown_member,
        latest_facts.fiscal_year_end, latest_facts.measure
      ORDER BY
        latest_facts.member = shown_members.shown_member DESC,
        latest_facts.filing_id = latest_facts.latest_filing_id DESC,
        latest_facts.dimension_count,
        latest_facts.value DESC
    ) = 1
  ),
  segments AS (
    SELECT
      cik,
      axis,
      parent_key,
      member,
      fiscal_year_end,
      ANY_VALUE(IF(measure = 'revenue', value, NULL)) AS revenue,
      ANY_VALUE(IF(measure = 'operating_income', value, NULL)) AS operating_income,
      ANY_VALUE(IF(measure = 'revenue', fact, NULL)) AS revenue_fact,
      ANY_VALUE(IF(measure = 'operating_income', fact, NULL)) AS operating_income_fact
    FROM segment_values
    GROUP BY cik, axis, parent_key, member, fiscal_year_end
  ),
  -- The currency of each company, by the same rule as in `statement_lines`.
  currencies AS (
    SELECT cik, ARRAY_AGG(unit ORDER BY latest_end DESC, latest_assets_end DESC, unit LIMIT 1)[OFFSET(0)] AS currency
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
    WHERE latest_end IS NOT NULL
    GROUP BY cik
  ),
  -- The one-year `Revenue` of each company, in its currency.
  -- If two years with one end differ in their start, the larger value counts. It gives the smaller
  -- excess, so step 6 keeps more entries.
  company_revenues AS (
    SELECT facts.cik, facts.period_end, MAX(facts.value) AS value
    FROM `${gold}.mirror_standardized_facts` AS facts
    JOIN currencies ON currencies.cik = facts.cik AND currencies.currency = facts.unit
    WHERE facts.concept = 'Revenue'
      AND ARRAY_LENGTH(facts.dimensions) = 0
      AND facts.value IS NOT NULL
      AND facts.quarters = 4
    GROUP BY facts.cik, facts.period_end
  ),
  -- Step 6: the years in which the entries of an axis add up to more than 1.01 times the revenue of
  -- the company. `tolerance` is the rounding unit of the values: a million, a thousand, or one. A
  -- year with more than 12 entries stays as filed, because its subsets are too many to test. Of two
  -- equal entries, the one without an operating income comes first, so step 6 keeps the other one.
  overlap_years AS (
    SELECT
      segments.cik,
      segments.axis,
      segments.fiscal_year_end,
      revenue_lines.value AS company_revenue,
      SUM(segments.revenue) AS total_revenue,
      CASE
        WHEN LOGICAL_AND(MOD(segments.revenue, 1000000) = 0) AND MOD(revenue_lines.value, 1000000) = 0 THEN 1000000
        WHEN LOGICAL_AND(MOD(segments.revenue, 1000) = 0) AND MOD(revenue_lines.value, 1000) = 0 THEN 1000
        ELSE 1
      END AS tolerance,
      ARRAY_AGG(
        STRUCT(segments.member, segments.revenue)
        ORDER BY segments.revenue DESC, segments.operating_income IS NOT NULL, segments.member
      ) AS entries
    FROM segments
    JOIN company_revenues AS revenue_lines
      ON revenue_lines.cik = segments.cik
      AND revenue_lines.period_end = segments.fiscal_year_end
    WHERE segments.parent_key = ''
      AND segments.revenue > 0
      AND revenue_lines.value > 0
    GROUP BY segments.cik, segments.axis, segments.fiscal_year_end, revenue_lines.value
    HAVING COUNT(*) BETWEEN 2 AND 12
      AND SUM(segments.revenue) > 1.01 * revenue_lines.value
  ),
  -- Each entry of such a year with its position by revenue, the largest first.
  overlap_entries AS (
    SELECT overlap_years.* EXCEPT (entries), position, entry.member, entry.revenue
    FROM overlap_years
    CROSS JOIN UNNEST(entries) AS entry WITH OFFSET AS position
  ),
  -- Each subset of the entries of such a year. Bit `position` of `subset` is 1 if the subset holds
  -- the entry.
  entry_subsets AS (
    SELECT
      cik,
      axis,
      fiscal_year_end,
      subset,
      (
        SELECT SUM(entry.revenue)
        FROM UNNEST(entries) AS entry WITH OFFSET AS position
        WHERE (subset >> position) & 1 = 1
      ) AS subset_revenue
    FROM overlap_years
    CROSS JOIN UNNEST(GENERATE_ARRAY(1, (1 << ARRAY_LENGTH(entries)) - 1)) AS subset
  ),
  -- The entries that equal the sum of entries after them.
  sum_entries AS (
    SELECT DISTINCT
      overlap_entries.cik,
      overlap_entries.axis,
      overlap_entries.fiscal_year_end,
      overlap_entries.position
    FROM overlap_entries
    JOIN entry_subsets
      ON entry_subsets.cik = overlap_entries.cik
      AND entry_subsets.axis = overlap_entries.axis
      AND entry_subsets.fiscal_year_end = overlap_entries.fiscal_year_end
    WHERE entry_subsets.subset & ((1 << (overlap_entries.position + 1)) - 1) = 0
      AND ABS(entry_subsets.subset_revenue - overlap_entries.revenue) <= overlap_entries.tolerance
  ),
  -- A total is an entry of `sum_entries`, or the only entry that is at least the revenue of the
  -- company while two or more others add up to that revenue within 5 %. The entries must exceed the
  -- revenue by half of the total or more, and the rest must cover 95 % of the revenue.
  total_entries AS (
    SELECT
      entries.*,
      SUM(entries.revenue) OVER (
        PARTITION BY entries.cik, entries.axis, entries.fiscal_year_end
        ORDER BY entries.position
      ) AS running_revenue,
      SUM(entries.revenue) OVER (
        PARTITION BY entries.cik, entries.axis, entries.fiscal_year_end
      ) AS all_totals_revenue
    FROM (
      SELECT
        *,
        COUNT(*) OVER (PARTITION BY cik, axis, fiscal_year_end) AS entry_count,
        COUNTIF(revenue >= company_revenue) OVER (PARTITION BY cik, axis, fiscal_year_end) AS whole_count
      FROM overlap_entries
    ) AS entries
    LEFT JOIN sum_entries USING (cik, axis, fiscal_year_end, position)
    WHERE entries.total_revenue - entries.company_revenue >= 0.5 * entries.revenue
      AND entries.total_revenue - entries.revenue >= 0.95 * entries.company_revenue
      AND (
        sum_entries.cik IS NOT NULL
        OR (
          entries.whole_count = 1
          AND entries.entry_count >= 3
          AND entries.revenue >= entries.company_revenue
          AND entries.total_revenue - entries.revenue <= 1.05 * entries.company_revenue
        )
      )
  ),
  -- The totals that go. Without the larger entries of `total_entries`, the rest must still exceed 1.01
  -- times the revenue. If it does not, it must exceed the revenue by more than the rounding unit, and
  -- the entries without any total must equal the revenue. Each total must also pass the two limits again. If a larger entry of `total_entries` stays, each smaller one stays too. Together
  -- with the smaller totals, a total must explain half of the excess that is left, because a small entry
  -- can equal a sum by chance.
  dropped_totals AS (
    SELECT cik, axis, fiscal_year_end, member
    FROM total_entries
    WHERE (
        total_revenue - (running_revenue - revenue) > 1.01 * company_revenue
        OR (
          total_revenue - (running_revenue - revenue) - company_revenue > tolerance
          AND ABS(total_revenue - all_totals_revenue - company_revenue) <= tolerance
        )
      )
      AND total_revenue - (running_revenue - revenue) - company_revenue >= 0.5 * revenue
      AND total_revenue - running_revenue >= 0.95 * company_revenue
    QUALIFY SUM(revenue) OVER (
      PARTITION BY cik, axis, fiscal_year_end
      ORDER BY position
      ROWS BETWEEN CURRENT ROW AND UNBOUNDED FOLLOWING
    ) >= 0.5 * (total_revenue - (running_revenue - revenue) - company_revenue)
  ),
  -- A year without a total can have entries inside another entry. Without these inner entries, the
  -- rest adds up to the revenue of the company. Exactly one other entry, the outer entry, is as
  -- large as they are, and they make up 90 % of it. The smallest set of inner entries wins.
  nested_entries AS (
    SELECT
      overlap_entries.cik,
      overlap_entries.axis,
      overlap_entries.fiscal_year_end,
      ANY_VALUE(overlap_entries.member) AS outer_member,
      entry_subsets.subset AS inner_subset
    FROM overlap_entries
    JOIN entry_subsets
      ON entry_subsets.cik = overlap_entries.cik
      AND entry_subsets.axis = overlap_entries.axis
      AND entry_subsets.fiscal_year_end = overlap_entries.fiscal_year_end
      AND ABS(overlap_entries.total_revenue - entry_subsets.subset_revenue - overlap_entries.company_revenue)
        <= overlap_entries.tolerance
      AND (entry_subsets.subset >> overlap_entries.position) & 1 = 0
      AND overlap_entries.revenue >= entry_subsets.subset_revenue
    LEFT JOIN dropped_totals
      ON dropped_totals.cik = overlap_entries.cik
      AND dropped_totals.axis = overlap_entries.axis
      AND dropped_totals.fiscal_year_end = overlap_entries.fiscal_year_end
    WHERE dropped_totals.cik IS NULL
    GROUP BY
      overlap_entries.cik,
      overlap_entries.axis,
      overlap_entries.fiscal_year_end,
      entry_subsets.subset,
      entry_subsets.subset_revenue
    HAVING COUNT(*) = 1
      AND entry_subsets.subset_revenue >= 0.9 * MAX(overlap_entries.revenue)
    QUALIFY ROW_NUMBER() OVER (
      PARTITION BY overlap_entries.cik, overlap_entries.axis, overlap_entries.fiscal_year_end
      ORDER BY BIT_COUNT(entry_subsets.subset), entry_subsets.subset
    ) = 1
  ),
  -- The entries that go: each total, and one side of a nested pair. On the axis `business` the outer
  -- entry goes, because the inner entries are the segments. On another axis the inner entries go,
  -- because the outer regions or products add up to the revenue of the company.
  dropped_entries AS (
    SELECT cik, axis, fiscal_year_end, member FROM dropped_totals
    UNION DISTINCT
    SELECT cik, axis, fiscal_year_end, overlap_entries.member
    FROM overlap_entries
    JOIN nested_entries USING (cik, axis, fiscal_year_end)
    WHERE IF(
      axis = 'business',
      overlap_entries.member = nested_entries.outer_member,
      (nested_entries.inner_subset >> overlap_entries.position) & 1 = 1
    )
  ),
  -- The entries of step 5 without the entries of `dropped_entries`.
  counted_segments AS (
    SELECT segments.*
    FROM segments
    LEFT JOIN dropped_entries
      ON segments.parent_key = ''
      AND dropped_entries.cik = segments.cik
      AND dropped_entries.axis = segments.axis
      AND dropped_entries.fiscal_year_end = segments.fiscal_year_end
      AND dropped_entries.member = segments.member
    WHERE dropped_entries.member IS NULL
  ),
  -- The filed member of each parent in its earliest fiscal year, as step 4 picks a member.
  filed_parents AS (
    SELECT
      cik,
      parent_key,
      ARRAY_AGG(parent_member ORDER BY fiscal_year_end, filed, parent_member LIMIT 1)[OFFSET(0)] AS filed_parent_member
    FROM segment_values
    WHERE parent_key != ''
    GROUP BY cik, parent_key
  ),
  -- The parent member of each entry: the member that the business entry of the parent shows, so a
  -- renamed parent names the same member as its business entry. A parent with no business entry
  -- keeps its filed member of the earliest fiscal year.
  parented_segments AS (
    SELECT
      counted_segments.*,
      IF(
        counted_segments.parent_key = '',
        NULL,
        COALESCE(parents.shown_member, filed_parents.filed_parent_member)
      ) AS parent_member
    FROM counted_segments
    LEFT JOIN filed_parents USING (cik, parent_key)
    LEFT JOIN shown_members AS parents
      ON parents.cik = counted_segments.cik
      AND parents.axis = 'business'
      AND parents.parent_key = ''
      AND parents.segment_key = counted_segments.parent_key
  ),
  -- The filed label of each segment: the label of the latest filing that reports a member of the
  -- segment and gives that member a label. So a renamed segment takes the label of its newest
  -- member. In that filing, `terseLabel` wins over `label`. A final ` [Member]`, ` [Domain]`, or
  -- ` [Axis]` is dropped.
  filed_labels AS (
    SELECT cik, member, label
    FROM (
      SELECT
        reports.cik,
        reports.shown_member AS member,
        reports.filed,
        reports.accepted,
        reports.filing_id,
        labels.role,
        NULLIF(TRIM(REGEXP_REPLACE(labels.label, r'\s*\[(Member|Domain|Axis)\]$', '')), '') AS label
      FROM (
        SELECT DISTINCT
          latest_facts.cik,
          shown_members.shown_member,
          latest_facts.member AS filed_member,
          latest_facts.filing_id,
          latest_facts.filed,
          latest_facts.accepted
        FROM latest_facts
        JOIN shown_members USING (cik, axis, parent_key, segment_key)
        WHERE latest_facts.filing_id = latest_facts.latest_filing_id
      ) AS reports
      JOIN `${gold}.mirror_member_labels` AS labels
        ON labels.filing_id = reports.filing_id
        AND labels.member = reports.filed_member
    )
    WHERE label IS NOT NULL
    QUALIFY ROW_NUMBER() OVER (
      PARTITION BY cik, member
      ORDER BY filed DESC, accepted DESC, filing_id DESC, role = 'terseLabel' DESC
    ) = 1
  ),
  -- The industry template of each segment, from the filing that `companies.sql` picks among the
  -- filings with a template of a member of the segment. A row of `mirror_filing_templates` names one
  -- pair, so an entry inside a parent has no template.
  segment_templates AS (
    SELECT members.cik, members.axis, members.shown_member AS member, filing_templates.template
    FROM (
      SELECT DISTINCT
        latest_facts.cik,
        latest_facts.axis,
        shown_members.shown_member,
        latest_facts.filed_axis,
        latest_facts.member AS filed_member
      FROM latest_facts
      JOIN shown_members USING (cik, axis, parent_key, segment_key)
      WHERE latest_facts.parent_key = ''
    ) AS members
    JOIN `${gold}.mirror_filing_templates` AS filing_templates
      ON filing_templates.cik = members.cik
      AND filing_templates.axis = members.filed_axis
      AND filing_templates.member = members.filed_member
    JOIN `${gold}.mirror_filings` AS filings ON filings.filing_id = filing_templates.filing_id
    QUALIFY ROW_NUMBER() OVER (
      PARTITION BY members.cik, members.axis, members.shown_member
      ORDER BY
        filings.form IN ('10-K', '10-K/A', '10-KT', '10-KT/A') DESC,
        filings.period_of_report DESC,
        filings.filed DESC,
        filings.accepted DESC,
        filings.accession_number DESC,
        members.filed_axis,
        members.filed_member
    ) = 1
  ),
  -- The rule for a member without a filed label, steps 1 to 4: drop a final period and a final
  -- `Segment`, `Segments`, or `Member`, split the words, write the small words in lowercase, and join
  -- `Mc` with the word after it, so `McLaneCompany` becomes `McLane Company`.
  rule_names AS (
    SELECT
      member,
      REGEXP_REPLACE(ARRAY_TO_STRING(
        ARRAY(
          SELECT
            IF(
              position > 0 AND LOWER(word) IN ('and', 'of', 'the', 'for', 'in'),
              LOWER(word),
              word
            )
          FROM UNNEST(
            SPLIT(
              REGEXP_REPLACE(
                REGEXP_REPLACE(
                  REGEXP_REPLACE(
                    COALESCE(
                      NULLIF(REGEXP_REPLACE(REGEXP_REPLACE(member, r'\.$', ''), r'(Segments|Segment|Member)$', ''), ''),
                      member
                    ),
                    r'([a-z])([A-Z])',
                    r'\1 \2'
                  ),
                  r'([A-Z]{2,})([A-Z][a-z])',
                  r'\1 \2'
                ),
                r'([A-Za-z])([0-9])',
                r'\1 \2'
              ),
              ' '
            )
          ) AS word WITH OFFSET AS position
          ORDER BY position
        ),
        ' '
      ), r'\bMc ([A-Z])', r'Mc\1') AS full_name
    FROM (SELECT DISTINCT member FROM segments)
  ),
  -- The full name of each member of a company: its filed label, else the name of the rule.
  full_names AS (
    SELECT
      members.cik,
      members.member,
      COALESCE(filed_labels.label, rule_names.full_name) AS full_name,
      IF(filed_labels.label IS NULL, 'rule', 'filed') AS name_source
    FROM (SELECT DISTINCT cik, member FROM segments) AS members
    LEFT JOIN filed_labels USING (cik, member)
    JOIN rule_names USING (member)
  ),
  -- Step 5: a name over 24 characters keeps its leading whole words that fit in 23 characters,
  -- or the first 23 characters of its first word, and ends with `…`.
  short_names AS (
    SELECT
      cik,
      member,
      full_name,
      name_source,
      IF(
        CHAR_LENGTH(full_name) <= 24,
        full_name,
        CONCAT(
          COALESCE(REGEXP_EXTRACT(full_name, r'^(.{1,23}) '), SUBSTR(full_name, 1, 23)),
          '…'
        )
      ) AS name
    FROM full_names
  )
SELECT
  segments.cik,
  segments.axis,
  segments.parent_member,
  segments.member,
  short_names.name,
  short_names.full_name,
  short_names.name_source,
  segments.fiscal_year_end,
  segments.revenue,
  segments.operating_income,
  segment_templates.template,
  segments.revenue_fact,
  segments.operating_income_fact
FROM parented_segments AS segments
JOIN short_names USING (cik, member)
LEFT JOIN segment_templates
  ON segment_templates.cik = segments.cik
  AND segment_templates.axis = segments.axis
  AND segment_templates.member = segments.member
  AND segments.parent_key = ''

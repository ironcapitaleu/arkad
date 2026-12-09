-- Table: segments. Inputs: gold.mirror_standardized_facts, gold.mirror_segment_axes, gold.mirror_filings, gold.statement_periods, gold.mirror_member_labels. Ticket: STA-771.
-- One row per segment value of a fiscal year: per CIK, axis, member, and fiscal year end.
-- `gold/DESIGN.md`, "`segments`", defines each rule of this query.
WITH
  -- The pairs of an axis and a member with the role `segment`, such as `OperatingSegments` of
  -- `ConsolidationItems`.
  segment_roles AS (
    SELECT IFNULL(ARRAY_AGG(STRUCT(axis, member)), []) AS pairs
    FROM `${gold}.mirror_segment_axes`
    WHERE member_role = 'segment'
  ),
  -- The segment facts: a one-year `Revenue` or `OperatingIncome` value with one member of a
  -- segment axis of the kind `business_segment` or `geography`. Each other pair of its dimensions
  -- is a pair of `segment_roles`.
  segment_facts AS (
    SELECT
      facts.cik,
      facts.filing_id,
      filings.filed,
      filings.accepted,
      facts.period_end,
      facts.value,
      ARRAY_LENGTH(facts.dimensions) AS dimension_count,
      IF(facts.concept = 'OperatingIncome', 'operating_income', 'revenue') AS measure,
      IF(axes.axis_kind = 'business_segment', 'business', 'geographic') AS axis,
      dimension.item.axis AS filed_axis,
      dimension.item.member
    FROM `${gold}.mirror_standardized_facts` AS facts
    CROSS JOIN UNNEST(facts.dimensions) AS dimension
    JOIN `${gold}.mirror_segment_axes` AS axes
      ON axes.axis = dimension.item.axis
      AND axes.member IS NULL
      AND axes.axis_kind IN ('business_segment', 'geography')
    CROSS JOIN segment_roles
    LEFT JOIN `${gold}.mirror_filings` AS filings ON filings.filing_id = facts.filing_id
    WHERE facts.quarters = 4
      AND facts.value IS NOT NULL
      AND facts.concept IN ('Revenue', 'OperatingIncome')
      AND (
        SELECT COUNTIF(other.item NOT IN UNNEST(segment_roles.pairs))
        FROM UNNEST(facts.dimensions) AS other
      ) = 1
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
  -- All members of the year come from that filing, so a recast year shows one set of segments.
  -- A filing with a revenue fact on the axis wins over a filing with only operating income facts,
  -- so a later filing that repeats only the operating income of a year does not drop its revenue.
  -- So a recast replaces the members only in the years for which the new filing reports revenue.
  -- If the filing reports two filed axes of one kind for the year, the filed axis whose name
  -- sorts first counts.
  latest_filings AS (
    SELECT cik, axis, fiscal_year_end, filing_id AS latest_filing_id, filed_axis
    FROM dated_facts
    GROUP BY cik, axis, fiscal_year_end, filing_id, filed_axis
    QUALIFY ROW_NUMBER() OVER (
      PARTITION BY cik, axis, fiscal_year_end
      ORDER BY LOGICAL_OR(measure = 'revenue') DESC, MAX(filed) DESC, MAX(accepted) DESC, filing_id DESC, filed_axis
    ) = 1
  ),
  -- The members of the latest filing. Silver keeps one value per key, from the newest filing that
  -- reports it. So a value of such a member can come from any filing. `segment_values` picks one.
  latest_members AS (
    SELECT DISTINCT cik, axis, fiscal_year_end, filed_axis, member, latest_filing_id
    FROM dated_facts
    JOIN latest_filings USING (cik, axis, fiscal_year_end, filed_axis)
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
    JOIN latest_members USING (cik, axis, fiscal_year_end, filed_axis, member)
  ),
  -- A renamed segment shows the member of its earliest fiscal year, so the member of a segment
  -- stays the same when the company renames it.
  shown_members AS (
    SELECT cik, axis, segment_key, member AS shown_member
    FROM latest_facts
    QUALIFY ROW_NUMBER() OVER (
      PARTITION BY cik, axis, segment_key
      ORDER BY fiscal_year_end, filed, member
    ) = 1
  ),
  -- One value per segment, fiscal year, and measure. In order: the fact of the shown member, the
  -- fact of the latest filing, the fact with fewer dimensions, and the higher value win.
  segment_values AS (
    SELECT
      latest_facts.cik,
      latest_facts.axis,
      shown_members.shown_member AS member,
      latest_facts.fiscal_year_end,
      latest_facts.measure,
      latest_facts.value
    FROM latest_facts
    JOIN shown_members USING (cik, axis, segment_key)
    QUALIFY ROW_NUMBER() OVER (
      PARTITION BY latest_facts.cik, latest_facts.axis, shown_members.shown_member,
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
      member,
      fiscal_year_end,
      ANY_VALUE(IF(measure = 'revenue', value, NULL)) AS revenue,
      ANY_VALUE(IF(measure = 'operating_income', value, NULL)) AS operating_income
    FROM segment_values
    GROUP BY cik, axis, member, fiscal_year_end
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
        JOIN shown_members USING (cik, axis, segment_key)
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
  -- The rule for a member without a filed label, steps 1 to 3: drop a final period and a final
  -- `Segment`, `Segments`, or `Member`, split the words, and write the small words in lowercase.
  rule_names AS (
    SELECT
      member,
      ARRAY_TO_STRING(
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
      ) AS full_name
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
  -- Step 4: a name over 24 characters keeps its leading whole words that fit in 23 characters,
  -- or the first 23 characters of its first word, and ends with `…`.
  short_names AS (
    SELECT
      cik,
      member,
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
  segments.member,
  short_names.name,
  short_names.name_source,
  segments.fiscal_year_end,
  segments.revenue,
  segments.operating_income
FROM segments
JOIN short_names USING (cik, member)

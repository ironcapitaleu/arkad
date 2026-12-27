-- Table: share_counts. Inputs: gold.mirror_share_counts, gold.mirror_filings, gold.mirror_member_labels. Tickets: STA-898, STA-1147.
-- One row per share count of a company as filed: per CIK, concept, place, member, and period.
-- gold/DESIGN.md, "`share_counts`", holds the rules. No step adds up counts or adjusts a value for a
-- split.
WITH
  -- The counts of each filing, concept, and period, from one silver unit: the instance unit, else
  -- the latest unit. A blocked count of that unit gets no value from the other unit. An amendment
  -- counts for nothing, as in `shares.sql`. `mirror_share_counts` holds no total that silver computes.
  facts AS (
    SELECT
      share_count.cik,
      share_count.filing_id,
      share_count.concept,
      share_count.kind,
      share_count.measure,
      share_count.place,
      share_count.axis,
      share_count.member,
      share_count.element,
      share_count.period_start,
      share_count.period_end,
      share_count.value,
      share_count.filed,
      share_count.accepted
    FROM `${gold}.mirror_share_counts` AS share_count
    WHERE share_count.period_end >= '2014-01-01'
      AND NOT EXISTS (
        SELECT 1
        FROM `${gold}.mirror_filings` AS filing
        WHERE filing.filing_id = share_count.filing_id
          AND filing.is_amendment
      )
    QUALIFY RANK() OVER (
      PARTITION BY
        share_count.cik, share_count.filing_id, share_count.concept,
        share_count.period_start, share_count.period_end
      ORDER BY IF(share_count.source = 'instance', 0, 1), share_count.unit_key DESC
    ) = 1
  ),
  -- The value of the latest filing for each period. A blocked count has no value and drops out, so an
  -- earlier filing can give the value.
  latest AS (
    SELECT *
    FROM facts
    WHERE value IS NOT NULL
    QUALIFY ROW_NUMBER() OVER (
      PARTITION BY cik, concept, place, member, period_start, period_end
      ORDER BY filed DESC, accepted DESC, filing_id DESC
    ) = 1
  ),
  -- The label of each member, by the rule of `shares.sql`: the label of the latest filing that
  -- reports the member and labels it. In that filing, `terseLabel` wins over `label`. A final
  -- ` [Member]` or ` [Domain]` is dropped.
  filed_labels AS (
    SELECT cik, member, label
    FROM (
      SELECT
        facts.cik,
        facts.member,
        facts.filed,
        facts.accepted,
        facts.filing_id,
        labels.role,
        NULLIF(TRIM(REGEXP_REPLACE(labels.label, r'\s*\[(Member|Domain)\]$', '')), '') AS label
      FROM facts
      JOIN `${gold}.mirror_member_labels` AS labels
        ON labels.filing_id = facts.filing_id
        AND labels.member = facts.member
    )
    WHERE label IS NOT NULL
    QUALIFY ROW_NUMBER() OVER (
      PARTITION BY cik, member
      ORDER BY filed DESC, accepted DESC, filing_id DESC, role = 'terseLabel' DESC
    ) = 1
  )
SELECT
  latest.cik,
  latest.concept,
  latest.kind,
  latest.measure,
  latest.place,
  latest.member,
  -- The filed label, else the words of the member, split as in `shares.sql`. Null without a member.
  COALESCE(
    filed_labels.label,
    REGEXP_REPLACE(
      REGEXP_REPLACE(
        REGEXP_REPLACE(latest.member, r'([a-z])([A-Z])', r'\1 \2'),
        r'([A-Z])([A-Z][a-z])',
        r'\1 \2'
      ),
      r'([A-Za-z])([0-9])',
      r'\1 \2'
    )
  ) AS name,
  latest.period_start,
  latest.period_end,
  latest.value,
  latest.filed,
  latest.filing_id,
  latest.axis,
  latest.element
FROM latest
LEFT JOIN filed_labels USING (cik, member)

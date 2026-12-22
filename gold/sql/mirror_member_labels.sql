-- Table: mirror_member_labels. Inputs: silver.member_labels, gold.mirror_standardized_facts, gold.mirror_share_totals, gold.mirror_share_counts. Tickets: STA-764, STA-848, STA-904.
-- One row per filing, member, and label role, for each member that a fact of
-- `mirror_standardized_facts`, a class of `mirror_share_totals`, or a row of `mirror_share_counts`
-- names. The rule of one row is in `gold/DESIGN.md`, "Current Rows".
SELECT
  labels.filing_id,
  LPAD(labels.entity_id, 10, '0') AS cik,
  labels.member,
  labels.role,
  labels.label
FROM `${silver}.member_labels` AS labels
-- Silver writes only these two roles. The filter keeps any other role out of `segments.sql`.
WHERE labels.role IN ('label', 'terseLabel')
  AND (
    EXISTS (
      SELECT 1
      FROM `${gold}.mirror_standardized_facts` AS facts, UNNEST(facts.dimensions) AS dimension
      WHERE facts.filing_id = labels.filing_id
        AND dimension.item.member = labels.member
    )
    OR EXISTS (
      SELECT 1
      FROM `${gold}.mirror_share_totals` AS share_total, UNNEST(share_total.classes) AS class
      WHERE share_total.filing_id = labels.filing_id
        AND class.member = labels.member
    )
    OR EXISTS (
      SELECT 1
      FROM `${gold}.mirror_share_counts` AS share_count
      WHERE share_count.filing_id = labels.filing_id
        AND share_count.member = labels.member
    )
  )
-- The row of the instance document wins over a Notes row. On a tie of `loaded_at`, the latest
-- `unit_key` wins, so each rebuild picks the same row.
QUALIFY ROW_NUMBER() OVER (
  PARTITION BY labels.filing_id, labels.member, labels.role
  ORDER BY IF(labels.source = 'instance', 0, 1), labels.loaded_at DESC, labels.unit_key DESC
) = 1

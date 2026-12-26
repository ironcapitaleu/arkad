-- Table: mirror_member_labels. Inputs: silver.member_labels_all_units, gold.mirror_standardized_facts, gold.mirror_share_totals, gold.mirror_share_counts, gold.mirror_customer_shares. Tickets: STA-764, STA-848, STA-904, STA-1093.
-- One row per filing, member, and label role, for each member that a fact of
-- `mirror_standardized_facts`, a class of `mirror_share_totals`, or a row of `mirror_share_counts` or
-- `mirror_customer_shares` names. The rule of one row is in `gold/DESIGN.md`, "Current Rows".
-- The build procedure sets `current_unit_keys` and `current_paths`, the unit keys and the files of
-- the current units. The two filters let BigQuery skip every other folder and file.
SELECT
  labels.filing_id,
  LPAD(labels.entity_id, 10, '0') AS cik,
  labels.member,
  labels.role,
  labels.label
FROM `${silver}.member_labels_all_units` AS labels
WHERE labels.unit_key IN UNNEST(current_unit_keys)
  AND REGEXP_REPLACE(labels._FILE_NAME, r'^gs://[^/]+/', '') IN UNNEST(current_paths)
  -- Silver writes only these two roles. The filter keeps any other role out of `segments.sql`.
  AND labels.role IN ('label', 'terseLabel')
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
    OR EXISTS (
      SELECT 1
      FROM `${gold}.mirror_customer_shares` AS customer_share
      WHERE customer_share.filing_id = labels.filing_id
        AND customer_share.member = labels.member
    )
  )
-- The row of the instance document wins over a Notes row. On a tie of `loaded_at`, the latest
-- `unit_key` wins, so each rebuild picks the same row.
QUALIFY ROW_NUMBER() OVER (
  PARTITION BY labels.filing_id, labels.member, labels.role
  ORDER BY IF(labels.source = 'instance', 0, 1), labels.loaded_at DESC, labels.unit_key DESC
) = 1

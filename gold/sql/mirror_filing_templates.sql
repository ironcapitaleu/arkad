-- Table: mirror_filing_templates. Inputs: silver.filing_templates_all_units. Ticket: STA-877.
-- One row per filing with an industry template, and one row per segment member of a filing with a
-- template of its own. The rule of one row is in `gold/DESIGN.md`, "Current Rows".
-- The build procedure sets `current_unit_keys` and `current_paths`, the unit keys and the files of
-- the current units. The two filters let BigQuery skip every other folder and file.
SELECT
  filing_id,
  LPAD(entity_id, 10, '0') AS cik,
  dimensions[SAFE_OFFSET(0)].item.axis AS axis,
  dimensions[SAFE_OFFSET(0)].item.member AS member,
  template,
  rule
FROM `${silver}.filing_templates_all_units`
WHERE unit_key IN UNNEST(current_unit_keys)
  AND REGEXP_REPLACE(_FILE_NAME, r'^gs://[^/]+/', '') IN UNNEST(current_paths)
  -- Silver writes no pair for the company and one pair for a segment member. The filter keeps a row
  -- with more pairs from passing for the member of its first pair.
  AND ARRAY_LENGTH(dimensions) <= 1
-- The row of the instance document wins over a Notes row. A Notes row counts if no instance row
-- exists, also if only the instance unit lacks its templates. On a tie of `loaded_at`, the latest
-- `unit_key` wins, so each rebuild picks the same row.
QUALIFY ROW_NUMBER() OVER (
  PARTITION BY filing_id, axis, member
  ORDER BY IF(source = 'instance', 0, 1), loaded_at DESC, unit_key DESC
) = 1

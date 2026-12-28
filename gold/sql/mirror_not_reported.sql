-- Table: mirror_not_reported. Inputs: silver.findings_all_units_by_source. Ticket: STA-1142.
-- One row per filing and standard concept that the filing provably does not report.
-- The build procedure sets `current_unit_keys` and `current_paths`, the unit keys and the files of
-- the current units. The two filters let BigQuery skip every other folder and file.
-- A filing can stand in a Notes unit and in an instance unit. Each proof is complete by itself, so one
-- of them is enough.
SELECT DISTINCT
  filing_id,
  LPAD(entity_id, 10, '0') AS cik,
  concept.item AS concept
FROM `${silver}.findings_all_units_by_source`, UNNEST(concepts) AS concept
WHERE unit_key IN UNNEST(current_unit_keys)
  AND REGEXP_REPLACE(_FILE_NAME, r'^gs://[^/]+/', '') IN UNNEST(current_paths)
  AND kind = 'NotReported'
  AND step = 'filing'

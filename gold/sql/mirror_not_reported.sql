-- Table: mirror_not_reported. Inputs: silver.findings_all_units_by_source, mirror_filings. Ticket: STA-1142.
-- One row per filing and standard concept that the filing provably does not report. The rule of the
-- source is in `gold/DESIGN.md`, "Current Rows".
-- The build procedure sets `current_unit_keys` and `current_paths`, the unit keys and the files of
-- the current units. The two filters let BigQuery skip every other folder and file.
SELECT DISTINCT
  findings.filing_id,
  LPAD(findings.entity_id, 10, '0') AS cik,
  concept.item AS concept
FROM `${silver}.findings_all_units_by_source` AS findings
-- The Notes reader sees fewer sums than the instance reader. So a proof counts only if its unit has
-- the source of the current row of the filing.
INNER JOIN `${gold}.mirror_filings` AS filings
  ON filings.filing_id = findings.filing_id AND filings.source = findings.source
CROSS JOIN UNNEST(findings.concepts) AS concept
WHERE findings.unit_key IN UNNEST(current_unit_keys)
  AND REGEXP_REPLACE(_FILE_NAME, r'^gs://[^/]+/', '') IN UNNEST(current_paths)
  AND findings.kind = 'NotReported'

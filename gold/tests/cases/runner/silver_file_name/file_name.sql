-- Table: mirror_share_totals. Inputs: silver.candidates_all_units. Tickets: STA-707, STA-772.
-- One row per candidate of the listed files of the listed units.
-- The script of the case `runner/silver_file_name/`. It is no file of `gold/sql/`.
DECLARE keys ARRAY<STRING> DEFAULT ['2026-12-03'];
DECLARE files ARRAY<STRING> DEFAULT [
  'gs://arkad-dev-516509-datasets/candidates/source=instance/unit_key=2026-12-03/part-b.parquet'
];
INSERT INTO `${gold}.mirror_share_totals` (filing_id, cik, value, rule, source, unit_key)
SELECT
  filing_id,
  LPAD(entity_id, 10, '0'),
  value,
  rule,
  source,
  unit_key
FROM `${silver}.candidates_all_units`
WHERE source = 'instance'
  AND unit_key IN UNNEST(keys)
  AND _FILE_NAME IN UNNEST(files)

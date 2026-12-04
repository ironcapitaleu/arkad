-- Table: mirror_as_is_facts. Inputs: silver.as_is_facts_all_units. Ticket: STA-707.
-- One row per fact of the listed files of the listed units.
-- The script of the case `runner/silver_file_name/`. It is no file of `gold/sql/`.
DECLARE keys ARRAY<STRING> DEFAULT ['2026-12-03'];
DECLARE files ARRAY<STRING> DEFAULT [
  'gs://arkad-dev-516509-datasets/as_is_facts/source=instance/unit_key=2026-12-03/part-b.parquet'
];
INSERT INTO `${gold}.mirror_as_is_facts` (filing_id, cik, concept_name, value_numeric, source, unit_key)
SELECT
  filing_id,
  LPAD(entity_id, 10, '0'),
  concept_name,
  value_numeric,
  source,
  unit_key
FROM `${silver}.as_is_facts_all_units`
WHERE source = 'instance'
  AND unit_key IN UNNEST(keys)
  AND _FILE_NAME IN UNNEST(files)

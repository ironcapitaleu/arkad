-- Findings per kind, source, and year. The year is the year of the first period of the finding.
-- `source` is `notes` or `instance` for a finding of the parse or standardize filing step, and
-- `series` for a finding of the series step. `UndeclaredFamily` and `UnmappedRow` have no period,
-- so their year is null.
SELECT
  kind,
  IFNULL(source, 'series') AS source,
  EXTRACT(YEAR FROM periods[SAFE_OFFSET(0)].item.period_end) AS year,
  COUNT(*) AS findings,
  COUNT(DISTINCT entity_id) AS entities
FROM `silver.findings`
GROUP BY kind, source, year
ORDER BY kind, source, year

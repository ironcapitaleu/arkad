-- Findings per kind, source, and year. The year is the year of the first period of the finding.
-- It reads the series rows, and the filing rows of `UndeclaredFamily`, `UnmappedRow`,
-- `InvalidLabelFile`, `InvalidCalculationFile`, `RoundedValue`, and `NotReported`, which have no series row. The series step copies each `Conflict`, so the query skips its filing row.
-- An entity without standardized facts gets no series run, so its `Conflict` rows do not count.
-- `source` is `notes` or `instance` for the six filing kinds, and `series` for the others. Of the
-- filing kinds, only `RoundedValue` has a period, so the year of the others is null. A series finding counts while it is open,
-- as `silver_layer.md`, "`findings`", defines it: its latest row is not `resolved`.
WITH
  series_findings_now AS (
    SELECT *
    FROM `silver.findings`
    WHERE step = 'series'
    QUALIFY ROW_NUMBER() OVER (
      PARTITION BY kind, entity_scheme, entity_id, TO_JSON_STRING(concepts),
        TO_JSON_STRING(periods), unit, TO_JSON_STRING(dimensions), filing_id, subject,
        IF(kind IN ('RollUpMismatch', 'NegativeOther', 'MixedStarts', 'MixedScopes',
          'RollForwardMismatch', 'SumMismatch'), reason, NULL)
      ORDER BY computed_at DESC, loaded_at DESC
    ) = 1
  ),
  open_findings AS (
    SELECT *
    FROM `silver.findings`
    WHERE step = 'filing' AND kind IN ('UndeclaredFamily', 'UnmappedRow', 'InvalidLabelFile', 'InvalidCalculationFile', 'RoundedValue', 'NotReported')
    UNION ALL
    SELECT *
    FROM series_findings_now
    WHERE change != 'resolved'
  )
SELECT
  kind,
  IFNULL(source, 'series') AS source,
  EXTRACT(YEAR FROM periods[SAFE_OFFSET(0)].item.period_end) AS year,
  COUNT(*) AS findings,
  COUNT(DISTINCT entity_id) AS entities
FROM open_findings
GROUP BY kind, source, year
ORDER BY kind, source, year

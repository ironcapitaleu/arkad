-- Gaps: per form and year, the annual reports and whether silver holds a consolidated value for
-- them. `status` is one of:
-- - `has_values`: a value ends on the period of report.
-- - `values_within_7_days`: a value ends 1 to 7 days from the period of report, as for a filer
--   with a 52-53 week year.
-- - `no_value_at_period_end`: the entity has values, but none near this period of report.
-- - `entity_without_any_value`: the entity has no consolidated value in `standardized_facts`.
WITH
  -- The current row of each key, as `silver_layer.md`, "`standardized_facts`", defines it.
  current_values AS (
    SELECT entity_id, concept, period_start, period_end, quarters, dimensions, change
    FROM `silver.standardized_facts`
    QUALIFY ROW_NUMBER() OVER (
      PARTITION BY entity_scheme, entity_id, concept, period_end, quarters, unit,
        TO_JSON_STRING(dimensions), IF(quarters = 0, period_start, NULL)
      ORDER BY computed_at DESC, loaded_at DESC
    ) = 1
  ),
  values_now AS (
    SELECT *
    FROM current_values
    WHERE change != 'removed'
  ),
  annual_reports AS (
    SELECT DISTINCT entity_id, form, period_of_report
    FROM `silver.filings`
    WHERE form IN ('10-K', '20-F', '40-F') AND period_of_report IS NOT NULL
  ),
  value_ends AS (
    SELECT DISTINCT entity_id, period_end
    FROM values_now
    WHERE ARRAY_LENGTH(dimensions) = 0
  ),
  entities AS (
    SELECT DISTINCT entity_id
    FROM value_ends
  ),
  nearest AS (
    SELECT
      annual_reports.entity_id,
      annual_reports.form,
      annual_reports.period_of_report,
      MIN(ABS(DATE_DIFF(value_ends.period_end, annual_reports.period_of_report, DAY))) AS days_off
    FROM annual_reports
    LEFT JOIN value_ends
      ON value_ends.entity_id = annual_reports.entity_id
      AND value_ends.period_end BETWEEN DATE_SUB(annual_reports.period_of_report, INTERVAL 7 DAY)
        AND DATE_ADD(annual_reports.period_of_report, INTERVAL 7 DAY)
    GROUP BY entity_id, form, period_of_report
  )
SELECT
  nearest.form,
  EXTRACT(YEAR FROM nearest.period_of_report) AS year,
  CASE
    WHEN nearest.days_off = 0 THEN 'has_values'
    WHEN nearest.days_off IS NOT NULL THEN 'values_within_7_days'
    WHEN entities.entity_id IS NOT NULL THEN 'no_value_at_period_end'
    ELSE 'entity_without_any_value'
  END AS status,
  COUNT(*) AS annual_reports
FROM nearest
LEFT JOIN entities USING (entity_id)
GROUP BY form, year, status
ORDER BY form, year, status

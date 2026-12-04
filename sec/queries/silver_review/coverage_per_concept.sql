-- Coverage per standard concept, form, and year. It counts the annual reports (10-K, 20-F, 40-F)
-- with a consolidated value of the concept for the year. A value counts if it is an annual flow
-- (`quarters` 4) or a balance (`quarters` 0 with no start), and if it ends at most 7 days from the
-- period of report. The Notes file rounds the period of report to the nearest month end, so an exact match
-- misses the filers with a 52-53 week year.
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
  concepts AS (
    SELECT DISTINCT concept
    FROM values_now
  ),
  annual_values AS (
    SELECT DISTINCT entity_id, concept, period_end
    FROM values_now
    WHERE ARRAY_LENGTH(dimensions) = 0
      AND (quarters = 4 OR (quarters = 0 AND period_start IS NULL))
  ),
  matches AS (
    SELECT DISTINCT annual_reports.entity_id, annual_reports.period_of_report, annual_values.concept
    FROM annual_reports
    JOIN annual_values
      ON annual_values.entity_id = annual_reports.entity_id
      AND annual_values.period_end BETWEEN DATE_SUB(annual_reports.period_of_report, INTERVAL 7 DAY)
        AND DATE_ADD(annual_reports.period_of_report, INTERVAL 7 DAY)
  )
SELECT
  concepts.concept,
  annual_reports.form,
  EXTRACT(YEAR FROM annual_reports.period_of_report) AS year,
  COUNT(*) AS annual_reports,
  COUNT(matches.concept) AS with_value
FROM annual_reports
CROSS JOIN concepts
LEFT JOIN matches
  ON matches.entity_id = annual_reports.entity_id
  AND matches.period_of_report = annual_reports.period_of_report
  AND matches.concept = concepts.concept
GROUP BY concept, form, year
ORDER BY concept, form, year

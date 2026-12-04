-- Coverage: per standard concept, form, and year, the annual reports (10-K, 20-F, 40-F) of an entity that
-- have a consolidated value of the concept for the year. A value counts if it is an annual flow
-- (`quarters` 4) or a balance (`quarters` 0), and if it ends at most 7 days from the period of
-- report. The Notes file rounds the period of report to the nearest month end, so an exact match
-- misses the filers with a 52-53 week year.
WITH
  annual_reports AS (
    SELECT DISTINCT entity_id, form, period_of_report
    FROM `silver.filings`
    WHERE form IN ('10-K', '20-F', '40-F') AND period_of_report IS NOT NULL
  ),
  concepts AS (
    SELECT DISTINCT concept
    FROM `silver.standardized_facts`
  ),
  annual_values AS (
    SELECT DISTINCT entity_id, concept, period_end
    FROM `silver.standardized_facts`
    WHERE ARRAY_LENGTH(dimensions) = 0 AND quarters IN (0, 4) AND change != 'removed'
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

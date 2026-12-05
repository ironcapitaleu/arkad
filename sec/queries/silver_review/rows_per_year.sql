-- Row counts per year: the filings per year of filing, and the current standardized facts per
-- year of their period end. A year far from its neighbors marks missing or doubled data. A year after the
-- current year holds values with a typo in the period.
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
  )
SELECT 'filings' AS dataset, EXTRACT(YEAR FROM filed) AS year, COUNT(*) AS row_count, COUNT(DISTINCT entity_id) AS entities
FROM `silver.filings`
GROUP BY year
UNION ALL
SELECT 'standardized_facts', EXTRACT(YEAR FROM period_end), COUNT(*), COUNT(DISTINCT entity_id)
FROM values_now
GROUP BY 2
ORDER BY dataset, year

-- Row counts per year: the filings per year of filing, and the standardized facts per year of
-- their period end. A year far from its neighbors marks missing or doubled data. A year after the
-- current year holds values with a typo in the period.
SELECT 'filings' AS dataset, EXTRACT(YEAR FROM filed) AS year, COUNT(*) AS row_count, COUNT(DISTINCT entity_id) AS entities
FROM `silver.filings`
GROUP BY year
UNION ALL
SELECT 'standardized_facts', EXTRACT(YEAR FROM period_end), COUNT(*), COUNT(DISTINCT entity_id)
FROM `silver.standardized_facts`
GROUP BY 2
ORDER BY dataset, year

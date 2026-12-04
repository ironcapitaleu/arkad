-- Gaps: the entities with a filing and no row in `standardized_facts`, by the taxonomy of their
-- as-is facts. This query reads `as_is_facts`, so it bills about 25 GB. Run it by hand, not from a
-- dashboard that refreshes.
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
  entity_filings AS (
    SELECT entity_id, COUNT(*) AS filings
    FROM `silver.filings`
    GROUP BY entity_id
  ),
  entities_with_values AS (
    SELECT DISTINCT entity_id
    FROM values_now
  ),
  entities_without_values AS (
    SELECT entity_filings.*
    FROM entity_filings
    LEFT JOIN entities_with_values USING (entity_id)
    WHERE entities_with_values.entity_id IS NULL
  ),
  taxonomies AS (
    SELECT
      entity_id,
      LOGICAL_OR(STARTS_WITH(concept_family, 'us-gaap')) AS has_us_gaap,
      LOGICAL_OR(STARTS_WITH(concept_family, 'ifrs') OR concept_family LIKE '%xbrl.ifrs.org%') AS has_ifrs
    FROM `silver.as_is_facts`
    WHERE entity_id IN (SELECT entity_id FROM entities_without_values)
    GROUP BY entity_id
  )
SELECT
  CASE
    WHEN taxonomies.entity_id IS NULL THEN 'no as-is facts'
    WHEN has_ifrs AND has_us_gaap THEN 'ifrs and us-gaap'
    WHEN has_ifrs THEN 'ifrs only'
    WHEN has_us_gaap THEN 'us-gaap only'
    ELSE 'neither: dei or extension only'
  END AS taxonomy,
  COUNT(*) AS entities,
  SUM(filings) AS filings
FROM entities_without_values
LEFT JOIN taxonomies USING (entity_id)
GROUP BY taxonomy
ORDER BY entities DESC

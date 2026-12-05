-- Table: mirror_standardized_facts. Inputs: silver.standardized_facts. Ticket: STA-713.
-- One row per current standardized fact without dimensions: per CIK, concept, period, and unit.
-- The rule of the current row is in `gold/DESIGN.md`, "Current Rows".
SELECT
  cik,
  concept,
  period_start,
  period_end,
  quarters,
  unit,
  value,
  rule,
  restated,
  filing_id,
  computed_at
FROM (
  SELECT
    LPAD(entity_id, 10, '0') AS cik,
    concept,
    period_start,
    period_end,
    quarters,
    unit,
    value,
    rule,
    restated,
    inputs[SAFE_OFFSET(0)].item.filing_id AS filing_id,
    computed_at,
    change
  FROM `${silver}.standardized_facts`
  WHERE ARRAY_LENGTH(dimensions) = 0
    AND scope IS NULL
    AND period_end >= DATE '2014-01-01'
  QUALIFY ROW_NUMBER() OVER (
    PARTITION BY LPAD(entity_id, 10, '0'), concept, period_start, period_end, unit
    ORDER BY computed_at DESC, loaded_at DESC
  ) = 1
)
-- A key whose current row is removed has no value. An older row of the key does not count.
WHERE change IS DISTINCT FROM 'removed'

-- Row counts per current unit, and the ratio to the median unit of the same dataset, source, and
-- unit kind. A ratio far from 1 marks a unit that is much larger or smaller than the others.
WITH
  units AS (
    SELECT
      dataset,
      IFNULL(source, unit_kind) AS source,
      unit_kind,
      unit_key,
      row_count,
      (SELECT SUM(file.item.bytes) FROM UNNEST(files) AS file) AS bytes
    FROM `silver.unit_manifests`
  ),
  medians AS (
    SELECT dataset, source, unit_kind, APPROX_QUANTILES(row_count, 2)[OFFSET(1)] AS median_rows
    FROM units
    GROUP BY dataset, source, unit_kind
  )
SELECT
  units.*,
  medians.median_rows,
  ROUND(SAFE_DIVIDE(units.row_count, medians.median_rows), 2) AS ratio_to_median
FROM units
JOIN medians USING (dataset, source, unit_kind)
ORDER BY dataset, source, unit_kind, unit_key

-- Dropped rows per current unit and reason, from `unit_manifests`. A rejected filing drops all its
-- rows with the reason `RejectedFiling`. In `filings`, one dropped row is one rejected filing. The
-- log event `filing_rejected` names the filing and the error.
SELECT
  dataset,
  source,
  unit_key,
  dropped.item.reason AS reason,
  dropped.item.rows AS dropped_rows,
  row_count
FROM `silver.unit_manifests`, UNNEST(dropped_rows) AS dropped
ORDER BY dataset, source, unit_key, reason

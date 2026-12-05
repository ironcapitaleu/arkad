-- Table: mirror_as_is_facts, built_units, build_lock, build_runs. Inputs: silver.unit_manifests, silver.as_is_facts_all_units, gold.built_units, gold.build_lock. Ticket: STA-713.
-- A script: the body of the procedure `gold.refresh_mirror(mode STRING, build_id STRING)`.
-- It replaces the rows of the changed as-is units in `mirror_as_is_facts` and writes one row of
-- `build_runs`. `gold/design/daily_build.md`, "Staging", describes each step.

-- The tables have columns named `mode` and `build_id`. In a query, a column name wins over a
-- variable of the same name, so the script copies the arguments into variables of other names.
DECLARE run_mode STRING DEFAULT mode;
DECLARE run_id STRING DEFAULT build_id;
DECLARE run_started_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP();
DECLARE insert_bytes INT64;
DECLARE instance_keys ARRAY<STRING>;
DECLARE notes_keys ARRAY<STRING>;
DECLARE insert_paths ARRAY<STRING>;
DECLARE run_as_of DATE;
DECLARE changed_units INT64;
DECLARE conflicts INT64;
DECLARE failure STRING;

IF run_mode IS NULL OR run_mode NOT IN ('daily', 'full') THEN
  RAISE USING MESSAGE = FORMAT("[InvalidMode] The mode must be 'daily' or 'full', Reason: '%t'", run_mode);
END IF;
IF run_id IS NULL OR run_id = '' THEN
  RAISE USING MESSAGE = '[MissingBuildId] The build ID must not be empty';
END IF;

-- A snapshot of the ledger, taken before the read of the manifests. Both sets come from it, and
-- the transaction compares the ledger with it. A run that commits after this statement changes the
-- ledger, and the comparison finds the change.
CREATE OR REPLACE TEMP TABLE refresh_ledger AS
SELECT dataset, source, unit_kind, unit_key, execution_id, written_at, build_id, built_at
FROM `${gold}.built_units`;

-- The current units of the three datasets that gold reads.
CREATE OR REPLACE TEMP TABLE refresh_current_units AS
SELECT dataset, source, unit_kind, unit_key, execution_id, written_at, files
FROM `${silver}.unit_manifests`
WHERE dataset IN ('standardized_facts', 'as_is_facts', 'filings');

-- Insert set: each current as-is unit with no ledger row of the same version. In the mode `full`,
-- every current as-is unit.
CREATE OR REPLACE TEMP TABLE refresh_insert_set AS
SELECT unit.*
FROM refresh_current_units AS unit
WHERE unit.dataset = 'as_is_facts'
  AND (
    run_mode = 'full'
    OR NOT EXISTS (
      SELECT 1
      FROM refresh_ledger AS ledger
      WHERE ledger.dataset = unit.dataset
        AND ledger.source IS NOT DISTINCT FROM unit.source
        AND ledger.unit_kind = unit.unit_kind
        AND ledger.unit_key = unit.unit_key
        AND ledger.execution_id IS NOT DISTINCT FROM unit.execution_id
        AND ledger.written_at = unit.written_at
    )
  );

-- Delete set: each ledger row with no current unit of the same version. In the mode `full`, every
-- ledger row.
CREATE OR REPLACE TEMP TABLE refresh_delete_set AS
SELECT ledger.dataset, ledger.source, ledger.unit_kind, ledger.unit_key, ledger.execution_id, ledger.written_at
FROM refresh_ledger AS ledger
WHERE run_mode = 'full'
  OR NOT EXISTS (
    SELECT 1
    FROM refresh_current_units AS unit
    WHERE unit.dataset = ledger.dataset
      AND unit.source IS NOT DISTINCT FROM ledger.source
      AND unit.unit_kind = ledger.unit_kind
      AND unit.unit_key = ledger.unit_key
      AND unit.execution_id IS NOT DISTINCT FROM ledger.execution_id
      AND unit.written_at = ledger.written_at
  );

-- One statement sets every variable, because each statement that reads a table bills at least
-- 10 MB. Only a filter on `unit_key` through a variable makes BigQuery skip the folders of the
-- other units. A folder also holds the files of a replaced version or a failed attempt of its unit,
-- so the read keeps only the files that the manifests list.
SET (run_as_of, insert_bytes, instance_keys, notes_keys, insert_paths, changed_units) = (
  SELECT AS STRUCT
    (SELECT DATE(MAX(written_at)) FROM refresh_current_units),
    (SELECT IFNULL(SUM(file.item.bytes), 0) FROM refresh_insert_set, UNNEST(files) AS file),
    (SELECT IFNULL(ARRAY_AGG(unit_key), []) FROM refresh_insert_set WHERE source = 'instance'),
    (SELECT IFNULL(ARRAY_AGG(unit_key), []) FROM refresh_insert_set WHERE source = 'notes'),
    (SELECT IFNULL(ARRAY_AGG(file.item.path), []) FROM refresh_insert_set, UNNEST(files) AS file),
    (SELECT COUNT(*) FROM refresh_insert_set) + (SELECT COUNT(*) FROM refresh_delete_set)
);

-- Guard: a daily run reads at most 2 GB of Parquet files. It fails before it reads an as-is fact.
IF run_mode = 'daily' AND insert_bytes > 2000000000 THEN
  RAISE USING MESSAGE = FORMAT(
    "[UnexpectedInsertSize] The changed as-is units hold more than 2 GB of files, run the mode 'full', Reason: '%d bytes'",
    insert_bytes
  );
END IF;

-- A manifest lists a path below the bucket, and `_FILE_NAME` starts with `gs://<bucket>/`.
CREATE OR REPLACE TEMP TABLE refresh_new_rows AS
SELECT
  filing_id,
  LPAD(entity_id, 10, '0') AS cik,
  concept_name,
  period_start,
  period_end,
  quarters,
  unit,
  dimensions,
  value_numeric,
  copy_rank,
  filed,
  accepted,
  source,
  unit_key
FROM (
  SELECT *
  FROM `${silver}.as_is_facts_all_units`
  WHERE source = 'instance'
    AND unit_key IN UNNEST(instance_keys)
    AND REGEXP_REPLACE(_FILE_NAME, r'^gs://[^/]+/', '') IN UNNEST(insert_paths)
  UNION ALL
  SELECT *
  FROM `${silver}.as_is_facts_all_units`
  WHERE source = 'notes'
    AND unit_key IN UNNEST(notes_keys)
    AND REGEXP_REPLACE(_FILE_NAME, r'^gs://[^/]+/', '') IN UNNEST(insert_paths)
)
WHERE concept_name = 'CommonStockSharesOutstanding'
  OR (
    quarters = 4
    AND concept_name IN (
      'RevenueFromContractWithCustomerExcludingAssessedTax',
      'Revenues',
      'SalesRevenueNet',
      'OperatingIncomeLoss'
    )
    AND EXISTS (
      SELECT 1
      FROM UNNEST(dimensions) AS dimension
      WHERE dimension.item.axis IN ('BusinessSegments', 'Geographical')
    )
  );

-- The first run finds no lock row. If first runs overlap, each can insert one.
INSERT INTO `${gold}.build_lock` (build_id, locked_at)
SELECT run_id, run_started_at
FROM UNNEST([1])
WHERE NOT EXISTS (SELECT 1 FROM `${gold}.build_lock`);

BEGIN
  BEGIN TRANSACTION;

  -- Each run updates every lock row, so BigQuery cancels one of two transactions that overlap.
  UPDATE `${gold}.build_lock`
  SET build_id = run_id, locked_at = run_started_at
  WHERE TRUE;
  IF @@row_count = 0 THEN
    RAISE USING MESSAGE = '[MissingBuildLock] The table build_lock holds no row';
  END IF;

  -- A run that committed after the snapshot changed the ledger. Set operations treat NULLs as equal.
  SET conflicts = (
    SELECT COUNT(*)
    FROM (
      (
        SELECT dataset, source, unit_kind, unit_key, execution_id, written_at, build_id, built_at
        FROM `${gold}.built_units`
        EXCEPT DISTINCT
        SELECT * FROM refresh_ledger
      )
      UNION ALL
      (
        SELECT * FROM refresh_ledger
        EXCEPT DISTINCT
        SELECT dataset, source, unit_kind, unit_key, execution_id, written_at, build_id, built_at
        FROM `${gold}.built_units`
      )
    )
  );
  IF conflicts > 0 THEN
    RAISE USING MESSAGE = FORMAT(
      '[UnexpectedLedgerChange] Another run changed the ledger built_units, Reason: \'%d units differ\'',
      conflicts
    );
  END IF;

  -- Replace the rows of each changed unit. A replaced unit keeps its `source` and `unit_key`. The
  -- `DELETE` bills the size of the whole table, so a run without a changed unit skips it.
  IF run_mode = 'full' OR changed_units > 0 THEN
    DELETE FROM `${gold}.mirror_as_is_facts` AS fact
    WHERE run_mode = 'full'
      OR EXISTS (
        SELECT 1
        FROM (
          SELECT source, unit_key FROM refresh_delete_set
          UNION ALL
          SELECT source, unit_key FROM refresh_insert_set
        ) AS changed
        WHERE changed.source = fact.source
          AND changed.unit_key = fact.unit_key
      );

    INSERT INTO `${gold}.mirror_as_is_facts` (
      filing_id, cik, concept_name, period_start, period_end, quarters, unit, dimensions,
      value_numeric, copy_rank, filed, accepted, source, unit_key
    )
    SELECT
      filing_id, cik, concept_name, period_start, period_end, quarters, unit, dimensions,
      value_numeric, copy_rank, filed, accepted, source, unit_key
    FROM refresh_new_rows;
  END IF;

  DELETE FROM `${gold}.built_units` AS ledger
  WHERE run_mode = 'full'
    OR EXISTS (
      SELECT 1
      FROM refresh_delete_set AS gone
      WHERE gone.dataset = ledger.dataset
        AND gone.source IS NOT DISTINCT FROM ledger.source
        AND gone.unit_kind = ledger.unit_kind
        AND gone.unit_key = ledger.unit_key
        AND gone.execution_id IS NOT DISTINCT FROM ledger.execution_id
        AND gone.written_at = ledger.written_at
    );

  INSERT INTO `${gold}.built_units` (
    dataset, source, unit_kind, unit_key, execution_id, written_at, build_id, built_at
  )
  SELECT dataset, source, unit_kind, unit_key, execution_id, written_at, run_id, CURRENT_TIMESTAMP()
  FROM refresh_insert_set;

  INSERT INTO `${gold}.build_runs` (build_id, mode, started_at, inserted_units, deleted_units, as_of)
  SELECT
    run_id,
    run_mode,
    run_started_at,
    (SELECT COUNT(*) FROM refresh_insert_set),
    (SELECT COUNT(*) FROM refresh_delete_set),
    run_as_of;

  COMMIT TRANSACTION;
EXCEPTION WHEN ERROR THEN
  -- A failed `COMMIT` can end the transaction, and the `ROLLBACK` then fails. The script keeps the
  -- first error and raises it.
  SET failure = @@error.message;
  BEGIN
    ROLLBACK TRANSACTION;
  EXCEPTION WHEN ERROR THEN
    SET failure = failure;
  END;
  RAISE USING MESSAGE = failure;
END;

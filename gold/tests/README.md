# Gold SQL Tests

`run.py` runs the SQL files of `gold/sql/` against BigQuery with literal input rows and compares
the result with the expected rows. An agent or a person runs it in the project `arkad-dev-516509`
while they write a query. CI does not run it.

## Run

```sh
python3 gold/tests/run.py                                   # every case under gold/tests/cases/
python3 gold/tests/run.py gold/tests/cases/example          # one case
python3 gold/tests/run.py --project arkad-dev-516509 --location europe-west6 gold/tests/cases/statement_periods/columns_match_schema
```

The runner needs Python 3.9 or later, with the standard library only, and the `bq` CLI with an
account that can run query jobs in the project. It prints `PASS` or `FAIL` per case, with the job
ID and the bytes billed. It exits with status 1 if a check or a case fails.

## What It Does

1. It checks the filter on the silver units in each file of `gold/sql/`. A file fails the run in
   one of these cases:
   - A statement reads tables of all units, such as `candidates_all_units` or
     `findings_all_units_of_series`, and holds fewer filters `unit_key IN UNNEST(` than such tables.
   - It holds `(source, unit_key)` or `(unit_key, source)`.
   - It holds a `STRUCT(` with `unit_key` in its arguments.

   Only `unit_key IN UNNEST(...)` makes BigQuery skip the folders of the other units. The other
   forms read every unit.
2. For each case it builds one BigQuery script:
   - One `CREATE TEMP TABLE` per input table, with the rows of the input file, typed by the
     schema of the table. A table that the SQL file reads and the case gives no input for gets an
     empty temp table.
   - The SQL file, with each `${gold}.<table>` and `${silver}.<table>` replaced by its temp table.
   - In mode `select`: `CREATE TEMP TABLE _result AS <sql>`. If the table has a schema in
     `deploy/tofu/bigquery/gold/`, the script also inserts the rows into a temp table of that
     schema, and the runner checks the column names and their order.
   - A silver external table, such as `candidates_all_units`, gets a column `file_name`. It stands
     for the pseudo column `_FILE_NAME`, and the runner rewrites `_FILE_NAME` in the SQL to
     `file_name`.
   - In mode `script`: the file inside `BEGIN … END`, after one `DECLARE` per entry of `args`.
   - One final `SELECT` that returns each expected table as JSON.
3. It runs the script with
   `bq query --use_legacy_sql=false --maximum_bytes_billed=1000000000 --format=json`.
4. It compares the rows without regard to their order. A case with `error` passes if `bq` fails
   and its output holds the text of `error`. The check ignores whitespace, because `bq` wraps a long
   error over several lines.

The script reads no real table and writes no table. The temp tables live only in the session of
the script.

## Cases

A case is a folder `gold/tests/cases/<table>/<case_name>/`, or `gold/tests/cases/runner/<case_name>/`
for a case that tests the runner itself:

| File | Content |
| ---- | ------- |
| `case.json` | `{"description": "…", "sql": "statement_lines.sql", "mode": "select", "args": {}}`. `description` says what the case checks. `sql` names a file of `gold/sql/`. A value that starts with `./` is a path relative to the case folder. `mode` is `select` or `script`. `args` holds the variables of the SQL file: string, integer, number, boolean, or list of strings. The files `mirror_standardized_facts.sql`, `mirror_member_labels.sql`, `mirror_filing_templates.sql`, and `mirror_not_reported.sql` need `current_unit_keys` and `current_paths`. If the case has `error`, BigQuery must stop the script with an error whose text holds that value, whitespace aside. Such a case needs no expected file. `ignore` maps a table to the columns that the comparison skips, such as `{"build_runs": ["started_at"]}`. |
| `input/<dataset>.<table>.json` | A JSON array of row objects, such as `input/gold.mirror_filings.json` or `input/silver.filings.json`. |
| `expected/<table>.json` | A JSON array of the expected rows. In mode `select`, `<table>` is the name of the SQL file. In mode `script`, it is a gold table that the script writes. |

The schema of a gold table comes from `deploy/tofu/bigquery/gold/<table>.json`. The schema of a
silver table comes from `deploy/tofu/bigquery/<dataset>.json`, plus the columns that the table
takes from its GCS path, such as `source` and `unit_key`. A silver external table also has the
column `file_name`. A silver input table holds only the columns that its rows name.

Rules of the comparison:

- A key with a null value counts as a missing key.
- An empty array does not count as a missing key. An expected row names each `REPEATED` column, such
  as `"classes": []`.
- Integers and decimals compare as decimal text: `12.50` equals `"12.5"`.
- A `FLOAT64` value compares at 12 significant digits.
- A timestamp compares as a UTC time: `2026-12-04 07:00:00 UTC` equals `2026-12-04T07:00:00Z`.

## What a Case Checks

A case checks the rows that the SQL returns or writes for its input rows. In mode `select`, it also
checks the column names, their order, and their types against the schema of the table. A case does
not check which files BigQuery reads. A temp table has no Hive folders and no Parquet files, so the
runner does not test the pruning by the Hive columns `source` and `unit_key`, or by `_FILE_NAME`.

The cases:

- `example/` runs its own file `example.sql` on four rows of `gold.statement_lines`.
- `runner/silver_file_name/` runs its own script `file_name.sql`. The script reads
  `silver.candidates_all_units` with a filter on `unit_key` and `_FILE_NAME`, and writes the rows
  of one file into `gold.mirror_share_totals`.
- `statement_periods/columns_match_schema/` runs the stub `statement_periods.sql`. It checks the
  column names, their order, and their types against the schema of `statement_periods`. The stub
  returns no rows for any input, so the case gives no input and expects no rows.
- `files/<case_name>/` runs `files.sql`. The `description` of each `case.json` says what the case
  checks. Five cases compare the bodies as text: they check the number format, the nulls, and the
  order of the entries. Six cases expect an error: no run, a latest run without `as_of`, and two
  rows for one entry of `statement_lines`, `metrics`, `shares`, or `segments`.

`files/compare_fixtures.py` is no case. It runs `files.sql` on the values of `gold/fixtures/` and
compares each body with its fixture:

```sh
python3 gold/tests/cases/files/compare_fixtures.py
```

It loads `run.py` and uses `GOLD_SQL`, `REFERENCE`, `MAXIMUM_BYTES_BILLED`, `strip_comments`,
`gold_schema`, `literal`, `type_sql`, `temp_name`, and `read_bytes_billed`. If one of them changes
its name or its result, change `compare_fixtures.py` too.

## Cost

BigQuery bills at least 10 MB for each statement that reads a table, temp tables included. A
statement that reads no table bills nothing. On 2026-12-04, the case `example/` billed
20,971,520 bytes, the case `runner/silver_file_name/` billed 31,457,280 bytes, and the case
`statement_periods/columns_match_schema/` billed 0 bytes. The runner caps each script at 1 GB.

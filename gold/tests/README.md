# Gold SQL Tests

`run.py` runs the SQL files of `gold/sql/` against BigQuery with literal input rows and compares
the result with the expected rows. An agent or a person runs it in the project `arkad-dev-516509`
while they write a query. CI does not run it.

## Run

```sh
python3 gold/tests/run.py                                   # every case under gold/tests/cases/
python3 gold/tests/run.py gold/tests/cases/example          # one case
python3 gold/tests/run.py --project arkad-dev-516509 --location europe-west6 gold/tests/cases/statement_periods/empty_input
```

The runner needs Python 3.9 or later, with the standard library only, and the `bq` CLI with an
account that can run query jobs in the project. It prints `PASS` or `FAIL` per case, with the job
ID and the bytes billed. It exits with status 1 if a check or a case fails.

## What It Does

1. It checks each file of `gold/sql/` for the text `STRUCT(` with `unit_key` in its arguments.
   Such a filter makes BigQuery read every silver unit. A match fails the run.
2. For each case it builds one BigQuery script:
   - One `CREATE TEMP TABLE` per input table, with the rows of the input file, typed by the
     schema of the table. A table that the SQL file reads and the case gives no input for gets an
     empty temp table.
   - The SQL file, with each `${gold}.<table>` and `${silver}.<table>` replaced by its temp table.
   - In mode `select`: `CREATE TEMP TABLE _result AS <sql>`. If the table has a schema in
     `deploy/tofu/bigquery/gold/`, the script also inserts the rows into a temp table of that
     schema, and the runner checks the column names and their order.
   - In mode `script`: the file inside `BEGIN … END`, after one `DECLARE` per entry of `args`.
   - One final `SELECT` that returns each expected table as JSON.
3. It runs the script with
   `bq query --use_legacy_sql=false --maximum_bytes_billed=1000000000 --format=json`.
4. It compares the rows without regard to their order.

The script reads no real table and writes no table. The temp tables live only in the session of
the script.

## Cases

A case is a folder `gold/tests/cases/<table>/<case_name>/`:

| File | Content |
| ---- | ------- |
| `case.json` | `{"sql": "statement_lines.sql", "mode": "select", "args": {}}`. `sql` names a file of `gold/sql/`. A value that starts with `./` is a path relative to the case folder. `mode` is `select` or `script`. `args` holds the arguments of a script: string, integer, number, or boolean. |
| `input/<dataset>.<table>.json` | A JSON array of row objects, such as `input/gold.mirror_filings.json` or `input/silver.filings.json`. |
| `expected/<table>.json` | A JSON array of the expected rows. In mode `select`, `<table>` is the name of the SQL file. In mode `script`, it is a gold table that the script writes. |

The schema of a gold table comes from `deploy/tofu/bigquery/gold/<table>.json`. The view
`gold.segment_labels` has the columns `cik`, `member`, and `label`. The schema of a silver table
comes from `deploy/tofu/bigquery/<dataset>.json`, plus the columns that the table takes from its
GCS path, such as `source` and `unit_key`. A silver input table holds only the columns that its
rows name.

Rules of the comparison:

- A key with a null value counts as a missing key.
- Integers and decimals compare as decimal text: `12.50` equals `"12.5"`.
- A `FLOAT64` value compares at 12 significant digits.
- A timestamp compares as a UTC time: `2026-12-04 07:00:00 UTC` equals `2026-12-04T07:00:00Z`.

The case `example/` runs its own file `example.sql` on four rows of `gold.statement_lines`. The
case `statement_periods/empty_input/` runs the file `statement_periods.sql` on empty inputs and
expects no rows.

## Cost

BigQuery bills at least 10 MB for each statement that reads a table, temp tables included. A
statement that reads no table bills nothing. On 2026-12-04, the case `example/` billed
20,971,520 bytes, and the case `statement_periods/empty_input/` billed 0 bytes. The runner caps
each script at 1 GB.

#!/usr/bin/env python3
"""Runs the SQL test cases of the gold build against BigQuery.

Usage: python3 gold/tests/run.py [--project arkad-dev-516509] [--location europe-west6] [case_dir ...]

Without a case folder, the runner runs every case under `gold/tests/cases/`. Each case becomes one
BigQuery script: one temp table per input table, the SQL file under test, and one final SELECT
that returns each expected table as JSON. The script reads no real table and writes no table.

Before the cases, the runner checks the filter of each file of `gold/sql/` that reads a silver
external table of all units, such as `candidates_all_units`. Only `unit_key IN UNNEST(...)` makes
BigQuery skip the folders of the other units. A filter on `(source, unit_key)` or on a
`STRUCT(...)` with `unit_key` reads every unit.

The runner exits with status 1 if a check or a case fails. See `gold/tests/README.md`.
"""

import argparse
import datetime
import decimal
import json
import pathlib
import re
import subprocess
import sys
import uuid

ROOT = pathlib.Path(__file__).resolve().parents[2]
GOLD_SQL = ROOT / "gold" / "sql"
GOLD_SCHEMAS = ROOT / "deploy" / "tofu" / "bigquery" / "gold"
SILVER_SCHEMAS = ROOT / "deploy" / "tofu" / "bigquery"
CASES = ROOT / "gold" / "tests" / "cases"

MAXIMUM_BYTES_BILLED = "1000000000"

# The columns that the silver tables take from their GCS paths (`deploy/tofu/locals.tf`,
# `silver_tables`). The schema files of `deploy/tofu/bigquery/` do not list them.
SILVER_PATH_COLUMNS = {
    "as_is_facts": ["source", "unit_key"],
    "filings": ["source", "unit_key"],
    "candidates": ["source", "unit_key"],
    "findings": ["source", "unit_key"],
    "findings_all_units_by_source": ["source", "unit_key"],
    "findings_all_units_of_series": ["unit_key"],
    "member_labels": ["source", "unit_key"],
    "filing_templates": ["source", "unit_key"],
    "standardized_facts": ["unit_key"],
    "taxonomy_elements": ["unit_key"],
    "segment_axes": ["unit_key"],
    "unit_manifests_all_units": ["execution"],
}

# The column that stands for the pseudo column `_FILE_NAME` of a silver external table. BigQuery
# reserves the prefix `_FILE_` for column names, so the temp table names it `file_name`, and the
# runner rewrites `_FILE_NAME` in the SQL to it.
FILE_NAME_COLUMN = "file_name"

SQL_TYPES = {
    "STRING": "STRING",
    "BYTES": "BYTES",
    "INTEGER": "INT64",
    "INT64": "INT64",
    "FLOAT": "FLOAT64",
    "FLOAT64": "FLOAT64",
    "NUMERIC": "NUMERIC",
    "BIGNUMERIC": "BIGNUMERIC",
    "BOOLEAN": "BOOL",
    "BOOL": "BOOL",
    "DATE": "DATE",
    "TIMESTAMP": "TIMESTAMP",
    "JSON": "JSON",
}
NUMBER_TYPES = {"INTEGER", "INT64", "NUMERIC", "BIGNUMERIC"}
FLOAT_TYPES = {"FLOAT", "FLOAT64"}

REFERENCE = re.compile(r"`?\$\{(gold|silver)\}\.(\w+)`?")
FILE_NAME = re.compile(r"\b_FILE_NAME\b", re.IGNORECASE)
STRUCT_CALL = re.compile(r"\bSTRUCT\s*\(", re.IGNORECASE)
UNIT_KEY_IN_UNNEST = re.compile(r"\bunit_key\s+IN\s+UNNEST\s*\(", re.IGNORECASE)
ALL_UNITS_TABLE = re.compile(r"\b(\w+)_all_units(?:_\w+)?\b")
TUPLE_OF_UNIT_KEY = re.compile(
    r"\(\s*(?:source\s*,\s*unit_key|unit_key\s*,\s*source)\s*\)", re.IGNORECASE
)


class CaseError(Exception):
    """A case that cannot run, with the reason."""


class ScriptError(CaseError):
    """A script that BigQuery ran and stopped with an error. `output` holds the output of `bq`."""

    def __init__(self, output, script):
        super().__init__(f"bq failed:\n{output}\nScript:\n{script}")
        self.output = output


def main():
    arguments = parse_arguments()
    failures = lint_sql_files()
    case_dirs = [pathlib.Path(path).resolve() for path in arguments.cases] or find_cases()
    for case_dir in case_dirs:
        if not run_case(case_dir, arguments.project, arguments.location):
            failures += 1
    print(f"{len(case_dirs)} cases, {failures} failures")
    sys.exit(1 if failures else 0)


def parse_arguments():
    parser = argparse.ArgumentParser(description="Run the SQL test cases of the gold build.")
    parser.add_argument("--project", default="arkad-dev-516509", help="The project of the jobs")
    parser.add_argument("--location", default="europe-west6", help="The location of the jobs")
    parser.add_argument("cases", nargs="*", help="Case folders. Default: every case")
    return parser.parse_args()


def find_cases():
    return sorted(path.parent for path in CASES.rglob("case.json"))


# --- Lint -------------------------------------------------------------------------------------


def lint_sql_files():
    """Returns the count of files of `gold/sql/` whose filter on the silver units reads every unit."""
    failures = 0
    for path in sorted(GOLD_SQL.glob("*.sql")):
        reason = lint_unit_filter(strip_comments(path.read_text()))
        if reason:
            print(f"FAIL lint {path.relative_to(ROOT)}: {reason}")
            failures += 1
    return failures


def lint_unit_filter(text):
    """Returns why the text reads every silver unit, or `None`."""
    for statement in text.split(";"):
        tables = [match.group(0) for match in ALL_UNITS_TABLE.finditer(statement)]
        filters = len(UNIT_KEY_IN_UNNEST.findall(statement))
        if filters < len(tables):
            names = ", ".join(f"`{table}`" for table in tables)
            return (
                f"a statement reads {names} with {filters} of {len(tables)} filters "
                "`unit_key IN UNNEST(`, so it reads every unit of a table"
            )
    for match in STRUCT_CALL.finditer(text):
        if "unit_key" in parenthesized(text, match.end() - 1):
            return "a filter on a `STRUCT(` with `unit_key` reads every unit"
    if TUPLE_OF_UNIT_KEY.search(text):
        return "a filter on a tuple of `source` and `unit_key` reads every unit"
    return None


def strip_comments(text):
    return re.sub(r"--[^\n]*", "", text)


def parenthesized(text, start):
    """Returns the text from the parenthesis at `start` to its closing parenthesis."""
    depth = 0
    for index in range(start, len(text)):
        if text[index] == "(":
            depth += 1
        elif text[index] == ")":
            depth -= 1
            if depth == 0:
                return text[start : index + 1]
    return text[start:]


# --- Case -------------------------------------------------------------------------------------


def run_case(case_dir, project, location):
    name = str(case_dir.relative_to(CASES)) if case_dir.is_relative_to(CASES) else str(case_dir)
    try:
        case = read_json(case_dir / "case.json")
        script, expected = build_script(case_dir, case)
        job_id = f"gold_test_{re.sub(r'[^A-Za-z0-9_]', '_', name)}_{uuid.uuid4().hex[:12]}"
        if "error" in case:
            return run_error_case(name, case["error"], script, project, location, job_id)
        results = run_script(script, project, location, job_id)
        bytes_billed = read_bytes_billed(job_id, project, location)
    except CaseError as error:
        print(f"FAIL {name}: {error}")
        return False
    passed = True
    for table, (fields, rows) in expected.items():
        if table not in results:
            print(f"FAIL {name}: the script returned no rows of `{table}`")
            passed = False
            continue
        ignored = case.get("ignore", {}).get(table, [])
        rows, found = (
            [{key: item for key, item in row.items() if key not in ignored} for row in table_rows]
            for table_rows in (rows, results[table])
        )
        passed &= compare(name, table, fields, rows, found)
    if "_columns" in results:
        passed &= compare_columns(name, expected, results["_columns"])
    print(f"{'PASS' if passed else 'FAIL'} {name} (job {job_id}, {bytes_billed} bytes billed)")
    return passed


def run_error_case(name, error_text, script, project, location, job_id):
    """Passes if BigQuery stops the script with an error whose output holds `error_text`."""
    try:
        run_script(script, project, location, job_id)
    except ScriptError as error:
        bytes_billed = read_bytes_billed(job_id, project, location)
        # `bq` wraps a long error over several lines, so the check ignores whitespace.
        if "".join(error_text.split()) in "".join(error.output.split()):
            print(f"PASS {name} (job {job_id}, {bytes_billed} bytes billed)")
            return True
        print(f"FAIL {name}: the error of the script does not hold `{error_text}`:\n{error.output}")
        return False
    print(f"FAIL {name}: the script ran without the error `{error_text}`")
    return False


def build_script(case_dir, case):
    """Returns the BigQuery script of a case and its expected tables with their schemas."""
    mode = case.get("mode", "select")
    if mode not in ("select", "script"):
        raise CaseError(f"unknown mode `{mode}`")
    sql_path = resolve_sql(case_dir, case["sql"])
    sql = sql_path.read_text().strip().rstrip(";")

    inputs = {}
    for path in sorted((case_dir / "input").glob("*.json")):
        dataset, _, table = path.stem.partition(".")
        inputs[(dataset, table)] = read_json(path)
    for dataset, table in REFERENCE.findall(strip_comments(sql)):
        inputs.setdefault((dataset, table), [])

    statements = [declare(name, value) for name, value in case.get("args", {}).items()]
    schemas = {}
    for (dataset, table), rows in sorted(inputs.items()):
        fields = input_schema(dataset, table, rows)
        schemas[(dataset, table)] = fields
        statements.extend(create_input(temp_name(dataset, table), fields, rows))

    body = REFERENCE.sub(lambda match: temp_name(match.group(1), match.group(2)), sql)
    body = FILE_NAME.sub(FILE_NAME_COLUMN, body)
    if "${" in strip_comments(body):
        raise CaseError("the SQL holds a variable other than `${gold}.<table>` or `${silver}.<table>`")

    expected = {}
    outputs = []
    if mode == "select":
        table = sql_path.stem
        fields = gold_schema(table)
        statements.append(f"CREATE TEMP TABLE _result AS\n{body};")
        if fields is not None:
            # The procedure inserts the rows by position, so the columns must have the types of
            # the table in its order.
            statements.append(f"CREATE TEMP TABLE _typed ({column_definitions(fields)});")
            statements.append("INSERT INTO _typed SELECT * FROM _result;")
            outputs.append(
                "SELECT '_columns' AS table_name, TO_JSON_STRING(shape) AS table_rows "
                "FROM (SELECT * FROM UNNEST([(SELECT AS STRUCT * FROM _result LIMIT 1)])) AS shape"
            )
        expected[table] = (fields, [] if "error" in case else read_expected(case_dir, table))
        outputs.append(select_rows(table, "_result"))
    else:
        statements.append(f"BEGIN\n{body};\nEND;")
        for path in sorted((case_dir / "expected").glob("*.json")):
            table = path.stem
            if ("gold", table) not in schemas:
                raise CaseError(f"the expected table `{table}` is no input and no reference of the script")
            expected[table] = (schemas[("gold", table)], read_json(path))
            outputs.append(select_rows(table, temp_name("gold", table)))
    if not expected and "error" not in case:
        raise CaseError("the case has no expected table")
    if outputs:
        statements.append("\nUNION ALL\n".join(outputs) + ";")
    return "\n".join(statements), expected


def resolve_sql(case_dir, sql):
    """Returns the SQL file: a path that starts with `.` is relative to the case folder."""
    path = (case_dir / sql) if sql.startswith(".") else (GOLD_SQL / sql)
    if not path.is_file():
        raise CaseError(f"no SQL file `{path}`")
    return path


def read_expected(case_dir, table):
    path = case_dir / "expected" / f"{table}.json"
    if not path.is_file():
        raise CaseError(f"no expected file `{path.relative_to(case_dir)}`")
    return read_json(path)


def read_json(path):
    try:
        return json.loads(path.read_text(), parse_float=decimal.Decimal)
    except (OSError, json.JSONDecodeError) as error:
        raise CaseError(f"cannot read `{path}`: {error}") from error


def temp_name(dataset, table):
    return f"_in_{dataset}_{table}"


def select_rows(table, source):
    return f"SELECT '{table}' AS table_name, TO_JSON_STRING(ARRAY(SELECT AS STRUCT * FROM {source})) AS table_rows"


def declare(name, value):
    if isinstance(value, bool):
        return f"DECLARE {name} BOOL DEFAULT {'TRUE' if value else 'FALSE'};"
    if isinstance(value, int):
        return f"DECLARE {name} INT64 DEFAULT {value};"
    if isinstance(value, decimal.Decimal):
        return f"DECLARE {name} FLOAT64 DEFAULT CAST('{value}' AS FLOAT64);"
    if isinstance(value, str):
        return f"DECLARE {name} STRING DEFAULT {string_literal(value)};"
    if isinstance(value, list) and all(isinstance(item, str) for item in value):
        items = ", ".join(string_literal(item) for item in value)
        return f"DECLARE {name} ARRAY<STRING> DEFAULT [{items}];"
    raise CaseError(f"the argument `{name}` is no string, number, boolean, or list of strings")


# --- Schemas and literals ---------------------------------------------------------------------


def gold_schema(table):
    path = GOLD_SCHEMAS / f"{table}.json"
    return read_json(path)["schema"] if path.is_file() else None


def silver_schema(table):
    all_units = ALL_UNITS_TABLE.fullmatch(table)
    dataset = all_units.group(1) if all_units else table
    path = SILVER_SCHEMAS / f"{dataset}.json"
    if not path.is_file():
        return None
    fields = read_json(path)
    path_columns = SILVER_PATH_COLUMNS.get(table, SILVER_PATH_COLUMNS.get(dataset, []))
    if all_units:
        path_columns = path_columns + [FILE_NAME_COLUMN]
    names = {field["name"] for field in fields}
    return fields + [{"name": name, "type": "STRING", "mode": "NULLABLE"} for name in path_columns if name not in names]


def input_schema(dataset, table, rows):
    """Returns the fields of an input table. A silver table keeps the columns the rows name."""
    fields = gold_schema(table) if dataset == "gold" else silver_schema(table)
    if fields is None:
        raise CaseError(f"no schema for the input table `{dataset}.{table}`")
    if dataset == "silver" and rows:
        named = {key for row in rows for key in row}
        fields = [field for field in fields if field["name"] in named]
    names = {field["name"] for field in fields}
    for row in rows:
        unknown = set(row) - names
        if unknown:
            raise CaseError(f"`{dataset}.{table}` has no column {', '.join(sorted(unknown))}")
    return fields


def create_input(name, fields, rows):
    statements = [f"CREATE TEMP TABLE {name} ({column_definitions(fields)});"]
    if rows:
        columns = ", ".join(field["name"] for field in fields)
        values = ",\n".join(
            "(" + ", ".join(literal(row.get(field["name"]), field) for field in fields) + ")" for row in rows
        )
        statements.append(f"INSERT INTO {name} ({columns}) VALUES\n{values};")
    return statements


def column_definitions(fields):
    return ", ".join(f"{field['name']} {type_sql(field)}" for field in fields)


def type_sql(field, element=False):
    if field.get("mode") == "REPEATED" and not element:
        return f"ARRAY<{type_sql(field, element=True)}>"
    if field["type"] in ("RECORD", "STRUCT"):
        return "STRUCT<" + ", ".join(f"{sub['name']} {type_sql(sub)}" for sub in field["fields"]) + ">"
    return SQL_TYPES[field["type"]]


def literal(value, field, element=False):
    """Returns a typed SQL literal of a JSON value."""
    if field.get("mode") == "REPEATED" and not element:
        items = value or []
        return f"{type_sql(field)}[" + ", ".join(literal(item, field, element=True) for item in items) + "]"
    if value is None:
        return f"CAST(NULL AS {type_sql(field, element=True)})"
    kind = field["type"]
    if kind in ("RECORD", "STRUCT"):
        values = ", ".join(literal(value.get(sub["name"]), sub) for sub in field["fields"])
        return f"{type_sql(field, element=True)}({values})"
    if kind in ("BOOLEAN", "BOOL"):
        return "TRUE" if value else "FALSE"
    if kind == "STRING":
        return string_literal(value)
    if kind == "JSON":
        return f"JSON {string_literal(json.dumps(value))}"
    return f"CAST({string_literal(str(value))} AS {SQL_TYPES[kind]})"


def string_literal(text):
    return json.dumps(text, ensure_ascii=False)


# --- Run --------------------------------------------------------------------------------------


def run_script(script, project, location, job_id):
    """Runs the script and returns the rows of each table of its final SELECT."""
    command = [
        "bq", "--quiet", f"--project_id={project}", f"--location={location}", "--format=json",
        "query", f"--job_id={job_id}", "--use_legacy_sql=false",
        f"--maximum_bytes_billed={MAXIMUM_BYTES_BILLED}",
    ]
    # Linux limits one argument to 128 KiB, and the script of a fixture case can be longer. So `bq` reads
    # the script from its standard input.
    process = subprocess.run(command, input=script, capture_output=True, text=True)
    if process.returncode != 0:
        raise ScriptError(process.stdout + process.stderr, script)
    try:
        output = json.loads(process.stdout, parse_float=decimal.Decimal)
    except json.JSONDecodeError as error:
        raise CaseError(f"cannot read the output of bq: {error}\n{process.stdout}") from error
    final = next(
        (item for item in reversed(output) if isinstance(item, list)),
        output if output and isinstance(output[0], dict) else [],
    )
    return {
        row["table_name"]: json.loads(row["table_rows"], parse_float=decimal.Decimal) for row in final
    }


def read_bytes_billed(job_id, project, location):
    command = ["bq", f"--project_id={project}", f"--location={location}", "--format=json", "show", "-j", job_id]
    process = subprocess.run(command, capture_output=True, text=True)
    if process.returncode != 0:
        return "unknown"
    statistics = json.loads(process.stdout).get("statistics", {}).get("query", {})
    return statistics.get("totalBytesBilled", "unknown")


# --- Compare ----------------------------------------------------------------------------------


def compare(name, table, fields, expected_rows, result_rows):
    expected = sorted(canonical_row(row, fields) for row in expected_rows)
    result = sorted(canonical_row(row, fields) for row in result_rows)
    if expected == result:
        return True
    print(f"FAIL {name}: the rows of `{table}` differ")
    for row in sorted(set(expected) - set(result)):
        print(f"  missing:    {row}")
    for row in sorted(set(result) - set(expected)):
        print(f"  unexpected: {row}")
    if set(expected) == set(result):
        print("  the rows are equal, their counts differ")
    return False


def compare_columns(name, expected, shape):
    table, (fields, _) = next(iter(expected.items()))
    want = [field["name"] for field in fields]
    got = list(shape)
    if want == got:
        return True
    print(f"FAIL {name}: the columns of `{table}` are {got}, the schema has {want}")
    return False


def canonical_row(row, fields):
    """Returns the canonical JSON text of a row: sorted keys, no null values, numbers as text."""
    return json.dumps(canonical(row, {"type": "RECORD", "fields": fields} if fields else None), sort_keys=True)


def canonical(value, field):
    if value is None:
        return None
    if field is not None and field.get("mode") == "REPEATED":
        element = dict(field, mode="NULLABLE")
        return [canonical(item, element) for item in value]
    if isinstance(value, dict):
        subfields = {sub["name"]: sub for sub in (field or {}).get("fields", [])} if field else {}
        pairs = {key: canonical(item, subfields.get(key)) for key, item in value.items()}
        return {key: item for key, item in pairs.items() if item is not None}
    if isinstance(value, list):
        return [canonical(item, None) for item in value]
    kind = field["type"] if field else None
    if kind in NUMBER_TYPES or (kind is None and isinstance(value, (int, decimal.Decimal)) and not isinstance(value, bool)):
        return decimal_text(decimal.Decimal(str(value)))
    if kind in FLOAT_TYPES:
        # Twelve significant digits, so a ratio does not depend on the last bits of a float.
        return decimal_text(decimal.Decimal(f"{float(value):.12g}"))
    if kind == "TIMESTAMP":
        return timestamp_text(value)
    return value


def decimal_text(number):
    text = format(number.normalize(), "f")
    return "0" if text in ("-0", "0") else text


def timestamp_text(value):
    text = str(value).replace(" UTC", "+00:00").replace("Z", "+00:00")
    try:
        moment = datetime.datetime.fromisoformat(text)
    except ValueError:
        return value
    if moment.tzinfo is None:
        moment = moment.replace(tzinfo=datetime.timezone.utc)
    return moment.astimezone(datetime.timezone.utc).isoformat()


if __name__ == "__main__":
    main()

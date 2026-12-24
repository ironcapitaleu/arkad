#!/usr/bin/env python3
"""Compares the bodies of `files.sql` with the fixtures of `gold/fixtures/`.

Usage: python3 gold/tests/cases/files/compare_fixtures.py [--project arkad-dev-516509] [--location europe-west6] [cik ...]

The script turns the values of the fixtures into input rows of the gold tables, runs `files.sql`
in BigQuery with the literal helpers of `gold/tests/run.py`, and compares each body with its
fixture after a canonical JSON form. Without a CIK, it compares the two list files and the six
company files. Each company runs as its own query: the rows of one company fill about 600 KB of
query text, and BigQuery takes at most 1 MB.

The canonical form sorts the keys of each object and writes each number as a normalized decimal.
It also sorts the segment entries by axis and member: `gold/DESIGN.md` puts the entries of the
axis `business` first and sets no order within an axis.

The script reads no real table and writes no table. It exits with status 1 if a body differs.
"""

import argparse
import decimal
import importlib.util
import json
import pathlib
import subprocess
import sys
import time

ROOT = pathlib.Path(__file__).resolve().parents[4]
FIXTURES = ROOT / "gold" / "fixtures"
RUNNER = ROOT / "gold" / "tests" / "run.py"

AS_OF = "2026-12-04"
PER_SHARE_CONCEPTS = {"EarningsPerShareBasic", "EarningsPerShareDiluted"}
AMOUNT_METRICS = {"free_cash_flow", "shareholder_returns", "cash_and_investments"}
NO_PROVENANCE = {
    "rules": [],
    "facts": {"element": [], "value": [], "period_start": [], "period_end": [], "accession_number": []},
    "values": [],
}
SCREENER_SKIPPED = {"cik", "ticker", "name", "currency", "active", "latest_filed", "template"}


def main():
    arguments = parse_arguments()
    runner = load_runner()
    companies = read_fixture(FIXTURES / "companies.json")
    screener = read_fixture(FIXTURES / "screener.json")
    ciks = arguments.ciks or [None] + list(companies["columns"]["cik"])
    failures = 0
    for cik in ciks:
        if cik is None:
            inputs = list_inputs(companies, screener)
            wanted = {
                "companies.json": companies,
                "screener.json": screener,
            }
        else:
            company = read_fixture(FIXTURES / "companies" / f"{cik}.json")
            # The two keys are optional in the contract, and `files.sql` always writes them.
            company.setdefault("share_counts", {"counts": [], "splits": []})
            company.setdefault("provenance", NO_PROVENANCE)
            inputs = company_inputs(company, screener)
            wanted = {f"companies/{cik}.json": company}
        label = cik or "lists"
        bodies, bytes_billed = run_files(runner, inputs, arguments, f"sta-719_fixture_{label}")
        for path, fixture in wanted.items():
            if path not in bodies:
                print(f"FAIL {path}: files.sql wrote no row for it")
                failures += 1
                continue
            differences = list(differ(canonical(fixture), canonical(bodies[path]), path))
            if differences:
                failures += 1
                print(f"FAIL {path} ({bytes_billed} bytes billed)")
                for line in differences[:20]:
                    print(f"  {line}")
            else:
                print(f"PASS {path} ({bytes_billed} bytes billed)")
    sys.exit(1 if failures else 0)


def parse_arguments():
    parser = argparse.ArgumentParser(description="Compare the bodies of files.sql with the fixtures.")
    parser.add_argument("--project", default="arkad-dev-516509", help="The project of the jobs")
    parser.add_argument("--location", default="europe-west6", help="The location of the jobs")
    parser.add_argument("ciks", nargs="*", help="CIKs of fixture companies. Default: the list files and every company")
    return parser.parse_args()


def load_runner():
    spec = importlib.util.spec_from_file_location("gold_test_runner", RUNNER)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def read_fixture(path):
    return json.loads(path.read_text(), parse_float=decimal.Decimal)


# --- Input rows -------------------------------------------------------------------------------


def build_runs():
    return [{"build_id": "fixture", "mode": "daily", "started_at": f"{AS_OF}T07:13:00Z", "as_of": AS_OF}]


def list_inputs(companies, screener):
    """Returns the rows of `companies`, `screener`, and `build_runs` for the two list files."""
    columns = companies["columns"]
    company_rows = [
        {"cik": cik, "name": name, "tickers": tickers, "currency": currency, "latest_filed": latest_filed,
         "template": template}
        for cik, name, tickers, currency, latest_filed, template in zip(
            columns["cik"],
            columns["name"],
            columns["tickers"],
            screener["columns"]["currency"],
            screener["columns"]["latest_filed"],
            screener["columns"]["template"],
        )
    ]
    return {
        "gold.build_runs": build_runs(),
        "gold.companies": company_rows,
        "gold.screener": screener_rows(screener),
    }


def screener_rows(screener):
    columns = screener["columns"]
    rows = []
    for index, cik in enumerate(columns["cik"]):
        row = {"cik": cik}
        for name, values in columns.items():
            if name not in SCREENER_SKIPPED and values[index] is not None:
                row[name] = values[index]
        rows.append(row)
    return rows


def company_inputs(company, screener):
    """Returns the input rows of every table that one company file reads."""
    info = company["company"]
    cik = info["cik"]
    filings = company["filings"]
    filing_rows = [dict(zip(filings, values), cik=cik) for values in zip(*filings.values())]
    company_row = {
        "cik": cik,
        "name": info["name"],
        "tickers": info["tickers"],
        "currency": info["currency"],
        "fiscal_year_end_month": info["fiscal_year_end_month"],
        "sic": info["sic"],
        "template": info["template"],
        "template_rule": info["template_rule"],
        "latest_filed": max(filings["filed"]) if filings["filed"] else None,
    }
    inputs = {
        "gold.build_runs": build_runs(),
        "gold.companies": [company_row],
        "gold.filings": [{key: value for key, value in row.items() if value is not None} for row in filing_rows],
        "gold.screener": [row for row in screener_rows(screener) if row["cik"] == cik],
        "gold.shares": share_rows(cik, company["shares"]),
        "gold.share_counts": share_count_rows(cik, company["share_counts"]["counts"]),
        "gold.split_events": [dict(split, cik=cik) for split in company["share_counts"]["splits"]],
        "gold.segments": segment_rows(cik, company["segments"]),
    }
    inputs.update(financial_rows(cik, company["financials"]))
    return inputs


def financial_rows(cik, financials):
    periods, lines, per_share, metrics = [], [], [], []
    for block, data in financials.items():
        period_ends = data["period_ends"]
        periods.extend({"cik": cik, "block": block, "period_end": end} for end in period_ends)
        for concept, values in data["lines"].items():
            derived = data["derived"].get(concept, [False] * len(values))
            for end, value, is_derived in zip(period_ends, values, derived):
                if value is None:
                    continue
                key = {"cik": cik, "block": block, "period_end": end, "concept": concept, "value": value}
                if concept in PER_SHARE_CONCEPTS:
                    per_share.append(key)
                else:
                    lines.append(dict(key, derived=is_derived))
        for metric, values in data["metrics"].items():
            column = "amount" if metric in AMOUNT_METRICS else "value"
            for end, value in zip(period_ends, values):
                if value is not None:
                    metrics.append({"cik": cik, "block": block, "period_end": end, "metric": metric, column: value})
    return {
        "gold.statement_periods": periods,
        "gold.statement_lines": lines,
        "gold.per_share_lines": per_share,
        "gold.metrics": metrics,
    }


def share_rows(cik, shares):
    return [
        {
            "cik": cik,
            "period_end": end,
            "shares_outstanding": count,
            "split_factor": factor,
            "classes": [
                {"member": entry["member"], "name": entry["name"], "shares": entry["shares_outstanding"][index]}
                for entry in shares.get("classes", [])
                if entry["shares_outstanding"][index] is not None
            ],
        }
        for index, (end, count, factor) in enumerate(
            zip(shares["period_ends"], shares["shares_outstanding"], shares["split_factor"])
        )
    ]


def share_count_rows(cik, counts):
    rows = []
    for entry in counts:
        starts = entry["period_starts"] or [None] * len(entry["period_ends"])
        key = {name: entry[name] for name in ("concept", "kind", "measure", "place", "member", "name")}
        for start, end, value, filed in zip(starts, entry["period_ends"], entry["values"], entry["filed"]):
            row = dict(key, cik=cik, period_start=start, period_end=end, value=value, filed=filed)
            rows.append({name: item for name, item in row.items() if item is not None})
    return rows


def segment_rows(cik, segments):
    rows = []
    for entry in segments["segments"]:
        for index, end in enumerate(segments["fiscal_year_ends"]):
            revenue, operating_income = entry["revenue"][index], entry["operating_income"][index]
            if revenue is None and operating_income is None:
                continue
            row = {"cik": cik, "axis": entry["axis"], "member": entry["member"], "name": entry["name"], "full_name": entry["full_name"], "template": entry["template"]}
            # A person chose the names of the fixtures. `files.sql` does not export `name_source`, so
            # any of its values gives the same body.
            row.update(name_source="filed", fiscal_year_end=end, revenue=revenue, operating_income=operating_income)
            rows.append({key: value for key, value in row.items() if value is not None})
    return rows


# --- Run --------------------------------------------------------------------------------------


def run_files(runner, inputs, arguments, label):
    """Runs `files.sql` on the input rows and returns the body of each path and the bytes billed."""
    job_id = f"{label}_{int(time.time())}"
    query = literal_query(runner, inputs)
    command = [
        "bq", "--quiet", f"--project_id={arguments.project}", f"--location={arguments.location}", "--format=json",
        "query", f"--job_id={job_id}", "--use_legacy_sql=false",
        f"--maximum_bytes_billed={runner.MAXIMUM_BYTES_BILLED}",
    ]
    # The query goes through standard input: one argument of a process holds at most 128 KiB.
    process = subprocess.run(command, input=query, capture_output=True, text=True)
    if process.returncode != 0:
        sys.exit(f"bq failed for job {job_id}:\n{process.stdout}{process.stderr}")
    bodies = {row["path"]: json.loads(row["body"], parse_float=decimal.Decimal) for row in json.loads(process.stdout)}
    return bodies, runner.read_bytes_billed(job_id, arguments.project, arguments.location)


def literal_query(runner, inputs):
    """Returns `files.sql` with each gold table replaced by a CTE of literal rows.

    The query references no table, so it bills nothing. A temp table of the runner bills at least
    10 MB per statement and table, about 136 MB for one run of `files.sql`.
    """
    sql = (runner.GOLD_SQL / "files.sql").read_text().strip().rstrip(";")
    tables = {table for _, table in runner.REFERENCE.findall(runner.strip_comments(sql))}
    ctes = []
    for table in sorted(tables):
        fields = runner.gold_schema(table)
        rows = inputs.get(f"gold.{table}", [])
        values = ",\n".join(
            "(" + ", ".join(runner.literal(row.get(field["name"]), field) for field in fields) + ")" for row in rows
        )
        struct ="STRUCT<" + ", ".join(f"{field['name']} {runner.type_sql(field)}" for field in fields) + ">"
        ctes.append(f"{runner.temp_name('gold', table)} AS (SELECT * FROM UNNEST(ARRAY<{struct}>[\n{values}]))")
    body = runner.REFERENCE.sub(lambda match: runner.temp_name(match.group(1), match.group(2)), sql)
    head, _, rest = body.partition("\nWITH\n")
    return f"{head}\nWITH\n" + ",\n".join(ctes) + ",\n" + rest


# --- Compare ----------------------------------------------------------------------------------


def canonical(value):
    """Returns the value with normalized numbers and the segment entries sorted by axis and member."""
    if isinstance(value, dict):
        result = {key: canonical(item) for key, item in sorted(value.items())}
        if "fiscal_year_ends" in result and "segments" in result:
            result["segments"] = sorted(result["segments"], key=lambda entry: (entry["axis"], entry["member"]))
        return result
    if isinstance(value, list):
        return [canonical(item) for item in value]
    if isinstance(value, bool) or value is None or isinstance(value, str):
        return value
    text = format(decimal.Decimal(str(value)).normalize(), "f")
    return "0" if text in ("-0", "0") else text


def differ(expected, result, path):
    """Yields one line per difference between two canonical values."""
    if isinstance(expected, dict) and isinstance(result, dict):
        for key in sorted(set(expected) | set(result)):
            if key not in result:
                yield f"{path}.{key}: missing"
            elif key not in expected:
                yield f"{path}.{key}: unexpected"
            else:
                yield from differ(expected[key], result[key], f"{path}.{key}")
    elif isinstance(expected, list) and isinstance(result, list) and len(expected) == len(result):
        for index, (left, right) in enumerate(zip(expected, result)):
            yield from differ(left, right, f"{path}[{index}]")
    elif expected != result:
        yield f"{path}: fixture {json.dumps(expected)[:120]}, files.sql {json.dumps(result)[:120]}"


if __name__ == "__main__":
    main()

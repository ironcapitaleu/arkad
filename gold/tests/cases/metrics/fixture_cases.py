#!/usr/bin/env python3
"""Writes the fixture cases of `metrics`, `per_share_lines`, and `screener` from `gold/fixtures/`.

Usage: python3 gold/tests/cases/metrics/fixture_cases.py

Each case seeds the input tables with the values of the six fixture companies and expects the
values of the fixtures. Run this script again after a change to the fixtures, then run the cases
with `gold/tests/run.py`.

The cases:

- `metrics/fixture_<cik>/`: one case per company, because `bq` takes a script of at most
  128 KiB. The input holds the lines that the metrics read, in both blocks.
- `screener/fixture_companies/`: the lines that the screener reads, in the latest 8 quarters, and
  the latest 8 share counts of each company. The screener reads at most 8 quarters and the counts
  of one year. `bq` takes a script of at most 128 KiB, so the case holds no other line.
- `per_share_lines/fixture_companies/`: the per-share lines before the split adjustment. The
  fixtures hold the adjusted values. This script multiplies each by the splits filed after the
  filing of the value, and the case checks that the SQL divides them back. The splits come from
  the changes of `split_factor` in the `shares` of the fixtures, plus the split of 7 for 1 of
  Apple, filed with the 10-Q for the quarter that ended on 2014-06-28. That split lies before the
  first share count of the fixtures.
"""

import datetime
import decimal
import json
import pathlib

ROOT = pathlib.Path(__file__).resolve().parents[4]
FIXTURES = ROOT / "gold" / "fixtures"
CASES = ROOT / "gold" / "tests" / "cases"

METRIC_CONCEPTS = [
    "Revenue", "GrossProfit", "OperatingIncome", "NetIncome", "ResearchDevelopment", "OperatingCashFlow",
    "CapitalExpenditures", "ShareRepurchases", "DividendsPaid", "CashAndEquivalents", "ShortTermInvestments",
]
SCREENER_CONCEPTS = [
    "Revenue", "GrossProfit", "OperatingIncome", "PretaxIncome", "NetIncome", "ResearchDevelopment", "OperatingCashFlow",
    "CapitalExpenditures", "CashAndEquivalents", "ShortTermInvestments", "LongTermDebt", "Equity",
]
PER_SHARE_CONCEPTS = ["EarningsPerShareBasic", "EarningsPerShareDiluted"]
AMOUNT_METRICS = {"free_cash_flow", "shareholder_returns", "cash_and_investments"}
SCREENER_QUARTERS = 8
SCREENER_SHARE_COUNTS = 8
# The split of Apple that lies before the first share count of the fixtures: (CIK, filed, ratio).
EARLY_SPLITS = [("0000320193", "2014-07-23", 7)]


def main():
    companies = [json.loads(path.read_text()) for path in sorted((FIXTURES / "companies").glob("*.json"))]
    for company in companies:
        write_metrics_case(company)
    write_screener_case(companies)
    write_per_share_case(companies)


def write_metrics_case(company):
    cik = company["company"]["cik"]
    periods, lines, expected = [], [], []
    for block, data in company["financials"].items():
        for index, period_end in enumerate(data["period_ends"]):
            periods.append({"cik": cik, "block": block, "period_end": period_end})
            lines.extend(line_rows(cik, block, data, index, METRIC_CONCEPTS))
            for metric, values in data["metrics"].items():
                if values[index] is None:
                    continue
                column = "amount" if metric in AMOUNT_METRICS else "value"
                expected.append({"cik": cik, "block": block, "period_end": period_end, "metric": metric,
                                 column: values[index]})
    write_case(
        "metrics", f"fixture_{cik}",
        f"The metrics of the fixture company {cik}, with the lines of its fixture as input. The "
        "fixture rounds each ratio to six decimals.",
        {"gold.statement_periods": periods, "gold.statement_lines": lines},
        expected,
    )


def write_screener_case(companies):
    inputs = {"gold.companies": [], "gold.statement_periods": [], "gold.statement_lines": [], "gold.shares": []}
    screener = json.loads((FIXTURES / "screener.json").read_text())["columns"]
    for company in companies:
        attributes = company["company"]
        cik = attributes["cik"]
        inputs["gold.companies"].append({
            "cik": cik, "name": attributes["name"], "tickers": attributes["tickers"],
            "currency": attributes["currency"], "fiscal_year_end_month": attributes["fiscal_year_end_month"],
            "sic": attributes["sic"], "template": attributes["template"],
        })
        quarterly = company["financials"]["quarterly"]
        first = len(quarterly["period_ends"]) - SCREENER_QUARTERS
        for index in range(max(first, 0), len(quarterly["period_ends"])):
            period_end = quarterly["period_ends"][index]
            inputs["gold.statement_periods"].append({"cik": cik, "block": "quarterly", "period_end": period_end})
            # No fixture quarter comes from a restated year, so each quarter adds its own value.
            inputs["gold.statement_lines"].extend(
                {**line, "trailing_value": line["value"]}
                for line in line_rows(cik, "quarterly", quarterly, index, SCREENER_CONCEPTS)
            )
        shares = company["shares"]
        for index in range(max(len(shares["period_ends"]) - SCREENER_SHARE_COUNTS, 0), len(shares["period_ends"])):
            inputs["gold.shares"].append({
                "cik": cik, "period_end": shares["period_ends"][index],
                "shares_outstanding": shares["shares_outstanding"][index],
                "split_factor": shares["split_factor"][index],
            })
    skipped = {"ticker", "name", "currency", "active", "latest_filed", "template"}
    expected = [
        {column: values[row] for column, values in screener.items() if column not in skipped and values[row] is not None}
        for row in range(len(screener["cik"]))
    ]
    write_case(
        "screener", "fixture_companies",
        "The screener rows of the six fixture companies, with their latest quarters and share counts "
        "as input. The fixture rounds each ratio to six decimals.",
        inputs, expected,
    )


def write_per_share_case(companies):
    splits, lines, expected = [], [], []
    for company in companies:
        cik = company["company"]["cik"]
        filings = company["filings"]
        company_splits = split_events(cik, company["shares"], filings)
        splits.extend(company_splits)
        for block, data in company["financials"].items():
            for index, period_end in enumerate(data["period_ends"]):
                filed = first_filing(filings, period_end)
                for concept in PER_SHARE_CONCEPTS:
                    value = data["lines"].get(concept, [None] * len(data["period_ends"]))[index]
                    if value is None:
                        continue
                    factor = 1
                    for split in company_splits:
                        if split["filed"] > filed:
                            factor *= split["ratio"]
                    lines.append({"cik": cik, "block": block, "period_end": period_end, "concept": concept,
                                  "value": scaled(value, factor), "derived": False,
                                  "filing_id": f"sec:{cik}-{filed}", "filed": filed})
                    expected.append({"cik": cik, "block": block, "period_end": period_end, "concept": concept,
                                     "value": value})
    write_case(
        "per_share_lines", "fixture_companies",
        "The per-share lines of the six fixture companies. The input holds each fixture value times "
        "the splits filed after its filing, and the SQL divides it back.",
        {"gold.split_events": splits, "gold.statement_lines": lines},
        expected,
    )


def line_rows(cik, block, data, index, concepts):
    rows = []
    for concept in concepts:
        value = data["lines"].get(concept, [None] * len(data["period_ends"]))[index]
        if value is None:
            continue
        derived = data.get("derived", {}).get(concept, [False] * len(data["period_ends"]))[index]
        rows.append({"cik": cik, "block": block, "period_end": data["period_ends"][index], "concept": concept,
                     "value": value, "derived": derived})
    return rows


def split_events(cik, shares, filings):
    """Returns a split wherever `split_factor` changes between two share counts."""
    events = [{"cik": cik, "filing_id": f"sec:{cik}-{filed}", "filed": filed, "ratio": ratio}
              for split_cik, filed, ratio in EARLY_SPLITS if split_cik == cik]
    factors = shares["split_factor"]
    for index in range(1, len(factors)):
        if factors[index] != factors[index - 1]:
            filed = first_filing(filings, shares["period_ends"][index])
            ratio = factors[index - 1] / factors[index]
            events.append({"cik": cik, "filing_id": f"sec:{cik}-{filed}", "filed": filed,
                           "ratio": int(ratio) if ratio == int(ratio) else ratio})
    return events


def first_filing(filings, period_end):
    """Returns the filing date of the first filing whose period of report lies within 7 days."""
    end = datetime.date.fromisoformat(period_end)
    dates = [
        filed for filed, report in zip(filings["filed"], filings["period_of_report"])
        if report and abs((datetime.date.fromisoformat(report) - end).days) <= 7
    ]
    if not dates:
        dates = [filed for filed in filings["filed"] if filed > period_end]
    return min(dates)


def scaled(value, factor):
    """Returns the value times the factor as an exact decimal text."""
    return str(decimal.Decimal(str(value)) * decimal.Decimal(str(factor)))


def write_case(table, name, description, inputs, expected):
    folder = CASES / table / name
    write_json(folder / "case.json", {"description": description, "sql": f"{table}.sql", "mode": "select", "args": {}})
    for input_name, rows in inputs.items():
        write_json(folder / "input" / f"{input_name}.json", rows)
    write_json(folder / "expected" / f"{table}.json", expected)


def write_json(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("[\n" + ",\n".join(json.dumps(row) for row in value) + "\n]\n" if isinstance(value, list)
                    else json.dumps(value, indent=2) + "\n")


if __name__ == "__main__":
    main()

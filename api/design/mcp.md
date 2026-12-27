# The MCP Server

## Purpose

The MCP server lets an AI client, such as Claude, read our figures. MCP is the Model Context
Protocol: a client asks a server for its list of tools, then calls a tool. The server is the route
`/mcp` of the service `api`. It offers three tools: `find_company`, `get_financials`, and
`get_segments`.

[ADR 0198](../../docs/adr/0198-mcp-server-as-a-route-of-api.md) says why the server is a route of
`api`, and why only tool calls count toward the quota.

Status: a design. No code implements it.

## Path of a Call

A client sends each message as `POST /mcp`, with an API key in the header `Authorization`.

```mermaid
flowchart TB
    C["Client: POST /mcp"] --> K{"Valid API key or login token,<br/>and a plan with API access?"}
    K -->|no| E1["401 or 403.<br/>No tool runs"]
    K -->|yes| T{"Is the message<br/>a protocol call?"}
    T -->|"yes: start, ping, tool list"| P["Answer of the protocol"]
    T -->|"no: tool call, or unknown"| Q{"Below the quota?"}
    Q -->|no| E2["429.<br/>No tool runs"]
    Q -->|yes| R["Tool"]
    R --> S["Port for company data"]
    S -->|"cache, else HTTP"| F["Company file or company list"]
```

- **The key check and the quota are the ones of `/v1`.** `check_access` runs first, then the quota.
  Both answer with the problem body of `/v1`.
- **A tool call costs one call of the quota.** It counts toward the same numbers as a call to `/v1`.
- **A protocol call needs a valid key, but costs nothing.** These are `initialize`, `ping`,
  `tools/list`, `server/discover`, and every message that starts with `notifications/`. The client
  sends them on its own. A body that the server cannot read, or with another method, costs one call.
- **The server keeps no state between two calls.** Cloud Run can stop the service and start it again
  without a break for the client.

## Source of the Figures

The tools read `companies.json` and `companies/{cik}.json`.
[`gold/DESIGN.md`](../../gold/DESIGN.md) describes both. A tool never reads another source and never
computes a figure.

The files sit behind a port of `api`, so another source needs a new adapter only. The first adapter
reads the files over HTTP. It has a base address from the configuration, a time limit, and a cache
with a limit on time and size.

**The company files are at public addresses.** A person who knows an address can read a whole file
without a key. The rules below protect the MCP server, not the files.
([STA-1073](https://linear.app/state-machine/issue/STA-1073), accessed 2026-12-27) is about closing
the addresses.

## Tools

Each answer is JSON. The figures of the examples are the figures of Apple on 2026-12-27.

### `find_company`

| Input | Type | Rule |
| ----- | ---- | ---- |
| `query` | text | A name, a part of a name, a ticker, or a CIK. Not empty |

The answer holds 5 companies at most, the best match first: an equal CIK or ticker, then an equal
name, then a name that starts with the text, then a name that holds it.

```json
{ "query": "AAPL" }
```

```json
{
  "matches": [{ "cik": "0000320193", "name": "Apple Inc.", "tickers": ["AAPL"] }],
  "more_matches": false
}
```

### `get_financials`

| Input | Type | Rule |
| ----- | ---- | ---- |
| `cik` | text | 1 to 10 digits |
| `period` | `annual` or `quarterly` | Default `annual` |
| `periods` | number | 1 to 12, counted back from the latest. Default 5 |
| `lines` | list of text | 1 to 15 names of a line or a metric. Default: the main lines |

The main lines are `Revenue`, `GrossProfit`, `OperatingIncome`, `NetIncome`,
`EarningsPerShareDiluted`, `OperatingCashFlow`, `CapitalExpenditures`, `free_cash_flow`, `Assets`,
and `Equity`.

```json
{ "cik": "0000320193", "periods": 2, "lines": ["Revenue", "gross_margin"] }
```

```json
{
  "company": { "cik": "0000320193", "name": "Apple Inc.", "tickers": ["AAPL"] },
  "currency": "USD",
  "data_date": "2026-12-27",
  "company_page": "https://arkadic.com/companies/0000320193",
  "period": "annual",
  "period_ends": ["2025-09-27", "2026-09-26"],
  "lines": [
    { "name": "Revenue", "unit": "USD", "values": [416161000000, 478834000000] },
    { "name": "gross_margin", "unit": "ratio", "values": [0.469052, 0.487856] }
  ],
  "notes": []
}
```

### `get_segments`

| Input | Type | Rule |
| ----- | ---- | ---- |
| `cik` | text | 1 to 10 digits |
| `periods` | number | 1 to 12 fiscal years, counted back from the latest. Default 5 |
| `axis` | `business`, `geographic`, `product`, or `subsegment` | Default: all four |

An answer holds 40 entries at most. If the company has more, a note says so and asks for one `axis`.

```json
{ "cik": "0000320193", "periods": 2, "axis": "business" }
```

```json
{
  "company": { "cik": "0000320193", "name": "Apple Inc.", "tickers": ["AAPL"] },
  "currency": "USD",
  "data_date": "2026-12-27",
  "company_page": "https://arkadic.com/companies/0000320193",
  "fiscal_year_ends": ["2025-09-27", "2026-09-26"],
  "segments": [
    {
      "axis": "business",
      "name": "Americas",
      "part_of": null,
      "revenue": [178353000000, 198083000000],
      "operating_income": [72480000000, 86008000000]
    }
  ],
  "notes": ["Each axis splits the same revenue in its own way. Never add entries of two axes."]
}
```

The example shows one entry of the answer. `part_of` names the business segment that holds the
entry. The value of the entry is already in the value of that segment.

## Answers Without a Figure

| Case | Answer |
| ---- | ------ |
| An empty figure | `null`, never 0. A note says: "null means that we have no value. It does not mean 0." |
| A main line that the company does not have | `null` for each period, with the same note |
| An unknown company | A tool error that asks the client to call `find_company` |
| An unknown line | A tool error that names the lines and metrics of this company |
| An empty search, or an input outside its rule | A tool error that names the rule |
| A failed read, or a file with an unknown `schema_version` | A tool error that says the data is not available now. The log holds the cause |

A tool error is an answer of the tool with `isError` set, so the AI reads the text and can correct
its call. The text never holds an address of a file.

## Protection of the Data

- No call without a valid key.
- One company per call of `get_financials` and `get_segments`.
- 12 periods at most per call, always the latest ones. No input skips a period.
- 15 lines at most per call, and 40 segment entries at most.
- 5 companies at most per search. No tool returns the list of all companies.
- No tool returns a whole company file.
- The depth of the plan holds as on `/v1`. A plan with recent years only gives those years, and
  `get_segments` answers with a tool error.

## What the Tools Never Do

A tool gives figures only. No answer and no description of a tool holds advice, a rating, or a
forecast.

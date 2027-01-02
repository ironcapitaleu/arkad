# The MCP Server

## Purpose

The MCP server lets an AI client, such as Claude, read our figures. MCP is the Model Context
Protocol: a client asks a server for its list of tools, then calls a tool. The server is the route
`/mcp` of the service `api`. It offers three tools: `find_company`, `get_financials`, and
`get_segments`.

[ADR 0198](../../docs/adr/0198-mcp-server-as-a-route-of-api.md) says why the server is a route of
`api`. [ADR 0199](../../docs/adr/0199-only-tool-calls-count-toward-the-quota.md) says why only tool
calls count toward the quota. [ADR 0208](../../docs/adr/0208-mcp-accepts-supabase-oauth-tokens.md)
says why `/mcp` accepts the tokens of the OAuth sign-in. [The guide](../docs/mcp.md)
says how to connect a client.

Status: `/mcp` offers the three tools.

## Path of a Call

A client sends each message as `POST /mcp`, with an API key or an OAuth token in the header
`Authorization`.

```mermaid
flowchart TB
    C["Client: POST /mcp"] --> K{"Valid API key or OAuth token,<br/>and a plan with API access?"}
    K -->|no| E1["401 or 403.<br/>No tool runs"]
    K -->|yes| T{"Is the message<br/>a protocol call?"}
    T -->|"yes: start, ping, tool list"| P["Answer of the protocol"]
    T -->|"no"| Q{"Below the quota?"}
    Q -->|no| E2["429, or 400 if a shorter list<br/>can succeed. No tool runs"]
    Q -->|yes| M{"Is it a tool call?"}
    M -->|no| E3["Error of the protocol"]
    M -->|yes| R["Tool"]
    R --> S["Port for company data"]
    S -->|"cache, else HTTP"| F["Company file or company list"]
```

- **The key check and the quota are the middleware of `/v1/account`.** `check_access` runs first,
  then the quota. Both answer with the problem body of `/v1`.
- **`/mcp` never accepts a login token of our website.** `check_access` gives such a token API access
  on every plan, for the pages of the website.
- **An OAuth token counts as an API key.** It gets the limits and the depth that the plan gives an API
  key, and shares the counts of the API keys of the account.
- **A tool call costs one call of the quota.** It counts toward the same numbers as a call to `/v1`.
  A call for a list of companies costs one call per company. See "Several Companies in One Call".
- **A protocol call needs a valid credential, but costs nothing.** These are `initialize`, `ping`,
  `tools/list`, `server/discover`, and every message whose method starts with `notifications/`. The
  client sends them on its own. A body that the server cannot read, or with another method, costs
  one call.
- **A body has 64 KB at most.** The server reads the whole body before it counts the call. A larger
  body gets `400` and costs nothing.
- **The server keeps no state between two calls.** Cloud Run can stop the service and start it again
  without a break for the client.

## Sign-In With OAuth

A person can connect an AI client without an API key. The client sends the person to the OAuth
server of our Supabase project, where the person signs in and agrees. The client then sends the
token that it got.

The sign-in is on if the variable `API_PUBLIC_URL` holds the public address of `api`. Without it,
`/mcp` accepts an API key only, answers `401` with the code `api_key_required` to every other
credential, and serves no metadata.

```mermaid
sequenceDiagram
    participant C as AI client
    participant A as api
    participant S as Supabase Auth
    C->>A: POST /mcp without a credential
    A-->>C: 401, WWW-Authenticate names the metadata
    C->>A: GET /.well-known/oauth-protected-resource/mcp
    A-->>C: Address of /mcp and of Supabase Auth
    C->>S: Sign-in and consent of the person
    S-->>C: Token
    C->>A: POST /mcp with the token
    A-->>C: Answer
```

- **Each `401` of `/mcp` names the metadata**, in the parameter `resource_metadata` of the header
  `WWW-Authenticate`.
- **The metadata follows RFC 9728** and needs no credential. `resource` is the address in
  `API_PUBLIC_URL` with `/mcp` at its end. A client compares it with the address that the person
  entered, so both must be equal. `authorization_servers` holds the issuer of the Supabase project.
- **The claim `client_id` marks an OAuth token.** The token of a sign-in on our website lacks it.
  Every other route refuses a token with this claim
  ([ADR 0205](../../docs/adr/0205-login-routes-refuse-oauth-tokens.md)).
- **A token works until it expires, one hour after its issue, even if its client lost the access.** `api`
  does not ask Supabase about each call. The check allows 30 more seconds for clocks that differ.
- **Two steps on Supabase stop new tokens.** The person revokes the grant of the client, or a
  maintainer deletes the client. A deletion stops the client for every person
  ([ADR 0208](../../docs/adr/0208-mcp-accepts-supabase-oauth-tokens.md), Amendment 1). The website has no
  page to revoke a grant. A disconnect in the client is a step of the client, and no test shows that it
  revokes the grant.
- **A token names no audience of ours.** `api` cannot tell whether a client got the token for `/mcp`
  or for another server that names the same Supabase project. The MCP specification asks for this
  check. [ADR 0208](../../docs/adr/0208-mcp-accepts-supabase-oauth-tokens.md) accepts the gap in
  `development` only.

## Protocol

The library `rmcp`, version 3.17, handles the protocol
([ADR 0200](../../docs/adr/0200-rmcp-handles-the-model-context-protocol.md)). It accepts the revisions
of MCP from 2024-11-05 to 2026-07-28. A client of a revision before 2026-07-28 starts with
`initialize`. The server does not offer the transport HTTP+SSE of revision 2024-11-05.

`api` changes four defaults of the library. It turns sessions and streams off, and it refuses every
request with the header `Origin`. It accepts every `Host`, because a web page that attacks through a
false host name sends `Origin` too.

| Message | Answer |
| ------- | ------ |
| A request | One JSON body, no stream |
| A notification | `202` with no body |
| An array of messages | `400`. No tool runs, and the body costs one call. This holds for revision 2025-03-26 too, which allows arrays |
| An unknown method | The error `-32601` of JSON-RPC, with `404` for revision 2026-07-28 and `200` for an older one |
| A missing or wrong header, revision 2026-07-28 | `400` with the error `-32020` of JSON-RPC |
| No header `MCP-Protocol-Version`, older revision | The normal answer |
| An unknown revision in the header and the body | `400` with the error `-32022` of JSON-RPC, which lists the supported revisions |
| An unknown revision in the header only | `400` |
| An unknown revision in `initialize` | `200` with a revision that the server supports |
| An unknown tool | The error `-32602` of JSON-RPC |
| `GET` or `DELETE` | `405`, because the server has no session. It costs no call, because it holds no message |
| A header `Origin` | `403`. A browser sends this header, and no web page calls the server |

## Source of the Figures

The tools read `companies.json` and `companies/{cik}.json`.
[`gold/DESIGN.md`](../../gold/DESIGN.md) describes both. A tool never reads another source and never
computes a figure. An answer gives the `as_of` date of the file as `data_date`.

The files sit behind a port of `api`, so another source needs a new adapter only. The first adapter
reads the files over HTTP. It has a time limit, and a cache with a limit on time and size. The configuration holds the address of
our website. The files are at `/data/` of this address, and the company pages are at `/companies/`. So
the link in an answer opens the page with the same figures.

**The company files are at public addresses.** A person who knows an address can read a whole file
without a key. The rules below protect the MCP server, not the files.
([STA-1073](https://linear.app/state-machine/issue/STA-1073), accessed 2026-12-27) is about closing
the addresses.

## Tools

An AI client picks a tool by its description. So each description says what the tool returns and when
to use it. The instructions of the server say when to use the tools as a group.

Each answer is JSON. The figures of the examples are the figures of Apple on 2026-12-27.

### `find_company`

| Input | Type | Rule |
| ----- | ---- | ---- |
| `query` | text | A name, a part of a name, a ticker, or a CIK with or without leading zeros. At least one letter or digit |

The answer holds 5 companies at most, the best match first: an equal CIK or ticker, then an equal
name, then a name that starts with the text, then a name that holds it. In each group, a company with a
ticker comes first, then the shorter name. The search compares only letters and digits, and
ignores case. So `coca-cola` finds `COCA COLA CO`, and `McDonald's` finds `MCDONALDS CORP`. Spaces and
signs count only for a match inside a name.

A match inside a name counts only if one of these holds:

- It crosses no space of the name, so `donalds` finds `McDonald's Corp`.
- It starts after a space, so `cocacola` finds `THE COCA COLA CO`.
- The query and the matched part of the name have a space or a sign at the same places, so
  `morgan chase` finds `JPMORGAN CHASE & CO`. An apostrophe does not count.

The match of `ikea` in `STRIKE AXE, INC` starts inside `STRIKE` and ends in `AXE`, but the query has no
space. So `ikea` does not find this company.

```json
{ "query": "AAPL" }
```

```json
{
  "matches": [{ "cik": "0000320193", "name": "Apple Inc.", "tickers": ["AAPL"] }],
  "more_matches": false,
  "notes": []
}
```

If the query has the form of an identifier that no company has, a note says what this means. See
"Identifiers That Match No Company".

### The Company of a Call

`get_financials` and `get_segments` take the company as a ticker, a full name, or a CIK. So a client
that knows the ticker needs no call of `find_company`.

- 1 to 10 digits are a CIK.
- A ticker counts only in capital letters. `COKE` is the ticker of Coca-Cola Consolidated, a bottler,
  so `Coke` must not return the figures of that company. `BRK.B` and `BRK-B` are the same ticker, but `H&R` is
  not the ticker `HR`.
- A full name counts without regard to case and signs, so `apple inc` names `Apple Inc.`.
- A tool returns figures only if the text names exactly one company. Otherwise the client gets the
  best matches of `find_company`, and never a guess.
- If the text has the form of an identifier that no company has, the error says what this means. See
  "Identifiers That Match No Company".

The input also accepts the name `cik` in place of `company`, because a client can hold an older list
of the tools. The schema of the tools does not show it.

[ADR 0209](../../docs/adr/0209-mcp-tools-take-a-company-by-its-exact-name.md) records why these rules
hold.

### Identifiers That Match No Company

A similar name does not help a client that gave an identifier. `SAP` is a part of `SAPIENT CORP`, but
Sapient is not the company that the client asks for. So if no company has the text, the
tools read its form:

| Kind | Form | In our list |
| ---- | ---- | ----------- |
| CIK | 1 to 10 digits, but not 9 | Yes |
| Ticker | 1 to 5 capital letters, such as `SAP`, or a root of 1 to 6 capital letters and digits with a suffix of 1 to 3 capital letters, such as `BRK.B` or `7203.T` | Yes |
| LEI | 20 capital letters and digits, the last 2 are digits | No |
| FIGI | `BBG`, then 9 capital letters and digits, the last one is a digit | No |
| ISIN | 2 capital letters, then 10 capital letters and digits, the last one is a digit | No |
| CUSIP | 9 capital letters and digits, at most one letter at the start, the last one is a digit | No |

If no company has the text as its identifier or as its full name, the answer depends on the kind:

- **Our list holds the kind.** The answer says that we do not cover the identifier. If the text is a
  name, the right company can be one of the similar names, and the error asks for a call with its CIK.
  Otherwise they are other companies. The company can still have another ticker in our list, so the
  answer asks for a search by name.
- **Our list does not hold the kind.** The answer says that we can still have the company, and
  asks for the ticker, the name, or the CIK. Apple has the LEI `HWUPKR0MPOU8FGXBT394`, and a text that
  says "no company matches" would be wrong.

A CIK and a CUSIP can both have nine digits. The tools look for a company with this CIK first. If no
company has it, they read a CUSIP, because this answer never says that we lack the company. The tools
check no check digit.

A sign in a ticker counts, so `NG.L` is not our ticker `NGL`. A text without the sign, such as `BRKB`,
still finds `BRK-B`.

[ADR 0209](../../docs/adr/0209-mcp-tools-take-a-company-by-its-exact-name.md), "Amendment 1", records why.

### The Note on Old Figures

If the latest period of an answer with figures is old, the first note names its end and tells the
client not to present the figures as current. The age counts from `data_date`.

| Latest period | Old after |
| ------------- | --------- |
| Fiscal year, in `get_financials` and `get_segments` | 18 months |
| Fiscal quarter, in `get_financials` | 9 months |

The rule reads the last period end of the table that the answer comes from, so it holds for each
company. It does not check each line. If one line stops and the others go on, its later figures are
`null`, and the answer has no note on old figures.

The note gives no reason, because the company file holds none. A company can have stopped filing, or
its newer reports can use a standard that we do not read, such as IFRS.

```json
{ "notes": ["These figures are old. The latest period ends on 2020-03-31, more than 18 months before the date of the data. We have no newer figures of this kind, so do not present these as current."] }
```

[ADR 0218](../../docs/adr/0218-figures-are-old-after-18-and-9-months.md) records the limits.

### `get_financials`

| Input | Type | Rule |
| ----- | ---- | ---- |
| `company` | text | A ticker in capital letters, a full name, or a CIK. See "The Company of a Call" |
| `companies` | list of text | 1 to 10 companies, in place of `company`. See "Several Companies in One Call" |
| `period` | `annual` or `quarterly` | Default `annual` |
| `periods` | number | 1 to 12, counted back from the latest. Default 5 |
| `lines` | list of text | 1 to 15 names of a line or a metric. Default: the main lines |

If a value in the answer is derived, such as a fourth quarter, the line has the key `derived`, with
one `true` or `false` per period. A metric never has the key, because our rules
compute every metric. The description of the tool says so.

Earnings per share are adjusted for later stock splits, as in the company file. So an older figure
can differ from its filing. The line has no mark for it. The description of the tool says so.

The main lines are `Revenue`, `GrossProfit`, `OperatingIncome`, `NetIncome`,
`EarningsPerShareDiluted`, `OperatingCashFlow`, `CapitalExpenditures`, `free_cash_flow`, `Assets`,
and `Equity`.

> **Status:** the next three paragraphs are planned. They hold from version 6 of the company file on, and STA-1235 adds them to the
> API. The API reads only version 4 today, and it does not read the field `template`.
>
> STA-957 writes version 5, and STA-1134 writes version 6. Before gold writes a version, the API and the frontend must
> accept it, and both must still accept the older one. If the API does not, each read of a company file fails, for every
> company. If the frontend does not, the Pages build fails, and the site keeps its last good deployment.
> [STA-1233](https://linear.app/state-machine/issue/STA-1233), accessed 2027-01-02, adds version 5 to the API and blocks
> STA-957. [STA-1235](https://linear.app/state-machine/issue/STA-1235), accessed 2027-01-02, adds version 6 and blocks
> STA-1134.

For a company with the template `broker_dealer`, `NetRevenue` takes the place of `Revenue`, and the main lines leave out
`GrossProfit` and `OperatingIncome`. Its company file holds
none of the three, and no `CostOfRevenue`
([`gold/DESIGN.md`](../../gold/DESIGN.md), "Metrics of Each Template"). If a call names one of
the four, the answer is the error for an unknown line, which names `NetRevenue`.

Three more templates change the main lines. For `lender`, `NetInterestIncome` takes the place of `Revenue`. For `investment_fund`,
`NetInvestmentIncome` does. `finance_company` keeps `Revenue`. All three leave out `GrossProfit` and `OperatingIncome`. Their company files
still hold these lines, so a call can name them.

For `utility`, `oil_gas`, and `health_plan`, the main lines leave out only `GrossProfit`. Gold derives none
there, so most files have no value. A call can still name the line. An empty value does not prove that the company files none.

```json
{ "company": "AAPL", "periods": 2, "lines": ["Revenue", "gross_margin"] }
```

```json
{
  "company": { "cik": "0000320193", "name": "Apple Inc.", "tickers": ["AAPL"] },
  "currency": "USD",
  "data_date": "2026-12-27",
  "company_page": "https://arkadic.dev/companies/0000320193",
  "period": "annual",
  "period_ends": ["2025-09-27", "2026-09-26"],
  "lines": [
    { "name": "Revenue", "unit": "USD", "values": [416161000000, 478834000000] },
    { "name": "gross_margin", "unit": "ratio", "values": [0.469052, 0.487856] }
  ],
  "notes": []
}
```

#### Several Companies in One Call

With `companies`, the answer holds one entry per company. `companies` lists the companies with figures.
Each entry has the form of the answer above. `failed` lists the others, each with the text
of the call and the error that a call for this company alone gives. So the client can correct these, and call
again with them only.

```json
{ "companies": ["AAPL", "SAP"], "periods": 1, "lines": ["Revenue"] }
```

```json
{
  "companies": [
    {
      "company": { "cik": "0000320193", "name": "Apple Inc.", "tickers": ["AAPL"] },
      "currency": "USD",
      "data_date": "2026-12-27",
      "company_page": "https://arkadic.dev/companies/0000320193",
      "period": "annual",
      "period_ends": ["2026-09-26"],
      "lines": [{ "name": "Revenue", "unit": "USD", "values": [478834000000] }],
      "notes": []
    }
  ],
  "failed": [
    { "company": "SAP", "error": "[UncoveredIdentifierInNames] We do not cover the ticker 'SAP', …" }
  ]
}
```

- **Each entry of the list costs one call, also one that fails or repeats.** The quota counts the list
  before the tool runs.
- **The tool never answers for more companies than the quota counted.** The quota passes its count to
  the tool. If a message names the list twice, the tool gives an error and no figures.
- **If the list is longer than the limit per minute or per day of the plan, the client gets `400`.** A later call
  cannot succeed either, so the answer is not `429`. It costs nothing.
- **If the list is longer than the calls left, the client gets `400` too.** A shorter list can succeed now,
  and the header `RateLimit` names the calls left. If no call is left today or this
  minute, the client gets `429`.
- **A list asks for 600 figures at most:** companies times lines times periods. Ten companies with
  the main lines and 5 periods are 500.
- **An error for the whole call**, such as 13 periods, comes once and not per company. The call still
  costs one call per company.

[ADR 0220](../../docs/adr/0220-one-mcp-call-for-several-companies.md) records why.

### `get_segments`

| Input | Type | Rule |
| ----- | ---- | ---- |
| `company` | text | A ticker in capital letters, a full name, or a CIK. See "The Company of a Call" |
| `periods` | number | 1 to 12 fiscal years, counted back from the latest. Default 5 |
| `axis` | `business`, `geographic`, `product`, or `subsegment` | Default: all four |

The answer leaves out an entry with no value in the chosen years, because most of these segments
ended. It holds 40 entries at most. If more remain, it holds the 40 with the largest revenue in the
latest year, and an entry without a revenue in that year ranks last. A note gives the number of the
others. If the entries have two or more axes, the note tells the client to ask for
one axis.

```json
{ "company": "AAPL", "periods": 2, "axis": "business" }
```

```json
{
  "company": { "cik": "0000320193", "name": "Apple Inc.", "tickers": ["AAPL"] },
  "currency": "USD",
  "data_date": "2026-12-27",
  "company_page": "https://arkadic.dev/companies/0000320193",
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
  "notes": ["Never add entries of two axes. Never add an entry with part_of to one without it. Entries of one axis can overlap too, so their sum can differ from the revenue of the company."]
}
```

The example shows one entry of the answer. `name` is the `full_name` of the file, or its `name`
if the file has no `full_name`. `part_of` is the name of the business segment that holds the entry,
and `null` if none does. The value of the entry is already in the value of that segment. The tool
looks for the segment in the whole file. If the file has no entry for it, `part_of` is the
`parent_member` of the file.

## Answers Without a Figure

| Case | Answer |
| ---- | ------ |
| An empty figure | `null`, never 0. A note says: "null means that we have no value. It does not mean 0." |
| A main line that the company does not have | `null` for each period, with the same note |
| No segment entry for the call | An empty list. A note says: "We have no entry for this call. It does not mean that the company reports none." |
| Fewer periods than the call asks for, because of the plan | A note names the limit of the plan |
| No figures for the asked kind of period, but some for the other kind | A tool error that asks for the other kind |
| No figures for any period | A tool error that says so |
| A ticker or a CIK that no company has | A tool error that says that we do not cover it, and gives the companies with a similar name, if there are any |
| An LEI, a FIGI, an ISIN, or a CUSIP | A tool error that asks for the ticker, the full name, or the CIK |
| A name that matches no company | A tool error that asks the client to call `find_company` |
| A text that does not name exactly one company | A tool error that names 5 possible companies at most, each with its CIK |
| An unknown line | A tool error that names the lines and metrics of this company for the asked kind of period |
| An empty search, or an input outside its rule | A tool error that names the rule |
| A failed read, or a file with an unknown `schema_version` | A tool error that says the data is not available now. The log holds the cause |

A tool error is an answer of the tool with `isError` set, so the AI reads the text and can correct
its call. The text never holds an address of a file.

## Protection of the Data

- No call without a valid API key or OAuth token.
- 10 companies at most per call of `get_financials`, and each one counts toward the quota. One company per
  call of `get_segments`.
- 12 periods at most per call, always the latest ones. No input skips a period.
- 15 lines at most per call, 600 figures at most for a list of companies, and 40 segment entries at most.
- 5 companies at most per search. No tool returns the list of all companies.
- No tool returns a whole company file.
- The tools apply the `Depth` of the plan. A plan with recent fiscal years only gives those years, or
  four quarters for each of them. `get_segments` answers such a plan with a tool error.

## What the Tools Never Do

A tool gives figures only. No answer and no description of a tool holds advice, a rating, or a
forecast.

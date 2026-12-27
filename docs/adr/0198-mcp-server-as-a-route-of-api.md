# ADR 0198: The MCP Server Is a Route of `api`

| Field | Value |
| ----- | ----- |
| Date | 2026-12-27 |
| Decided by | The owner chose the route of `api` and the company files as the source. The agent of STA-1148 chose the server without state and the library |
| Ticket | [STA-1148](https://linear.app/state-machine/issue/STA-1148), accessed 2026-12-27 |

## Context

An AI client, such as Claude, reads figures through a server of the Model Context Protocol (MCP).
The server needs a place to run, a check of the caller, and a source for the figures.

`api` has a middleware that checks API keys and login tokens (`check_access`) and one that counts the
calls of an account (`enforce_quota`). Both guard the routes under `/v1/account`, which accept login
tokens only. The routes of `/v1` that read figures answer `501` and run neither. The company files
hold every figure that the first tools need.

The choice binds STA-1149 to STA-1152.

## Assumptions

- The first version serves callers with an API key only, in development only.
- Claude sends a fixed `Authorization` header from Claude Code and from a custom connector on the
  web. If that stops, the server needs OAuth.
- One company file holds all that one tool call needs. A file had 90 KB for Apple on 2026-12-27.
- Cloud Run stops an idle `api` and can run more than one instance.

## Decision

1. **The MCP server is the route `/mcp` of `api`, for API keys only.** It uses `check_access` and
   `enforce_quota` unchanged, before a tool runs. `check_access` gives a login token API access on
   every plan, so the route refuses a login token first.
2. **The tools read the company files, behind a port.** If the files move behind a check, or the
   figures come from a database, only the adapter changes.
3. **The server keeps no state between two calls.** It opens no session. It answers a request with one
   JSON body, and a notification with `202` and no body.
4. **The library `rmcp` handles the protocol.** It is the official MCP library for Rust. `api` uses it
   without its default features, because one of them needs `chrono`, which has a known vulnerability.

## Options Considered

Read on 2026-12-27 on `main` at `12d41cf`.

| Option | Key check and quota | New thing to deploy | Language |
| ------ | ------------------- | ------------------- | -------- |
| **A (chosen): a route of `api`** | Exist | Nothing | Rust |
| B: a separate service on Cloud Run | Must move to a shared crate, or be built twice | A service, an image, and its access to the database | Rust |
| C: a function on Cloudflare Pages, next to the files | Must be built again | A function and its access to the database | JavaScript |

- A uses the check that the read routes of `/v1` will need too, so a revoked key stops on both.
- B separates the load of AI clients from `/v1`. The first version has no load to separate.
- C is nearest to the files, but it needs a second copy of the rules for keys, plans, and quotas.

| Option for the state | Effect |
| -------------------- | ------ |
| **No state (chosen)** | Any instance can answer any call |
| Sessions in memory | A stop of the instance ends the session, and a second instance does not know it |

| Option for the protocol | Revisions of MCP | Code of our own | Links OpenSSL |
| ----------------------- | ---------------- | --------------- | ------------- |
| **`rmcp` 3.17 (chosen)** | 2024-11-05 to 2026-07-28 | The tools | No |
| Our own code | The ones we write | The tools, the handshake, the headers, and the errors of each revision | No |

## Consequences

- `/mcp` is the first route where an API key reaches a handler.
- The server cannot send a message on its own, such as "the list of tools changed".
- A fault in `/mcp` can stop `/v1`, because both run in one process.
- The company files stay at public addresses, so the key guards the server and not the files.

## Open Questions

- Whether the company files stay public. [STA-1073](https://linear.app/state-machine/issue/STA-1073),
  accessed 2026-12-27, answers it.
- Whether `/mcp` needs OAuth. The first caller who is not the owner reopens the question.
- Whether `/mcp` gets its own service. Load from AI clients that slows `/v1` reopens Decision 1.

## Sources

- `api/src/routes/v1/mod.rs`, `api/src/middleware/authentication/access_check/mod.rs`, and
  `api/src/middleware/quota/mod.rs` on `main` at `12d41cf`.
- `https://arkadic.dev/data/companies/0000320193.json`, 89,576 bytes, read on 2026-12-27.
- ([Authentication for connectors](https://claude.com/docs/connectors/building/authentication),
  accessed 2026-12-27): a custom connector can send a fixed header.
- ([Connect Claude Code to tools via MCP](https://code.claude.com/docs/en/mcp), accessed
  2026-12-27): `claude mcp add` takes a header.
- Source of `rmcp` 3.17.0 on crates.io, `src/model.rs`, `KNOWN_VERSIONS`, and `cargo tree -i
  openssl-sys` on a build of `api` with `rmcp`, run on 2026-12-27.
- [ADR 0047](0047-jiff-for-dates-and-time-zones.md), for the advisory RUSTSEC-2026-0543 on `chrono`.
- Linear document ([MCP server: comparison and recommendation](https://linear.app/state-machine/document/mcp-server-comparison-and-recommendation-e23df1842ca3),
  accessed 2026-12-27).

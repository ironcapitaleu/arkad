# ADR 0198: The MCP Server Is a Route of `api`

| Field | Value |
| ----- | ----- |
| Date | 2026-12-27 |
| Decided by | The owner chose the route of `api` and the company files as the source. The agent of STA-1148 chose the count of the calls and the server without state |
| Ticket | [STA-1148](https://linear.app/state-machine/issue/STA-1148), accessed 2026-12-27 |

## Context

An AI client, such as Claude, reads figures through a server of the Model Context Protocol (MCP).
The server needs a place to run, a check of the caller, and a source for the figures.

`api` already checks API keys and login tokens (`check_access`) and counts the calls of an account
(`enforce_quota`). The routes of `/v1` that read figures do not exist yet. The company files hold
every figure that the first tools need.

An AI client sends more than tool calls. It starts the connection and asks for the list of tools on
its own, so the user does not see these calls.

The choice binds STA-1149 to STA-1152.

## Assumptions

- The first version serves callers with an API key only, in development only.
- Claude sends a fixed `Authorization` header from Claude Code and from a custom connector on the
  web. If that stops, the server needs OAuth.
- One company file holds all that one tool call needs. A file had 90 KB for Apple on 2026-12-27.
- Cloud Run stops an idle `api` and can run more than one instance.

## Decision

1. **The MCP server is the route `/mcp` of `api`.** It uses `check_access` and `enforce_quota`
   unchanged, before a tool runs.
2. **The tools read the company files, behind a port.** If the files move behind a check, or the
   figures come from a database, only the adapter changes.
3. **Only a tool call counts toward the quota, as one call.** A protocol call needs a valid key and
   costs nothing. The list of free methods is fixed. Every other message counts, also one that the
   server cannot read, so a new method is never free by accident.
4. **The server keeps no state between two calls.** It opens no session, and answers each `POST`
   with one JSON body.

## Options Considered

Read on 2026-12-27 on `main` at `12d41cf`.

| Option | Key check and quota | New thing to deploy | Language |
| ------ | ------------------- | ------------------- | -------- |
| **A (chosen): a route of `api`** | Exist | Nothing | Rust |
| B: a separate service on Cloud Run | Must move to a shared crate, or be built twice | A service, an image, and its access to the database | Rust |
| C: a function on Cloudflare Pages, next to the files | Must be built again | A function and its access to the database | JavaScript |

- A reuses the check that already guards `/v1`, so one leaked or revoked key acts the same on both.
- B separates the load of AI clients from `/v1`. The first version has no load to separate.
- C is nearest to the files, but it needs a second copy of the rules for keys, plans, and quotas.

| Option for the count | Effect |
| -------------------- | ------ |
| **Only tool calls count (chosen)** | The user pays for what they ask |
| Every message counts | To connect costs several calls before the first question, and a client decides how many |

| Option for the state | Effect |
| -------------------- | ------ |
| **No state (chosen)** | Any instance can answer any call |
| Sessions in memory | A stop of the instance ends the session, and a second instance does not know it |

## Consequences

- A caller can send protocol calls without a limit from the quota. Each one needs a valid key, reads
  no company file, and returns the same short text.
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
- ([MCP server: comparison and recommendation](https://linear.app/state-machine/document/mcp-server-comparison-and-recommendation-e23df1842ca3),
  accessed 2026-12-27).

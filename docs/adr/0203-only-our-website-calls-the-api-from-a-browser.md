# ADR 0203: Only Our Website Calls the Account Routes From a Browser

| Field | Value |
| ----- | ----- |
| Date | 2026-12-27 |
| Decided by | The owner approved the direct calls from the website. The agent of the MCP server project chose the routes and the origin |
| Ticket | None |

## Context

The website has a screen that creates, lists, and revokes API keys. `api` runs at another address, so
the website is another origin for a browser. A browser first asks `api` with an `OPTIONS` request, the
preflight, whether the origin can call it. `api` answered the preflight with `401`, because a browser
sends no login token with it. So no page of the website was able to call `api`.

## Assumptions

- Each environment has one website, at the address in `SITE_URL`.
- The website sends the login token in the `Authorization` header and uses no cookie of `api`.

## Decision

1. **`api` allows one origin, the address in `SITE_URL`.** It never allows every origin.
2. **Only the routes under `/v1/account` allow it.** A route that a page needs later joins them in
   its own PR. `/mcp` allows no origin and refuses each request with the header `Origin`.
3. **The preflight needs no login token and costs no call.**

## Options Considered

| Option | New thing to run | Path of the login token | Limit |
| ------ | ---------------- | ----------------------- | ----- |
| **A (chosen): `api` allows the origin of the website** | Nothing | Browser to `api` | One origin per environment |
| B: a function on Cloudflare Pages passes the calls on | A function | Browser to Cloudflare to `api` | `api` sees the address of Cloudflare, not of the user |
| C: `api` allows every origin | Nothing | Browser to `api` | Any site can read an answer if it holds a token |

- A needs no new part, and the address was already in the configuration.
- B adds a part that can fail and that reads each new API key.
- C gives nothing that the website needs.

## Consequences

- A preview of the website on `pages.dev` cannot show the API keys, because its origin differs.
- The rule protects a user in a browser. It stops no script on a server. The login token and the API
  key still guard each route.
- A change of `SITE_URL` changes the allowed origin.
- A local website can call a local `api` only if `SITE_URL` holds the address of the local website.
  The tools of `/mcp` then read the company data from that address too.
- A page cannot read the headers `RateLimit`, `RateLimit-Policy`, `Retry-After`,
  `WWW-Authenticate`, and `X-Request-Id`. The website uses none of them. A page that needs one adds
  it to the layer.

## Sources

- `api/src/routes/v1/mod.rs` on `main` at `71926cc`.
- A preflight request to `api` in development on 2026-12-27, which answered `401`.
- `src/lib/apiKeys/httpApiKeyGateway.ts` of `ironcapitaleu/frontend` at `eda77bf`: the page sends only
  `Authorization` and `Content-Type`, and reads no header of an answer.
- `tower-http` 0.6.8, `src/cors/`: the layer answers each `OPTIONS` request itself and compares the
  origin with the allowed one.

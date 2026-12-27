# ADR 0205: A Route Refuses the Token of an OAuth Client

| Field | Value |
| ----- | ----- |
| Date | 2026-12-27 |
| Decided by | The agent that leads the MCP project chose the rule. The agent of STA-1165 chose the place of the check. The owner approved the build of the OAuth sign-in on 2026-12-27, not this rule |
| Ticket | [STA-1165](https://linear.app/state-machine/issue/STA-1165), accessed 2026-12-27 |

## Context

Supabase Auth can be an OAuth server. A person then lets an OAuth client, such as an AI client, act for
them. Supabase signs the token of the client with the same issuer, audience, and role as the token of a
sign-in on our website. Only the claim `client_id` tells them apart. The OAuth server is off on
2026-12-27, and STA-1165 prepares `api` for it.

The routes under `/v1/account` create, list, and revoke API keys, and accept a login token only
([ADR 0080](0080-key-routes-under-v1-account.md)). This ADR says which login tokens they accept. An API
key works until a person revokes it. So a client that creates a key keeps its access after the person
disconnects the client.

## Assumptions

- Each OAuth token has the claim `client_id`, and no token of our website has it. A new and a
  refreshed token of each kind show whether this holds.

## Decision

1. **A route refuses a token with the claim `client_id`, unless the route asks for such tokens.** The
   answer is `401` with the code `invalid_credentials`.
2. **The verifier reports the client, and the access check decides.** `VerifiedToken` holds the client,
   and `check_access` refuses the token.

## Options Considered

| Option for the place of the check | Effect on a route that accepts OAuth tokens |
| --------------------------------- | ------------------------------------------- |
| **A (chosen): the access check** | `check_access` needs a setting per route, because `/mcp` and `/v1/account` share it. The verifier stays as it is |
| B: the verifier refuses the token | It needs a second verifier with the same keys |
| C: a middleware on the routes under `/v1/account` | None, but a new route without the middleware accepts the token |

## Consequences

- Nothing changes for a token of our website or for an API key.
- A new caller of the verifier must read the client itself. Today `check_access` is the only caller.
- The text of the `401` names no OAuth client. The answers of `/v1` stay as they are for the callers of
  today.
- The decision covers `api` only. The token also works on Supabase itself, such as on its Auth API.

## Open Questions

- Whether a real OAuth token has the claim `client_id`. A real new token and a real refreshed token
  must show the claim before people use the OAuth sign-in. If one of them lacks it, this decision
  protects nothing.

## Sources

- ([Token Security and Row Level Security](https://supabase.com/docs/guides/auth/oauth-server/token-security),
  accessed 2026-12-27): the claims of an OAuth token.
- `api/src/routes/v1/mod.rs` and `api/src/middleware/authentication/access_check/mod.rs` at `d3542a6`.
- `supabase/config.toml` at `d3542a6`: the OAuth server is off.

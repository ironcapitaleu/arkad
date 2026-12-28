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
   answer is `401` with the code `invalid_credentials`. `/mcp` accepts an API key only, so it answers
   `api_key_required` to every login token.
2. **The verifier reports the client, and the access check decides.** `VerifiedToken` holds the client,
   and `check_access` refuses the token.

## Amendment 1: Supabase Auth v2.198.0 Closes the Account Routes

Date: 2026-12-28. Decided by the agent that leads the MCP project, on the tests of the agent of STA-1169.

This answers the open question on a client that changes the sign-in of the person. From v2.198.0,
Supabase Auth itself refuses the token of an OAuth client on the routes that change an account. The OAuth
server runs only with this version or a later one
([ADR 0207](0207-oauth-server-only-with-supabase-auth-2-198.md)).

## Amendment 2: `/mcp` Asks for OAuth Tokens

Date: 2026-12-28. Decided by the agent of STA-1165.

Decision 1 said that `/mcp` accepts an API key only. If the OAuth sign-in is on, `/mcp` asks for the tokens
of OAuth clients ([ADR 0208](0208-mcp-accepts-supabase-oauth-tokens.md)). It then answers
`invalid_credentials` to a login token of our website. If the sign-in is off, Decision 1 holds as written.

## Amendment 3: The Text of the `401` Gives the Kind of the Token as a Reason

Date: 2026-12-28. Decided by the owner, for the routes under `/v1`.

"Consequences" says that the answers of `/v1` stay as they are. The `detail` of `invalid_credentials`
now also says that a route can refuse a login token because of its kind. Without this reason, the
text was wrong for a valid token of an OAuth client. The status, the code, and the header stay the
same.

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

- Whether a token of the hosted Supabase project has the claim `client_id`. In a local test on
  2026-12-27, a new and a refreshed token of Supabase Auth v2.186.0 had it, and the tokens of a
  website sign-in lacked it. A real new token and a real refreshed token of the hosted project must
  show the same before people use the OAuth sign-in. `check_access` treats a token without the claim
  as a sign-in on our website.
- How to stop an OAuth client that changes the sign-in of the person on Supabase itself. Such a client
  can get a token without `client_id`, which `check_access` accepts.
  [STA-1169](https://linear.app/state-machine/issue/STA-1169), accessed 2026-12-28, must close this
  before the OAuth server goes on.

## Sources

- ([Token Security and Row Level Security](https://supabase.com/docs/guides/auth/oauth-server/token-security),
  accessed 2026-12-27): the claims of an OAuth token.
- `api/src/routes/v1/mod.rs` and `api/src/middleware/authentication/access_check/mod.rs` at `d3542a6`.
- `supabase/config.toml` at `d3542a6`: the OAuth server is off.
- A local test on 2026-12-27: the image `supabase/gotrue:v2.186.0` with
  `GOTRUE_OAUTH_SERVER_ENABLED=true` and a Postgres 16. A client registered itself, the person agreed,
  and the server issued a token and refreshed it. Both tokens had `client_id` and `is_anonymous` set
  to `false`. A new and a refreshed token of a website sign-in lacked `client_id`.

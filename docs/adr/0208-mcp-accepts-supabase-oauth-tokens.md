# ADR 0208: `/mcp` Accepts the OAuth Tokens of Supabase

| Field | Value |
| ----- | ----- |
| Date | 2026-12-27 |
| Decided by | The agent that leads the MCP project chose Supabase Auth as the OAuth server, and the limits of an API key for these calls. The agent of STA-1165 chose the rest. The owner approved the build of the OAuth sign-in on 2026-12-27 |
| Ticket | [STA-1165](https://linear.app/state-machine/issue/STA-1165), accessed 2026-12-27 |

## Context

[ADR 0198](0198-mcp-server-as-a-route-of-api.md) opened `/mcp` for API keys only, and left open
whether it needs OAuth. ChatGPT connects to a server through OAuth only, so a person cannot use an API
key there. In Claude, a sign-in replaces the copy of a key.

An OAuth client is a program that a person lets act for them, here an AI client. The claim `client_id`
marks its token. Each route refuses such a token unless it asks for it
([ADR 0205](0205-login-routes-refuse-oauth-tokens.md)).

The choice binds STA-1167, and each later address of `/mcp`.

## Assumptions

- `/mcp` only reads figures, and every account gets the same figures within its plan. A tool that
  writes, or that reads data of one person, makes this false.
- A token expires one hour after its issue, as `supabase/config.toml` sets it.

## Decision

1. **`/mcp` accepts a token of Supabase with the claim `client_id`, next to an API key.** It is the only
   route that asks for such tokens.
2. **`/mcp` refuses a token without the claim.** The token of our website gives API access on every
   plan, so it would pass the limits of the API keys.
3. **An OAuth call counts as a call with an API key.** It has the same limits and the same depth, and it
   shares the counts of the account.
4. **The variable `API_PUBLIC_URL` holds the public address, and turns the sign-in on.** Without it,
   `/mcp` works as before.
5. **In `development`, `api` does not check for which server a client got the token.** The section "The
   Audience" gives the reason and the risk. Before the sign-in goes live in `production`, the audience
   is checked, or a new decision accepts the risk there
   ([STA-1172](https://linear.app/state-machine/issue/STA-1172), accessed 2026-12-28). The agent that
   leads the MCP project set this limit.

## Amendment 1: What Ends the Access of a Client

Date: 2026-12-28. Decided by the agent of STA-1167.

This ADR says "disconnect" for a revoked grant on Supabase. The local test in "Sources" sent
`DELETE /user/oauth/grants` for the person. A disconnect in Claude or ChatGPT is another step, and no
test shows that it revokes the grant. The website has no page to revoke a grant. So a person cannot end
the access of a foreign client alone.

If a person allowed a foreign client, a maintainer deletes the client in Supabase. This stops the client
for every person who allowed it. "Decision" stays as it is for `development`. The answer of STA-1172 for
`production` must also cover how a person ends the access of a client.

A local test on 2026-12-28 with the image `supabase/gotrue:v2.200.0` and a Postgres 17 shows the effect.
The test deleted the client with `DELETE /admin/oauth/clients/{id}`. A refresh before the deletion
worked and gave a new refresh token. After the deletion, each request below sent that unused token and
got `400`:

- At `/oauth/token` with the ID of the client: `invalid_credentials`. This is the refresh that worked
  before.
- At `/oauth/token` without an ID: `invalid_credentials`. With the ID of another client:
  `invalid_client`.
- At `/token`, the route for a website sign-in, with and without the ID: `invalid_client`. This route
  refuses the refresh token of each OAuth client, also without a deletion
  ([ADR 0207](0207-oauth-server-only-with-supabase-auth-2-198.md)).

The last token still worked on Supabase Auth.

The test did not use the dashboard of Supabase. No test shows that a deletion there has the same effect.

## Options Considered

| Option for the OAuth server | Effect |
| --------------------------- | ------ |
| **A (chosen): Supabase Auth** | The accounts and the sign-in of our website stay the only ones. The token names no audience of ours |
| B: our own OAuth server | We can bind the audience. We build and run the consent and the storage of clients and tokens |

| Option for the count | Effect |
| -------------------- | ------ |
| **A (chosen): the count of the API keys** | A person gets the same number of calls with a key, a sign-in, or both |
| B: a count of its own | A person with a key and a sign-in gets twice the calls, and the plans need a third set of limits |

| Option for the public address | Effect |
| ----------------------------- | ------ |
| **A (chosen): a variable** | A person sets it once per environment |
| B: the header `Host` | The caller chooses the header, so the caller chooses the address in the metadata |
| C: the address that Cloud Run gives the service | The configuration of the service cannot read its own address, and a domain of our own changes it |

## The Audience

The audience of a token names the server that the token is for. Supabase writes `authenticated` into
every token, so `api` cannot tell for which server a client got it.

The risk: a foreign MCP server names our Supabase project as its OAuth server. A person connects to it
and agrees on our consent page. The foreign server then holds a token that `/mcp` accepts, and can refresh
it until the person disconnects the client.

**`/mcp` breaks a rule of the MCP specification with this.** The specification says: "MCP servers
**MUST** only accept tokens specifically intended for themselves and **MUST** reject tokens that do not
include them in the audience claim or otherwise verify that they are the intended recipient of the
token." So no text can say that the sign-in of `/mcp` conforms to the specification.

The risk is acceptable in `development`, for these reasons:

- The foreign server gets figures within the plan of the person, and it uses up their calls. It reaches no
  API key and no other route of `api` with this token.
- The person must agree on our consent page first.

A hook of Supabase can write another audience into a token. In a local test, it gave the token of each
OAuth client the same audience, because it does not learn for which server the client asked. So it says
no more than the claim `client_id`.

## Consequences

- A person connects ChatGPT or Claude without an API key, after the OAuth server of Supabase is on.
- **A disconnected client keeps its access until its token expires, one hour at most.** The check adds
  30 seconds for clocks that differ. `api` checks the signature and asks Supabase about no call.
- An account on a plan without API access gets `403` with an OAuth token, as with an API key.
- An OAuth token also reads the account on Supabase Auth itself.
  [ADR 0207](0207-oauth-server-only-with-supabase-auth-2-198.md) says which version of Supabase Auth stops it
  from changing the account.
- The address that a person enters must equal `API_PUBLIC_URL` with `/mcp` at its end. If the service
  gets a second address, the sign-in works on one of the two only.

## Open Questions

- Whether the tokens of the hosted Supabase project match those of the local test under "Sources".
- How `/mcp` checks the audience in `production`, or why it can do without. This must have an answer
  before the sign-in goes live there (Decision 5). STA-1172 holds the question. A list of approved
  clients is no answer: if a person connects Claude to a foreign server, the client is still Claude.
- Whether Supabase gets an audience per server. If it does, `api` checks it, and the risk above ends.
- A tool that writes, or that reads data of one person, reopens Decision 5.

## Sources

- ([Token Security and Row Level Security](https://supabase.com/docs/guides/auth/oauth-server/token-security),
  accessed 2026-12-27): the claims of an OAuth token, and the input of the hook.
- ([OAuth 2.1 Flows](https://supabase.com/docs/guides/auth/oauth-server/oauth-flows), accessed
  2026-12-27): the token works like the token of a session, and a revoked grant ends the sessions
  and the refresh tokens of the client.
- ([Authentication for connectors](https://claude.com/docs/connectors/building/authentication),
  accessed 2026-12-27): the `401`, the parameter `resource_metadata`, the exact match of
  `resource`, and the paths where Claude looks for the metadata.
- ([Authorization](https://modelcontextprotocol.io/specification/2025-11-25/basic/authorization), MCP
  specification 2025-11-25, section "Access Token Privilege Restriction", accessed 2026-12-28 as the
  [source of the page](https://github.com/modelcontextprotocol/modelcontextprotocol/blob/main/docs/specification/2025-11-25/basic/authorization.mdx)):
  the rule on the audience.
- STA-1165, read on 2026-12-27: ChatGPT accepts OAuth only.
- `supabase/config.toml` at `d3542a6`: `jwt_expiry = 3600`, and anonymous sign-ins are off.
- A local test on 2026-12-28 with Supabase Auth v2.200.0, its OAuth server on, and the database of the
  local stack: `/mcp` listed its tools for a new and a refreshed OAuth token, and refused the token of a
  website sign-in. A call with an API key and a call with an OAuth token lowered the same daily count by
  one each. The client asked for a token of another server, and `/mcp` accepted that token. The last token
  still worked after the person had disconnected the client, and a refresh then failed.

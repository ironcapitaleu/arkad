# ADR 0207: The OAuth Server Runs Only With Supabase Auth v2.198.0 or Later

| Field | Value |
| ----- | ----- |
| Date | 2026-12-28 |
| Decided by | The agent that leads the MCP project chose the version floor over the hook, on the tests of the agent of STA-1169 |
| Ticket | [STA-1169](https://linear.app/state-machine/issue/STA-1169), accessed 2026-12-28 |

## Context

[ADR 0205](0205-login-routes-refuse-oauth-tokens.md) asks how to stop an OAuth client that changes the
sign-in of a person on Supabase itself. Such a client can get a token without the claim `client_id`,
and `api` then takes it for a sign-in on our website.

The **account routes** are the routes of Supabase Auth that change an account, such as `PUT /user` and
`POST /logout`. Whether they accept the token of an OAuth client depends on the version of Supabase
Auth. Supabase chooses the version of a hosted project, so the local stack and each hosted project can
run different ones.

The choice binds STA-1167, which turns on the OAuth server, and each later project, such as
`production`.

## Assumptions

- A later version of Supabase Auth keeps the account routes closed to OAuth clients. "Consequences"
  says when a person repeats the test.
- Supabase does not move a hosted project back to an older version.

## Decision

1. **The OAuth server runs only in a project with Supabase Auth v2.198.0 or later.** From this
   version, the account routes answer `403` to the token of an OAuth client. A person reads the version
   of each project before the switch:

   ```bash
   curl -H 'apikey: <publishable key>' https://<project_ref>.supabase.co/auth/v1/health
   ```

2. **After the switch, a test on the real project comes before a person connects an OAuth client.** A test
   client gets an OAuth token for a test account, and sends two requests with that same token:

   1. `GET /user` must answer `200`. This shows that the token is valid.
   2. `PUT /user` must answer `403` with the error code `no_authorization`. An expired or false token
      also gets `403`, but with another code, such as `bad_jwt`.

   If one answer differs, turn the OAuth server off.
3. **`double_confirm_changes` stays `true` until that test passes in every project that
   `supabase/config.toml` configures, and in `production`, which gets no push yet.** The file holds one
   value for all of them. On an older version, this setting is what stops a client that changes the
   email address.
4. **No hook runs in Supabase Auth.**

## Amendment 1: Each Project Has Two Switches

Date: 2026-12-28. Decided by the agent of STA-1167. The agent that leads the MCP project asked for two
switches.

1. **`supabase/config.toml` reads `enabled` and `allow_dynamic_registration` with `env()`, each from its
   own variable.** The one value for every project, which "Consequences" names, is gone.
2. **Dynamic registration goes on only after two tests pass in the project.** The first shows that a new
   and a refreshed token have the claim `client_id`, that `/mcp` accepts them, and that the API key routes
   refuse them. [ADR 0205](0205-login-routes-refuse-oauth-tokens.md) leaves the claim open for a hosted
   project. The second is the test of Decision 2. With registration off, only a client that a person
   registered in the dashboard can ask for access. So both tests run before a foreign client can connect.
3. **A missing variable means off.** A new environment starts with a closed server.

One switch for both settings needs one variable less, but it opens registration before the tests.

A test on 2026-12-28 ran the Supabase CLI 3.2.0 against a stand-in for the Management API. `config push`
sent both settings from `env()`. The switch of the server alone closes it, also while registration is on.
While the server is off, the CLI sends no registration setting and prints no error. If the server goes on
again, it sends the registration setting too. So an old value of the project cannot open registration.

## Options Considered

Tested on 2026-12-28 with the local stack of the Supabase CLI 3.2.0, our `config.toml`, and the OAuth
server on. The images `supabase/gotrue` v2.186.0, v2.198.0, and v2.200.0 ran against its database.

An **access token hook** is a Postgres function that Supabase Auth calls before it issues each token.

| Option | Account routes closed on v2.186.0 | What can go wrong |
| ------ | --------------------------------- | ----------------- |
| **A (chosen): a version floor** | None, so the floor excludes this version | A person forgets to read the version. The test of Decision 2 shows it |
| B: a hook refuses the sign-in with a password | None. It stops only the sign-in after a new password | If the hook fails, each sign-in and each refresh answers `500` |
| C: a hook gives the token of an OAuth client its own audience | None. Supabase Auth ignores the audience there | As in B |
| D: a hook gives the token of an OAuth client a session ID that does not exist | All | As in B. The token holds a false claim, and the client cannot read the account |

- A closes the routes at the source and adds nothing that can stop a sign-in.
- B worked on v2.186.0 and v2.198.0. With A, it guards a gap that is closed, and its failure stops the
  sign-in of every person. A failed hook ended no session: the same refresh token worked after the
  hook was off.
- C does not bind a token to `/mcp` either. The hook does not learn for which server the client asked.
- D is the way out if a project cannot run v2.198.0.

The token of an OAuth client on the account routes, with `[auth.mfa]` and `enable_manual_linking` off, as
in our `config.toml`. On v2.198.0 and v2.200.0, the same token read the account with `200` before and
after each refused request, so it was valid. Each `403` had the code `no_authorization`:

| Action | v2.186.0 | v2.198.0 and v2.200.0 |
| ------ | -------- | --------------------- |
| Set a password | Allowed. If the sign-in is older than 24 hours, `400`, because of `secure_password_change` | `403` |
| Change the email address, `double_confirm_changes = true` | Waits for the old address | `403` |
| Change the email address, `double_confirm_changes = false` | Allowed | `403` |
| Change the phone number | `500`, no SMS provider | `403` |
| Change the profile data | Allowed | `403` |
| Add a second factor | `422`, the factor is off | `403` |
| Link or remove an identity | `404`, manual linking is off | `403` |
| Ask for the reauthentication mail | Allowed | `403` |
| End every session of the person | Allowed | `403` |
| Agree to another OAuth client, or remove one | Allowed | `403` |
| Use the refresh token on the route for website sign-ins | `400` | `400` |
| List the passkeys | Not tested | `404`, passkeys are off |
| Read the account | Allowed | Allowed |

## Consequences

- `development` runs v2.200.0 on 2026-12-28, so it meets the floor.
- `production` needs its own look at the version and its own test.
- **Nothing repeats the test by itself.** Supabase can move a project to a version that opens a route
  again, and no one gets a notice. The test also covers `PUT /user` only. A person repeats it when the
  OAuth server goes live in a further project, and when someone notices a new version.
- `supabase/config.toml` holds one value of `[auth.oauth_server] enabled` for every project. STA-1167
  must read it with `env()`, as the Google sign-in does, so each project has its own switch.
- The table holds for these settings only. Before someone turns on passkeys, second factors, or manual
  linking, a person tests those routes again.
- An OAuth client can still read the account on Supabase Auth, such as the email address.
- A sign-in with a password stays possible through the API of Supabase Auth, as before.

## Open Questions

- Whether real `development` answers as the local v2.200.0 does. The test of Decision 2 in STA-1167
  answers it.
- Whether a scheduled check repeats the test. The agent that leads the MCP project decides after
  STA-1167 turns on the OAuth server.

## Sources

- ([`CHANGELOG.md` of Supabase Auth v2.198.0](https://github.com/supabase/auth/blob/v2.198.0/CHANGELOG.md),
  accessed 2026-12-28): "restrict OAuth client access tokens to OAuth endpoints". The check
  `IsOAuthClientSession` is in `internal/api/auth.go` of v2.198.0 and not in v2.197.0.
- ([Custom Access Token Hook](https://supabase.com/docs/guides/auth/auth-hooks/custom-access-token-hook),
  accessed 2026-12-28): the event of the hook.
- `GET /auth/v1/health` of `development`, read on 2026-12-28 by the agent that leads the MCP project:
  v2.200.0.
- `supabase/config.toml` at `8e71bde`: the settings of the test.

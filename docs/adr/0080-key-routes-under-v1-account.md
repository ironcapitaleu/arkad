# ADR 0080: The Key Routes Live Under `/v1/account` and Accept a Login Token Only

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project lead on 2026-12-01 ([STA-582 comment `bee20092`](https://linear.app/state-machine/issue/STA-582#comment-bee20092), accessed 2026-12-01) |
| Date | 2026-12-01 |
| Deciders | The project lead |
| Ticket | [STA-582](https://linear.app/state-machine/issue/STA-582), accessed 2026-12-01 |

## Context

STA-582 adds the route that creates an API key, and STA-583 adds the routes that list and revoke
keys. The account area of the frontend calls them. On 2026-12-01, the Linear document "The `/v1`
API Contract (Draft)" left their place open:

- Its section "Scope" puts "the account endpoints for API keys and usage" out of scope, and says
  "A later ticket designs them".
- Its open question 6 asks: "The account area needs endpoints for API keys and usage. Where do they
  live, and which ticket designs them?"

STA-582 asks for the route in `api/openapi.json`, and says: "If the contract names no path or error
for key management yet, add it to the contract in this ticket's PR." On the commit this PR branches
from, `api::openapi()` builds the spec from the `/v1` router only (`api/src/lib.rs`).

STA-582 also asks that an API key as credential gets `403`. The contract has one `403` code,
`plan_required`, for a plan that does not include a request.

The choice binds STA-583, the account area of the frontend, and the access middleware of STA-581,
which runs before the `/v1` handlers.

## Decision

1. **The key routes live under `/v1/account/api-keys`.**
   - `POST /v1/account/api-keys` creates a key and returns the full key once.
   - `GET /v1/account/api-keys` lists the keys of the account.
   - `POST /v1/account/api-keys/{key_id}/revoke` revokes one key.
2. **The key routes accept a login token only.** A bearer credential that starts with `ak_` gets
   `403` with the new code `login_required`. A leaked API key cannot create more keys or revoke the
   keys of its owner.
3. **The key routes add three error codes to the contract.**
   - `400` `invalid_parameter` for every fault of the request: a missing JSON content type, a
     body that is not the expected JSON or cannot be read in full, a bad name, or a bad key ID.
     The `errors` list of the contract names the parameter.
   - `409` `api_key_limit_reached` when the account holds 10 active keys.
   - `404` `api_key_not_found` for a revoke of an unknown key or of the key of another account, as
     ADR 0060 sets.

## Options Considered

Read on 2026-12-01 on the commit this PR branches from.

| Option | In `api/openapi.json` with no change to how the spec is built | Versioned with `/v1` | Credential |
| ------ | ------------------------------------------------------------- | -------------------- | ---------- |
| **A (chosen): under `/v1/account`** | Yes | Yes | Login token only |
| B: under `/account`, outside `/v1` | No. A second router and spec | No | Login token only |
| C: both credentials | Yes | Yes | Login token or API key |

- A puts the routes in the one spec, and a breaking change to them follows the versioning rules of
  `/v1`.
- B needs its own spec and its own versioning rules.
- C lets a leaked key create keys that outlive a revoke of the leaked key.

## Consequences

- The contract document gets a section for the account routes, the three codes, and the answer to
  open question 6.
- STA-583 uses the paths of Decision 1 and the codes of Decision 3.
- The access middleware of STA-581 runs before every `/v1` handler. It must not ask an
  `/v1/account` call for API access of the plan. Whether these calls count toward the daily cap of
  login tokens stays open for STA-581.
- The decision does not cover the usage routes of the account area. Their ticket places them.

## Open Questions

- Whether `/v1/account` calls count toward the daily cap of login tokens. STA-581 decides it.

## Sources

- [STA-582](https://linear.app/state-machine/issue/STA-582), "Description", "Definition of Done",
  and "Additional Notes", accessed 2026-12-01.
- Linear document "The `/v1` API Contract (Draft)", sections "Scope", "Errors", and "Open
  Questions", read on 2026-12-01.
- `api/src/lib.rs` and `api/src/routes/v1/mod.rs` on the commit this PR branches from.

# ADR 0210: The Usage Route Is `GET /v1/account/usage` and Counts API Calls Only

| Field | Value |
| ----- | ----- |
| Date | 2026-12-28 |
| Decided by | The owner asked for the calls left and approved a new route. The agent of STA-1177 chose the parts below |
| Ticket | [STA-1177](https://linear.app/state-machine/issue/STA-1177), accessed 2026-12-28 |

## Context

The account area does not show how many API calls are left today. The quota step counts each call in
`access.api_usage`, one row per account, channel, and UTC day. No route reads the rows.

[ADR 0080](0080-key-routes-under-v1-account.md) puts the key routes under `/v1/account` and leaves
the place of the usage routes to their ticket. [ADR 0119](0119-breaking-changes-to-v1.md) makes a
break of a route under `/v1` fail CI, so the shape of the answer binds the website and this API.

## Assumptions

- A user asks for the calls left and for the trend of the last weeks, not for a whole year.
- `Channel::ApiKey` counts the calls with an API key and the calls of connected apps, such as
  Claude, in one number.

## Decision

1. **The route is `GET /v1/account/usage`, and it accepts a login token only**, as the key routes do.
2. **It returns the last 30 UTC days, the oldest first and today last.** A day without a call has 0
   calls.
3. **It counts `Channel::ApiKey` only.** Calls of the website have their own limit and are not in the
   answer.
4. **It returns the daily and the per-minute limit of the plan.** Both are `null` if the plan has no
   API access. The website computes the calls left.
5. **A new port, `UsageHistory`, lists the days in one query.** `QuotaStore::get` reads one day, so
   30 days take 30 queries. `QuotaStore` stays unchanged, so its implementors and callers do not
   change.

## Amendment 1: The Answer Also Lists the Calls per Call Source

Date: 2026-12-28. Decided by the agent of STA-1181. The owner asked to see which key hits a limit.

The numbers of the account do not show which key uses up the calls.
[ADR 0212](0212-calls-per-source-in-their-own-table.md) stores the counts per call source. The answer
of this route now returns them:

1. **`sources` holds one entry per API key and one entry for all connected apps,** the most calls
   first. An entry holds the calls of today, the calls of the 30 days, and the calls that each limit
   rejected.
2. **An active key is always in the list.** A revoked key and the connected apps are in it only if they
   have a count. So a user sees that a new key has no call, and the list does not grow with each
   revoked key.
3. **`sources_since` is the first day with a count, or `null`.** The sum of the entries can be lower
   than the calls in `days`, because the table has no counts from before its deploy, and a failed
   count is lost. The website needs the day to explain the difference.
4. **The route answers `501` without the store of the counts or of the keys.** An empty list would
   say that the account has no key.

The two points of "Consequences" below hold for `days` only. `sources` shows the numbers per key and
the rejected calls.

The daily and the per-minute limit stay numbers of the account. A removal or a rename of one of these
fields is a break under [ADR 0119](0119-breaking-changes-to-v1.md).

## Options Considered

| Option | Shows the calls left without an API call | Shows the last weeks |
| ------ | ---------------------------------------- | -------------------- |
| **A (chosen): a route under `/v1/account`** | Yes | Yes |
| B: the `RateLimit` headers of a call | No. Each read costs a call | No |
| C: the website reads the table through Supabase | Yes | Yes. The website then depends on the table, and the plan limits are not in the database |

## Consequences

- The numbers cover the account, not one API key. [STA-1181](https://linear.app/state-machine/issue/STA-1181),
  accessed 2026-12-28, adds counts per key.
- A call that a limit rejects does not count, so the answer does not show how often a limit was hit.

## Open Questions

- Whether 30 days are enough. The rows stay 400 days
  ([ADR 0117](0117-usage-rows-stay-400-days.md)), so a longer range needs no new data.

## Sources

- `api/src/middleware/`, `api/src/traits/quota_store/`, and `supabase/migrations/` on `main` at
  `0322c44`.

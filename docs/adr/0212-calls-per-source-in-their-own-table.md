# ADR 0212: The Calls per API Key Live in Their Own Table and Decide on No Call

| Field | Value |
| ----- | ----- |
| Date | 2026-12-28 |
| Decided by | The owner asked which key makes the calls and how often a limit was hit. The agent of STA-1181 chose the parts below |
| Ticket | [STA-1181](https://linear.app/state-machine/issue/STA-1181), accessed 2026-12-28 |

## Context

All API keys and connected apps of an account share one daily and one per-minute limit. The upsert
of `access.api_usage` locks one row per account, channel, and UTC day, and this lock makes the limits
hold for calls at the same time
([ADR 0062](0062-quota-limits-hold-for-the-first-call-of-a-day.md)). The table holds no key. A call
that a limit rejects leaves no trace.

## Assumptions

- A count that a rare failure loses is acceptable, because the counts are for display.
- One line for all connected apps answers the question of the user. The tokens name the client of a
  connected app, so a later ticket can split the line.

## Decision

1. **A new table, `access.api_usage_by_source`, holds the counts per account, call source, and UTC
   day:** the allowed calls, and the calls that each limit rejected. A call source, or source, is an
   API key, or all connected apps together.
2. **The counts never decide on a call.** If a count fails, the API logs it, and the call goes on.
3. **The count runs at the same time as the handler, in its own task.** The response waits for it
   for 250 ms at most. A count that takes longer goes on after the response. At most 4 counts per
   instance hold a connection at the same time, so slow counts leave the other connections of the
   pool to the other adapters. A count that waits more than 5 s for its turn fails.
4. **A new port, `SourceUsageStore`, writes and lists the counts.** `QuotaStore` stays unchanged.
5. **Calls of the website are not in the table.**
6. **A row stays 400 days**, as the rows of `access.api_usage` do
   ([ADR 0117](0117-usage-rows-stay-400-days.md)), and the same daily job deletes it.

## Options Considered

| Option | Keeps one lock per account | Extra writes per call |
| ------ | -------------------------- | --------------------- |
| **A (chosen): a second table** | Yes | 1 |
| B: a key column in `access.api_usage` | No. Each key gets its own row, so the limit needs a sum over rows and a new lock | 0 |
| C: the counts from the logs | Yes | 0. The logs name no key, and the website cannot read them |

## Consequences

- Each API call costs one more small write, also a call that a limit rejects.
- Cloud Run gives an instance no CPU between requests. A count that is still open after its response
  can wait for the next request, or get lost if the instance stops.
- The sum of the calls per source can be lower than the calls in `access.api_usage` if a count
  failed or got lost.
- There are no counts per source for the days before the deploy.

## Open Questions

- Whether a user needs one line per connected app.

## Sources

- `api/src/middleware/quota/`, `api/src/implementations/pg_quota_store/`, and
  `supabase/migrations/` on `main` at `242cefa`.

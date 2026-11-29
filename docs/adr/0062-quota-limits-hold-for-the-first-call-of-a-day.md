# ADR 0062: The Quota Limits Hold for the First Call of a Day

| Field | Value |
| ----- | ----- |
| Status | Accepted by the project lead on 2026-11-29 ([STA-574 comment `fc68ec0d`](https://linear.app/state-machine/issue/STA-574#comment-fc68ec0d), accessed 2026-11-29) |
| Date | 2026-11-29 |
| Deciders | The project lead |
| Ticket | [STA-574](https://linear.app/state-machine/issue/STA-574), accessed 2026-11-29 |

## Context

STA-574 adds the `QuotaStore` port to `storage`. Its method `consume` counts one `/v1` call with a
weight against a daily limit and a per-minute limit. The store keeps one row per account, channel,
and UTC day. The first call of a day creates the row.

On 2026-11-29, before STA-574 changed it, the Linear document "Access Control for `/v1`: Tokens,
API Keys, and Quotas (Draft)", section "The Atomic Update", held this statement for the Postgres
adapter:

```sql
INSERT INTO access.api_usage AS u
    (account_id, channel, day, calls, minute_start, minute_calls)
VALUES
    ($1, $2, (now() AT TIME ZONE 'UTC')::date, $3, date_trunc('minute', now()), $3)
ON CONFLICT (account_id, channel, day) DO UPDATE SET
    ...
WHERE u.calls + $3 <= $4
  AND (...) <= $5
```

The `WHERE` clause belongs to `DO UPDATE`. It does not run on the insert, so the first call of a day
counts at any weight. The same section says: "The first call of a day inserts the row. Its weight
never passes a limit, because every limit is above the largest weight."

That rests on the limits. The limits come from `PLAN_LIMITS` at start (STA-576), and the weights
come from the API version of the call. No code ties the two together.

The choice binds the fake of STA-574 and the Postgres adapter of STA-580.

## Decision

1. **`consume` rejects any call whose weight passes a limit, the first call of a day too.** The
   rejected first call returns counts of 0 and writes no row.
2. **The Postgres adapter keeps the rule on the insert path.** For example, it rejects a call
   whose weight passes a limit before it runs the statement.

## Options Considered

The facts of the table come from the statement quoted in "Context".

| Option | A first call of weight 5 against a daily limit of 4 | Rules in the contract | Change to the statement of the design |
| ------ | --------------------------------------------------- | --------------------- | ------------------------------------- |
| **A (chosen): limits hold for every call** | Rejected, nothing counts | One | A check before the insert |
| B: the first call of a day always counts | Counts 5, above the limit of 4 | Two: one for the first call, one for the rest | None |

- A gives every call one rule, so the counts never pass a limit.
- B lets a heavy first call pass a limit, if a later change of the limits or of the weights breaks
  the assumption of the design.

## Consequences

- The contract checks `should_reject_the_first_call_of_a_day_when_its_weight_passes_a_limit` and
  `should_return_none_when_the_only_call_of_the_day_was_rejected` hold every implementor to the
  rule.
- With the planned limits and weights, A and B give the same result, because every limit is above
  the largest weight.
- The decision does not cover a limit of 0. Such a limit rejects every call, and STA-576 rejects it
  at start.

## Open Questions

- None.

## Sources

- [STA-576](https://linear.app/state-machine/issue/STA-576), "Definition of Done": "Parsing fails
  with a config error if a plan is missing, a limit is 0", accessed 2026-11-29.

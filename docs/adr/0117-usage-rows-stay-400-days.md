# ADR 0117: The Usage Rows Stay 400 Days

| Field | Value |
| ----- | ----- |
| Status | Accepted by the owner of STA-588 on 2026-12-09 ([STA-588 comment `3e2164d0`](https://linear.app/state-machine/issue/STA-588#comment-3e2164d0), accessed 2026-12-09) |
| Date | 2026-12-08 |
| Deciders | The owner of STA-588 |
| Ticket | [STA-588](https://linear.app/state-machine/issue/STA-588), accessed 2026-12-08 |

## Context

`access.api_usage` holds one row per account, channel, and UTC day. Each row counts the calls of
that day. Without a limit, the table keeps every row forever.

A **usage row** is one row of `access.api_usage`. The **retention** is the number of days a usage
row stays after its day.

Facts on 2026-12-08:

- The access control design of `/v1` keeps the usage rows for 400 days: a yearly plan plus one
  month for billing disputes. STA-588 copies this number into its Definition of Done.
- `AccountPlan` in `api/src/shared/account_plan/mod.rs` names four plans. A plan sets the API
  access, the quotas, and the depth of data. No code prices a call, so a usage row shows that a
  quota held, not what a customer pays.
- The owner asked in the session of STA-588 whether 400 days is a good limit, and kept it.

A deleted row is gone. A shorter retention later deletes rows that the current one keeps.

## Decision

1. **A usage row stays 400 days after its day, in UTC.** The row of the day 400 days before the
   current UTC day stays. The row of the day before it goes.
2. **No other table keeps a copy or a sum of the deleted rows.**

## Options Considered

| Option | Covers a dispute about the last yearly plan | Rows per account and channel |
| ------ | ------------------------------------------- | ---------------------------- |
| **A (chosen): 400 days** | Yes, with 35 days after the end of the plan | 401 at most |
| B: 120 days | No | 121 at most |
| C: No retention | Yes | One more each day, without end |

- A covers a whole yearly plan and the month after it.
- B deletes the rows of a yearly plan before the plan ends.
- C keeps the usage of an account for longer than any dispute needs.

## Consequences

- A dispute about calls older than 400 days finds no usage row.
- If a plan ever prices each call, the usage rows become billing records. Then this retention needs
  a new decision.
- The decision does not cover the job that deletes the rows. ADR 0118 holds that choice.

## Open Questions

- The dispute window of the payment provider is not checked. If a card network lets a customer
  dispute a charge later than 400 days after the day of the call, the retention needs a new
  decision. The owner of the payment integration answers this.

## Sources

- `api/src/shared/account_plan/mod.rs` on `main` at `c48b7f63`, read on 2026-12-08.
- The Definition of Done of [STA-588](https://linear.app/state-machine/issue/STA-588), accessed
  2026-12-08.
